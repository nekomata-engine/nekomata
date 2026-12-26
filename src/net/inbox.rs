//! Where a connection's transport reports what happens and the game reads
//! it: the status and the queue of unread events, shared across threads.
//!
//! The rules every platform follows live here, so a transport reports
//! plainly and may report late: the queue ends with exactly one `close`,
//! an `error` comes right before it, and nothing follows it.
//!
//! The time a connection has to open is kept here too. Nothing waits on it:
//! whoever looks at the inbox after it ran out finds the connection closed.
//! The transport hears of that, as of every ending it didn't report itself,
//! by reading [`Status::Closed`] or by its link being dropped.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::Message;

/// How many events wait to be read at most.
const MAX_UNREAD: usize = 1024;

/// How many bytes of messages wait to be read at most, so also the biggest
/// message a game can receive.
pub(super) const MAX_UNREAD_BYTES: usize = 16 << 20;

/// Where a connection is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Connecting,
    Open,
    /// The game closed it and the server hasn't answered yet.
    Closing,
    Closed,
}

impl Status {
    /// The status as Lua reads it.
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Connecting => "connecting",
            Self::Open => "open",
            Self::Closing => "closing",
            Self::Closed => "closed",
        }
    }
}

/// What a game reads from `events()`.
#[derive(Debug)]
pub(super) enum Event {
    Open,
    Message(Message),
    Close {
        /// The code in the server's close, if it sent one.
        code: Option<u16>,
        reason: String,
        /// Whether both sides agreed to close.
        clean: bool,
    },
    Error(String),
}

/// The `error` for a message over [`MAX_UNREAD_BYTES`] on its own.
pub(super) fn too_big() -> String {
    format!(
        "the server sent a message over {} MiB, the most a game can receive",
        MAX_UNREAD_BYTES >> 20
    )
}

pub(super) struct Inbox(Mutex<State>);

struct State {
    status: Status,
    connect_timeout: Duration,
    /// When a connection still connecting fails.
    connect_by: Instant,
    /// The unread events. Only messages count towards the caps, so the
    /// `error` and `close` of a full queue still fit.
    unread: VecDeque<Event>,
    /// The size of the unread messages.
    unread_bytes: usize,
}

impl State {
    /// Ends a connection that isn't closed: an `error`, then an unclean
    /// `close`.
    fn fail(&mut self, message: String) {
        self.unread.push_back(Event::Error(message));
        self.end(None, String::new(), false);
    }

    fn end(&mut self, code: Option<u16>, reason: String, clean: bool) {
        self.status = Status::Closed;
        self.unread.push_back(Event::Close {
            code,
            reason,
            clean,
        });
    }
}

/// The game's side.
impl Inbox {
    /// The inbox of a connection that has `connect_timeout` from now to
    /// open.
    pub(super) fn new(connect_timeout: Duration) -> Self {
        Self(Mutex::new(State {
            status: Status::Connecting,
            connect_timeout,
            connect_by: Instant::now() + connect_timeout,
            unread: VecDeque::new(),
            unread_bytes: 0,
        }))
    }

    /// The state, after failing a connection that took too long to open.
    fn state(&self) -> MutexGuard<'_, State> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.status == Status::Connecting && Instant::now() >= state.connect_by {
            let seconds = state.connect_timeout.as_secs_f32();
            state.fail(format!(
                "the connection didn't open within {seconds} seconds"
            ));
        }
        state
    }

    pub(super) fn status(&self) -> Status {
        self.state().status
    }

    pub(super) fn unread(&self) -> usize {
        self.state().unread.len()
    }

    pub(super) fn next(&self) -> Option<Event> {
        let mut state = self.state();
        let event = state.unread.pop_front();
        if let Some(Event::Message(message)) = &event {
            state.unread_bytes -= message.len();
        }
        event
    }

    /// Starts a close the game asked for, and returns the status it found:
    /// an open connection is now closing, one still connecting is closed.
    pub(super) fn start_closing(&self) -> Status {
        let mut state = self.state();
        let found = state.status;
        match found {
            Status::Connecting => state.end(None, String::new(), false),
            Status::Open => state.status = Status::Closing,
            Status::Closing | Status::Closed => {}
        }
        found
    }
}

/// The transport's side.
impl Inbox {
    /// The connection is ready.
    #[cfg_attr(web, expect(dead_code, reason = "the web transport isn't in yet"))]
    pub(super) fn opened(&self) {
        let mut state = self.state();
        if state.status == Status::Connecting {
            state.status = Status::Open;
            state.unread.push_back(Event::Open);
        }
    }

    /// A message arrived. One that arrives while closing is dropped, as in
    /// a browser. One that no longer fits fails the connection, which the
    /// transport must then end.
    #[cfg_attr(web, expect(dead_code, reason = "the web transport isn't in yet"))]
    pub(super) fn message(&self, message: Message) {
        let mut state = self.state();
        if state.status != Status::Open {
            return;
        }
        let bytes = message.len();
        if bytes > MAX_UNREAD_BYTES {
            state.fail(too_big());
        } else if state.unread_bytes + bytes > MAX_UNREAD_BYTES {
            state.fail(format!(
                "more than {} MiB of messages were waiting to be read; \
                 read conn:events() every frame",
                MAX_UNREAD_BYTES >> 20
            ));
        } else if state.unread.len() >= MAX_UNREAD {
            state.fail(format!(
                "more than {MAX_UNREAD} events were waiting to be read; \
                 read conn:events() every frame"
            ));
        } else {
            state.unread_bytes += bytes;
            state.unread.push_back(Event::Message(message));
        }
    }

    /// Both sides closed the connection, with the code (if any) and reason
    /// the server sent.
    #[cfg_attr(web, expect(dead_code, reason = "the web transport isn't in yet"))]
    pub(super) fn closed(&self, code: Option<u16>, reason: String) {
        let mut state = self.state();
        if state.status != Status::Closed {
            state.end(code, reason, true);
        }
    }

    /// The connection failed or was lost: an `error`, then an unclean
    /// `close`. Losing one that was closing anyway is only an unclean
    /// close.
    pub(super) fn failed(&self, message: String) {
        let mut state = self.state();
        match state.status {
            Status::Connecting | Status::Open => state.fail(message),
            Status::Closing => state.end(None, String::new(), false),
            Status::Closed => {}
        }
    }
}
