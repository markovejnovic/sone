//! Probe 5: blocking network I/O off the main thread, results back into an entity, a
//! dedicated thread feeding a channel, timers, debouncing and coalescing slider updates.
//! Talks to the live speakers with read-only SOAP (GetVolume) only.
use std::{
    io::{Read as _, Write as _},
    net::{SocketAddr, TcpStream},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use gpui::{
    App, AppContext as _, AsyncApp, Bounds, Context, Entity, IntoElement, Render, Task,
    TaskExt as _, WeakEntity, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use gpui_platform::application;
use calcprobe::log;

const LIVING_ROOM: &str = "192.0.2.11";
const KITCHEN: &str = "192.0.2.13";

/// One blocking SOAP call; returns the response body.
fn soap(ip: &str, path: &str, service: &str, action: &str, args: &str) -> std::io::Result<String> {
    let body = format!(
        r#"<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:{action} xmlns:u="urn:schemas-upnp-org:service:{service}:1">{args}</u:{action}></s:Body></s:Envelope>"#
    );
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {ip}:1400\r\nContent-Type: text/xml; charset=\"utf-8\"\r\nSOAPACTION: \"urn:schemas-upnp-org:service:{service}:1#{action}\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let addr: SocketAddr = format!("{ip}:1400").parse().expect("addr");
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.write_all(request.as_bytes())?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    Ok(response)
}

fn get_volume(ip: &str) -> std::io::Result<u8> {
    let r = soap(
        ip,
        "/MediaRenderer/RenderingControl/Control",
        "RenderingControl",
        "GetVolume",
        "<InstanceID>0</InstanceID><Channel>Master</Channel>",
    )?;
    let v = r
        .split("<CurrentVolume>")
        .nth(1)
        .and_then(|s| s.split('<').next())
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| std::io::Error::other(format!("no CurrentVolume in {r:.200}")))?;
    Ok(v)
}

/// Latest-value mailbox: the UI overwrites the wanted volume as often as it likes; one worker
/// sends whatever is newest when the previous request finishes, so at most one request is in
/// flight and stale intermediate values are dropped.
#[derive(Default)]
struct Coalescer {
    wanted: Arc<Mutex<Option<f32>>>,
    worker: Option<Task<()>>,
    sent: Arc<Mutex<Vec<f32>>>,
}

struct Probe {
    start: Instant,
    volumes: Vec<(String, String)>,
    channel_msgs: Vec<String>,
    coalescer: Coalescer,
    debounce: Option<Task<()>>,
    debounce_fired: u32,
}

impl Probe {
    /// Called on every slider movement.
    fn set_volume(&mut self, v: f32, cx: &mut Context<Self>) {
        *self.coalescer.wanted.lock().unwrap() = Some(v);
        if self.coalescer.worker.is_some() {
            return; // the running worker will pick it up
        }
        let wanted = self.coalescer.wanted.clone();
        let sent = self.coalescer.sent.clone();
        self.coalescer.worker = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Some(v) = wanted.lock().unwrap().take() else { break };
                let sent = sent.clone();
                // Stand-in for SetVolume: a real read-only round trip, so the latency is real.
                cx.background_executor()
                    .spawn(async move {
                        let _ = get_volume(LIVING_ROOM);
                        sent.lock().unwrap().push(v);
                    })
                    .await;
            }
            this.update(cx, |this, _| this.coalescer.worker = None).ok();
        }));
    }

    /// Trailing debounce: every call replaces (and so cancels) the pending task.
    fn debounced(&mut self, cx: &mut Context<Self>) {
        self.debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(100)).await;
            this.update(cx, |this, _| this.debounce_fired += 1).ok();
        }));
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_4()
            .children(self.volumes.iter().map(|(k, v)| format!("{k}: {v}")))
            .children(self.channel_msgs.iter().cloned())
    }
}

fn main_thread_id() -> std::thread::ThreadId {
    std::thread::current().id()
}

async fn script(probe: Entity<Probe>, cx: &mut AsyncApp) {
    let start = probe.read_with(cx, |p, _| p.start);
    let main = main_thread_id();
    let ex = cx.background_executor().clone();

    // 1. Two blocking reads in parallel on the background executor, while a foreground ticker
    //    proves the main thread keeps running.
    let ticks = Arc::new(Mutex::new(0u32));
    let ticker = {
        let ticks = ticks.clone();
        let ex = ex.clone();
        cx.spawn(async move |_| {
            loop {
                ex.timer(Duration::from_millis(10)).await;
                *ticks.lock().unwrap() += 1;
            }
        })
    };
    let t = Instant::now();
    let reads: Vec<Task<(String, std::io::Result<u8>, Duration, bool)>> = [("Living Room", LIVING_ROOM), ("Kitchen", KITCHEN)]
        .into_iter()
        .map(|(name, ip)| {
            ex.spawn(async move {
                let t = Instant::now();
                let r = get_volume(ip);
                (name.to_string(), r, t.elapsed(), std::thread::current().id() != main)
            })
        })
        .collect();
    for read in reads {
        let (name, r, took, off_main) = read.await;
        log(start, format!("GetVolume {name}: {r:?} in {took:?}, ran off the main thread: {off_main}"));
        probe
            .update(cx, |p, cx| {
                p.volumes.push((name, format!("{r:?}")));
                cx.notify();
            });
    }
    log(start, format!("both reads done in {:?}; main-thread ticker advanced {} times meanwhile (10 ms timer)", t.elapsed(), ticks.lock().unwrap()));
    drop(ticker); // dropping a Task cancels it

    // 2. A dedicated OS thread (e.g. a GENA NOTIFY listener) feeding the UI through a channel.
    let (tx, rx) = async_channel::unbounded::<(String, Instant)>();
    std::thread::spawn(move || {
        for i in 0..5 {
            std::thread::sleep(Duration::from_millis(50));
            if tx.send_blocking((format!("event {i}"), Instant::now())).is_err() {
                break;
            }
        }
    });
    let mut lat = Vec::new();
    while let Ok((msg, sent_at)) = rx.recv().await {
        lat.push(sent_at.elapsed());
        let on_main = std::thread::current().id() == main;
        probe.update(cx, |p, cx| {
            p.channel_msgs.push(format!("{msg} (handled on main thread: {on_main})"));
            cx.notify();
        });
    }
    log(start, format!("channel: {} messages from a std::thread, send->handled latency {:?}", lat.len(), lat));

    // 3. Timer accuracy.
    for ms in [16u64, 250, 1000] {
        let t = Instant::now();
        ex.timer(Duration::from_millis(ms)).await;
        log(start, format!("timer({ms} ms) took {:?}", t.elapsed()));
    }

    // 4. Coalescing: 100 slider positions over ~1 s.
    let t = Instant::now();
    for i in 1..=100 {
        let v = i as f32 / 100.;
        probe.update(cx, |p, cx| p.set_volume(v, cx));
        ex.timer(Duration::from_millis(10)).await;
    }
    while probe.read_with(cx, |p, _| p.coalescer.worker.is_some()) {
        ex.timer(Duration::from_millis(5)).await;
    }
    let sent = probe.read_with(cx, |p, _| p.coalescer.sent.lock().unwrap().clone());
    log(start, format!(
        "coalescing: 100 updates in ~1 s -> {} requests, last sent {:?}, total {:?}; sent {:?}",
        sent.len(), sent.last(), t.elapsed(), sent
    ));

    // 5. Debounce by replacing the Task.
    for _ in 0..20 {
        probe.update(cx, |p, cx| p.debounced(cx));
        ex.timer(Duration::from_millis(10)).await;
    }
    ex.timer(Duration::from_millis(250)).await;
    log(start, format!("debounce: 20 calls 10 ms apart -> fired {} time(s)", probe.read_with(cx, |p, _| p.debounce_fired)));

    cx.update(|cx| cx.quit());
}

fn main() {
    let start = Instant::now();
    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(320.), px(240.)), cx);
        let window = cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
            move |_, cx| {
                cx.new(|_| Probe {
                    start,
                    volumes: Vec::new(),
                    channel_msgs: Vec::new(),
                    coalescer: Coalescer::default(),
                    debounce: None,
                    debounce_fired: 0,
                })
            },
        );
        cx.spawn(async move |cx| {
            let window = window.await?;
            let probe = window.update(cx, |_, _, cx| cx.entity())?;
            script(probe, cx).await;
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
    });
}
