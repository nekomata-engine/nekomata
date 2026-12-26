//! Where a connection's transport reports what happens and the game reads
//! it: the status and the queue of unread events, shared across threads.
//!
//! The rules every platform follows live here, so a transport reports
//! plainly and may report late: the queue ends with exactly one `close`,
//! an `error` comes right before it, and nothing follows it.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::Message;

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

pub(super) struct Inbox(Mutex<State>);

struct State {
    status: Status,
    unread: VecDeque<Event>,
}

impl State {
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
    pub(super) fn new() -> Self {
        Self(Mutex::new(State {
            status: Status::Connecting,
            unread: VecDeque::new(),
        }))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn status(&self) -> Status {
        self.state().status
    }

    pub(super) fn unread(&self) -> usize {
        self.state().unread.len()
    }

    pub(super) fn next(&self) -> Option<Event> {
        self.state().unread.pop_front()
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
    /// a browser.
    #[cfg_attr(web, expect(dead_code, reason = "the web transport isn't in yet"))]
    pub(super) fn message(&self, message: Message) {
        let mut state = self.state();
        if state.status == Status::Open {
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
        if matches!(state.status, Status::Connecting | Status::Open) {
            state.unread.push_back(Event::Error(message));
        }
        if state.status != Status::Closed {
            state.end(None, String::new(), false);
        }
    }
}
