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
//!   the same functions: `open`, `send`, `close`, `finish`, and `unsent`,
//!   what the messages it hasn't handed to the network count for
//!   ([`Message::unsent_len`]). It
//!   reports what happens to the [`Inbox`], from any thread, and never sees
//!   Lua. `open` gives `None` when it couldn't start, after reporting the
//!   failure. A link keeps the `running` it gets until it has ended, so that
//!   closed ones still count. Dropping a link ends the connection without
//!   waiting, and `finish` does the same but lets its last bytes leave the
//!   process.
//!
//! The fixed limits are on the neutral side too: how many connections are
//! open, how long one has to open and how much waits to be sent here, how
//! much waits to be read in `inbox.rs`, which also keeps the time to open.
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

/// How many connections a **session** has open at once, those still
/// connecting or closing included.
const MAX_OPEN: usize = 8;

/// How many connections a **session** has running at once, those that are
/// closed and haven't ended yet included. A native one that was looking up its
/// server's name when the game closed it goes on until the lookup is over,
/// which can take most of a minute. Far more than a game reaches that gives up
/// on a server after a few seconds and tries again.
const MAX_RUNNING: usize = 64;

/// How long a connection has to open.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// How many bytes of messages wait to be sent at most, each with its
/// [`MESSAGE_OVERHEAD`].
const MAX_UNSENT_BYTES: usize = 16 << 20;

/// What a message waiting to be sent counts for besides its own bytes: about
/// what keeping it takes, so that empty ones can't fill the memory.
const MESSAGE_OVERHEAD: usize = 64;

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

    /// What it counts for while it waits to be sent.
    fn unsent_len(&self) -> usize {
        self.len() + MESSAGE_OVERHEAD
    }
}

/// What `net.connect` asks for, already checked by `args.rs`.
struct Request {
    /// A `ws://` or `wss://` URL with a host.
    url: http::Uri,
    /// The subprotocols to offer the server, most wanted first.
    protocols: Vec<String>,
}

impl Request {
    /// The server as an error names it: the URL's scheme, host and port. The
    /// rest of a URL can hold a token, and players post errors in public.
    fn server(&self) -> String {
        let scheme = self.url.scheme_str().unwrap_or_default();
        let server = self.url.authority().map_or("", |a| a.as_str());
        format!("{scheme}://{server}")
    }
}

/// Where a transport that opens its own sockets connects to.
#[cfg(not(web))]
impl Request {
    /// Whether the connection runs over TLS.
    fn is_secure(&self) -> bool {
        self.url.scheme_str() == Some("wss")
    }

    /// The server's name or address.
    fn host(&self) -> &str {
        // The brackets round an IPv6 address are the URL's, not the address's.
        let host = self.url.host().unwrap_or_default();
        host.trim_start_matches('[').trim_end_matches(']')
    }

    fn port(&self) -> u16 {
        let default = if self.is_secure() { 443 } else { 80 };
        self.url.port_u16().unwrap_or(default)
    }
}

/// The close code of a connection that simply ends. A browser lets a page
/// send no other the protocol defines.
const NORMAL_CLOSE: u16 = 1000;

/// How long the server gets to answer a close before the connection ends
/// without its answer. It starts over while the server still takes what was
/// queued before the close.
const CLOSE_GRACE: Duration = Duration::from_secs(2);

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
    connect_timeout: Duration,
    /// The connections games still hold.
    held: RefCell<Vec<Weak<Connection>>>,
    /// Every transport at work holds a clone, a closed connection's too
    /// until it has ended.
    running: Arc<()>,
}

impl Connections {
    pub(crate) fn new() -> Self {
        Self {
            reachable: true,
            access: OnceCell::new(),
            connect_timeout: CONNECT_TIMEOUT,
            held: RefCell::default(),
            running: Arc::default(),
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

    /// Has every connection still connecting see `time` go by, for tests
    /// that can't wait [`CONNECT_TIMEOUT`].
    #[cfg(all(test, desktop))]
    fn pretend_later(&self, time: Duration) {
        for connection in self.held.borrow().iter().filter_map(Weak::upgrade) {
            connection.inbox.pretend_later(time);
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
        // One is this side's own.
        if Arc::strong_count(&self.running) > MAX_RUNNING {
            return Err(format!(
                "{MAX_RUNNING} connections are still running in the background, those the \
                 game closed included; wait longer before connecting again"
            ));
        }
        let inbox = Arc::new(Inbox::new(self.connect_timeout));
        let link = if self.reachable {
            transport::Link::open(request, Arc::clone(&inbox), Arc::clone(&self.running))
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
        self.drop_link_if_closed();
        self.inbox.status()
    }

    /// Lets go of the transport's side once the connection is closed: the
    /// inbox can end it without the transport.
    fn drop_link_if_closed(&self) {
        if self.inbox.status() == Status::Closed {
            *self.link.borrow_mut() = None;
        }
    }

    /// How many events wait to be read.
    fn unread(&self) -> usize {
        self.drop_link_if_closed();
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
        if link.unsent() + message.unsent_len() > MAX_UNSENT_BYTES {
            self.inbox.failed(format!(
                "more than {} MiB of sent messages were waiting for the network, \
                 counting {MESSAGE_OVERHEAD} bytes more for each; send less, or less often",
                MAX_UNSENT_BYTES >> 20
            ));
            *held = None;
            return false;
        }
        link.send(message);
        true
    }

    /// Closes the connection with an optional code and a reason. One that
    /// never opened closes at once; one already closing or closed stays as
    /// it is.
    fn close(&self, code: Option<u16>, reason: String) {
        match self.inbox.start_closing() {
            // A closed one may still have its link: the inbox can end the
            // connection without the transport.
            Status::Connecting | Status::Closed => *self.link.borrow_mut() = None,
            Status::Open => {
                if let Some(link) = &*self.link.borrow() {
                    link.close(code, reason);
                }
            }
            Status::Closing => {}
        }
    }
}
