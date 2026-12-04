//! The WebSocket side of [`Conn`]: a blocking `tungstenite` client on the worker thread (collab-server.md §5).
//!
//! The engine reads with a short timeout, so one thread both sends and receives. A frame that doesn't parse ends
//! the connection (the server would send a `bye` for the same fault from its side).

use super::engine::{Conn, Connector};
use fc_sync::protocol::{self, ClientMessage, MAX_WELCOME_BYTES, ServerMessage};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// `ws://host:port/rooms/<room>/ws` (or `wss://`) for a server address `http(s)://host:port`.
pub fn websocket_url(server: &str, room: &str) -> Result<String, String> {
    let server = server.trim_end_matches('/');
    let rest = if let Some(rest) = server.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = server.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        return Err(format!("`{server}` is not an http or https address"));
    };
    Ok(format!("{rest}/rooms/{room}/ws"))
}

pub struct WsConnector {
    pub server: String,
    pub room: String,
}

impl Connector for WsConnector {
    fn connect(&mut self) -> Result<Box<dyn Conn>, String> {
        let url = websocket_url(&self.server, &self.room)?;
        let request = tungstenite::client::IntoClientRequest::into_client_request(url.as_str())
            .map_err(|error| error.to_string())?;
        let uri = request.uri();
        let host = uri.host().ok_or("the server address has no host")?.to_owned();
        let port = uri.port_u16().unwrap_or(if uri.scheme_str() == Some("wss") { 443 } else { 80 });
        let address = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|error| format!("{host}: {error}"))?
            .next()
            .ok_or_else(|| format!("{host} has no address"))?;
        let stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(|error| format!("{host}: {error}"))?;
        // The handshake must not hang on a server that accepts and goes quiet.
        stream.set_read_timeout(Some(CONNECT_TIMEOUT)).map_err(|error| error.to_string())?;
        stream.set_write_timeout(Some(CONNECT_TIMEOUT)).map_err(|error| error.to_string())?;
        stream.set_nodelay(true).ok();
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_WELCOME_BYTES))
            .max_frame_size(Some(MAX_WELCOME_BYTES));
        let (socket, _) = tungstenite::client_tls_with_config(request, stream, Some(config), None)
            .map_err(|error| format!("{host}: {error}"))?;
        Ok(Box::new(WsConn { socket }))
    }
}

struct WsConn {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
}

impl WsConn {
    fn tcp(&self) -> Option<&TcpStream> {
        match self.socket.get_ref() {
            MaybeTlsStream::Plain(stream) => Some(stream),
            MaybeTlsStream::Rustls(stream) => Some(stream.get_ref()),
            _ => None,
        }
    }
}

impl Conn for WsConn {
    fn send(&mut self, message: &ClientMessage) -> Result<(), String> {
        let text = protocol::to_text(message);
        match self.socket.send(Message::text(text)) {
            Ok(()) => Ok(()),
            // A full buffer: the frame is queued and goes out with the next flush.
            Err(tungstenite::Error::Io(error)) if is_timeout(&error) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn recv(&mut self, wait: Duration) -> Result<Option<ServerMessage>, String> {
        if let Some(stream) = self.tcp() {
            // A zero timeout means "block forever" to the OS: ask for the shortest wait instead.
            stream.set_read_timeout(Some(wait.max(Duration::from_millis(1)))).map_err(|error| error.to_string())?;
        }
        loop {
            match self.socket.read() {
                Ok(Message::Text(text)) => {
                    return protocol::parse::<ServerMessage>(text.as_str(), MAX_WELCOME_BYTES).map(Some);
                }
                Ok(Message::Close(_)) => return Err("the server closed the connection".to_owned()),
                // Pings are answered by tungstenite on the next write; binary frames aren't part of the protocol.
                Ok(_) => continue,
                Err(tungstenite::Error::Io(error)) if is_timeout(&error) => {
                    // Flush a queued pong or frame.
                    let _ = self.socket.flush();
                    return Ok(None);
                }
                Err(error) => return Err(error.to_string()),
            }
        }
    }
}

fn is_timeout(error: &std::io::Error) -> bool {
    matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_address_becomes_the_rooms_websocket_address() {
        assert_eq!(websocket_url("http://127.0.0.1:4000", "r1").unwrap(), "ws://127.0.0.1:4000/rooms/r1/ws");
        assert_eq!(websocket_url("https://a.trycloudflare.com/", "r-2").unwrap(), "wss://a.trycloudflare.com/rooms/r-2/ws");
        assert!(websocket_url("ftp://x", "r").is_err());
    }
}
