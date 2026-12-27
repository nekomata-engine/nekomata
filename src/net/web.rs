//! The web transport: the browser's own WebSocket, through
//! `web/neko_net.js`.
//!
//! The browser moves the bytes. It calls [`report`] from its event loop,
//! between two frames, so the [`Inbox`] fills without the game's help and
//! nothing here waits.

use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use super::inbox::{self, Inbox, Status};
use super::{CLOSE_GRACE, MESSAGE_OVERHEAD, Message, Request};

unsafe extern "C" {
    // Defined by `web/neko_net.js` and linked via `--js-library`. The
    // browser's side is known by the address of its `Listener`. Each function
    // is done with the pointers it gets when it returns, except
    // `neko_net_open`, which keeps the listener until `neko_net_end` or until
    // `report` returns 0.
    fn neko_net_open(
        listener: *const c_void,
        report: Report,
        url: *const u8,
        url_len: usize,
        protocols: *const u8,
        protocols_len: usize,
    ) -> i32;
    fn neko_net_read(to: *mut u8);
    fn neko_net_send(listener: *const c_void, bytes: *const u8, len: usize, binary: i32);
    fn neko_net_unsent(listener: *const c_void, overhead: usize) -> usize;
    fn neko_net_close(
        listener: *const c_void,
        code: i32,
        reason: *const u8,
        reason_len: usize,
        grace_ms: i32,
    );
    fn neko_net_end(listener: *const c_void);
}

type Report = extern "C" fn(*const c_void, i32, usize, i32) -> i32;

/// What [`report`] tells, as `web/neko_net.js` numbers it.
mod kind {
    pub(super) const OPENED: i32 = 0;
    pub(super) const TEXT: i32 = 1;
    pub(super) const BINARY: i32 = 2;
    /// Both sides closed it: comes with the code and the reason.
    pub(super) const CLOSED: i32 = 3;
    /// It ended any other way. Browsers don't tell a page why.
    pub(super) const LOST: i32 = 4;
    /// The browser wouldn't even try: comes with what it says.
    pub(super) const REFUSED: i32 = 5;
}

/// The code a browser gives a close that came without one.
const NO_CODE: i32 = 1005;

/// Who hears what happens to a browser's WebSocket.
struct Listener {
    inbox: Arc<Inbox>,
    /// What an error calls the server.
    server: String,
    /// Held until the connection is over.
    _running: Arc<()>,
}

/// The game's end of a browser's WebSocket. Dropping it closes the
/// WebSocket and stops the reports.
pub(super) struct Link {
    /// On the heap, so that the address the browser's side knows stays.
    listener: Rc<Listener>,
}

impl Link {
    /// Starts connecting. The browser refuses some connections right away,
    /// such as `ws://` from a page loaded over HTTPS.
    pub(super) fn open(request: Request, inbox: Arc<Inbox>, running: Arc<()>) -> Option<Self> {
        let url = request.url.to_string();
        let protocols = request.protocols.join(",");
        let listener = Rc::new(Listener {
            inbox,
            server: request.server(),
            _running: running,
        });
        // SAFETY: the listener stays where it is until `drop` has the
        // browser's side forget it. A refused one is already forgotten.
        let opened = unsafe {
            neko_net_open(
                Rc::as_ptr(&listener).cast(),
                report,
                url.as_ptr(),
                url.len(),
                protocols.as_ptr(),
                protocols.len(),
            )
        };
        (opened != 0).then(|| Self { listener })
    }

    /// What the browser's side knows the connection by.
    fn key(&self) -> *const c_void {
        Rc::as_ptr(&self.listener).cast()
    }

    pub(super) fn send(&self, message: Message) {
        let (bytes, binary) = match &message {
            Message::Text(text) => (text.as_bytes(), 0),
            Message::Binary(bytes) => (bytes.as_slice(), 1),
        };
        // SAFETY: `bytes` outlives the call.
        unsafe { neko_net_send(self.key(), bytes.as_ptr(), bytes.len(), binary) }
    }

    /// What the messages the browser hasn't sent count for.
    pub(super) fn unsent(&self) -> usize {
        // SAFETY: only reads the browser's side.
        unsafe { neko_net_unsent(self.key(), MESSAGE_OVERHEAD) }
    }

    pub(super) fn close(&self, code: Option<u16>, reason: String) {
        // SAFETY: `reason` outlives the call.
        unsafe {
            neko_net_close(
                self.key(),
                code.map_or(0, i32::from),
                reason.as_ptr(),
                reason.len(),
                CLOSE_GRACE.as_millis() as i32,
            );
        }
    }

    /// Ends the connection as dropping the link does: the browser sends what
    /// is left on its own.
    pub(super) fn finish(self, _by: Instant) {}
}

impl Drop for Link {
    fn drop(&mut self) {
        // SAFETY: the browser's side doesn't use the listener after this.
        unsafe { neko_net_end(self.key()) }
    }
}

/// Hears from the browser. `len` is the size of what comes with it, for
/// [`incoming`]. Returns 0 once the connection is over, also when the inbox
/// ended it: it opened too late, or a message didn't fit.
extern "C" fn report(listener: *const c_void, kind: i32, len: usize, code: i32) -> i32 {
    // SAFETY: the browser's side forgets a listener before it goes away.
    let Listener { inbox, server, .. } = unsafe { &*listener.cast::<Listener>() };
    match kind {
        kind::OPENED => inbox.opened(),
        // Before making room for it.
        kind::TEXT | kind::BINARY if len > inbox::MAX_UNREAD_BYTES => {
            inbox.failed(inbox::too_big());
        }
        kind::TEXT => inbox.message(Message::Text(incoming_text(len))),
        kind::BINARY => inbox.message(Message::Binary(incoming(len))),
        kind::CLOSED => {
            let code = u16::try_from(code).ok().filter(|_| code != NO_CODE);
            inbox.closed(code, incoming_text(len));
        }
        kind::REFUSED => {
            let mut why = incoming_text(len);
            // The browser quotes the URL, which may hold a token.
            if why.contains("://") {
                why = "the browser refuses the URL".into();
            }
            inbox.failed(format!("can't connect to {server}: {why}"));
        }
        kind::LOST if inbox.status() == Status::Connecting => inbox.failed(format!(
            "can't connect to {server}: the server can't be reached or refused the connection"
        )),
        _ => inbox.failed("the connection was lost".into()),
    }
    i32::from(inbox.status() != Status::Closed)
}

/// The `len` bytes that come with what is being reported.
fn incoming(len: usize) -> Vec<u8> {
    let mut bytes = vec![0; len];
    // SAFETY: the browser's side writes the `len` bytes it announced.
    unsafe { neko_net_read(bytes.as_mut_ptr()) };
    bytes
}

/// [`incoming`] as text, which the browser's side encodes as UTF-8.
fn incoming_text(len: usize) -> String {
    String::from_utf8_lossy(&incoming(len)).into_owned()
}
