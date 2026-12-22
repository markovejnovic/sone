//! Hand-rolled HTTP/1.1 over `std::net`, one exchange per connection.
//!
//! Players answer every request with `Connection: close`, so there is nothing to pool: connect,
//! write the request once, read until the peer closes or `CONTENT-LENGTH` bytes are in. Newer
//! firmware (90.x) sends device descriptions `Transfer-Encoding: chunked`; those bodies are joined
//! before use. The same reader serves the GENA listener's NOTIFY requests.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, SocketAddrV4, TcpStream};
use std::time::Duration;

/// The largest message read; the biggest real one (a topology NOTIFY) is about 11 KB.
const MAX_BYTES: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeouts {
    pub connect: Duration,
    /// For each read and write.
    pub io: Duration,
}

impl Timeouts {
    /// A LAN player answers in 15-80 ms; these only bound a dead one.
    pub const DEFAULT: Self = Self {
        connect: Duration::from_millis(1500),
        io: Duration::from_secs(3),
    };
}

#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("connect failed: {0}")]
    Connect(#[source] io::Error),
    #[error("no answer in time")]
    TimedOut,
    #[error("I/O failed: {0}")]
    Io(#[source] io::Error),
    #[error("malformed HTTP: {0}")]
    Malformed(&'static str),
    #[error("message over {MAX_BYTES} bytes")]
    TooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        header(&self.headers, name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        header(&self.headers, name)
    }
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Send one request to `addr` and read the whole response.
pub fn send(
    addr: SocketAddrV4,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
    timeouts: Timeouts,
) -> Result<Response, HttpError> {
    let mut stream = TcpStream::connect_timeout(&SocketAddr::V4(addr), timeouts.connect)
        .map_err(HttpError::Connect)?;
    stream
        .set_read_timeout(Some(timeouts.io))
        .map_err(HttpError::Io)?;
    stream
        .set_write_timeout(Some(timeouts.io))
        .map_err(HttpError::Io)?;
    stream.set_nodelay(true).map_err(HttpError::Io)?;
    let mut message = format!(
        "{method} {path} HTTP/1.1\r\nHOST: {addr}\r\nCONTENT-LENGTH: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        message.push_str(name);
        message.push_str(": ");
        message.push_str(value);
        message.push_str("\r\n");
    }
    message.push_str("\r\n");
    message.push_str(body);
    stream.write_all(message.as_bytes()).map_err(io_error)?;
    let raw = read_message(&mut stream, Unsized::ReadToEof)?;
    parse_response(&raw)
}

/// Read one request from a connection the GENA listener accepted.
pub fn read_request(stream: &mut TcpStream) -> Result<Request, HttpError> {
    let raw = read_message(stream, Unsized::Empty)?;
    let (head, body) = split(&raw)?;
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(path)) = (request_line.next(), request_line.next()) else {
        return Err(HttpError::Malformed("no request line"));
    };
    let headers = parse_headers(lines);
    let body = body_text(&headers, body)?;
    Ok(Request {
        method: method.to_owned(),
        path: path.to_owned(),
        headers,
        body,
    })
}

pub fn parse_response(raw: &[u8]) -> Result<Response, HttpError> {
    let (head, body) = split(raw)?;
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or(HttpError::Malformed("no status line"))?;
    let headers = parse_headers(lines);
    let body = body_text(&headers, body)?;
    Ok(Response {
        status,
        headers,
        body,
    })
}

/// What a message without `CONTENT-LENGTH` carries.
#[derive(Clone, Copy, Debug)]
enum Unsized {
    /// A response: everything until the peer closes.
    ReadToEof,
    /// A request: no body.
    Empty,
}

fn read_message(stream: &mut TcpStream, body_kind: Unsized) -> Result<Vec<u8>, HttpError> {
    let mut raw = Vec::with_capacity(4096);
    let mut buf = [0_u8; 8192];
    loop {
        let read = match stream.read(&mut buf) {
            Ok(read) => read,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(io_error(err)),
        };
        if read == 0 {
            return Ok(raw);
        }
        raw.extend_from_slice(buf.get(..read).unwrap_or_default());
        if raw.len() > MAX_BYTES {
            return Err(HttpError::TooLarge);
        }
        if message_len(&raw, body_kind).is_some_and(|len| raw.len() >= len) {
            return Ok(raw);
        }
    }
}

/// The full length of the message once its head is in, if it says so.
fn message_len(raw: &[u8], body_kind: Unsized) -> Option<usize> {
    let head_end = raw.windows(4).position(|window| window == b"\r\n\r\n")?;
    let head = std::str::from_utf8(raw.get(..head_end)?).ok()?;
    let length = head.split("\r\n").skip(1).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())?
    });
    let body = match (length, body_kind) {
        (Some(length), _) => length,
        (None, Unsized::Empty) => 0,
        (None, Unsized::ReadToEof) => return None,
    };
    (head_end + 4).checked_add(body)
}

/// The head as text and the body as it came.
fn split(raw: &[u8]) -> Result<(&str, &[u8]), HttpError> {
    let head_end = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or(HttpError::Malformed("no end of headers"))?;
    let head = std::str::from_utf8(raw.get(..head_end).unwrap_or_default())
        .map_err(|_| HttpError::Malformed("headers are not UTF-8"))?;
    Ok((head, raw.get(head_end + 4..).unwrap_or_default()))
}

fn body_text(headers: &[(String, String)], body: &[u8]) -> Result<String, HttpError> {
    let chunked = header(headers, "Transfer-Encoding")
        .is_some_and(|encoding| encoding.eq_ignore_ascii_case("chunked"));
    let body = if chunked {
        dechunk(body)?
    } else {
        body.to_vec()
    };
    String::from_utf8(body).map_err(|_| HttpError::Malformed("body is not UTF-8"))
}

/// Join the chunks of a `Transfer-Encoding: chunked` body; trailers are ignored.
fn dechunk(mut rest: &[u8]) -> Result<Vec<u8>, HttpError> {
    let mut body = Vec::with_capacity(rest.len());
    loop {
        let line_end = rest
            .windows(2)
            .position(|window| window == b"\r\n")
            .ok_or(HttpError::Malformed("chunk size without CRLF"))?;
        let size = std::str::from_utf8(rest.get(..line_end).unwrap_or_default())
            .ok()
            .and_then(|line| line.split(';').next())
            .and_then(|size| usize::from_str_radix(size.trim(), 16).ok())
            .ok_or(HttpError::Malformed("bad chunk size"))?;
        rest = rest.get(line_end + 2..).unwrap_or_default();
        if size == 0 {
            return Ok(body);
        }
        let chunk = rest
            .get(..size)
            .ok_or(HttpError::Malformed("chunk shorter than its size"))?;
        body.extend_from_slice(chunk);
        rest = rest
            .get(size..)
            .and_then(|after| after.strip_prefix(b"\r\n"))
            .ok_or(HttpError::Malformed("chunk without CRLF"))?;
    }
}

fn parse_headers<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<(String, String)> {
    lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
        .collect()
}

fn io_error(err: io::Error) -> HttpError {
    match err.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => HttpError::TimedOut,
        _ => HttpError::Io(err),
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, TcpListener};
    use std::thread;

    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::ok(
        "HTTP/1.1 200 OK\r\nCONTENT-LENGTH: 2\r\nSID: uuid:x\r\n\r\nhi",
        200,
        Some("uuid:x"),
        "hi"
    )]
    #[case::fault("HTTP/1.1 500 Internal Server Error\r\n\r\n", 500, None, "")]
    #[case::precondition(
        "HTTP/1.1 412 Precondition Failed\r\nContent-Length: 0\r\n\r\n",
        412,
        None,
        ""
    )]
    fn responses_parse(
        #[case] raw: &str,
        #[case] status: u16,
        #[case] sid: Option<&str>,
        #[case] body: &str,
    ) {
        let response = parse_response(raw.as_bytes()).unwrap();
        assert_eq!(
            (
                response.status,
                response.header("sid"),
                response.body.as_str()
            ),
            (status, sid, body)
        );
    }

    #[rstest]
    #[case::empty("")]
    #[case::no_end_of_headers("HTTP/1.1 200 OK\r\nCONTENT-LENGTH: 2")]
    #[case::no_status("garbage\r\n\r\n")]
    #[case::bad_status("HTTP/1.1 abc OK\r\n\r\n")]
    fn malformed_responses_are_errors_not_panics(#[case] raw: &str) {
        assert!(matches!(
            parse_response(raw.as_bytes()),
            Err(HttpError::Malformed(_))
        ));
    }

    #[test]
    fn chunked_bodies_are_joined() {
        let raw = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\n<root\r\n3;ext=1\r\n/>\n\r\n0\r\n\r\n";
        assert_eq!(parse_response(raw.as_bytes()).unwrap().body, "<root/>\n");
    }

    #[rstest]
    #[case::not_hex("zz\r\nab\r\n0\r\n\r\n")]
    #[case::short_chunk("9\r\nab\r\n0\r\n\r\n")]
    #[case::no_crlf_after_chunk("2\r\nabXX0\r\n\r\n")]
    #[case::no_terminating_chunk("2\r\nab\r\n")]
    #[case::huge_size("ffffffffffffffffff\r\nab\r\n")]
    fn malformed_chunks_are_errors_not_panics(#[case] body: &str) {
        let raw = format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{body}");
        assert!(matches!(
            parse_response(raw.as_bytes()),
            Err(HttpError::Malformed(_))
        ));
    }

    proptest::proptest! {
        #[test]
        fn chunking_round_trips(
            body in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..400),
            sizes in proptest::collection::vec(1..64_usize, 1..16),
        ) {
            let mut chunked = Vec::new();
            let mut rest = body.as_slice();
            for size in sizes.iter().cycle() {
                if rest.is_empty() {
                    break;
                }
                let (chunk, after) = rest.split_at((*size).min(rest.len()));
                chunked.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
                chunked.extend_from_slice(chunk);
                chunked.extend_from_slice(b"\r\n");
                rest = after;
            }
            chunked.extend_from_slice(b"0\r\n\r\n");
            proptest::prop_assert_eq!(dechunk(&chunked).ok(), Some(body));
        }
    }

    #[test]
    fn non_utf8_is_an_error() {
        assert!(matches!(
            parse_response(b"HTTP/1.1 200 OK\r\n\r\n\xff"),
            Err(HttpError::Malformed(_))
        ));
    }

    /// The reader stops at `CONTENT-LENGTH` even when the peer keeps the connection open.
    #[test]
    fn reads_a_sized_response_from_a_peer_that_does_not_close() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let SocketAddr::V4(addr) = listener.local_addr().unwrap() else {
            unreachable!("bound to IPv4")
        };
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream).unwrap();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nCONTENT-LENGTH: 5\r\n\r\nhello")
                .unwrap();
            thread::sleep(Duration::from_millis(500));
            request
        });
        let response = send(
            addr,
            "POST",
            "/x",
            &[("SOAPACTION", "\"a#b\"")],
            "body",
            Timeouts::DEFAULT,
        )
        .unwrap();
        assert_eq!(response.body, "hello");
        let request = server.join().unwrap();
        assert_eq!(
            (
                request.method.as_str(),
                request.path.as_str(),
                request.body.as_str()
            ),
            ("POST", "/x", "body")
        );
        assert_eq!(request.header("soapaction"), Some("\"a#b\""));
    }

    #[test]
    fn a_refused_connection_is_a_connect_error() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let SocketAddr::V4(addr) = listener.local_addr().unwrap() else {
            unreachable!("bound to IPv4")
        };
        drop(listener);
        assert!(matches!(
            send(addr, "GET", "/", &[], "", Timeouts::DEFAULT),
            Err(HttpError::Connect(_))
        ));
    }
}
