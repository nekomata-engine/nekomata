//! A WebSocket server on `127.0.0.1` for tests: each client that connects
//! gets a thread running the test's handler.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tungstenite::{Message, WebSocket};

/// The server's end of one client.
pub(crate) type Client = WebSocket<TcpStream>;

/// The server's end of one client that came over TLS.
pub(crate) type TlsClient = WebSocket<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>;

/// A running server. Dropping it stops it taking clients; a handler still
/// running ends when its client goes away.
pub(crate) struct TestServer {
    scheme: &'static str,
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
            scheme: "ws",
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

    /// A `wss://` server that shows `identity`, completes both handshakes,
    /// then hands the client to `serve`.
    pub(crate) fn tls(
        identity: Identity,
        serve: impl Fn(&mut TlsClient) + Send + Sync + 'static,
    ) -> Self {
        let config = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![identity.certificate], identity.key)
            .unwrap();
        let config = Arc::new(config);
        let mut server = Self::tcp(move |stream| {
            let tls = rustls::ServerConnection::new(config.clone()).unwrap();
            if let Ok(mut client) = tungstenite::accept(rustls::StreamOwned::new(tls, stream)) {
                serve(&mut client);
            }
        });
        server.scheme = "wss";
        server
    }

    /// The server's URL.
    pub(crate) fn url(&self) -> String {
        format!("{}://{}", self.scheme, self.addr)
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
pub(crate) fn echo<S: Read + Write>(client: &mut WebSocket<S>) {
    while let Ok(message) = client.read() {
        if matches!(message, Message::Text(_) | Message::Binary(_)) && client.send(message).is_err()
        {
            return;
        }
    }
}

/// The certificate a TLS server shows, and its key.
pub(crate) struct Identity {
    certificate: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
}

impl Identity {
    /// A certificate for `host` that no authority signed.
    pub(crate) fn self_signed(host: &str) -> Self {
        let key = KeyPair::generate().unwrap();
        let params = CertificateParams::new([host.to_owned()]).unwrap();
        Self {
            certificate: params.self_signed(&key).unwrap().into(),
            key: key.into(),
        }
    }

    /// A certificate for `host` signed by [`authority`], which connections
    /// trust in tests.
    pub(crate) fn trusted(host: &str) -> Self {
        let key = KeyPair::generate().unwrap();
        let params = CertificateParams::new([host.to_owned()]).unwrap();
        Self {
            certificate: params.signed_by(&key, &AUTHORITY.1).unwrap().into(),
            key: key.into(),
        }
    }
}

/// A certificate authority made for this test run.
static AUTHORITY: LazyLock<(CertificateDer<'static>, Issuer<'static, KeyPair>)> =
    LazyLock::new(|| {
        let key = KeyPair::generate().unwrap();
        let mut params = CertificateParams::default();
        // Its own name, so no self-signed certificate looks issued by it.
        let name = "nekomata test authority";
        params.distinguished_name.push(DnType::CommonName, name);
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let certificate = params.self_signed(&key).unwrap().into();
        (certificate, Issuer::new(params, key))
    });

/// The root certificate connections trust in tests, besides the bundled
/// ones.
pub(crate) fn authority() -> CertificateDer<'static> {
    AUTHORITY.0.clone()
}
