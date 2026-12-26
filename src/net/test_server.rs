//! A WebSocket server on `127.0.0.1` for tests: each client that connects
//! gets a thread running the test's handler.

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use tungstenite::{Message, WebSocket};

/// The server's end of one client.
pub(crate) type Client = WebSocket<TcpStream>;

/// A running server. Dropping it stops it taking clients; a handler still
/// running ends when its client goes away.
pub(crate) struct TestServer {
    addr: SocketAddr,
    clients: Arc<AtomicUsize>,
    stopped: Arc<AtomicBool>,
}

impl TestServer {
    /// A server that sends every text and binary message back.
    pub(crate) fn echo() -> Self {
        Self::websocket(echo)
    }

    /// A server that completes the WebSocket handshake, then hands the
    /// client to `serve`.
    pub(crate) fn websocket(serve: impl Fn(&mut Client) + Send + Sync + 'static) -> Self {
        Self::tcp(move |stream| {
            if let Ok(mut client) = tungstenite::accept(stream) {
                serve(&mut client);
            }
        })
    }

    /// A server that hands each bare TCP connection to `serve`: for one
    /// that answers the handshake its own way, or not at all.
    pub(crate) fn tcp(serve: impl Fn(TcpStream) + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self {
            addr: listener.local_addr().unwrap(),
            clients: Arc::default(),
            stopped: Arc::default(),
        };
        let (clients, stopped) = (server.clients.clone(), server.stopped.clone());
        let serve = Arc::new(serve);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                clients.fetch_add(1, Ordering::SeqCst);
                let serve = serve.clone();
                std::thread::spawn(move || serve(stream));
            }
        });
        server
    }

    /// The server's `ws://` URL.
    pub(crate) fn url(&self) -> String {
        format!("ws://{}", self.addr)
    }

    /// How many clients have connected so far.
    pub(crate) fn clients(&self) -> usize {
        self.clients.load(Ordering::SeqCst)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        // Wakes the listener so its thread sees the flag.
        let _ = TcpStream::connect(self.addr);
    }
}

/// Sends every text and binary message back until the client goes away.
pub(crate) fn echo(client: &mut Client) {
    while let Ok(message) = client.read() {
        if matches!(message, Message::Text(_) | Message::Binary(_)) && client.send(message).is_err()
        {
            return;
        }
    }
}
