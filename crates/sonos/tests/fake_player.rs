//! Fake Sonos players on 127.0.0.1 that speak a synthetic household.
//!
//! Household A uses sanitized fixtures: one listener per player (seven), each answering SOAP reads from
//! `fixtures/reads.json`, `GetZoneGroupState` from `fixtures/zgs_raw.xml` and device descriptions
//! (chunked, as 90.x firmware sends them) from `fixtures/device_description/`, with every
//! `192.0.2.N:1400` rewritten to the fake player's own port. Household B has
//! one room, a stereo pair of One SL (S38), made from the Library's captures under new ids. Writes
//! answer 200 (or an injected fault) and change nothing. SUBSCRIBE answers with a SID and then
//! POSTs the captured initial NOTIFY to the callback, 10 ms later; a SUBSCRIBE with the same
//! callback replaces the earlier SID, as on a real player. Every request is recorded. A player can
//! be powered off (its port then refuses connections, and a NOTIFY still due is never sent) or
//! hung (it takes requests and never answers).
//!
//! **Safety**: the rewritten bodies are checked to hold no LAN address, so a household started
//! against these fakes can never learn, and so never write to, a real speaker.

#![allow(dead_code, reason = "each test uses a different part of the fake")]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// A fake player: its octet (the last of its captured address), its label in `reads.json`, and
/// the captured player whose description and NOTIFYs it serves.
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

/// Household B's stereo pair on a second test network.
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
/// The Gallery's players: its visible Five, the hidden right Five, the Sub.
pub const GALLERY_PLAYERS: [u8; 3] = [GALLERY, 16, 14];
pub const B_LEFT: u8 = 21;
pub const B_RIGHT: u8 = 22;
/// Household B's one room, `Studio Loft`, led by its left One SL.
pub const B_STUDIO_LOFT_ID: &str = "RINCON_02AABBCC411601400";
const B_RIGHT_ID: &str = "RINCON_02AABBCC411701400";
/// The next SID, unique across every fake of the run: a household started again on the same
/// ports must not hand out a SID the household under test still holds from the last one.
static NEXT_SID: AtomicU32 = AtomicU32::new(0);
/// The captured Library's id, which household B's players replace with their own.
const LIBRARY_CAPTURED_ID: &str = "RINCON_02AABBCC211301400";

/// Which household the fakes are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    /// The captured one: Gallery, Library, Studio Loft.
    #[default]
    A,
    /// One room, a stereo pair of One SL.
    B,
}

/// How the fake household behaves.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub household: Which,
    /// POST the captured initial NOTIFY after each SUBSCRIBE. Off: a firewall that holds them.
    pub notify: bool,
    /// Answer these actions with a UPnP fault of this code.
    pub faults: Vec<(&'static str, u16)>,
    /// Delay every write's answer by this much, like a real player's round trip.
    pub write_latency: Duration,
    /// Delay the answers to these reads by this much, like a player having a slow moment.
    pub slow: Vec<(&'static str, Duration)>,
    /// Delay these players' device descriptions by this much; the Playbar here takes 400 ms.
    pub slow_describe: Vec<(u8, Duration)>,
    /// Answer every fresh SUBSCRIBE (one without a SID) with this status line instead of 200.
    pub subscribe_status: Option<&'static str>,
    /// Bind these players on these ports instead of free ones, to put a player where another
    /// was.
    pub ports: Vec<(u8, u16)>,
    /// Serve this Master volume for household A's Studio Loft instead of the fixture value of 32.
    pub studio_loft_volume: Option<u8>,
}

/// One request a fake player received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub player: u8,
    pub method: String,
    pub path: String,
    /// `GetVolume`, for SOAP requests.
    pub action: Option<String>,
    pub body: String,
}

impl Recorded {
    /// The text of `<name>` in the request body.
    pub fn arg(&self, name: &str) -> Option<&str> {
        let open = format!("<{name}>");
        let start = self.body.find(&open)? + open.len();
        let end = self.body[start..].find(&format!("</{name}>"))? + start;
        Some(&self.body[start..end])
    }
}

#[derive(Debug, Default)]
struct Shared {
    requests: Mutex<Vec<Recorded>>,
    /// Live subscriptions: (player, callback) → SID.
    subscriptions: Mutex<BTreeMap<(u8, String), String>>,
    /// Players that record requests and never answer them.
    hung: Mutex<BTreeSet<u8>>,
    /// Players powered off. A NOTIFY is sent under the read guard once its player is seen on, so
    /// powering one off, which takes the write guard, waits for the NOTIFYs it is sending, and no
    /// NOTIFY leaves it afterwards.
    off: RwLock<BTreeSet<u8>>,
}

#[derive(Debug)]
struct Fixtures {
    reads: HashMap<u8, serde_json::Map<String, serde_json::Value>>,
    topology: String,
    descriptions: HashMap<u8, String>,
    /// (player, service type) → initial NOTIFY body.
    notifies: HashMap<(u8, String), String>,
}

/// One fake player's listener.
#[derive(Debug)]
struct Listening {
    stop: Arc<AtomicBool>,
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
                    .map_or(0, |(_, port)| *port);
                (
                    *spec,
                    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap(),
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
                let stop = Arc::new(AtomicBool::new(false));
                let (fixtures, shared, stopping, options) = (
                    Arc::clone(&fixtures),
                    Arc::clone(&shared),
                    Arc::clone(&stop),
                    Arc::clone(&options),
                );
                let thread = thread::spawn(move || {
                    serve(
                        spec.octet, &listener, &fixtures, &shared, &stopping, &options,
                    );
                });
                (spec.octet, Listening { stop, thread })
            })
            .collect();
        Self {
            seed,
            ports,
            shared,
            listening,
        }
    }

    /// The address to seed the household with (A's Library, B's left One SL).
    pub fn seed(&self) -> SocketAddrV4 {
        self.addr(self.seed)
    }

    pub fn addr(&self, octet: u8) -> SocketAddrV4 {
        SocketAddrV4::new(Ipv4Addr::LOCALHOST, self.ports[&octet])
    }

    pub fn port(&self, octet: u8) -> u16 {
        self.ports[&octet]
    }

    /// Every player's port, by octet.
    pub fn ports(&self) -> Vec<(u8, u16)> {
        self.ports
            .iter()
            .map(|(octet, port)| (*octet, *port))
            .collect()
    }

    /// Unplug one player: its port refuses connections from now on, and it sends no NOTIFY.
    pub fn power_off(&mut self, octet: u8) {
        let Some(listening) = self.listening.remove(&octet) else {
            return;
        };
        stop(&listening, self.ports[&octet]);
        self.shared.off.write().unwrap().insert(octet);
    }

    /// Unplug every player, freeing their ports for another household.
    pub fn power_off_all(&mut self) {
        let listening = std::mem::take(&mut self.listening);
        for (octet, listening) in &listening {
            stop(listening, self.ports[octet]);
        }
        self.shared.off.write().unwrap().extend(listening.keys());
    }

    /// Hang one player: it still takes connections and records requests, and answers none, like
    /// a player wedged mid-update. The household's requests to it time out.
    pub fn hang(&self, octet: u8) {
        self.shared.hung.lock().unwrap().insert(octet);
    }

    /// The callback URL of every live subscription.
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

    /// Every SOAP request for `action`, in arrival order.
    pub fn soap(&self, action: &str) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|request| request.action.as_deref() == Some(action))
            .collect()
    }

    /// Every SUBSCRIBE without a SID (a fresh one, not a renewal), in arrival order.
    pub fn fresh_subscribes(&self) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|request| request.method == "SUBSCRIBE" && request.body.is_empty())
            .collect()
    }

    /// Every SOAP action that is not a read.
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

    /// The SID `octet` holds for `callback_path` (`/<uuid>/<service>`), if any.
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

/// Stop one listener and wait until its port is closed.
fn stop(listening: &Listening, port: u16) {
    log::info!("powering off the fake on port {port}");
    listening.stop.store(true, Ordering::Release);
    let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, port));
    while !listening.thread.is_finished() {
        thread::sleep(Duration::from_millis(1));
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Point every captured player address at its fake, and prove nothing else is left.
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

/// XML-escape `text` for a SOAP argument or an event property.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Household B's `ZoneGroupState`: one room, a stereo pair of One SL on 90.0 firmware.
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
        // B's captured bodies come from A's players; every A address in them goes to B's left.
        let captured_ports: BTreeMap<u8, u16> = match which {
            Which::A => ports.clone(),
            Which::B => HOUSEHOLD_A
                .iter()
                .map(|spec| (spec.octet, ports[&B_LEFT]))
                .collect(),
        };
        let topology = match which {
            // The capture ends with curl's `[HTTP 200 …]` line.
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

/// The first `SEQ: 0` NOTIFY each captured player sent per service, rewritten to `ports`.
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

fn serve(
    octet: u8,
    listener: &TcpListener,
    fixtures: &Arc<Fixtures>,
    shared: &Arc<Shared>,
    stop: &AtomicBool,
    options: &Arc<Options>,
) {
    for stream in listener.incoming() {
        if stop.load(Ordering::Acquire) {
            return;
        }
        let Ok(stream) = stream else { continue };
        let (fixtures, shared, options) = (
            Arc::clone(fixtures),
            Arc::clone(shared),
            Arc::clone(options),
        );
        thread::spawn(move || handle(octet, stream, &fixtures, &shared, &options));
    }
}

struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut raw = Vec::new();
    let mut buf = [0_u8; 8192];
    loop {
        let read = stream.read(&mut buf).ok()?;
        if read == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..read]);
        let text = String::from_utf8_lossy(&raw);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = head
            .lines()
            .find_map(|line| {
                line.split_once(':')
                    .filter(|(key, _)| key.trim().eq_ignore_ascii_case("content-length"))
            })
            .and_then(|(_, value)| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        if body.len() >= length {
            break;
        }
    }
    let text = String::from_utf8(raw).ok()?;
    let (head, body) = text.split_once("\r\n\r\n")?;
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next()?.split(' ');
    let (method, path) = (
        request_line.next()?.to_owned(),
        request_line.next()?.to_owned(),
    );
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_owned(), value.trim().to_owned()))
        .collect();
    Some(Request {
        method,
        path,
        headers,
        body: body.to_owned(),
    })
}

fn respond(stream: &mut TcpStream, status: &str, headers: &[(&str, &str)], body: &str) {
    let extra: String = headers
        .iter()
        .map(|(name, value)| [*name, ": ", value, "\r\n"].concat())
        .collect();
    let response = format!(
        "HTTP/1.1 {status}\r\nCONTENT-LENGTH: {}\r\nConnection: close\r\n{extra}\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
}

/// Answer the way 90.x firmware sends its device description: chunked, no length.
fn respond_chunked(stream: &mut TcpStream, body: &str) {
    let mut response = b"HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n".to_vec();
    for chunk in body.as_bytes().chunks(1000) {
        response.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        response.extend_from_slice(chunk);
        response.extend_from_slice(b"\r\n");
    }
    response.extend_from_slice(b"0\r\n\r\n");
    let _ = stream.write_all(&response);
}

fn handle(
    octet: u8,
    mut stream: TcpStream,
    fixtures: &Fixtures,
    shared: &Arc<Shared>,
    options: &Options,
) {
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let action = request
        .header("SOAPACTION")
        .and_then(|value| value.trim_matches('"').split_once('#'))
        .map(|(urn, action)| (service_of(urn).to_owned(), action.to_owned()));
    let body = match (request.method.as_str(), request.header("SID")) {
        // A renewal is told from a fresh SUBSCRIBE by its SID; record that in the body slot.
        ("SUBSCRIBE", Some(sid)) => format!("SID: {sid}"),
        _ => request.body.clone(),
    };
    shared.requests.lock().unwrap().push(Recorded {
        player: octet,
        method: request.method.clone(),
        path: request.path.clone(),
        action: action.as_ref().map(|(_, action)| action.clone()),
        body,
    });
    if shared.hung.lock().unwrap().contains(&octet) {
        return hold(&mut stream);
    }
    match (request.method.as_str(), action) {
        ("POST", Some((service, action))) => soap(
            octet,
            &mut stream,
            &service,
            &action,
            &request,
            fixtures,
            options,
        ),
        ("GET", None) if request.path == "/xml/device_description.xml" => {
            if let Some((_, delay)) = options.slow_describe.iter().find(|(o, _)| *o == octet) {
                thread::sleep(*delay);
            }
            respond_chunked(&mut stream, &fixtures.descriptions[&octet]);
        }
        ("SUBSCRIBE", None) => subscribe(octet, &mut stream, &request, fixtures, shared, options),
        ("UNSUBSCRIBE", None) => {
            let sid = request.header("SID").unwrap_or_default().to_owned();
            let mut subscriptions = shared.subscriptions.lock().unwrap();
            let before = subscriptions.len();
            subscriptions.retain(|(player, _), live| !(*player == octet && *live == sid));
            let status = if subscriptions.len() < before {
                "200 OK"
            } else {
                "412 Precondition Failed"
            };
            drop(subscriptions);
            respond(&mut stream, status, &[], "");
        }
        _ => respond(&mut stream, "405 Method Not Allowed", &[], ""),
    }
}

/// Keep a connection open without answering until the client gives up and closes it.
fn hold(stream: &mut TcpStream) {
    const AT_MOST: Duration = Duration::from_secs(10);
    let _ = stream.set_read_timeout(Some(AT_MOST));
    let _ = stream.read(&mut [0_u8; 1]);
}

/// `urn:schemas-upnp-org:service:RenderingControl:1` → `RenderingControl`.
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

fn soap(
    octet: u8,
    stream: &mut TcpStream,
    service: &str,
    action: &str,
    request: &Request,
    fixtures: &Fixtures,
    options: &Options,
) {
    let xml = [("CONTENT-TYPE", "text/xml; charset=\"utf-8\"")];
    if let Some((_, delay)) = options.slow.iter().find(|(name, _)| *name == action) {
        thread::sleep(*delay);
    }
    if let Some((_, code)) = options.faults.iter().find(|(name, _)| *name == action) {
        return respond(stream, "500 Internal Server Error", &xml, &fault(*code));
    }
    if action == "GetZoneGroupState" {
        return respond(stream, "200 OK", &xml, &fixtures.topology);
    }
    if !action.starts_with("Get") {
        thread::sleep(options.write_latency);
        let urn = format!("urn:schemas-upnp-org:service:{service}:1");
        let out = match action {
            "SetRelativeVolume" | "SetRelativeGroupVolume" => "<NewVolume>40</NewVolume>",
            _ => "",
        };
        return respond(
            stream,
            "200 OK",
            &xml,
            &envelope(&format!(
                r#"<u:{action}Response xmlns:u="{urn}">{out}</u:{action}Response>"#
            )),
        );
    }
    let recorded = Recorded {
        player: octet,
        method: String::new(),
        path: String::new(),
        action: None,
        body: request.body.clone(),
    };
    let argument = recorded.arg("Channel").or_else(|| recorded.arg("EQType"));
    let reads = &fixtures.reads[&octet];
    let with_argument = argument.map(|argument| format!("{service}.{action}({argument})"));
    let captured = with_argument
        .and_then(|key| reads.get(&key))
        .or_else(|| reads.get(&format!("{service}.{action}")))
        .and_then(|entry| Some((entry[0].as_u64()?, entry[1].as_str()?.to_owned())));
    match captured {
        Some((200, body)) => respond(stream, "200 OK", &xml, &body),
        Some((_, body)) => respond(stream, "500 Internal Server Error", &xml, &body),
        None => respond(stream, "500 Internal Server Error", &xml, &fault(401)),
    }
}

fn subscribe(
    octet: u8,
    stream: &mut TcpStream,
    request: &Request,
    fixtures: &Fixtures,
    shared: &Arc<Shared>,
    options: &Options,
) {
    if let Some(sid) = request.header("SID") {
        let live = shared
            .subscriptions
            .lock()
            .unwrap()
            .values()
            .any(|live| live == sid);
        let status = if live {
            "200 OK"
        } else {
            "412 Precondition Failed"
        };
        return respond(
            stream,
            status,
            &[("SID", sid), ("TIMEOUT", "Second-1800")],
            "",
        );
    }
    if let Some(status) = options.subscribe_status {
        return respond(stream, status, &[], "");
    }
    let Some(callback) = request
        .header("CALLBACK")
        .map(|value| value.trim_matches(['<', '>']).to_owned())
    else {
        return respond(stream, "412 Precondition Failed", &[], "");
    };
    let sid = format!(
        "uuid:FAKE_{octet}_sub{:010}",
        NEXT_SID.fetch_add(1, Ordering::Relaxed)
    );
    shared
        .subscriptions
        .lock()
        .unwrap()
        .insert((octet, callback.clone()), sid.clone());
    respond(
        stream,
        "200 OK",
        &[("SID", &sid), ("TIMEOUT", "Second-1800")],
        "",
    );
    if !options.notify {
        return;
    }
    let service = service_of_event_path(&request.path);
    let Some(body) = fixtures.notifies.get(&(octet, service.to_owned())).cloned() else {
        return;
    };
    let shared = Arc::clone(shared);
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(10));
        let off = shared.off.read().unwrap();
        if !off.contains(&octet) {
            notify(&callback, &sid, &body);
        }
        drop(off);
    });
}

/// `/MediaRenderer/RenderingControl/Event` → `RenderingControl`.
fn service_of_event_path(path: &str) -> &str {
    path.trim_end_matches("/Event")
        .rsplit('/')
        .next()
        .unwrap_or_default()
}

/// POST one NOTIFY to `callback`, as a player does.
pub fn notify(callback: &str, sid: &str, body: &str) {
    let Some(rest) = callback.strip_prefix("http://") else {
        return;
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return;
    };
    let Ok(addr) = authority.parse::<SocketAddr>() else {
        return;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(1)) else {
        return;
    };
    let message = format!(
        "NOTIFY /{path} HTTP/1.1\r\nHOST: {authority}\r\nCONTENT-TYPE: text/xml\r\nCONTENT-LENGTH: {}\r\nNT: upnp:event\r\nNTS: upnp:propchange\r\nSID: {sid}\r\nSEQ: 0\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(message.as_bytes());
    // Powering the player off waits for this send; a listener left behind by a dropped household
    // takes the connection and may never answer it.
    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    let mut reply = Vec::new();
    let _ = stream.read_to_end(&mut reply);
}
