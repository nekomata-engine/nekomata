//! TLS for `wss://` connections, on desktop and Android.
//!
//! It trusts the root certificates bundled in the binary, never the
//! operating system's store (ADR 0019), so a server works for every player
//! or for none.

use std::io::{self, ErrorKind, Read, Write};
use std::sync::{Arc, OnceLock};

use rustls::pki_types::ServerName;
use rustls::{CertificateError, ClientConfig, ClientConnection, RootCertStore};

use super::Request;

/// A TLS stream to `request`'s server over `under`. The TLS handshake runs with
/// the first reads and writes, so a failure in it comes from those:
/// [`explain`] words it.
pub(super) fn secure<S: Read + Write>(request: &Request, under: S) -> Result<TlsStream<S>, String> {
    let tls = ServerName::try_from(request.host().to_owned())
        .map_err(|e| e.to_string())
        .and_then(|name| ClientConnection::new(config(), name).map_err(|e| e.to_string()))
        .map_err(|e| format!("can't connect to {}: {e}", request.server()))?;
    Ok(TlsStream { tls, under })
}

/// TLS over a stream that never blocks. rustls' own `StreamOwned` won't
/// read while a write is blocked, so a server that waits for the game to
/// read before it reads itself would leave both waiting forever.
pub(super) struct TlsStream<S: Read + Write> {
    tls: ClientConnection,
    under: S,
}

impl<S: Read + Write> TlsStream<S> {
    /// Writes out what TLS has ready, until the stream under it is full.
    fn send_ready(&mut self) -> io::Result<()> {
        while self.tls.wants_write() {
            if self.tls.write_tls(&mut self.under)? == 0 {
                return Err(ErrorKind::WriteZero.into());
            }
        }
        Ok(())
    }
}

impl<S: Read + Write> Read for TlsStream<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.tls.reader().read(buf) {
                Err(e) if e.kind() == ErrorKind::WouldBlock => {}
                // The server left without TLS's goodbye. WebSocket has its
                // own, so this is the end of the stream like any other.
                Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(0),
                done => return done,
            }
            // The handshake waits on what this sends. A full stream doesn't
            // stop the reading.
            match self.send_ready() {
                Err(e) if e.kind() != ErrorKind::WouldBlock => return Err(e),
                _ => {}
            }
            self.tls.read_tls(&mut self.under)?;
            if let Err(e) = self.tls.process_new_packets() {
                // Tells the server why, if the stream takes it.
                let _ = self.send_ready();
                return Err(io::Error::new(ErrorKind::InvalidData, e));
            }
        }
    }
}

impl<S: Read + Write> Write for TlsStream<S> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // TLS keeps a limited amount unsent, so make room first.
        self.send_ready()?;
        // The flush that follows sends it.
        match self.tls.writer().write(buf)? {
            // Until the TLS handshake is over it keeps that amount and takes
            // no more. To the WebSocket layer a 0 would be a broken stream.
            0 if !buf.is_empty() => Err(ErrorKind::WouldBlock.into()),
            written => Ok(written),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.send_ready()?;
        self.under.flush()
    }
}

impl<S: Read + Write> Drop for TlsStream<S> {
    /// Says TLS's goodbye if the stream takes it, without waiting.
    fn drop(&mut self) {
        self.tls.send_close_notify();
        let _ = self.send_ready();
    }
}

/// What went wrong, for the `error` event, when `error` is TLS's.
pub(super) fn explain(error: &io::Error) -> Option<String> {
    let error = error.get_ref()?.downcast_ref::<rustls::Error>()?;
    Some(match error {
        rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer) => {
            "the server's certificate isn't trusted: its issuer is unknown".into()
        }
        rustls::Error::InvalidCertificate(e) => {
            format!("the server's certificate isn't trusted: {e}")
        }
        e => format!("the secure connection failed: {e}"),
    })
}

/// The settings every `wss://` connection shares.
fn config() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    let config = CONFIG.get_or_init(|| {
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        // Lets the tests talk to a server they made themselves.
        #[cfg(all(test, desktop))]
        let roots = {
            let mut roots = roots;
            roots.add(super::test_server::authority()).unwrap();
            roots
        };
        let config = ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        Arc::new(config)
    });
    Arc::clone(config)
}
