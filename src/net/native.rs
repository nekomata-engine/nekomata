//! The desktop and Android transport: one I/O thread for each
//! **connection**.
//!
//! The thread owns the socket. The game's side queues [`Order`]s on a
//! channel and wakes it; it reports to the [`Inbox`]. The socket never
//! blocks, not even to connect: the thread sleeps in [`Wire::rest`] until
//! the socket is ready or an order comes, so nothing waits on a slow server
//! and a dropped connection's thread ends at once. The exception is looking
//! up the host's name ([`IoThread::connect_tcp`]).

use std::cell::Cell;
use std::collections::VecDeque;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use polling::{Events, Poller};
use socket2::{Domain, SockRef, Type};
use tungstenite::client::IntoClientRequest;
use tungstenite::error::{CapacityError, ProtocolError};
use tungstenite::handshake::HandshakeError;
use tungstenite::handshake::client::Request as Handshake;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tungstenite::{Error, WebSocket};

use super::inbox::{self, Inbox, Status};
use super::{CLOSE_GRACE, Message, Request, tls};

/// How many bytes of messages, as `unsent` counts them, go to the WebSocket together. The next ones
/// wait until these are on the wire, so that `unsent` counts down as they
/// leave.
const BATCH_BYTES: usize = 64 << 10;

/// How long an address of the server's has to itself before the next one is
/// tried as well: what RFC 8305 recommends, for a host whose IPv6 address
/// leads nowhere.
const HEAD_START: Duration = Duration::from_millis(250);

/// How many bytes one call hands the system. Windows takes a send whole,
/// however big, while its socket's buffer has any room: one message would
/// count as sent long before it is, and go on being sent once the game
/// dropped the connection.
const SEND_BYTES: usize = 64 << 10;

/// How often an ending connection looks whether the server still takes what
/// was sent: nothing wakes the thread for that.
const GLANCE: Duration = Duration::from_millis(100);

/// How many bytes the thread reads before it looks at its orders again. A
/// server can send without end what makes no message, and the layers above
/// the socket would go on reading that.
const READ_BYTES: usize = 1 << 20;

/// How many bytes of answers to pings wait to be sent at most. Only a server
/// that pings without reading gets there: that is over 8000 of the biggest
/// pings.
const MAX_UNSENT_PONGS: usize = 1 << 20;

/// What the game's side asks of the I/O thread.
enum Order {
    Send(Message),
    Close(Option<u16>, String),
    /// Nobody holds the connection any more: end it.
    Abandon,
}

/// The game's end of a connection's I/O thread. Dropping it ends the
/// connection without waiting for the thread.
pub(super) struct Link {
    orders: Sender<Order>,
    poller: Arc<Poller>,
    /// Disconnects when the thread ends.
    ended: Receiver<()>,
    /// What the messages ordered and not yet on the wire count for.
    unsent: Arc<AtomicUsize>,
}

impl Link {
    /// Starts connecting on a new I/O thread.
    pub(super) fn open(request: Request, inbox: Arc<Inbox>, running: Arc<()>) -> Option<Self> {
        let start = || -> io::Result<Self> {
            let poller = Arc::new(Poller::new()?);
            let (orders, receiver) = channel();
            let (ending, ended) = channel::<()>();
            let unsent = Arc::new(AtomicUsize::new(0));
            let thread = IoThread {
                request,
                inbox: Arc::clone(&inbox),
                orders: receiver,
                poller: Arc::clone(&poller),
                outbox: Outbox::new(Arc::clone(&unsent)),
            };
            std::thread::Builder::new()
                .name("nekomata-net".into())
                .spawn(move || {
                    let _until_it_ends = (running, ending);
                    thread.run();
                })?;
            Ok(Self {
                orders,
                poller,
                ended,
                unsent,
            })
        };
        start()
            .map_err(|e| inbox.failed(format!("can't start the connection: {e}")))
            .ok()
    }

    pub(super) fn send(&self, message: Message) {
        self.unsent
            .fetch_add(message.unsent_len(), Ordering::Relaxed);
        self.order(Order::Send(message));
    }

    pub(super) fn unsent(&self) -> usize {
        self.unsent.load(Ordering::Relaxed)
    }

    pub(super) fn close(&self, code: Option<u16>, reason: String) {
        self.order(Order::Close(code, reason));
    }

    /// Ends the connection as dropping the link does, but waits for the
    /// thread, until `by` at the latest, so that its last bytes are with
    /// the system if the process ends next. An open connection's thread
    /// never waits for the server once told to end.
    pub(super) fn finish(self, by: Instant) {
        self.order(Order::Abandon);
        let left = by.saturating_duration_since(Instant::now());
        let _ = self.ended.recv_timeout(left);
    }

    fn order(&self, order: Order) {
        // A thread that has ended takes no orders: the inbox already has
        // the connection's `close`.
        let _ = self.orders.send(order);
        let _ = self.poller.notify();
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.order(Order::Abandon);
    }
}

/// How a connection ended, other than by failing.
enum Ending {
    /// Both sides closed it, with what the server's close said.
    Closed(Option<CloseFrame>),
    /// The game dropped it, or its inbox ended it, so there is nothing to
    /// report.
    Abandoned,
}

/// What the I/O thread works with, from connecting to the end.
struct IoThread {
    request: Request,
    inbox: Arc<Inbox>,
    orders: Receiver<Order>,
    poller: Arc<Poller>,
    outbox: Outbox,
}

impl IoThread {
    /// Connects, talks until the connection ends, and reports the ending.
    fn run(mut self) {
        match self.connect_and_talk() {
            Ok(Ending::Closed(frame)) => {
                let (code, reason) = frame.map_or((None, String::new()), |f| {
                    (Some(f.code.into()), f.reason.to_string())
                });
                self.inbox.closed(code, reason);
            }
            Ok(Ending::Abandoned) => {}
            Err(message) => self.inbox.failed(message),
        }
    }

    fn connect_and_talk(&mut self) -> Result<Ending, String> {
        let handshake = handshake_request(&self.request).map_err(|e| describe(&e))?;
        let wire = self
            .connect_tcp()
            .map_err(|e| format!("can't connect to {}: {e}", self.request.server()))?;
        let Some(wire) = wire.map(Rc::new) else {
            return Ok(Ending::Abandoned);
        };
        let stream = Socket(Rc::clone(&wire));
        if self.request.is_secure() {
            let stream = tls::secure(&self.request, stream)?;
            self.open_and_talk(handshake, stream, &wire)
        } else {
            self.open_and_talk(handshake, stream, &wire)
        }
    }

    /// Opens the WebSocket over `stream`, whose bytes travel on `wire`, and
    /// talks until the connection ends.
    fn open_and_talk<S: Read + Write>(
        &mut self,
        handshake: Handshake,
        stream: S,
        wire: &Wire,
    ) -> Result<Ending, String> {
        let Some(socket) = self.shake_hands(handshake, stream, wire)? else {
            return Ok(Ending::Abandoned);
        };
        self.inbox.opened();
        self.talk(socket, wire).map_err(|e| describe(&e))
    }

    /// Opens the TCP connection to the first of the host's addresses that
    /// answers. `None` when the game dropped the connection meanwhile.
    ///
    /// Looking up the host's name is the only step that blocks the thread:
    /// the system can't be told to give it up. A thread dropped there ends
    /// as soon as the lookup does, without connecting.
    fn connect_tcp(&self) -> io::Result<Option<Wire>> {
        let server = (self.request.host(), self.request.port());
        self.connect_to_first(server.to_socket_addrs()?)
    }

    /// [`connect_tcp`](Self::connect_tcp) to whichever of `addrs` answers
    /// first. The next one is tried when one fails or its [`HEAD_START`] is
    /// over, while those before it go on.
    fn connect_to_first(
        &self,
        addrs: impl Iterator<Item = SocketAddr>,
    ) -> io::Result<Option<Wire>> {
        let mut addrs = addrs.enumerate().peekable();
        let mut trying: Vec<Wire> = Vec::new();
        let mut next_at = Instant::now();
        let mut failure = io::Error::new(ErrorKind::NotFound, "the host has no address");
        loop {
            if self.is_abandoned() {
                return Ok(None);
            }
            if Instant::now() >= next_at
                && let Some((key, addr)) = addrs.next()
            {
                match Wire::connecting(addr, Arc::clone(&self.poller), key) {
                    Ok(wire) => {
                        trying.push(wire);
                        next_at = Instant::now() + HEAD_START;
                    }
                    Err(e) => failure = e,
                }
            }
            let more = addrs.peek().is_some();
            if trying.is_empty() {
                if more {
                    continue;
                }
                return Err(failure);
            }
            for wire in &trying {
                wire.write_blocked.set(true);
                wire.wake_when_ready(true)?;
            }
            let left = more.then(|| next_at.saturating_duration_since(Instant::now()));
            let mut events = Events::new();
            self.poller.wait(&mut events, left)?;
            for wire in std::mem::take(&mut trying) {
                // The socket takes writes once it has connected or failed,
                // and not before. Asking for the server's address instead
                // doesn't tell: Windows gives it while still connecting.
                if !events.iter().any(|e| e.key == wire.key && e.writable) {
                    trying.push(wire);
                    continue;
                }
                match wire.tcp.take_error() {
                    Ok(None) => return Ok(Some(wire)),
                    Ok(Some(e)) | Err(e) => {
                        failure = e;
                        next_at = Instant::now();
                    }
                }
            }
        }
    }

    /// Completes the WebSocket handshake over `stream`, whose bytes travel
    /// on `wire`. `None` when the game dropped the connection meanwhile.
    fn shake_hands<S: Read + Write>(
        &self,
        request: Handshake,
        stream: S,
        wire: &Wire,
    ) -> Result<Option<WebSocket<S>>, String> {
        // A bigger message fails as it arrives, not once it is all in memory.
        let config = WebSocketConfig::default()
            .max_message_size(Some(inbox::MAX_UNREAD_BYTES))
            .max_frame_size(Some(inbox::MAX_UNREAD_BYTES));
        let mut step = tungstenite::client::client_with_config(request, stream, Some(config));
        loop {
            match step {
                Ok((socket, _response)) => return Ok(Some(socket)),
                Err(HandshakeError::Failure(e)) => return Err(describe(&e)),
                Err(HandshakeError::Interrupted(unfinished)) => {
                    if self.is_abandoned() {
                        return Ok(None);
                    }
                    wire.rest(None).map_err(|e| describe(&e.into()))?;
                    step = unfinished.handshake();
                }
            }
        }
    }

    /// Carries out orders and reports messages until the connection ends.
    /// tungstenite answers the server's pings on its own.
    fn talk<S: Read + Write>(
        &mut self,
        mut socket: WebSocket<S>,
        wire: &Wire,
    ) -> Result<Ending, Error> {
        // Runs once the connection is ending: the game closed it, or the
        // server takes nothing more.
        let mut grace: Option<Grace> = None;
        loop {
            // Before any writing: what the server said before it hung up can
            // still be there, and on Windows not for long.
            let mut idle = false;
            match socket.read() {
                Ok(tungstenite::Message::Text(text)) => {
                    self.inbox.message(Message::Text(text.as_str().to_owned()));
                }
                Ok(tungstenite::Message::Binary(bytes)) => {
                    self.inbox.message(Message::Binary(bytes.into()));
                }
                Ok(tungstenite::Message::Close(frame)) => {
                    self.answer_close(&mut socket, wire);
                    return Ok(Ending::Closed(frame));
                }
                Ok(tungstenite::Message::Ping(data)) => self.outbox.answers(data.len())?,
                Ok(_) => {}
                Err(e) if is_blocked(&e) => idle = true,
                Err(e) => return Err(e),
            }
            // It opened too late, or its last message didn't fit.
            if self.inbox.status() == Status::Closed {
                self.outbox.say_goodbye(socket, wire);
                return Ok(Ending::Abandoned);
            }
            while let Some(order) = self.next_order() {
                match order {
                    Order::Send(message) => {
                        self.outbox.waiting.push_back(Outgoing::Message(message));
                    }
                    Order::Close(code, reason) => {
                        let frame = code.map(|code| CloseFrame {
                            code: code.into(),
                            reason: reason.into(),
                        });
                        self.outbox.waiting.push_back(Outgoing::Close(frame));
                        grace = Some(Grace::new(wire));
                    }
                    Order::Abandon => {
                        self.outbox.say_goodbye(socket, wire);
                        return Ok(Ending::Abandoned);
                    }
                }
            }
            self.outbox.write(&mut socket)?;
            if wire.write_failed.get() {
                grace.get_or_insert_with(|| Grace::new(wire));
            }
            // Also while messages keep coming: they don't extend it.
            let left = grace.as_mut().map(|grace| grace.left(wire));
            if left == Some(Duration::ZERO) {
                return Err(io::Error::from(ErrorKind::TimedOut).into());
            }
            if idle {
                wire.rest(left.map(|left| left.min(GLANCE)))?;
            }
        }
    }

    /// Sends the answer to the server's close, for as long as
    /// [`CLOSE_GRACE`] and while the game holds the connection. Nothing is
    /// read any more, and TLS needs no reads to send once it is connected.
    fn answer_close<S: Read + Write>(&self, socket: &mut WebSocket<S>, wire: &Wire) {
        let by = Instant::now() + CLOSE_GRACE;
        while socket.flush().is_err_and(|e| is_blocked(&e)) {
            // The server hears nothing more, so a message or a close is
            // dropped.
            while let Some(order) = self.next_order() {
                if matches!(order, Order::Abandon) {
                    return;
                }
            }
            let left = by.saturating_duration_since(Instant::now());
            if left.is_zero() || wire.rest_without_reading(left).is_err() {
                return;
            }
        }
    }

    /// The next order waiting, if any. The game's side going away is an
    /// [`Order::Abandon`].
    fn next_order(&self) -> Option<Order> {
        match self.orders.try_recv() {
            Ok(order) => Some(order),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Order::Abandon),
        }
    }

    /// Whether the game dropped a connection that hasn't opened: until it
    /// has, the only order is [`Order::Abandon`].
    fn is_abandoned(&self) -> bool {
        self.next_order().is_some()
    }
}

/// The WebSocket handshake's HTTP request.
fn handshake_request(request: &Request) -> Result<Handshake, Error> {
    let mut handshake = request.url.clone().into_client_request()?;
    if !request.protocols.is_empty() {
        let offered = request.protocols.join(", ").parse()?;
        handshake
            .headers_mut()
            .insert("Sec-WebSocket-Protocol", offered);
    }
    Ok(handshake)
}

/// Whether a connect that returned `error` goes on in the background.
fn is_under_way(error: &io::Error) -> bool {
    #[cfg(unix)]
    if error.raw_os_error() == Some(libc::EINPROGRESS) {
        return true;
    }
    error.kind() == ErrorKind::WouldBlock
}

/// The time an ending connection has left: [`CLOSE_GRACE`] from the last
/// time the server took something. So a slow server gets all that was
/// queued, and one that stopped reading can't hold the connection.
struct Grace {
    by: Instant,
    /// What the server had taken at the last look.
    delivered: u64,
}

impl Grace {
    fn new(wire: &Wire) -> Self {
        Self {
            by: Instant::now() + CLOSE_GRACE,
            delivered: wire.delivered(),
        }
    }

    fn left(&mut self, wire: &Wire) -> Duration {
        if wire.delivered() > self.delivered {
            *self = Self::new(wire);
        }
        self.by.saturating_duration_since(Instant::now())
    }
}

/// What goes out to the server.
enum Outgoing {
    Message(Message),
    Close(Option<CloseFrame>),
}

/// What the game sent, in order, until the wire takes it.
struct Outbox {
    waiting: VecDeque<Outgoing>,
    /// What the messages the WebSocket is writing count for.
    writing: usize,
    /// The size of the answers to pings since the wire last took everything.
    pongs: usize,
    /// What [`Link::unsent`] reads.
    unsent: Arc<AtomicUsize>,
}

impl Outbox {
    fn new(unsent: Arc<AtomicUsize>) -> Self {
        Self {
            waiting: VecDeque::new(),
            writing: 0,
            pongs: 0,
            unsent,
        }
    }

    /// Counts the answer the WebSocket gives a ping that came with `len`
    /// bytes. Fails when too many are waiting: nothing else limits them.
    fn answers(&mut self, len: usize) -> io::Result<()> {
        /// A small frame's header and mask.
        const HEADER: usize = 6;
        self.pongs += HEADER + len;
        if self.pongs > MAX_UNSENT_PONGS {
            return Err(io::Error::other(
                "the server sends pings but doesn't read the answers",
            ));
        }
        Ok(())
    }

    /// Writes as much as the wire takes without blocking.
    fn write<S: Read + Write>(&mut self, socket: &mut WebSocket<S>) -> Result<(), Error> {
        loop {
            match socket.flush() {
                Err(e) if is_blocked(&e) => return Ok(()),
                other => other?,
            }
            self.unsent.fetch_sub(self.writing, Ordering::Relaxed);
            self.writing = 0;
            self.pongs = 0;
            if self.waiting.is_empty() {
                return Ok(());
            }
            while self.writing < BATCH_BYTES
                && let Some(next) = self.waiting.pop_front()
            {
                self.write_one(socket, next)?;
            }
        }
    }

    fn write_one<S: Read + Write>(
        &mut self,
        socket: &mut WebSocket<S>,
        next: Outgoing,
    ) -> Result<(), Error> {
        unless_blocked(match next {
            Outgoing::Message(message) => {
                self.writing += message.unsent_len();
                socket.write(message.into())
            }
            Outgoing::Close(frame) => socket.close(frame),
        })
    }

    /// Ends the connection: sends what is waiting and a close, as far as
    /// the wire takes them without waiting, then hangs up.
    fn say_goodbye<S: Read + Write>(&mut self, mut socket: WebSocket<S>, wire: &Wire) {
        let _ = self.write_last(&mut socket);
        // TLS says its own goodbye as it drops, so before the wire ends.
        drop(socket);
        wire.hang_up();
    }

    fn write_last<S: Read + Write>(&mut self, socket: &mut WebSocket<S>) -> Result<(), Error> {
        while let Some(next) = self.waiting.pop_front() {
            self.write_one(socket, next)?;
        }
        socket.close(Some(CloseFrame {
            code: CloseCode::Normal,
            reason: "".into(),
        }))
    }
}

fn is_blocked(error: &Error) -> bool {
    matches!(error, Error::Io(e) if e.kind() == ErrorKind::WouldBlock)
}

/// `result`, with a full socket counted as success: tungstenite keeps what
/// it couldn't write for the next flush.
fn unless_blocked(result: Result<(), Error>) -> Result<(), Error> {
    match result {
        Err(e) if is_blocked(&e) => Ok(()),
        other => other,
    }
}

/// What went wrong, for the `error` event.
fn describe(error: &Error) -> String {
    match error {
        Error::Http(response) => format!(
            "the server refused the connection: it answered HTTP {}",
            response.status()
        ),
        Error::Protocol(ProtocolError::ResetWithoutClosingHandshake) => {
            "the connection was lost".into()
        }
        Error::Capacity(CapacityError::MessageTooLong { .. }) => inbox::too_big(),
        Error::Io(e) => tls::explain(e).unwrap_or_else(|| format!("the connection was lost: {e}")),
        other => other.to_string(),
    }
}

impl From<Message> for tungstenite::Message {
    fn from(message: Message) -> Self {
        match message {
            Message::Text(text) => Self::Text(text.into()),
            Message::Binary(bytes) => Self::Binary(bytes.into()),
        }
    }
}

/// The TCP connection and what the thread needs to sleep on it.
struct Wire {
    tcp: TcpStream,
    poller: Arc<Poller>,
    /// Which of the poller's sockets it is.
    key: usize,
    /// Whether a write found the socket full since the last rest.
    write_blocked: Cell<bool>,
    /// Whether the server takes nothing more. What it said before may still
    /// be there to read.
    write_failed: Cell<bool>,
    /// How many bytes the system took.
    written: Cell<u64>,
    /// How many more bytes may be read before the next rest.
    readable: Cell<usize>,
}

impl Wire {
    fn new(tcp: TcpStream, poller: Arc<Poller>, key: usize) -> io::Result<Self> {
        tcp.set_nonblocking(true)?;
        // A game's messages are small and shouldn't wait to be grouped.
        tcp.set_nodelay(true)?;
        // SAFETY: `Drop` takes the socket off the poller before closing it.
        unsafe { poller.add(&tcp, polling::Event::none(key))? };
        Ok(Self {
            tcp,
            poller,
            key,
            write_blocked: Cell::new(false),
            write_failed: Cell::new(false),
            written: Cell::new(0),
            readable: Cell::new(READ_BYTES),
        })
    }

    /// One that starts connecting to `addr`.
    fn connecting(addr: SocketAddr, poller: Arc<Poller>, key: usize) -> io::Result<Self> {
        let tcp = socket2::Socket::new(Domain::for_address(addr), Type::STREAM, None)?;
        let wire = Self::new(tcp.into(), poller, key)?;
        match SockRef::from(&wire.tcp).connect(&addr.into()) {
            Err(e) if !is_under_way(&e) => Err(e),
            _ => Ok(wire),
        }
    }

    /// How many bytes the server's system has confirmed.
    fn delivered(&self) -> u64 {
        self.written.get().saturating_sub(self.unconfirmed())
    }

    /// How many bytes the system took and the server's hasn't confirmed: on
    /// a slow network that can be seconds' worth. Windows doesn't say, so
    /// there it is 0: it holds little more than [`SEND_BYTES`] unless the
    /// network is fast.
    fn unconfirmed(&self) -> u64 {
        #[cfg(any(target_os = "linux", android))]
        {
            use std::os::fd::AsRawFd;
            let mut bytes: libc::c_int = 0;
            // SAFETY: the socket is open, and `TIOCOUTQ` writes one `c_int`.
            let asked = unsafe { libc::ioctl(self.tcp.as_raw_fd(), libc::TIOCOUTQ, &mut bytes) };
            if asked == 0 {
                return bytes.try_into().unwrap_or(0);
            }
        }
        #[cfg(target_vendor = "apple")]
        {
            use std::os::fd::AsRawFd;
            let mut bytes: libc::c_int = 0;
            let mut size = size_of::<libc::c_int>() as libc::socklen_t;
            // SAFETY: the socket is open, and `SO_NWRITE` writes one `c_int`.
            let asked = unsafe {
                libc::getsockopt(
                    self.tcp.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_NWRITE,
                    (&raw mut bytes).cast(),
                    &mut size,
                )
            };
            if asked == 0 {
                return bytes.try_into().unwrap_or(0);
            }
        }
        0
    }

    /// Sleeps until the socket has something to read, takes writes again
    /// (when one was blocked), an order comes, or `timeout` passes. May
    /// also wake for nothing. Ends at once when [`READ_BYTES`] cut the
    /// reading short: the system still has the rest, and the poller looks at
    /// what is there, not at what arrives.
    fn rest(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.wake_when_ready(true)?;
        self.poller.wait(&mut Events::new(), timeout)?;
        self.readable.set(READ_BYTES);
        Ok(())
    }

    /// [`rest`](Self::rest) for a thread that reads nothing more: what the
    /// server still sends would end every rest at once.
    fn rest_without_reading(&self, timeout: Duration) -> io::Result<()> {
        self.wake_when_ready(false)?;
        self.poller.wait(&mut Events::new(), Some(timeout))?;
        Ok(())
    }

    /// Has the poller's next wait end when the socket takes writes again, if
    /// one was blocked, or, with `reading`, has something to read.
    fn wake_when_ready(&self, reading: bool) -> io::Result<()> {
        let interest = polling::Event::new(self.key, reading, self.write_blocked.take());
        self.poller.modify(&self.tcp, interest)
    }

    /// Ends the TCP connection without waiting. Closing a socket with
    /// something left to read resets the connection, which can cost the
    /// server the last bytes sent to it, so this first reads what is there.
    fn hang_up(&self) {
        /// Enough for full socket buffers, so a server that never stops
        /// sending can't keep the thread.
        const MOST_READS: usize = 256;
        let _ = self.tcp.shutdown(Shutdown::Write);
        let mut unread = [0; 32 * 1024];
        for _ in 0..MOST_READS {
            if !matches!((&self.tcp).read(&mut unread), Ok(1..)) {
                return;
            }
        }
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        let _ = self.poller.delete(&self.tcp);
    }
}

/// The [`Wire`] as the stream the WebSocket (or a layer between) reads and
/// writes. It sits at the bottom, so it sees which way a layer above is
/// blocked.
struct Socket(Rc<Wire>);

impl Read for Socket {
    /// Says it is blocked after [`READ_BYTES`], until the thread rests.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let readable = &self.0.readable;
        let most = buf.len().min(readable.get());
        if most == 0 && !buf.is_empty() {
            return Err(ErrorKind::WouldBlock.into());
        }
        let read = (&self.0.tcp).read(&mut buf[..most])?;
        readable.set(readable.get() - read);
        Ok(read)
    }
}

impl Write for Socket {
    /// Once a write has failed, this drops what it gets as if it were sent.
    /// The layers above would stop at the error, with messages or the
    /// server's close still to read; instead the reading says how it ends.
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let wire = &self.0;
        if wire.write_failed.get() {
            return Ok(buf.len());
        }
        match send_in_pieces(buf, |piece| (&wire.tcp).write(piece)) {
            Ok(written) => {
                wire.written.set(wire.written.get() + written as u64);
                Ok(written)
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                wire.write_blocked.set(true);
                Err(e)
            }
            Err(_) => {
                wire.write_failed.set(true);
                Ok(buf.len())
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Has `send` take `buf`, at most [`SEND_BYTES`] a call, until it takes no
/// more. Returns how much it took; an error only when that is nothing.
fn send_in_pieces(
    buf: &[u8],
    mut send: impl FnMut(&[u8]) -> io::Result<usize>,
) -> io::Result<usize> {
    let mut taken = 0;
    for piece in buf.chunks(SEND_BYTES) {
        match send(piece) {
            Ok(sent) => {
                taken += sent;
                if sent < piece.len() {
                    break;
                }
            }
            // The next write meets it again.
            Err(_) if taken > 0 => break,
            Err(e) => return Err(e),
        }
    }
    Ok(taken)
}

// Not through a game: that takes a host name with two addresses, and no name
// has the same two on every machine.
#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    fn thread() -> (IoThread, Sender<Order>) {
        let (orders, receiver) = channel();
        let thread = IoThread {
            request: Request {
                url: "ws://two.example".parse().unwrap(),
                protocols: Vec::new(),
            },
            inbox: Arc::new(Inbox::new(super::super::CONNECT_TIMEOUT)),
            orders: receiver,
            poller: Arc::new(Poller::new().unwrap()),
            outbox: Outbox::new(Arc::default()),
        };
        (thread, orders)
    }

    /// Connects to the first of `ports` that answers, and says which.
    fn first_of(ports: &[u16]) -> io::Result<u16> {
        let (thread, _orders) = thread();
        let addrs: Vec<_> = ports.iter().map(|&p| ([127, 0, 0, 1], p).into()).collect();
        let started = Instant::now();
        let wire = thread.connect_to_first(addrs.into_iter())?.unwrap();
        assert!(started.elapsed() < Duration::from_secs(5), "too slow");
        Ok(wire.tcp.peer_addr().unwrap().port())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_address_that_never_answers_doesnt_keep_the_next_one_waiting() {
        let (dead, _full) = super::super::tests::full_server();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let live = server.local_addr().unwrap().port();
        assert_eq!(first_of(&[dead, live]).unwrap(), live);
        assert_eq!(first_of(&[live, dead]).unwrap(), live);
    }

    // Windows tries a refused address for 2 seconds, so there it is also one
    // that is slow to answer.
    #[test]
    fn a_refused_address_moves_on_to_the_next_until_none_is_left() {
        let gone = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let refused = gone.local_addr().unwrap().port();
        drop(gone);
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let live = server.local_addr().unwrap().port();
        assert_eq!(first_of(&[refused, live]).unwrap(), live);
        let error = first_of(&[refused, refused]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::ConnectionRefused);
    }

    #[test]
    fn a_rest_ends_at_once_while_something_is_left_to_read() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp = TcpStream::connect(server.local_addr().unwrap()).unwrap();
        let (mut sending, _) = server.accept().unwrap();
        let wire = Rc::new(Wire::new(tcp, Arc::new(Poller::new().unwrap()), 0).unwrap());
        sending.write_all(&[7; 100]).unwrap();
        // The first rest waits for the bytes. Those left are old news to the
        // next ones, which must still see them.
        for _ in 0..3 {
            let started = Instant::now();
            wire.rest(Some(Duration::from_secs(20))).unwrap();
            assert!(started.elapsed() < Duration::from_secs(10), "slept on");
            wire.readable.set(10);
            let mut read = [0; 50];
            assert_eq!(Socket(Rc::clone(&wire)).read(&mut read).unwrap(), 10);
            let blocked = Socket(Rc::clone(&wire)).read(&mut read).unwrap_err();
            assert_eq!(blocked.kind(), ErrorKind::WouldBlock);
        }
    }

    /// The WebSocket's stream, counting how often it is written to.
    struct Counted(Socket, Rc<Cell<usize>>);

    impl Read for Counted {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }

    impl Write for Counted {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.1.set(self.1.get() + 1);
            self.0.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }

    #[test]
    fn answering_a_close_sleeps_while_the_server_reads_nothing_and_sent_more() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let tcp = TcpStream::connect(server.local_addr().unwrap()).unwrap();
        let (mut sending, _) = server.accept().unwrap();
        let (thread, orders) = thread();
        let wire = Rc::new(Wire::new(tcp, Arc::clone(&thread.poller), 0).unwrap());
        let mut full = Socket(Rc::clone(&wire));
        // Full only once it stays so for a while: the system moves some on to
        // the server's side, and can make its buffers bigger.
        let mut full_for = 0;
        while full_for < 5 {
            full_for += 1;
            while full.write(&[0; 32 << 10]).is_ok() {
                full_for = 0;
            }
            while full.write(&[0; 1]).is_ok() {
                full_for = 0;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        sending.write_all(&[0x88, 0]).unwrap();
        let writes = Rc::new(Cell::new(0));
        let mut socket = WebSocket::from_raw_socket(
            Counted(full, Rc::clone(&writes)),
            tungstenite::protocol::Role::Client,
            None,
        );
        while !matches!(socket.read(), Ok(tungstenite::Message::Close(_))) {
            wire.rest(None).unwrap();
        }
        // More than the close, which nobody reads.
        sending.write_all(&[0; 1000]).unwrap();

        let poller = Arc::clone(&thread.poller);
        let game = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            orders.send(Order::Abandon).unwrap();
            poller.notify().unwrap();
        });
        writes.set(0);
        thread.answer_close(&mut socket, &wire);
        game.join().unwrap();
        // Once finds the socket full, and once more after the order came. A
        // system that found room after all takes the first one.
        assert!(writes.get() < 20, "{} writes", writes.get());
    }

    #[test]
    fn a_system_that_takes_any_send_whole_still_gets_a_big_message_bit_by_bit() {
        // Winsock's rule: a send fits while less than the buffer's size waits.
        const BUFFER: usize = 128 << 10;
        let mut waiting = 0;
        let mut send = |piece: &[u8]| {
            if waiting >= BUFFER {
                return Err(ErrorKind::WouldBlock.into());
            }
            waiting += piece.len();
            Ok(piece.len())
        };
        let message = vec![0; 12_000_000];
        let taken = send_in_pieces(&message, &mut send).unwrap();
        assert!((BUFFER..BUFFER + SEND_BYTES).contains(&taken), "{taken}");
        let full = send_in_pieces(&message[taken..], &mut send).unwrap_err();
        assert_eq!(full.kind(), ErrorKind::WouldBlock);
    }
}
