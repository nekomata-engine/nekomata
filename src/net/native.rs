//! The desktop and Android transport: one I/O thread for each
//! **connection**.
//!
//! The thread owns the socket. The game's side queues [`Order`]s on a
//! channel and wakes it; it reports to the [`Inbox`]. The socket never
//! blocks, not even to connect: the thread sleeps in [`Wire::rest`] until
//! the socket is ready or an order comes, so nothing waits on a slow server
//! and a dropped connection's thread ends at once. The exception is looking
//! up the host's name ([`connect_tcp`]).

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
use super::{Message, Request, tls};

/// How long the server gets to answer a close before the connection ends
/// without its answer, as browsers do.
const CLOSE_GRACE: Duration = Duration::from_secs(2);

/// How many bytes of messages go to the WebSocket together. The next ones
/// wait until these are on the wire, so that `unsent` counts down as they
/// leave.
const BATCH_BYTES: usize = 64 << 10;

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
    /// The size of the messages ordered and not yet on the wire.
    unsent: Arc<AtomicUsize>,
}

impl Link {
    /// Starts connecting on a new I/O thread.
    pub(super) fn open(request: Request, inbox: Arc<Inbox>) -> Option<Self> {
        let start = || -> io::Result<Self> {
            let poller = Arc::new(Poller::new()?);
            let (orders, receiver) = channel();
            let (running, ended) = channel::<()>();
            let thread_poller = Arc::clone(&poller);
            let thread_inbox = Arc::clone(&inbox);
            let unsent = Arc::new(AtomicUsize::new(0));
            let outbox = Outbox::new(Arc::clone(&unsent));
            std::thread::Builder::new()
                .name("nekomata-net".into())
                .spawn(move || {
                    let _running = running;
                    run(&request, &thread_inbox, &receiver, outbox, thread_poller);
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
        self.unsent.fetch_add(message.len(), Ordering::Relaxed);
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

/// The I/O thread: connects, talks until the connection ends, and reports
/// the ending.
fn run(
    request: &Request,
    inbox: &Inbox,
    orders: &Receiver<Order>,
    outbox: Outbox,
    poller: Arc<Poller>,
) {
    match connect_and_talk(request, inbox, orders, outbox, poller) {
        Ok(Ending::Closed(frame)) => {
            let (code, reason) = frame.map_or((None, String::new()), |f| {
                (Some(f.code.into()), f.reason.to_string())
            });
            inbox.closed(code, reason);
        }
        Ok(Ending::Abandoned) => {}
        Err(message) => inbox.failed(message),
    }
}

fn connect_and_talk(
    request: &Request,
    inbox: &Inbox,
    orders: &Receiver<Order>,
    outbox: Outbox,
    poller: Arc<Poller>,
) -> Result<Ending, String> {
    let handshake = handshake_request(request).map_err(|e| describe(&e))?;
    let wire = connect_tcp(&request.url, &poller, orders)
        .map_err(|e| format!("can't connect to {}: {e}", request.url))?;
    let Some(wire) = wire.map(Rc::new) else {
        return Ok(Ending::Abandoned);
    };
    let stream = Socket(Rc::clone(&wire));
    if request.url.scheme_str() == Some("wss") {
        let stream = tls::secure(&request.url, stream)?;
        open_and_talk(handshake, stream, &wire, inbox, orders, outbox)
    } else {
        open_and_talk(handshake, stream, &wire, inbox, orders, outbox)
    }
}

/// Opens the WebSocket over `stream`, whose bytes travel on `wire`, and
/// talks until the connection ends.
fn open_and_talk<S: Read + Write>(
    handshake: Handshake,
    stream: S,
    wire: &Wire,
    inbox: &Inbox,
    orders: &Receiver<Order>,
    outbox: Outbox,
) -> Result<Ending, String> {
    let Some(socket) = shake_hands(handshake, stream, wire, orders)? else {
        return Ok(Ending::Abandoned);
    };
    inbox.opened();
    talk(socket, wire, inbox, orders, outbox).map_err(|e| describe(&e))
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

/// Opens the TCP connection, trying each of the host's addresses in turn.
/// `None` when the game dropped the connection meanwhile.
///
/// Looking up the host's name is the only step that blocks the thread: the
/// system can't be told to give it up. A thread dropped there ends as soon
/// as the lookup does, without connecting.
fn connect_tcp(
    url: &http::Uri,
    poller: &Arc<Poller>,
    orders: &Receiver<Order>,
) -> io::Result<Option<Wire>> {
    // The brackets round an IPv6 address are the URL's, not the address's.
    let host = url.host().unwrap_or_default();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let default = if url.scheme_str() == Some("wss") {
        443
    } else {
        80
    };
    let mut failure = io::Error::new(ErrorKind::NotFound, "the host has no address");
    for addr in (host, url.port_u16().unwrap_or(default)).to_socket_addrs()? {
        if is_abandoned(orders) {
            return Ok(None);
        }
        match connect_to(addr, Arc::clone(poller), orders) {
            Err(e) => failure = e,
            done => return done,
        }
    }
    Err(failure)
}

/// [`connect_tcp`] to one address.
fn connect_to(
    addr: SocketAddr,
    poller: Arc<Poller>,
    orders: &Receiver<Order>,
) -> io::Result<Option<Wire>> {
    let tcp = socket2::Socket::new(Domain::for_address(addr), Type::STREAM, None)?;
    let wire = Wire::new(tcp.into(), poller)?;
    match SockRef::from(&wire.tcp).connect(&addr.into()) {
        Err(e) if !is_under_way(&e) => return Err(e),
        _ => {}
    }
    loop {
        if let Some(e) = wire.tcp.take_error()? {
            return Err(e);
        }
        if wire.tcp.peer_addr().is_ok() {
            return Ok(Some(wire));
        }
        // The socket takes writes once it has connected or failed.
        wire.write_blocked.set(true);
        wire.rest(None)?;
        if is_abandoned(orders) {
            return Ok(None);
        }
    }
}

/// Whether a connect that returned `error` goes on in the background.
fn is_under_way(error: &io::Error) -> bool {
    #[cfg(unix)]
    if error.raw_os_error() == Some(libc::EINPROGRESS) {
        return true;
    }
    error.kind() == ErrorKind::WouldBlock
}

/// Whether the game dropped a connection that hasn't opened: until it has,
/// the only order is [`Order::Abandon`].
fn is_abandoned(orders: &Receiver<Order>) -> bool {
    next_order(orders).is_some()
}

/// Completes the WebSocket handshake over `stream`, whose bytes travel on
/// `wire`. `None` when the game dropped the connection meanwhile.
fn shake_hands<S: Read + Write>(
    request: Handshake,
    stream: S,
    wire: &Wire,
    orders: &Receiver<Order>,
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
                if is_abandoned(orders) {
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
    mut socket: WebSocket<S>,
    wire: &Wire,
    inbox: &Inbox,
    orders: &Receiver<Order>,
    mut outbox: Outbox,
) -> Result<Ending, Error> {
    let mut close_by: Option<Instant> = None;
    loop {
        // It opened too late, or its last message didn't fit.
        if inbox.status() == Status::Closed {
            outbox.say_goodbye(socket, wire);
            return Ok(Ending::Abandoned);
        }
        while let Some(order) = next_order(orders) {
            match order {
                Order::Send(message) => outbox.waiting.push_back(Outgoing::Message(message)),
                Order::Close(code, reason) => {
                    let frame = code.map(|code| CloseFrame {
                        code: code.into(),
                        reason: reason.into(),
                    });
                    outbox.waiting.push_back(Outgoing::Close(frame));
                    // From now, not from when the close goes out: a server
                    // that stopped reading may never let it.
                    close_by = Some(Instant::now() + CLOSE_GRACE);
                }
                Order::Abandon => {
                    outbox.say_goodbye(socket, wire);
                    return Ok(Ending::Abandoned);
                }
            }
        }
        outbox.write(&mut socket)?;
        match socket.read() {
            Ok(tungstenite::Message::Text(text)) => {
                inbox.message(Message::Text(text.as_str().to_owned()));
            }
            Ok(tungstenite::Message::Binary(bytes)) => {
                inbox.message(Message::Binary(bytes.into()));
            }
            Ok(tungstenite::Message::Close(frame)) => {
                answer_close(&mut socket, wire, orders);
                return Ok(Ending::Closed(frame));
            }
            Ok(_) => {}
            Err(e) if is_blocked(&e) => {
                let left = close_by.map(|by| by.saturating_duration_since(Instant::now()));
                if left == Some(Duration::ZERO) {
                    return Err(io::Error::from(ErrorKind::TimedOut).into());
                }
                wire.rest(left)?;
            }
            Err(e) => return Err(e),
        }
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
    /// The size of the messages the WebSocket is writing.
    writing: usize,
    /// What [`Link::unsent`] reads.
    unsent: Arc<AtomicUsize>,
}

impl Outbox {
    fn new(unsent: Arc<AtomicUsize>) -> Self {
        Self {
            waiting: VecDeque::new(),
            writing: 0,
            unsent,
        }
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
                self.writing += message.len();
                socket.write(message.into())
            }
            Outgoing::Close(frame) => socket.close(frame),
        })
    }

    /// Ends the connection: sends what is waiting and a close, as far as
    /// the wire takes them without waiting, then hangs up.
    fn say_goodbye<S: Read + Write>(mut self, mut socket: WebSocket<S>, wire: &Wire) {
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

/// Sends the answer to the server's close, for as long as [`CLOSE_GRACE`]
/// and while the game holds the connection.
fn answer_close<S: Read + Write>(socket: &mut WebSocket<S>, wire: &Wire, orders: &Receiver<Order>) {
    let by = Instant::now() + CLOSE_GRACE;
    while socket.flush().is_err_and(|e| is_blocked(&e)) {
        // The server hears nothing more, so a message or a close is dropped.
        while let Some(order) = next_order(orders) {
            if matches!(order, Order::Abandon) {
                return;
            }
        }
        let left = by.saturating_duration_since(Instant::now());
        if left.is_zero() || wire.rest(Some(left)).is_err() {
            return;
        }
    }
}

/// The next order waiting, if any. The game's side going away is an
/// [`Order::Abandon`].
fn next_order(orders: &Receiver<Order>) -> Option<Order> {
    match orders.try_recv() {
        Ok(order) => Some(order),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Order::Abandon),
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
    /// Whether a write found the socket full since the last rest.
    write_blocked: Cell<bool>,
}

impl Wire {
    /// The one source on the poller.
    const KEY: usize = 0;

    fn new(tcp: TcpStream, poller: Arc<Poller>) -> io::Result<Self> {
        tcp.set_nonblocking(true)?;
        // A game's messages are small and shouldn't wait to be grouped.
        tcp.set_nodelay(true)?;
        // SAFETY: `Drop` takes the socket off the poller before closing it.
        unsafe { poller.add(&tcp, polling::Event::none(Self::KEY))? };
        Ok(Self {
            tcp,
            poller,
            write_blocked: Cell::new(false),
        })
    }

    /// Sleeps until the socket has something to read, takes writes again
    /// (when one was blocked), an order comes, or `timeout` passes. May
    /// also wake for nothing.
    fn rest(&self, timeout: Option<Duration>) -> io::Result<()> {
        let interest = polling::Event::new(Self::KEY, true, self.write_blocked.take());
        self.poller.modify(&self.tcp, interest)?;
        self.poller.wait(&mut Events::new(), timeout)?;
        Ok(())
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
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&self.0.tcp).read(buf)
    }
}

impl Write for Socket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = (&self.0.tcp).write(buf);
        if matches!(&written, Err(e) if e.kind() == ErrorKind::WouldBlock) {
            self.0.write_blocked.set(true);
        }
        written
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
