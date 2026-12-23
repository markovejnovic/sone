use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use log::{debug, warn};

use super::{Msg, StartError};
use crate::wire::http;

const EXTRA_PORTS: u16 = 9;
const READ_TIMEOUT: Duration = Duration::from_secs(1);
const STOP_WAIT: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub path: String,
    pub sid: Option<String>,
    pub seq: Option<u32>,
    pub body: String,
}

#[derive(Debug)]
pub struct Gena {
    port: u16,
    wake: SocketAddr,
    stop: Arc<AtomicBool>,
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
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("sonos-gena".to_owned())
            .spawn(move || listen(&listener, &stopping, &msgs))
            .map_err(|source| StartError::Spawn {
                thread: "sonos-gena",
                source,
            })?;
        debug!("GENA listener on {host}:{port}");
        Ok(Self {
            port,
            wake: SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            stop,
            thread: Some(thread),
        })
    }

    pub const fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Gena {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Err(err) = TcpStream::connect_timeout(&self.wake, Duration::from_millis(200)) {
            warn!("could not wake the GENA listener: {err}");
        }
        if let Some(thread) = self.thread.take() {
            super::join_within(thread, STOP_WAIT, "sonos-gena");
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
    let source = last_error.unwrap_or_else(|| std::io::Error::other("empty port range"));
    Err(StartError::NoCallbackPort {
        first: first_port,
        last,
        source,
    })
}

fn listen(listener: &TcpListener, stop: &AtomicBool, msgs: &flume::Sender<Msg>) {
    for stream in listener.incoming() {
        if stop.load(Ordering::Acquire) {
            return;
        }
        let stream = match stream {
            Ok(stream) => stream,
            Err(err) => {
                warn!("GENA accept failed: {err}");
                continue;
            }
        };
        let Some((mut stream, notification)) = receive(stream) else {
            continue;
        };
        if msgs.send(Msg::Notify(notification)).is_err() {
            return;
        }
        answer(
            &mut stream,
            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
    }
}

fn receive(mut stream: TcpStream) -> Option<(TcpStream, Notification)> {
    if let Err(err) = stream
        .set_read_timeout(Some(READ_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(READ_TIMEOUT)))
    {
        warn!("GENA connection setup failed: {err}");
        return None;
    }
    let request = match http::read_request(&mut stream) {
        Ok(request) => request,
        Err(err) => {
            warn!("skipping an unreadable GENA request: {err}");
            return None;
        }
    };
    if request.method != "NOTIFY" {
        warn!("ignoring a {} request on the GENA listener", request.method);
        answer(
            &mut stream,
            b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return None;
    }
    let notification = Notification {
        sid: request.header("SID").map(str::to_owned),
        seq: request
            .header("SEQ")
            .and_then(|seq| seq.trim().parse().ok()),
        path: request.path,
        body: request.body,
    };
    Some((stream, notification))
}

fn answer(stream: &mut TcpStream, reply: &[u8]) {
    if let Err(err) = stream.write_all(reply) {
        debug!("could not answer a GENA request: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_returns_when_the_wake_lands_on_another_socket() {
        let (msgs, _inbox) = flume::unbounded();
        let seed: SocketAddrV4 = "127.0.0.1:1400".parse().unwrap();
        let mut gena = Gena::start(34_900, &[seed], msgs).unwrap();
        let squatter = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        gena.wake = squatter.local_addr().unwrap();
        let (dropped, done) = flume::bounded(1);
        let started = std::time::Instant::now();
        thread::spawn(move || {
            drop(gena);
            let _ = dropped.send(());
        });
        done.recv_timeout(Duration::from_secs(2))
            .expect("the drop must not wait on a listener its wake did not reach");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "dropping took {:?}",
            started.elapsed()
        );
    }
}
