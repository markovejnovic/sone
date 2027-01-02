#![allow(dead_code, reason = "each test uses only some of the household")]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::convert::Infallible;
use std::fmt::Write as _;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse as _, Response};
use futures_util::stream;
use tokio::runtime;
use tokio::sync::oneshot;
use tokio::time::sleep;

#[derive(Clone, Copy, Debug)]
struct Spec {
    octet: u8,
    reads: &'static str,
    like: u8,
}

const HOUSEHOLD_A: [Spec; 7] = [
    Spec {
        octet: 11,
        reads: "StudioLoft(.11 Playbar)",
        like: 11,
    },
    Spec {
        octet: 12,
        reads: "Loft sat(.12 Play:1 RR)",
        like: 12,
    },
    Spec {
        octet: 13,
        reads: "Library(.13 One SL)",
        like: 13,
    },
    Spec {
        octet: 14,
        reads: "Sub(.14)",
        like: 14,
    },
    Spec {
        octet: 15,
        reads: "Gallery(.15 Five L, coord)",
        like: 15,
    },
    Spec {
        octet: 16,
        reads: "Gallery(.16 Five R, hidden)",
        like: 16,
    },
    Spec {
        octet: 17,
        reads: "Loft sat(.17 Play:1 LR)",
        like: 17,
    },
];

const HOUSEHOLD_B: [Spec; 2] = [
    Spec {
        octet: B_LEFT,
        reads: "Library(.13 One SL)",
        like: 13,
    },
    Spec {
        octet: B_RIGHT,
        reads: "Library(.13 One SL)",
        like: 13,
    },
];

pub const STUDIO_LOFT: u8 = 11;
pub const LIBRARY: u8 = 13;
pub const GALLERY: u8 = 15;
pub const GALLERY_PLAYERS: [u8; 3] = [GALLERY, 16, 14];
pub const B_LEFT: u8 = 21;
pub const B_RIGHT: u8 = 22;
pub const B_STUDIO_LOFT_ID: &str = "RINCON_02AABBCC411601400";
const B_RIGHT_ID: &str = "RINCON_02AABBCC411701400";
static NEXT_SID: AtomicU32 = AtomicU32::new(0);
const LIBRARY_CAPTURED_ID: &str = "RINCON_02AABBCC211301400";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    #[default]
    A,
    B,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub household: Which,
    pub notify: bool,
    pub faults: Vec<(&'static str, u16)>,
    pub write_latency: Duration,
    pub slow: Vec<(&'static str, Duration)>,
    pub slow_describe: Vec<(u8, Duration)>,
    pub subscribe_status: Option<StatusCode>,
    /// How long a new subscription waits for its answer.
    pub slow_subscribe: Duration,
    pub ports: Vec<(u8, u16)>,
    pub studio_loft_volume: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub player: u8,
    pub method: String,
    pub path: String,
    pub action: Option<String>,
    pub body: String,
}

impl Recorded {
    pub fn arg(&self, name: &str) -> Option<&str> {
        let open = format!("<{name}>");
        let start = self.body.find(&open)? + open.len();
        let end = self.body[start..].find(&format!("</{name}>"))? + start;
        Some(&self.body[start..end])
    }
}

#[derive(Debug, Default)]
struct Shared {
    topologies: Mutex<BTreeMap<u8, String>>,
    requests: Mutex<Vec<Recorded>>,
    subscriptions: Mutex<BTreeMap<(u8, String), String>>,
    hung: Mutex<BTreeSet<u8>>,
    off: RwLock<BTreeSet<u8>>,
}

#[derive(Debug)]
struct Fixtures {
    reads: HashMap<u8, serde_json::Map<String, serde_json::Value>>,
    topology: String,
    descriptions: HashMap<u8, String>,
    notifies: HashMap<(u8, String), String>,
}

#[derive(Debug)]
struct Listening {
    stop: oneshot::Sender<()>,
    thread: JoinHandle<()>,
}

#[derive(Debug)]
pub struct FakeHousehold {
    seed: u8,
    ports: BTreeMap<u8, u16>,
    shared: Arc<Shared>,
    listening: BTreeMap<u8, Listening>,
}

impl FakeHousehold {
    /// Each slice lists the coordinator first, followed by the other rooms.
    /// Different players can disagree while a group is changing.
    pub fn report_groups(&self, players: &[u8], groups: &[&[&str]]) {
        let state = self.group_state(groups);
        let answer = envelope(&format!(
            r#"<u:GetZoneGroupStateResponse xmlns:u="urn:schemas-upnp-org:service:ZoneGroupTopology:1"><ZoneGroupState>{state}</ZoneGroupState></u:GetZoneGroupStateResponse>"#,
        ));
        let mut reports = self.shared.topologies.lock().unwrap();
        for player in players {
            reports.insert(*player, answer.clone());
        }
    }

    pub fn announce_groups(&self, groups: &[&[&str]]) {
        let state = self.group_state(groups);
        let body = format!(
            r#"<e:propertyset xmlns:e="urn:schemas-upnp-org:event-1-0"><e:property><ZoneGroupState>{state}</ZoneGroupState></e:property></e:propertyset>"#,
        );
        let callback = self
            .callbacks()
            .into_iter()
            .find(|url| url.ends_with("/ZoneGroupTopology"))
            .unwrap();
        let sid = self.sid(GALLERY, &callback).unwrap();
        notify(&callback, &sid, &body);
    }

    fn group_state(&self, groups: &[&[&str]]) -> String {
        let xml = rewrite(include_str!("fixtures/zgs.xml"), &self.ports);
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let mut state = String::from("<ZoneGroupState><ZoneGroups>");
        for group in groups {
            let leader = group[0];
            write!(
                state,
                r#"<ZoneGroup Coordinator="{leader}" ID="{leader}:1">"#
            )
            .unwrap();
            for room in *group {
                let original = doc
                    .descendants()
                    .find(|g| g.attribute("Coordinator") == Some(*room))
                    .unwrap();
                for player in original.children().filter(roxmltree::Node::is_element) {
                    state.push_str(&xml[player.range()]);
                }
            }
            state.push_str("</ZoneGroup>");
        }
        state.push_str("</ZoneGroups></ZoneGroupState>");
        escape(&state)
    }

    pub fn start(options: Options) -> Self {
        crate::capture_logs();
        let (specs, seed): (&[Spec], u8) = match options.household {
            Which::A => (&HOUSEHOLD_A, LIBRARY),
            Which::B => (&HOUSEHOLD_B, B_LEFT),
        };
        let listeners: Vec<(Spec, TcpListener)> = specs
            .iter()
            .map(|spec| {
                let port = options
                    .ports
                    .iter()
                    .find(|(octet, _)| *octet == spec.octet)
                    .map(|(_, port)| *port);
                (
                    *spec,
                    port.map_or_else(bind_unused, |port| {
                        TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap()
                    }),
                )
            })
            .collect();
        let ports: BTreeMap<u8, u16> = listeners
            .iter()
            .map(|(spec, listener)| (spec.octet, listener.local_addr().unwrap().port()))
            .collect();
        log::info!("fake household {:?} on ports {ports:?}", options.household);
        let fixtures = Arc::new(Fixtures::load(options.household, specs, &ports, &options));
        let shared = Arc::new(Shared::default());
        let options = Arc::new(options);
        let listening = listeners
            .into_iter()
            .map(|(spec, listener)| {
                let player = Player {
                    octet: spec.octet,
                    fixtures: Arc::clone(&fixtures),
                    shared: Arc::clone(&shared),
                    options: Arc::clone(&options),
                };
                (spec.octet, player.listen(listener))
            })
            .collect();
        Self {
            seed,
            ports,
            shared,
            listening,
        }
    }

    pub fn seed(&self) -> SocketAddrV4 {
        self.addr(self.seed)
    }

    pub fn addr(&self, octet: u8) -> SocketAddrV4 {
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.ports[&octet])
    }

    pub fn port(&self, octet: u8) -> u16 {
        self.ports[&octet]
    }

    pub fn ports(&self) -> Vec<(u8, u16)> {
        self.ports
            .iter()
            .map(|(octet, port)| (*octet, *port))
            .collect()
    }

    pub fn power_off(&mut self, octet: u8) {
        let Some(listening) = self.listening.remove(&octet) else {
            return;
        };
        self.stop([(octet, listening)]);
    }

    /// Takes every player down at once, as a power cut does.
    pub fn power_off_all(&mut self) {
        let listening = std::mem::take(&mut self.listening);
        self.stop(listening);
    }

    fn stop(&self, players: impl IntoIterator<Item = (u8, Listening)>) {
        let stopping: Vec<(u8, JoinHandle<()>)> = players
            .into_iter()
            .map(|(octet, Listening { stop, thread })| {
                log::info!("powering off the fake on port {}", self.ports[&octet]);
                drop(stop);
                (octet, thread)
            })
            .collect();
        for (octet, thread) in stopping {
            thread.join().unwrap();
            self.shared.off.write().unwrap().insert(octet);
        }
    }

    pub fn hang(&self, octet: u8) {
        self.shared.hung.lock().unwrap().insert(octet);
    }

    pub fn callbacks(&self) -> Vec<String> {
        self.shared
            .subscriptions
            .lock()
            .unwrap()
            .keys()
            .map(|(_, callback)| callback.clone())
            .collect()
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.shared.requests.lock().unwrap().clone()
    }

    pub fn soap(&self, action: &str) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|request| request.action.as_deref() == Some(action))
            .collect()
    }

    pub fn fresh_subscribes(&self) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|request| request.method == "SUBSCRIBE" && request.body.is_empty())
            .collect()
    }

    pub fn writes(&self) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|request| {
                request
                    .action
                    .as_deref()
                    .is_some_and(|action| !action.starts_with("Get"))
            })
            .collect()
    }

    pub fn active_subscriptions(&self) -> usize {
        self.shared.subscriptions.lock().unwrap().len()
    }

    pub fn sid(&self, octet: u8, callback_path: &str) -> Option<String> {
        self.shared
            .subscriptions
            .lock()
            .unwrap()
            .iter()
            .find(|((player, callback), _)| *player == octet && callback.ends_with(callback_path))
            .map(|(_, sid)| sid.clone())
    }
}

impl Drop for FakeHousehold {
    fn drop(&mut self) {
        self.power_off_all();
    }
}

/// Binds a port that no fake of this process has had: the system may hand out the port of a player
/// that is off again, and another test's fake would answer in its place.
fn bind_unused() -> TcpListener {
    static NEXT: AtomicU16 = AtomicU16::new(20_000);
    loop {
        let port = NEXT.fetch_add(1, Ordering::Relaxed);
        assert!(port < 30_000, "no port left for a fake player");
        if let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            return listener;
        }
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn rewrite(text: &str, ports: &BTreeMap<u8, u16>) -> String {
    let mut text = text.to_owned();
    for (octet, port) in ports {
        text = text.replace(
            &format!("192.0.2.{octet}:1400"),
            &format!("127.0.0.1:{port}"),
        );
    }
    assert!(
        !text.contains("192.168.") && !text.contains("192.0.2."),
        "a non-loopback player address survived the rewrite; refusing to serve it"
    );
    text
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn b_topology(ports: &BTreeMap<u8, u16>) -> String {
    let map = format!("{B_STUDIO_LOFT_ID}:LF,LF;{B_RIGHT_ID}:RF,RF");
    let member = |id: &str, octet: u8, invisible: &str| {
        format!(
            r#"<ZoneGroupMember UUID="{id}" Location="http://127.0.0.1:{}/xml/device_description.xml" ZoneName="Studio Loft" SoftwareVersion="90.0-00003" ChannelMapSet="{map}"{invisible}/>"#,
            ports[&octet]
        )
    };
    format!(
        r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="{B_STUDIO_LOFT_ID}" ID="{B_STUDIO_LOFT_ID}:1"><ZoneGroupMember UUID="{B_STUDIO_LOFT_ID}" Location="http://127.0.0.1:{}/xml/device_description.xml" ZoneName="Studio Loft" SoftwareVersion="90.0-00003" ChannelMapSet="{map}"/>{}</ZoneGroup></ZoneGroups><VanishedDevices></VanishedDevices></ZoneGroupState>"#,
        ports[&B_LEFT],
        member(B_RIGHT_ID, B_RIGHT, r#" Invisible="1""#),
    )
}

impl Fixtures {
    fn load(which: Which, specs: &[Spec], ports: &BTreeMap<u8, u16>, options: &Options) -> Self {
        let dir = fixture_dir();
        let all: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("reads.json")).unwrap())
                .unwrap();
        let mut reads: HashMap<u8, serde_json::Map<String, serde_json::Value>> = specs
            .iter()
            .map(|spec| (spec.octet, all[spec.reads].as_object().unwrap().clone()))
            .collect();
        let captured_ports: BTreeMap<u8, u16> = match which {
            Which::A => ports.clone(),
            Which::B => HOUSEHOLD_A
                .iter()
                .map(|spec| (spec.octet, ports[&B_LEFT]))
                .collect(),
        };
        let topology = match which {
            Which::A => {
                let raw = std::fs::read_to_string(dir.join("zgs_raw.xml")).unwrap();
                rewrite(raw.lines().next().unwrap(), ports)
            }
            Which::B => envelope(&format!(
                r#"<u:GetZoneGroupStateResponse xmlns:u="urn:schemas-upnp-org:service:ZoneGroupTopology:1"><ZoneGroupState>{}</ZoneGroupState></u:GetZoneGroupStateResponse>"#,
                escape(&b_topology(ports))
            )),
        };
        let descriptions = specs
            .iter()
            .map(|spec| {
                let path = dir.join(format!("device_description/dd_{}.xml", spec.like));
                let text = std::fs::read_to_string(path).unwrap();
                let text = match (which, spec.octet) {
                    (Which::A, _) => text,
                    (Which::B, octet) => {
                        let id = if octet == B_LEFT {
                            B_STUDIO_LOFT_ID
                        } else {
                            B_RIGHT_ID
                        };
                        text.replace(LIBRARY_CAPTURED_ID, id).replace(
                            "<modelNumber>S22</modelNumber>",
                            "<modelNumber>S38</modelNumber>",
                        )
                    }
                };
                (spec.octet, text)
            })
            .collect();
        let captured = captured_notifies(&dir, &captured_ports);
        let mut notifies: HashMap<(u8, String), String> = HashMap::new();
        for spec in specs {
            for ((octet, service), body) in &captured {
                if *octet == spec.like {
                    notifies.insert((spec.octet, service.clone()), body.clone());
                }
            }
        }
        if which == Which::B {
            let body = format!(
                r#"<e:propertyset xmlns:e="urn:schemas-upnp-org:event-1-0"><e:property><ZoneGroupState>{}</ZoneGroupState></e:property></e:propertyset>"#,
                escape(&b_topology(ports))
            );
            for spec in specs {
                notifies.insert((spec.octet, "ZoneGroupTopology".to_owned()), body.clone());
            }
        }
        if let (Which::A, Some(volume)) = (which, options.studio_loft_volume) {
            for entry in reads.get_mut(&STUDIO_LOFT).unwrap().values_mut() {
                if let Some(body) = entry[1].as_str() {
                    let body = body.replace(
                        "<CurrentVolume>32</CurrentVolume>",
                        &format!("<CurrentVolume>{volume}</CurrentVolume>"),
                    );
                    entry[1] = serde_json::Value::String(body);
                }
            }
            for ((octet, _), body) in &mut notifies {
                if *octet == STUDIO_LOFT {
                    *body = body.replace(
                        "channel=&quot;Master&quot; val=&quot;32&quot;",
                        &format!("channel=&quot;Master&quot; val=&quot;{volume}&quot;"),
                    );
                }
            }
        }
        Self {
            reads,
            topology,
            descriptions,
            notifies,
        }
    }
}

fn captured_notifies(dir: &Path, ports: &BTreeMap<u8, u16>) -> HashMap<(u8, String), String> {
    let mut notifies = HashMap::new();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("gena"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    for file in files {
        let raw = std::fs::read_to_string(&file).unwrap();
        let Some((head, body)) = raw.split_once("\n\n") else {
            continue;
        };
        let header = |name: &str| {
            head.lines()
                .find_map(|line| line.strip_prefix(name))
                .map(|value| value.trim().to_owned())
        };
        let (Some(from), Some(service), Some(seq)) = (
            header("# from 192.0.2."),
            header("X-SONOS-SERVICETYPE:"),
            header("SEQ:"),
        ) else {
            continue;
        };
        let Some(octet) = from
            .split(' ')
            .next()
            .and_then(|octet| octet.parse::<u8>().ok())
        else {
            continue;
        };
        if seq == "0" {
            notifies
                .entry((octet, service))
                .or_insert_with(|| rewrite(body, ports));
        }
    }
    notifies
}

#[derive(Clone)]
struct Player {
    octet: u8,
    fixtures: Arc<Fixtures>,
    shared: Arc<Shared>,
    options: Arc<Options>,
}

impl Player {
    fn listen(self, listener: TcpListener) -> Listening {
        let (stop, stopped) = oneshot::channel();
        let thread = thread::spawn(move || {
            let runtime = runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let app = Router::new().fallback(move |method, uri, headers, body| {
                let player = self.clone();
                async move { player.handle(method, uri, headers, body).await }
            });
            runtime.block_on(async {
                listener.set_nonblocking(true).unwrap();
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                tokio::select! {
                    served = axum::serve(listener, app) => served.unwrap(),
                    _ = stopped => {}
                }
            });
        });
        Listening { stop, thread }
    }

    async fn handle(&self, method: Method, uri: Uri, headers: HeaderMap, body: String) -> Response {
        let header = |name| headers.get(name).and_then(|value| value.to_str().ok());
        let action = header("SOAPACTION")
            .and_then(|value| value.trim_matches('"').split_once('#'))
            .map(|(urn, action)| (service_of(urn).to_owned(), action.to_owned()));
        let recorded = Recorded {
            player: self.octet,
            method: method.to_string(),
            path: uri.path().to_owned(),
            action: action.as_ref().map(|(_, action)| action.clone()),
            body: match (method.as_str(), header("SID")) {
                ("SUBSCRIBE", Some(sid)) => format!("SID: {sid}"),
                _ => body,
            },
        };
        self.shared.requests.lock().unwrap().push(recorded.clone());
        let hung = self.shared.hung.lock().unwrap().contains(&self.octet);
        if hung {
            return std::future::pending().await;
        }
        match (method.as_str(), action) {
            ("POST", Some((service, action))) => self.soap(&service, &action, &recorded).await,
            ("GET", None) if uri.path() == "/xml/device_description.xml" => self.describe().await,
            ("SUBSCRIBE", None) => {
                let answer = self.subscribe(uri.path(), header("SID"), header("CALLBACK"));
                sleep(self.options.slow_subscribe).await;
                answer
            }
            ("UNSUBSCRIBE", None) => self.unsubscribe(header("SID").unwrap_or_default()),
            _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
        }
    }

    async fn describe(&self) -> Response {
        let slow = &self.options.slow_describe;
        if let Some((_, delay)) = slow.iter().find(|(octet, _)| *octet == self.octet) {
            sleep(*delay).await;
        }
        let chunks: Vec<Result<Vec<u8>, Infallible>> = self.fixtures.descriptions[&self.octet]
            .as_bytes()
            .chunks(1000)
            .map(|chunk| Ok(chunk.to_vec()))
            .collect();
        ([XML], Body::from_stream(stream::iter(chunks))).into_response()
    }

    async fn soap(&self, service: &str, action: &str, request: &Recorded) -> Response {
        if let Some((_, delay)) = self.options.slow.iter().find(|(name, _)| *name == action) {
            sleep(*delay).await;
        }
        if let Some((_, code)) = self.options.faults.iter().find(|(name, _)| *name == action) {
            return xml(StatusCode::INTERNAL_SERVER_ERROR, fault(*code));
        }
        if action == "GetZoneGroupState" {
            let answer = self
                .shared
                .topologies
                .lock()
                .unwrap()
                .get(&self.octet)
                .unwrap_or(&self.fixtures.topology)
                .clone();
            return xml(StatusCode::OK, answer);
        }
        if !action.starts_with("Get") {
            sleep(self.options.write_latency).await;
            let urn = format!("urn:schemas-upnp-org:service:{service}:1");
            let out = match action {
                "SetRelativeVolume" | "SetRelativeGroupVolume" => "<NewVolume>40</NewVolume>",
                _ => "",
            };
            return xml(
                StatusCode::OK,
                envelope(&format!(
                    r#"<u:{action}Response xmlns:u="{urn}">{out}</u:{action}Response>"#
                )),
            );
        }
        let argument = request.arg("Channel").or_else(|| request.arg("EQType"));
        let reads = &self.fixtures.reads[&self.octet];
        let captured = argument
            .and_then(|argument| reads.get(&format!("{service}.{action}({argument})")))
            .or_else(|| reads.get(&format!("{service}.{action}")))
            .and_then(|entry| Some((entry[0].as_u64()?, entry[1].as_str()?.to_owned())));
        match captured {
            Some((200, body)) => xml(StatusCode::OK, body),
            Some((_, body)) => xml(StatusCode::INTERNAL_SERVER_ERROR, body),
            None => xml(StatusCode::INTERNAL_SERVER_ERROR, fault(401)),
        }
    }

    fn subscribe(&self, path: &str, sid: Option<&str>, callback: Option<&str>) -> Response {
        let mut subscriptions = self.shared.subscriptions.lock().unwrap();
        if let Some(sid) = sid {
            return if subscriptions.values().any(|live| live == sid) {
                subscribed(sid)
            } else {
                StatusCode::PRECONDITION_FAILED.into_response()
            };
        }
        if let Some(status) = self.options.subscribe_status {
            return status.into_response();
        }
        let Some(callback) = callback.map(|value| value.trim_matches(['<', '>']).to_owned()) else {
            return StatusCode::PRECONDITION_FAILED.into_response();
        };
        let sid = format!(
            "uuid:FAKE_{}_sub{:010}",
            self.octet,
            NEXT_SID.fetch_add(1, Ordering::Relaxed)
        );
        subscriptions.insert((self.octet, callback.clone()), sid.clone());
        drop(subscriptions);
        let answer = subscribed(&sid);
        let event = (self.octet, service_of_event_path(path).to_owned());
        let body = self.fixtures.notifies.get(&event).cloned();
        if let Some(body) = body.filter(|_| self.options.notify) {
            let (octet, shared) = (self.octet, Arc::clone(&self.shared));
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(10));
                let off = shared.off.read().unwrap();
                if !off.contains(&octet) {
                    notify(&callback, &sid, &body);
                }
                drop(off);
            });
        }
        answer
    }

    fn unsubscribe(&self, sid: &str) -> Response {
        let mut subscriptions = self.shared.subscriptions.lock().unwrap();
        let before = subscriptions.len();
        subscriptions.retain(|(player, _), live| !(*player == self.octet && live == sid));
        if subscriptions.len() < before {
            StatusCode::OK.into_response()
        } else {
            StatusCode::PRECONDITION_FAILED.into_response()
        }
    }
}

const XML: (&str, &str) = ("Content-Type", "text/xml; charset=\"utf-8\"");

fn xml(status: StatusCode, body: String) -> Response {
    (status, [XML], body).into_response()
}

fn subscribed(sid: &str) -> Response {
    [("SID", sid), ("TIMEOUT", "Second-1800")].into_response()
}

fn service_of(urn: &str) -> &str {
    urn.rsplit(':').nth(1).unwrap_or_default()
}

fn envelope(inner: &str) -> String {
    format!(
        r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body>{inner}</s:Body></s:Envelope>"#
    )
}

fn fault(code: u16) -> String {
    envelope(&format!(
        r#"<s:Fault><faultcode>s:Client</faultcode><faultstring>UPnPError</faultstring><detail><UPnPError xmlns="urn:schemas-upnp-org:control-1-0"><errorCode>{code}</errorCode></UPnPError></detail></s:Fault>"#
    ))
}

fn service_of_event_path(path: &str) -> &str {
    path.trim_end_matches("/Event")
        .rsplit('/')
        .next()
        .unwrap_or_default()
}

pub fn notify(callback: &str, sid: &str, body: &str) {
    let request = ureq::http::Request::builder()
        .method("NOTIFY")
        .uri(callback)
        .header("Content-Type", "text/xml")
        .header("NT", "upnp:event")
        .header("NTS", "upnp:propchange")
        .header("SID", sid)
        .header("SEQ", "0")
        .body(body)
        .unwrap();
    let agent = ureq::Agent::config_builder()
        .allow_non_standard_methods(true)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(1)))
        .build()
        .new_agent();
    if let Err(err) = agent.run(request) {
        log::info!("no NOTIFY to {callback}: {err}");
    }
}
