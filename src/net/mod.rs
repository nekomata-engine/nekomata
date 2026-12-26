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
//!   the same functions: `open`, `send`, `close` and `finish`. It reports
//!   what happens to the [`Inbox`], from any thread, and never sees Lua.
//!   `open` gives `None` when it couldn't start, after reporting the
//!   failure. Dropping a link ends the connection without waiting, and
//!   `finish` does the same but lets its last bytes leave the process.
//!
//! [`Connections`] belongs to the engine link, so it outlives a **reset**,
//! which closes every connection. **Live reload** and pauses don't touch
//! them: events wait in the [`Inbox`] until the game reads them.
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
#[cfg(not(web))]
mod tls;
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
use std::time::{Duration, Instant};

use inbox::{Event, Inbox, Status};

/// A message, either way: text and binary stay apart, as WebSocket keeps
/// them.
#[derive(Debug)]
enum Message {
    Text(String),
    Binary(Vec<u8>),
}

/// What `net.connect` asks for, already checked by `args.rs`.
struct Request {
    /// A `ws://` or `wss://` URL with a host.
    url: http::Uri,
    /// The subprotocols to offer the server, most wanted first.
    #[cfg_attr(web, expect(dead_code, reason = "the web transport isn't in yet"))]
    protocols: Vec<String>,
}

/// The close code of a connection that simply ends. A browser lets a page
/// send no other the protocol defines.
const NORMAL_CLOSE: u16 = 1000;

/// How long quitting may take to hand every connection's last bytes to the
/// system. It takes far less unless the machine is overloaded.
const QUIT_GRACE: Duration = Duration::from_millis(100);

/// Every **connection** a **session** opened.
pub(crate) struct Connections {
    /// Whether connecting reaches the network; `nekomata check` never does.
    reachable: bool,
    /// Whether the game has **network access**: what the first game built
    /// on the engine link declared, since `_config` changes apply on
    /// restart, not on a **reset**.
    access: OnceCell<bool>,
    /// The connections games still hold.
    held: RefCell<Vec<Weak<Connection>>>,
}

impl Connections {
    pub(crate) fn new() -> Self {
        Self {
            reachable: true,
            access: OnceCell::new(),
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

    /// Records whether the game declares **network access**. Only the
    /// first call counts.
    pub(crate) fn declare_access(&self, network: bool) {
        self.access.get_or_init(|| network);
    }

    fn has_access(&self) -> bool {
        self.access.get().copied().unwrap_or(false)
    }

    /// Starts connecting. A network failure arrives as events.
    fn connect(&self, request: Request) -> Rc<Connection> {
        let inbox = Arc::new(Inbox::new());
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
        let mut held = self.held.borrow_mut();
        held.retain(|c| c.strong_count() > 0);
        held.push(Rc::downgrade(&connection));
        connection
    }

    /// Closes every connection, for a **reset**, and stops counting them:
    /// what the next run opens starts from none. A game that still holds
    /// one reads its `close`.
    pub(crate) fn close_all(&self) {
        for connection in self.take_held() {
            connection.close(Some(NORMAL_CLOSE), String::new());
        }
    }

    /// Closes every connection as the game quits, and gives what they still
    /// had to send a moment to leave the process, at most [`QUIT_GRACE`].
    /// Never waits for a server.
    pub(crate) fn quit(&self) {
        let by = Instant::now() + QUIT_GRACE;
        let held = self.take_held();
        for connection in &held {
            connection.close(Some(NORMAL_CLOSE), String::new());
        }
        for connection in &held {
            if let Some(link) = connection.link.take() {
                link.finish(by);
            }
        }
    }

    fn take_held(&self) -> Vec<Rc<Connection>> {
        let held = self.held.take();
        held.iter().filter_map(Weak::upgrade).collect()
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
        self.inbox.status()
    }

    /// How many events wait to be read.
    fn unread(&self) -> usize {
        self.inbox.unread()
    }

    /// Takes the oldest unread event.
    fn next_event(&self) -> Option<Event> {
        self.inbox.next()
    }

    /// Queues `message` for sending, without blocking. Returns whether it
    /// was queued: only an open connection sends.
    fn send(&self, message: Message) -> bool {
        match &*self.link.borrow() {
            Some(link) if self.status() == Status::Open => {
                link.send(message);
                true
            }
            _ => false,
        }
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
