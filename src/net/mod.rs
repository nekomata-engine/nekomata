//! **Connections** (ADR 0019): outgoing WebSocket links behind the `net`
//! engine table.
//!
//! A connection has a platform-neutral side and a transport:
//!
//! - [`Connection`] is what a game's handle holds. It and its [`Inbox`]
//!   keep the status and the unread events, and decide what every platform
//!   does the same way: when a message is sent or dropped, which events a
//!   close or a failure gives, and in what order.
//! - `transport::Link` moves the bytes. There is one per platform
//!   (`native.rs` on desktop and Android, `web.rs` in a browser), each with
//!   the same functions: `open`, `send`, `close`, and `unsent`, how many
//!   bytes of messages it hasn't handed to the network. It reports what
//!   happens to the [`Inbox`], from any thread, and never sees Lua. `open`
//!   gives `None` when it couldn't start, after reporting the failure.
//!   Dropping a link ends the connection.
//!
//! The fixed limits are on the neutral side too: how many connections are
//! open and how much waits to be sent here, the connect timeout and how
//! much waits to be read in `inbox.rs`.
//!
//! [`Connections`] belongs to the engine link, so it outlives a **reset**.
//! `args.rs` checks what a game passes, and `lua.rs` is the binding.

mod args;
mod inbox;
mod lua;
#[cfg(not(web))]
mod native;
#[cfg(all(test, desktop))]
pub(crate) mod test_server;
#[cfg(all(test, desktop))]
mod tests;
#[cfg(web)]
mod web;

pub(crate) use lua::register_api;

#[cfg(not(web))]
use native as transport;
#[cfg(web)]
use web as transport;

use std::cell::{OnceCell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use inbox::{Event, Inbox, Status};

/// How many connections a **session** has open at once, those still
/// connecting or closing included.
const MAX_OPEN: usize = 8;

/// How long a connection has to open.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// How many bytes of messages wait to be sent at most.
const MAX_UNSENT_BYTES: usize = 16 << 20;

/// A message, either way: text and binary stay apart, as WebSocket keeps
/// them.
#[derive(Debug)]
enum Message {
    Text(String),
    Binary(Vec<u8>),
}

impl Message {
    /// Its size in bytes.
    fn len(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Binary(bytes) => bytes.len(),
        }
    }
}

/// What `net.connect` asks for, already checked by `args.rs`.
struct Request {
    /// A `ws://` or `wss://` URL with a host.
    url: http::Uri,
    /// The subprotocols to offer the server, most wanted first.
    #[cfg_attr(web, expect(dead_code, reason = "the web transport isn't in yet"))]
    protocols: Vec<String>,
}

/// Every **connection** a **session** opened.
pub(crate) struct Connections {
    /// Whether connecting reaches the network; `nekomata check` never does.
    reachable: bool,
    /// Whether the game has **network access**: what the first game built
    /// on the engine link declared, since `_config` changes apply on
    /// restart, not on a **reset**.
    access: OnceCell<bool>,
    connect_timeout: Duration,
    /// The connections games still hold.
    held: RefCell<Vec<Weak<Connection>>>,
}

impl Connections {
    pub(crate) fn new() -> Self {
        Self {
            reachable: true,
            access: OnceCell::new(),
            connect_timeout: CONNECT_TIMEOUT,
            held: RefCell::default(),
        }
    }

    /// Connections that all fail without touching the network, for
    /// `nekomata check`.
    #[cfg(desktop)]
    pub(crate) fn unreachable() -> Self {
        Self {
            reachable: false,
            ..Self::new()
        }
    }

    /// Connections that fail when they haven't opened after `timeout`, for
    /// tests that can't wait [`CONNECT_TIMEOUT`].
    #[cfg(all(test, desktop))]
    fn with_connect_timeout(timeout: Duration) -> Self {
        Self {
            connect_timeout: timeout,
            ..Self::new()
        }
    }

    /// Records whether the game declares **network access**. Only the
    /// first call counts.
    pub(crate) fn declare_access(&self, network: bool) {
        self.access.get_or_init(|| network);
    }

    fn has_access(&self) -> bool {
        self.access.get().copied().unwrap_or(false)
    }

    /// Starts connecting, or says why the game may not. A network failure
    /// arrives as events.
    fn connect(&self, request: Request) -> Result<Rc<Connection>, String> {
        let mut held = self.held.borrow_mut();
        held.retain(|c| c.strong_count() > 0);
        let open = held
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|c| c.status() != Status::Closed)
            .count();
        if open >= MAX_OPEN {
            return Err(format!(
                "{MAX_OPEN} connections are already open, the most a game can have; \
                 close the ones it no longer uses with conn:close()"
            ));
        }
        let inbox = Arc::new(Inbox::new(self.connect_timeout));
        let link = if self.reachable {
            transport::Link::open(request, Arc::clone(&inbox))
        } else {
            inbox.failed("nekomata check doesn't connect to the network".into());
            None
        };
        let connection = Rc::new(Connection {
            inbox,
            link: RefCell::new(link),
        });
        held.push(Rc::downgrade(&connection));
        Ok(connection)
    }
}

/// One **connection**. Dropping it closes it.
struct Connection {
    inbox: Arc<Inbox>,
    /// The platform's side; `None` once there is nothing left to end.
    link: RefCell<Option<transport::Link>>,
}

impl Connection {
    fn status(&self) -> Status {
        let status = self.inbox.status();
        if status == Status::Closed {
            // The inbox can end the connection without the transport.
            *self.link.borrow_mut() = None;
        }
        status
    }

    /// How many events wait to be read.
    fn unread(&self) -> usize {
        self.status();
        self.inbox.unread()
    }

    /// Takes the oldest unread event.
    fn next_event(&self) -> Option<Event> {
        self.inbox.next()
    }

    /// Queues `message` for sending, without blocking. Returns whether it
    /// was queued: only an open connection sends, and one with too much
    /// waiting already fails.
    fn send(&self, message: Message) -> bool {
        if self.status() != Status::Open {
            return false;
        }
        let mut held = self.link.borrow_mut();
        let Some(link) = &*held else { return false };
        if link.unsent() + message.len() > MAX_UNSENT_BYTES {
            self.inbox.failed(format!(
                "more than {} MiB of sent messages were waiting for the network; \
                 send less, or less often",
                MAX_UNSENT_BYTES >> 20
            ));
            *held = None;
            return false;
        }
        link.send(message);
        true
    }

    /// Closes the connection with an optional code and a reason. One that
    /// never opened closes at once; one already closing or closed is left
    /// alone.
    fn close(&self, code: Option<u16>, reason: String) {
        match self.inbox.start_closing() {
            Status::Connecting => *self.link.borrow_mut() = None,
            Status::Open => {
                if let Some(link) = &*self.link.borrow() {
                    link.close(code, reason);
                }
            }
            Status::Closing | Status::Closed => {}
        }
    }
}
