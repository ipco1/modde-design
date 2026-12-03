//! Windows MCP client transport. No bytes are sent until the pipe's owner has been authenticated.

use fc_core::remote::{ClientHello, Request, Response, request_line, windows_pipe_key};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::time::Duration;

const MAX_REPLY_BYTES: u64 = 64 * 1024 * 1024;

pub(super) fn call(
    root: &Path,
    request: &Request,
    from: &ClientHello,
    timeout: Duration,
) -> io::Result<Response> {
    let key = windows_pipe_key(root)?;
    let address = fc_net::local_pipe::Address::new(&key)?;
    let mut connection = address.connect(timeout)?;
    connection.write_all(request_line(request, Some(from)).map_err(io::Error::other)?.as_bytes())
        .map_err(io::Error::other)?;
    let mut reply = Vec::new();
    BufReader::new(connection).take(MAX_REPLY_BYTES).read_until(b'\n', &mut reply).map_err(io::Error::other)?;
    if reply.last() != Some(&b'\n') {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Incomplete or oversized live response"));
    }
    serde_json::from_slice(&reply).map_err(io::Error::other)
}
