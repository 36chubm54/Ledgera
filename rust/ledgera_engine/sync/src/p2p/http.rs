//! Minimal HTTP/1.1 over `std::net` for the LAN protocol: one request per
//! connection (`Connection: close`), `Content-Length` bodies only, hard size
//! limits. Peers are Ledgera instances, so this is all the protocol needs and
//! it keeps the engine free of an HTTP stack.
//!
//! The same code runs over TLS ([`send_tls`], see `tls.rs`) and over plain
//! TCP (tests and the public `/v1/info`): it only needs a byte stream.

use std::cell::Cell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::P2pResult;
use super::tls;
use crate::{ErrorCode, SyncError};

pub const MAX_HEADER_BYTES: usize = 16 * 1024;
pub const MAX_REQUEST_BODY: usize = 1024 * 1024;
pub const MAX_RESPONSE_BODY: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    /// Path with query string, exactly as sent (it is signed).
    pub target: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
    /// Arrived over TLS (set by the server, not sent by the peer).
    pub tls: bool,
}

impl Request {
    pub fn header(&self, name: &str) -> &str {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
            .unwrap_or("")
    }

    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    pub fn query(&self, name: &str) -> Option<&str> {
        let query = self.target.split_once('?')?.1;
        query.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (key == name).then_some(value)
        })
    }
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    /// Lower-case header names.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", String::as_str)
    }
}

/// A connection that must be done by a moment set with [`Deadline::set`],
/// however it spreads its bytes: a timeout per read alone lets a peer send one
/// byte at a time and hold the connection for hours.
pub struct Timed {
    stream: TcpStream,
    until: Deadline,
}

/// When a [`Timed`] connection ends; clones share it.
#[derive(Clone)]
pub struct Deadline(Rc<Cell<Instant>>);

impl Deadline {
    pub fn after(time: Duration) -> Self {
        Self(Rc::new(Cell::new(Instant::now() + time)))
    }

    /// Starts over: `time` from now.
    pub fn set(&self, time: Duration) {
        self.0.set(Instant::now() + time);
    }

    /// The timeout of the next read or write: `step`, or less near the end.
    fn step(&self, step: Duration) -> std::io::Result<Option<Duration>> {
        let left = self.0.get().saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        Ok(Some(left.min(step)))
    }
}

/// Longest silence inside a request or an answer.
const SILENCE: Duration = Duration::from_secs(15);

impl Timed {
    pub fn new(stream: TcpStream, until: Deadline) -> Self {
        Self { stream, until }
    }
}

impl Read for Timed {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.stream.set_read_timeout(self.until.step(SILENCE)?)?;
        self.stream.read(buffer)
    }
}

impl Write for Timed {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.stream.set_write_timeout(self.until.step(SILENCE)?)?;
        self.stream.write(buffer)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.stream.flush()
    }
}

fn closed() -> SyncError {
    ErrorCode::Unreachable.because("the connection was closed")
}

/// A dropped or silent connection is `Unreachable`; anything else has no code
/// yet. Told by the error's kind, because the operating system words it in the
/// user's language.
fn io_error(error: &std::io::Error) -> SyncError {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => {
            ErrorCode::Unreachable.because("the connection timed out")
        }
        ErrorKind::UnexpectedEof
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe => closed(),
        _ => error.to_string().into(),
    }
}

fn read_head(reader: &mut impl BufRead) -> P2pResult<(String, HashMap<String, String>)> {
    let mut total = 0;
    let mut first = String::new();
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        let read = reader
            .by_ref()
            .take((MAX_HEADER_BYTES - total + 1) as u64)
            .read_line(&mut line)
            .map_err(|error| io_error(&error))?;
        if read == 0 {
            return Err(closed());
        }
        total += read;
        if total > MAX_HEADER_BYTES {
            return Err("headers too large".into());
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if first.is_empty() {
            first = line.to_owned();
            continue;
        }
        if line.is_empty() {
            return Ok((first, headers));
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
}

fn read_body(
    reader: &mut impl Read,
    headers: &HashMap<String, String>,
    limit: usize,
) -> P2pResult<Vec<u8>> {
    let length: usize = headers
        .get("content-length")
        .map(|value| value.parse().map_err(|_| "bad content-length".to_owned()))
        .transpose()?
        .unwrap_or(0);
    if length > limit {
        return Err("body too large".into());
    }
    // Grow with the bytes that actually arrive: a `Content-Length` near the
    // limit from a device that sends nothing must not reserve the memory.
    let mut body = Vec::with_capacity(length.min(64 * 1024));
    reader
        .take(length as u64)
        .read_to_end(&mut body)
        .map_err(|error| io_error(&error))?;
    if body.len() < length {
        return Err(closed());
    }
    Ok(body)
}

pub fn read_request(stream: &mut impl Read) -> P2pResult<Request> {
    let mut reader = BufReader::new(stream);
    let (first, headers) = read_head(&mut reader)?;
    let mut parts = first.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Err("bad request line".into());
    };
    let body = read_body(&mut reader, &headers, MAX_REQUEST_BODY)?;
    Ok(Request {
        method: method.to_owned(),
        target: target.to_owned(),
        headers,
        body,
        tls: false,
    })
}

pub fn write_response(
    stream: &mut impl Write,
    status: u16,
    extra_headers: &[(&str, String)],
    body: &[u8],
) -> P2pResult<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in extra_headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .and_then(|()| stream.flush())
        .map_err(|error| error.to_string().into())
}

pub fn resolve(address: &str) -> P2pResult<SocketAddr> {
    address
        .to_socket_addrs()
        .map_err(|error| {
            ErrorCode::Unreachable.because(format!("cannot resolve {address}: {error}"))
        })?
        .next()
        .ok_or_else(|| ErrorCode::Unreachable.because(format!("cannot resolve {address}")))
}

/// Plain HTTP. Sync itself never uses it; a server answers it only with the
/// public `/v1/info` and a 426 for the rest.
pub fn send(
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
    timeout: Duration,
) -> P2pResult<Response> {
    let mut stream = connect(address, timeout)?;
    exchange(&mut stream, address, method, target, headers, body)
}

/// HTTPS to a peer's self-signed certificate; `dial` says which fingerprint
/// it must present and records the one it did.
pub fn send_tls(
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
    timeout: Duration,
    dial: &tls::Dial,
) -> P2pResult<Response> {
    let socket = connect(address, timeout)?;
    let mut stream = rustls::StreamOwned::new(dial.connection()?, socket);
    exchange(&mut stream, address, method, target, headers, body).map_err(|error| {
        if dial.mismatched() {
            ErrorCode::Certificate
                .because(format!("{address}: the device's certificate has changed"))
        } else if error.code == ErrorCode::Unreachable {
            // Silence or a dropped line is the network, not missing TLS.
            ErrorCode::Unreachable.because(format!("{address} is unreachable: {error}"))
        } else {
            ErrorCode::Insecure.because(format!("{address}: no secure connection: {error}"))
        }
    })
}

fn connect(address: &str, timeout: Duration) -> P2pResult<TcpStream> {
    let socket = resolve(address)?;
    let stream = TcpStream::connect_timeout(&socket, timeout.min(SILENCE)).map_err(|error| {
        ErrorCode::Unreachable.because(format!("{address} is unreachable: {}", io_error(&error)))
    })?;
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|()| stream.set_write_timeout(Some(timeout)))
        .map_err(|error| error.to_string())?;
    Ok(stream)
}

fn exchange(
    stream: &mut (impl Read + Write),
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> P2pResult<Response> {
    let mut head = format!(
        "{method} {target} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(body))
        .and_then(|()| stream.flush())
        .map_err(|error| io_error(&error))?;
    let mut reader = BufReader::new(stream);
    let (first, response_headers) = read_head(&mut reader)?;
    let status = first
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| "bad status line".to_owned())?;
    let body = read_body(&mut reader, &response_headers, MAX_RESPONSE_BODY)?;
    Ok(Response {
        status,
        headers: response_headers,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_sent_byte_by_byte_runs_into_the_deadline() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut slow = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (stream, _) = listener.accept().unwrap();
        let sender = std::thread::spawn(move || {
            while slow.write_all(b"x").is_ok() {
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let started = Instant::now();
        let mut timed = Timed::new(stream, Deadline::after(Duration::from_millis(300)));
        assert!(read_request(&mut timed).is_err());
        assert!(started.elapsed() < Duration::from_secs(5));
        drop(timed);
        sender.join().unwrap();
    }
}
