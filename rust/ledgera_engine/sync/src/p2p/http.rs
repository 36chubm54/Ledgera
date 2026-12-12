//! Minimal HTTP/1.1 over `std::net` for the LAN protocol: one request per
//! connection (`Connection: close`), `Content-Length` bodies only, hard size
//! limits. Peers are Ledgera instances, so this is all the protocol needs and
//! it keeps the engine free of an HTTP stack.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

use super::P2pResult;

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
            .map_err(|error| error.to_string())?;
        if read == 0 {
            return Err("connection closed".to_owned());
        }
        total += read;
        if total > MAX_HEADER_BYTES {
            return Err("headers too large".to_owned());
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
        return Err("body too large".to_owned());
    }
    let mut body = vec![0_u8; length];
    reader
        .read_exact(&mut body)
        .map_err(|error| error.to_string())?;
    Ok(body)
}

pub fn read_request(stream: &TcpStream) -> P2pResult<Request> {
    let mut reader = BufReader::new(stream);
    let (first, headers) = read_head(&mut reader)?;
    let mut parts = first.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Err("bad request line".to_owned());
    };
    let body = read_body(&mut reader, &headers, MAX_REQUEST_BODY)?;
    Ok(Request {
        method: method.to_owned(),
        target: target.to_owned(),
        headers,
        body,
    })
}

pub fn write_response(
    mut stream: &TcpStream,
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
        .map_err(|error| error.to_string())
}

pub fn resolve(address: &str) -> P2pResult<SocketAddr> {
    address
        .to_socket_addrs()
        .map_err(|error| format!("cannot resolve {address}: {error}"))?
        .next()
        .ok_or_else(|| format!("cannot resolve {address}"))
}

pub fn send(
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
    timeout: Duration,
) -> P2pResult<Response> {
    let socket = resolve(address)?;
    let stream = TcpStream::connect_timeout(&socket, timeout)
        .map_err(|error| format!("{address} is unreachable: {error}"))?;
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|()| stream.set_write_timeout(Some(timeout)))
        .map_err(|error| error.to_string())?;
    let mut head = format!(
        "{method} {target} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let mut writer = &stream;
    writer
        .write_all(head.as_bytes())
        .and_then(|()| writer.write_all(body))
        .and_then(|()| writer.flush())
        .map_err(|error| error.to_string())?;
    let mut reader = BufReader::new(&stream);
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
