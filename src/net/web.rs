//! The web transport. Not built yet: every connection fails.

use std::sync::Arc;
use std::time::Instant;

use super::inbox::Inbox;
use super::{Message, Request};

pub(super) struct Link;

impl Link {
    pub(super) fn open(request: Request, inbox: Arc<Inbox>) -> Option<Self> {
        inbox.failed(format!(
            "can't connect to {}: connections don't work on the web yet",
            request.url
        ));
        None
    }

    pub(super) fn send(&self, _message: Message) {}

    pub(super) fn unsent(&self) -> usize {
        0
    }

    pub(super) fn close(&self, _code: Option<u16>, _reason: String) {}

    /// The browser sends what is queued on its own.
    pub(super) fn finish(self, _by: Instant) {}
}
