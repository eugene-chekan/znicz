//! The blocking WebSocket connection to Soloist on `127.0.0.1`.
//!
//! One reader (the supervisor thread) polls for messages with a short read
//! timeout. Any thread may send: a send puts the message in an outbox, and the
//! reader writes the outbox before each read, so no sender waits on a read.

use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use tungstenite::{Message, WebSocket};

use crate::error::{Result, SpotifyError};

/// How long one read waits before the reader looks around (the outbox, a
/// stop, a restart). A command waits at most this long to go out.
pub(crate) const READ_POLL: Duration = Duration::from_millis(50);

pub(crate) struct Conn {
    /// Used by the reader alone.
    socket: Mutex<WebSocket<TcpStream>>,
    outbox: Mutex<Vec<String>>,
    open: AtomicBool,
}

/// What one read gave.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Read {
    Text(String),
    /// Nothing arrived within the read timeout.
    Idle,
    /// Soloist closed the connection.
    Closed,
}

impl Conn {
    /// Connect to `addr` (`host:port`) and do the WebSocket handshake.
    pub(crate) fn connect(addr: &str, timeout: Duration) -> Result<Self> {
        let failed =
            |e: String| SpotifyError::Soloist(format!("can't reach Soloist at {addr}: {e}"));
        let socket_addr: SocketAddr = addr
            .to_socket_addrs()
            .map_err(|e| failed(e.to_string()))?
            .next()
            .ok_or_else(|| failed("no address".into()))?;
        let stream =
            TcpStream::connect_timeout(&socket_addr, timeout).map_err(|e| failed(e.to_string()))?;
        stream
            .set_read_timeout(Some(timeout))
            .and_then(|()| stream.set_write_timeout(Some(timeout)))
            .map_err(|e| failed(e.to_string()))?;
        let _ = stream.set_nodelay(true);
        let url = format!("ws://{addr}/");
        let (socket, _response) =
            tungstenite::client::client(url.as_str(), stream).map_err(|e| failed(e.to_string()))?;
        socket
            .get_ref()
            .set_read_timeout(Some(READ_POLL))
            .map_err(|e| failed(e.to_string()))?;
        Ok(Self {
            socket: Mutex::new(socket),
            outbox: Mutex::new(Vec::new()),
            open: AtomicBool::new(true),
        })
    }

    /// Queue one JSON message; the reader sends it within one read timeout.
    pub(crate) fn send(&self, message: &Value) -> Result<()> {
        if !self.open.load(Ordering::SeqCst) {
            return Err(SpotifyError::Soloist(
                "the connection to Soloist is closed".into(),
            ));
        }
        self.outbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(message.to_string());
        Ok(())
    }

    /// Send what is queued, then wait up to the read timeout for one text
    /// message. Only the reader calls this.
    pub(crate) fn read(&self) -> Read {
        let mut socket = self.socket.lock().unwrap_or_else(|e| e.into_inner());
        let queued = std::mem::take(&mut *self.outbox.lock().unwrap_or_else(|e| e.into_inner()));
        for text in queued {
            if let Err(e) = socket.send(Message::text(text)) {
                tracing::debug!(error = %e, "could not send to Soloist");
                self.open.store(false, Ordering::SeqCst);
                return Read::Closed;
            }
        }
        let read = match socket.read() {
            Ok(Message::Text(text)) => Read::Text(text.as_str().to_string()),
            Ok(Message::Close(_)) => {
                // Send tungstenite's queued reply to the close.
                let _ = socket.flush();
                Read::Closed
            }
            // Pings are answered by tungstenite on the next read or write.
            Ok(_) => Read::Idle,
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                // Flush a queued pong, if any; a failure shows on the next read.
                let _ = socket.flush();
                Read::Idle
            }
            Err(e) => {
                tracing::debug!(error = %e, "Soloist connection ended");
                Read::Closed
            }
        };
        if read == Read::Closed {
            self.open.store(false, Ordering::SeqCst);
        }
        read
    }

    /// Close politely; the process is stopped right after anyway.
    pub(crate) fn close(&self) {
        self.open.store(false, Ordering::SeqCst);
        let mut socket = self.socket.lock().unwrap_or_else(|e| e.into_inner());
        let _ = socket.close(None);
        let _ = socket.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn commands_go_out_and_events_come_in() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            ws.send(Message::text(r#"{"type":"auth_state","logged_in":true}"#))
                .unwrap();
            let got = ws.read().unwrap();
            ws.close(None).unwrap();
            got.into_text().unwrap().to_string()
        });

        let conn = Conn::connect(&addr, Duration::from_secs(2)).expect("connect");
        let mut first = Read::Idle;
        for _ in 0..20 {
            first = conn.read();
            if first != Read::Idle {
                break;
            }
        }
        assert_eq!(
            first,
            Read::Text(r#"{"type":"auth_state","logged_in":true}"#.into())
        );
        conn.send(&crate::events::command("pause")).expect("send");
        let mut end = Read::Idle;
        for _ in 0..20 {
            end = conn.read();
            if end != Read::Idle {
                break;
            }
        }
        assert_eq!(end, Read::Closed);
        let sent: Value = serde_json::from_str(&server.join().unwrap()).unwrap();
        assert_eq!(sent["command"], "pause");
    }

    #[test]
    fn nobody_listening_is_an_error_naming_the_address() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        drop(listener);
        let err = Conn::connect(&addr, Duration::from_millis(300))
            .err()
            .expect("refused");
        assert!(err.to_string().contains(&addr), "{err}");
    }
}
