use std::io;
use std::net::SocketAddrV4;
use std::sync::LazyLock;
use std::time::Duration;

use derive_more::Display;
use strum::IntoStaticStr;
use ureq::config::AutoHeaderValue;
use ureq::http::{self, HeaderMap, StatusCode};
use ureq::{Agent, AsSendBody, Timeout};

pub const MAX_BYTES: usize = 1 << 20;

/// Opens a connection per request and never goes through a proxy: players are on this network.
static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    Agent::config_builder()
        .allow_non_standard_methods(true)
        .http_status_as_error(false)
        .max_idle_connections(0)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .proxy(None)
        .user_agent(AutoHeaderValue::None)
        .build()
        .new_agent()
});

#[derive(Clone, Copy, Debug, Display, PartialEq, Eq, Hash, IntoStaticStr)]
#[display("{}", self.into_str())]
#[strum(serialize_all = "UPPERCASE", const_into_str)]
pub enum Method {
    Get,
    Post,
    Subscribe,
    Unsubscribe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeouts {
    pub connect: Duration,
    /// For each read and each write.
    pub io: Duration,
}

impl Timeouts {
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
    Malformed(#[source] ureq::Error),
    #[error("message over {MAX_BYTES} bytes")]
    TooLarge,
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "both enums grow; what is new counts as neither a refusal nor a time out"
)]
impl From<ureq::Error> for HttpError {
    fn from(err: ureq::Error) -> Self {
        match err {
            ureq::Error::Timeout(Timeout::Connect) => Self::Connect(io::ErrorKind::TimedOut.into()),
            ureq::Error::Timeout(_) => Self::TimedOut,
            ureq::Error::ConnectionFailed => Self::Connect(io::Error::other(err)),
            ureq::Error::BodyExceedsLimit(_) => Self::TooLarge,
            ureq::Error::Io(err) => match err.kind() {
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => Self::TimedOut,
                io::ErrorKind::ConnectionRefused
                | io::ErrorKind::HostUnreachable
                | io::ErrorKind::NetworkUnreachable
                | io::ErrorKind::NetworkDown => Self::Connect(err),
                io::ErrorKind::InvalidData => Self::Malformed(err.into()),
                _ => Self::Io(err),
            },
            other => Self::Malformed(other),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: String,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub method: Method,
    pub path: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a str,
}

impl Request<'static> {
    pub const fn get(path: &'static str) -> Self {
        Self {
            method: Method::Get,
            path,
            headers: &[],
            body: "",
        }
    }
}

pub fn send(
    addr: SocketAddrV4,
    request: Request<'_>,
    timeouts: Timeouts,
) -> Result<Response, HttpError> {
    let Request {
        method,
        path,
        headers,
        body,
    } = request;
    let request = headers.iter().fold(
        http::Request::builder()
            .method(method.into_str())
            .uri(format!("http://{addr}{path}")),
        |request, (name, value)| request.header(*name, *value),
    );
    // `ureq` refuses a GET that has a body, even an empty one.
    if body.is_empty() {
        run(request.body(()), timeouts)
    } else {
        run(request.body(body), timeouts)
    }
}

fn run(
    request: http::Result<http::Request<impl AsSendBody>>,
    timeouts: Timeouts,
) -> Result<Response, HttpError> {
    let request = AGENT
        .configure_request(request.map_err(ureq::Error::from)?)
        .timeout_connect(Some(timeouts.connect))
        .timeout_per_read(Some(timeouts.io))
        .timeout_per_write(Some(timeouts.io))
        .build();
    let (head, mut body) = AGENT.run(request)?.into_parts();
    Ok(Response {
        status: head.status,
        headers: head.headers,
        body: body
            .with_config()
            .limit(MAX_BYTES as u64)
            .read_to_string()?,
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::{Ipv4Addr, SocketAddr, TcpListener};
    use std::thread::{self, JoinHandle};
    use std::time::Instant;

    use rstest::rstest;

    use super::*;

    fn listen() -> (TcpListener, SocketAddrV4) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let SocketAddr::V4(addr) = listener.local_addr().unwrap() else {
            unreachable!("bound to IPv4")
        };
        (listener, addr)
    }

    /// Answers a request ending in `end` with `raw`, then holds the connection open for `hold`.
    fn answering(
        raw: Vec<u8>,
        end: &'static str,
        hold: Duration,
    ) -> (SocketAddrV4, JoinHandle<String>) {
        let (listener, addr) = listen();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buf = [0_u8; 1024];
            while !request.ends_with(end.as_bytes()) {
                let read = stream.read(&mut buf).unwrap();
                assert_ne!(read, 0, "the request ended before {end:?}");
                request.extend_from_slice(&buf[..read]);
            }
            let _ = stream.write_all(&raw);
            thread::sleep(hold);
            String::from_utf8(request).unwrap()
        });
        (addr, server)
    }

    fn get(raw: impl Into<Vec<u8>>) -> Result<Response, HttpError> {
        let (addr, server) = answering(raw.into(), "\r\n\r\n", Duration::ZERO);
        let response = send(addr, Request::get("/"), Timeouts::DEFAULT);
        server.join().unwrap();
        response
    }

    #[rstest]
    #[case::ok(
        "HTTP/1.1 200 OK\r\nCONTENT-LENGTH: 2\r\nSID: uuid:x\r\n\r\nhi",
        200,
        Some("uuid:x"),
        "hi"
    )]
    #[case::fault("HTTP/1.1 500 Internal Server Error\r\n\r\nwhy", 500, None, "why")]
    #[case::precondition(
        "HTTP/1.1 412 Precondition Failed\r\nContent-Length: 0\r\n\r\n",
        412,
        None,
        ""
    )]
    #[case::chunked(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n<root\r\n3;ext=1\r\n/>\n\r\n0\r\n\r\n",
        200,
        None,
        "<root/>\n"
    )]
    fn responses_parse(
        #[case] raw: &str,
        #[case] status: u16,
        #[case] sid: Option<&str>,
        #[case] body: &str,
    ) {
        let response = get(raw).unwrap();
        assert_eq!(
            (
                response.status.as_u16(),
                response.header("sid"),
                response.body.as_str()
            ),
            (status, sid, body)
        );
    }

    #[rstest]
    #[case::bad_length(b"HTTP/1.1 200 OK\r\nContent-Length: two\r\n\r\nhi".to_vec())]
    #[case::bad_chunk(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\nab\r\n0\r\n\r\n".to_vec())]
    #[case::not_utf8(b"HTTP/1.1 200 OK\r\n\r\n\xff".to_vec())]
    fn malformed_responses_are_errors(#[case] raw: Vec<u8>) {
        assert!(matches!(get(raw), Err(HttpError::Malformed(_))));
    }

    #[rstest]
    fn an_oversized_response_is_refused() {
        let mut raw = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
        raw.resize(raw.len() + MAX_BYTES + 1, b'a');
        assert!(matches!(get(raw), Err(HttpError::TooLarge)));
    }

    #[rstest]
    fn reads_a_sized_response_from_a_peer_that_does_not_close() {
        let raw = b"HTTP/1.1 200 OK\r\nCONTENT-LENGTH: 5\r\n\r\nhello".to_vec();
        let (addr, server) = answering(raw, "body", Duration::from_millis(500));
        let response = send(
            addr,
            Request {
                method: Method::Subscribe,
                path: "/x",
                headers: &[("SOAPACTION", "\"a#b\"")],
                body: "body",
            },
            Timeouts::DEFAULT,
        )
        .unwrap();
        assert_eq!(response.body, "hello");
        let request = server.join().unwrap();
        assert!(
            request.starts_with("SUBSCRIBE /x HTTP/1.1\r\n"),
            "{request}"
        );
        let request = request.to_lowercase();
        let action = "soapaction: \"a#b\"\r\n";
        let host = format!("host: {addr}\r\n");
        assert!(
            request.contains(action) && request.contains(&host),
            "{request}"
        );
    }

    #[rstest]
    fn a_silent_peer_times_out() {
        let (addr, server) = answering(Vec::new(), "\r\n\r\n", Duration::from_millis(600));
        let answer = send(
            addr,
            Request::get("/"),
            Timeouts {
                io: Duration::from_millis(200),
                ..Timeouts::DEFAULT
            },
        );
        assert!(matches!(answer, Err(HttpError::TimedOut)), "{answer:?}");
        server.join().unwrap();
    }

    #[rstest]
    fn an_unplugged_player_is_a_connect_error_within_the_connect_timeout() {
        const NOBODY: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 1), 1400);
        let connect = Duration::from_millis(200);
        let started = Instant::now();
        let answer = send(
            NOBODY,
            Request::get("/"),
            Timeouts {
                connect,
                ..Timeouts::DEFAULT
            },
        );
        assert!(matches!(answer, Err(HttpError::Connect(_))), "{answer:?}");
        assert!(started.elapsed() < connect * 3, "{:?}", started.elapsed());
    }

    #[rstest]
    fn a_refused_connection_is_a_connect_error() {
        let (listener, addr) = listen();
        drop(listener);
        assert!(matches!(
            send(addr, Request::get("/"), Timeouts::DEFAULT),
            Err(HttpError::Connect(_))
        ));
    }
}
