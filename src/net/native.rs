//! The desktop and Android transport: one I/O thread for each
//! **connection**.
//!
//! The thread owns the socket. The game's side queues [`Order`]s on a
//! channel and wakes it; it reports to the [`Inbox`]. After connecting, the
//! socket never blocks: the thread sleeps in [`Wire::rest`] until the
//! socket is ready or an order comes, so nothing waits on a slow server.

use std::cell::Cell;
use std::io::{self, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use polling::{Events, Poller};
use tungstenite::client::IntoClientRequest;
use tungstenite::error::ProtocolError;
use tungstenite::handshake::HandshakeError;
use tungstenite::handshake::client::Request as Handshake;
use tungstenite::protocol::CloseFrame;
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::{Error, WebSocket};

use super::inbox::Inbox;
use super::{Message, Request, tls};

/// How long the server gets to answer a close before the connection ends
/// without its answer, as browsers do.
const CLOSE_GRACE: Duration = Duration::from_secs(2);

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
}

impl Link {
    /// Starts connecting on a new I/O thread.
    pub(super) fn open(request: Request, inbox: Arc<Inbox>) -> Option<Self> {
        let start = || -> io::Result<Self> {
            let poller = Arc::new(Poller::new()?);
            let (orders, receiver) = channel();
            let thread_poller = Arc::clone(&poller);
            let thread_inbox = Arc::clone(&inbox);
            std::thread::Builder::new()
                .name("nekomata-net".into())
                .spawn(move || run(&request, &thread_inbox, &receiver, thread_poller))?;
            Ok(Self { orders, poller })
        };
        start()
            .map_err(|e| inbox.failed(format!("can't start the connection: {e}")))
            .ok()
    }

    pub(super) fn send(&self, message: Message) {
        self.order(Order::Send(message));
    }

    pub(super) fn close(&self, code: Option<u16>, reason: String) {
        self.order(Order::Close(code, reason));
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
    /// The game dropped it, so nobody reads how it ended.
    Abandoned,
}

/// The I/O thread: connects, talks until the connection ends, and reports
/// the ending.
fn run(request: &Request, inbox: &Inbox, orders: &Receiver<Order>, poller: Arc<Poller>) {
    match connect_and_talk(request, inbox, orders, poller) {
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
    poller: Arc<Poller>,
) -> Result<Ending, String> {
    let handshake = handshake_request(request).map_err(|e| describe(&e))?;
    let wire = connect_tcp(&request.url)
        .and_then(|tcp| Wire::new(tcp, poller))
        .map_err(|e| format!("can't connect to {}: {e}", request.url))?;
    let wire = Rc::new(wire);
    let stream = Socket(Rc::clone(&wire));
    if request.url.scheme_str() == Some("wss") {
        let stream = tls::secure(&request.url, stream)?;
        open_and_talk(handshake, stream, &wire, inbox, orders)
    } else {
        open_and_talk(handshake, stream, &wire, inbox, orders)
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
) -> Result<Ending, String> {
    let Some(mut socket) = shake_hands(handshake, stream, wire, orders)? else {
        return Ok(Ending::Abandoned);
    };
    inbox.opened();
    talk(&mut socket, wire, inbox, orders).map_err(|e| describe(&e))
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

/// Opens the TCP connection. The only step that blocks the thread.
fn connect_tcp(url: &http::Uri) -> io::Result<TcpStream> {
    // The brackets round an IPv6 address are the URL's, not the address's.
    let host = url.host().unwrap_or_default();
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let default = if url.scheme_str() == Some("wss") {
        443
    } else {
        80
    };
    TcpStream::connect((host, url.port_u16().unwrap_or(default)))
}

/// Completes the WebSocket handshake over `stream`, whose bytes travel on
/// `wire`. `None` when the game dropped the connection meanwhile.
fn shake_hands<S: Read + Write>(
    request: Handshake,
    stream: S,
    wire: &Wire,
    orders: &Receiver<Order>,
) -> Result<Option<WebSocket<S>>, String> {
    let mut step = tungstenite::client(request, stream);
    loop {
        match step {
            Ok((socket, _response)) => return Ok(Some(socket)),
            Err(HandshakeError::Failure(e)) => return Err(describe(&e)),
            Err(HandshakeError::Interrupted(unfinished)) => {
                // Until the connection opens the only order is `Abandon`.
                if !matches!(orders.try_recv(), Err(TryRecvError::Empty)) {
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
    socket: &mut WebSocket<S>,
    wire: &Wire,
    inbox: &Inbox,
    orders: &Receiver<Order>,
) -> Result<Ending, Error> {
    let mut close_by: Option<Instant> = None;
    loop {
        loop {
            match orders.try_recv() {
                Ok(Order::Send(message)) => {
                    unless_blocked(socket.write(message.into()))?;
                }
                Ok(Order::Close(code, reason)) => {
                    let frame = code.map(|code| CloseFrame {
                        code: code.into(),
                        reason: reason.into(),
                    });
                    unless_blocked(socket.close(frame))?;
                    close_by = Some(Instant::now() + CLOSE_GRACE);
                }
                Ok(Order::Abandon) | Err(TryRecvError::Disconnected) => {
                    // Tells the server if the wire takes it, without waiting.
                    let _ = socket.close(Some(CloseFrame {
                        code: CloseCode::Normal,
                        reason: "".into(),
                    }));
                    return Ok(Ending::Abandoned);
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        unless_blocked(socket.flush())?;
        match socket.read() {
            Ok(tungstenite::Message::Text(text)) => {
                inbox.message(Message::Text(text.as_str().to_owned()));
            }
            Ok(tungstenite::Message::Binary(bytes)) => {
                inbox.message(Message::Binary(bytes.into()));
            }
            Ok(tungstenite::Message::Close(frame)) => {
                answer_close(socket, wire);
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

/// Sends the answer to the server's close, for as long as [`CLOSE_GRACE`].
fn answer_close<S: Read + Write>(socket: &mut WebSocket<S>, wire: &Wire) {
    let by = Instant::now() + CLOSE_GRACE;
    while socket.flush().is_err_and(|e| is_blocked(&e)) {
        let left = by.saturating_duration_since(Instant::now());
        if left.is_zero() || wire.rest(Some(left)).is_err() {
            return;
        }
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
