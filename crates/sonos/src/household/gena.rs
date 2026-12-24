use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use axum::Router;
use axum::extract::{DefaultBodyLimit, FromRequest as _, Request, State};
use axum::http::StatusCode;
use log::{debug, warn};
use tokio::runtime;
use tokio::sync::oneshot;

use super::{Msg, StartError};
use crate::wire::events::Sid;
use crate::wire::http::MAX_BYTES;

const THREAD: &str = "sonos-gena";
const EXTRA_PORTS: u16 = 9;
const READ_TIMEOUT: Duration = Duration::from_secs(1);
const STOP_WAIT: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub path: String,
    pub sid: Option<Sid>,
    pub seq: Option<u32>,
    pub body: String,
}

#[derive(Debug)]
pub struct Gena {
    port: u16,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Gena {
    pub fn start(
        first_port: u16,
        seeds: &[SocketAddrV4],
        msgs: flume::Sender<Msg>,
    ) -> Result<Self, StartError> {
        let loopback_only = !seeds.is_empty() && seeds.iter().all(|seed| seed.ip().is_loopback());
        let host = if loopback_only {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        let (listener, port) = bind(host, first_port)?;
        let (stop, stopped) = oneshot::channel();
        let thread = spawn(listener, msgs, stopped).map_err(|source| StartError::Spawn {
            thread: THREAD,
            source,
        })?;
        debug!("GENA listener on {host}:{port}");
        Ok(Self {
            port,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    pub const fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Gena {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            super::join_within(thread, STOP_WAIT, THREAD);
        }
    }
}

fn bind(host: Ipv4Addr, first_port: u16) -> Result<(TcpListener, u16), StartError> {
    let last = first_port.saturating_add(EXTRA_PORTS);
    let mut last_error = None;
    for port in first_port..=last {
        match TcpListener::bind((host, port)) {
            Ok(listener) => return Ok((listener, port)),
            Err(err) => last_error = Some(err),
        }
    }
    let source = last_error.unwrap_or_else(|| io::Error::other("empty port range"));
    Err(StartError::NoCallbackPort {
        first: first_port,
        last,
        source,
    })
}

fn spawn(
    listener: TcpListener,
    msgs: flume::Sender<Msg>,
    stopped: oneshot::Receiver<()>,
) -> io::Result<JoinHandle<()>> {
    listener.set_nonblocking(true)?;
    let runtime = runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = {
        let _in_runtime = runtime.enter();
        tokio::net::TcpListener::from_std(listener)?
    };
    let app = Router::new()
        .fallback(receive)
        .layer(DefaultBodyLimit::max(MAX_BYTES))
        .with_state(msgs);
    thread::Builder::new()
        .name(THREAD.to_owned())
        .spawn(move || {
            runtime.block_on(async {
                tokio::select! {
                    served = axum::serve(listener, app) => {
                        if let Err(err) = served {
                            warn!("the GENA listener stopped: {err}");
                        }
                    }
                    _ = stopped => {}
                }
            });
        })
}

async fn receive(State(msgs): State<flume::Sender<Msg>>, request: Request) -> StatusCode {
    let (head, body) = request.into_parts();
    if head.method.as_str() != "NOTIFY" {
        warn!("ignoring a {} request on the GENA listener", head.method);
        return StatusCode::METHOD_NOT_ALLOWED;
    }
    let header = |name| head.headers.get(name)?.to_str().ok();
    let sid = header("SID").and_then(|sid| Sid::try_new(sid).ok());
    let seq = header("SEQ").and_then(|seq| seq.trim().parse().ok());
    let path = head.uri.path().to_owned();
    let request = Request::from_parts(head, body);
    let body = match tokio::time::timeout(READ_TIMEOUT, String::from_request(request, &())).await {
        Ok(Ok(body)) => body,
        Ok(Err(err)) => {
            warn!("skipping an unreadable GENA request: {err}");
            return err.status();
        }
        Err(_) => {
            warn!("skipping a GENA request that stalled");
            return StatusCode::REQUEST_TIMEOUT;
        }
    };
    let notification = Notification {
        path,
        sid,
        seq,
        body,
    };
    match msgs.send(Msg::Notify(notification)) {
        Ok(()) => StatusCode::OK,
        Err(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpStream;
    use std::time::Instant;

    use rstest::{fixture, rstest};

    use super::*;

    const PROMPTLY: Duration = Duration::from_millis(500);

    struct Listening {
        gena: Gena,
        inbox: flume::Receiver<Msg>,
    }

    impl Listening {
        fn send(&self, raw: &str) -> TcpStream {
            let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.gena.port())).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            stream.write_all(raw.as_bytes()).unwrap();
            stream
        }

        fn status(&self, raw: &str) -> String {
            let mut answer = [0_u8; 12];
            self.send(raw).read_exact(&mut answer).unwrap();
            String::from_utf8(answer[9..].to_vec()).unwrap()
        }

        fn heard(&self) -> Option<Notification> {
            match self.inbox.recv_timeout(PROMPTLY) {
                Ok(Msg::Notify(notification)) => Some(notification),
                Ok(_) | Err(_) => None,
            }
        }
    }

    #[fixture]
    fn listening() -> Listening {
        let (msgs, inbox) = flume::unbounded();
        let seed = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1400);
        let gena = (34_900..35_900)
            .step_by(10)
            .find_map(|port| Gena::start(port, &[seed], msgs.clone()).ok())
            .unwrap();
        Listening { gena, inbox }
    }

    #[rstest]
    #[case::sized("Content-Length: 4\r\n\r\n<a/>")]
    #[case::chunked("Transfer-Encoding: chunked\r\n\r\n2\r\n<a\r\n2\r\n/>\r\n0\r\n\r\n")]
    fn a_notify_is_forwarded(listening: Listening, #[case] rest: &str) {
        let raw = format!("NOTIFY /1/2 HTTP/1.1\r\nHost: x\r\nSID: uuid:s\r\nSEQ: 7\r\n{rest}");
        assert_eq!(listening.status(&raw), "200");
        assert_eq!(
            listening.heard(),
            Some(Notification {
                path: "/1/2".to_owned(),
                sid: Sid::try_new("uuid:s").ok(),
                seq: Some(7),
                body: "<a/>".to_owned(),
            })
        );
    }

    #[rstest]
    #[case::other_method("GET / HTTP/1.1\r\nHost: x\r\n\r\n", "405")]
    #[case::not_http("garbage\r\n\r\n", "400")]
    #[case::bad_length("NOTIFY / HTTP/1.1\r\nHost: x\r\nContent-Length: x\r\n\r\n", "400")]
    #[case::stalled("NOTIFY / HTTP/1.1\r\nHost: x\r\nContent-Length: 9\r\n\r\nab", "408")]
    fn anything_else_is_refused(listening: Listening, #[case] raw: &str, #[case] status: &str) {
        assert_eq!(listening.status(raw), status);
        assert_eq!(listening.heard(), None);
    }

    #[rstest]
    fn an_oversized_event_is_dropped(listening: Listening) {
        let length = MAX_BYTES + 1;
        let mut stream = listening.send(&format!(
            "NOTIFY / HTTP/1.1\r\nHost: x\r\nContent-Length: {length}\r\n\r\n"
        ));
        // The listener may hang up before it has all of this.
        let _ = stream.write_all(&vec![b'a'; length]);
        assert_eq!(listening.heard(), None);
    }

    #[rstest]
    fn a_stalled_player_does_not_hold_up_the_others(listening: Listening) {
        let _stalled =
            listening.send("NOTIFY /slow HTTP/1.1\r\nHost: x\r\nContent-Length: 9\r\n\r\nab");
        let _next = listening.send("NOTIFY /next HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(listening.heard().unwrap().path, "/next");
    }

    #[rstest]
    fn dropping_frees_the_port_even_with_a_stalled_player(listening: Listening) {
        let port = listening.gena.port();
        let _stalled = listening.send("NOTIFY / HT");
        let started = Instant::now();
        drop(listening);
        assert!(
            started.elapsed() < STOP_WAIT,
            "dropping took {:?}",
            started.elapsed()
        );
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    }
}
