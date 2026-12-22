//! Throwaway probe: mDNS discovery, SOAP reads, GENA and XML decoding against a live Sonos household.
//!
//! Read-only by construction: `soap()` refuses any action that is not `Get*`.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const SONOS_UPNP_PORT: u16 = 1400;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1500);
const IO_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug)]
enum Service {
    RenderingControl,
    GroupRenderingControl,
    AvTransport,
    ZoneGroupTopology,
}

impl Service {
    const fn control_path(self) -> &'static str {
        match self {
            Self::RenderingControl => "/MediaRenderer/RenderingControl/Control",
            Self::GroupRenderingControl => "/MediaRenderer/GroupRenderingControl/Control",
            Self::AvTransport => "/MediaRenderer/AVTransport/Control",
            Self::ZoneGroupTopology => "/ZoneGroupTopology/Control",
        }
    }

    const fn event_path(self) -> &'static str {
        match self {
            Self::RenderingControl => "/MediaRenderer/RenderingControl/Event",
            Self::GroupRenderingControl => "/MediaRenderer/GroupRenderingControl/Event",
            Self::AvTransport => "/MediaRenderer/AVTransport/Event",
            Self::ZoneGroupTopology => "/ZoneGroupTopology/Event",
        }
    }

    const fn urn(self) -> &'static str {
        match self {
            Self::RenderingControl => "urn:schemas-upnp-org:service:RenderingControl:1",
            Self::GroupRenderingControl => "urn:schemas-upnp-org:service:GroupRenderingControl:1",
            Self::AvTransport => "urn:schemas-upnp-org:service:AVTransport:1",
            Self::ZoneGroupTopology => "urn:schemas-upnp-org:service:ZoneGroupTopology:1",
        }
    }
}

#[derive(Debug)]
enum ProbeError {
    Io(std::io::Error),
    Http(String),
    UpnpFault { http: u16, code: Option<u16> },
    Xml(roxmltree::Error),
    Shape(&'static str),
    Mdns(mdns_sd::Error),
}

impl From<std::io::Error> for ProbeError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<roxmltree::Error> for ProbeError {
    fn from(e: roxmltree::Error) -> Self {
        Self::Xml(e)
    }
}
impl From<mdns_sd::Error> for ProbeError {
    fn from(e: mdns_sd::Error) -> Self {
        Self::Mdns(e)
    }
}

type Result<T> = std::result::Result<T, ProbeError>;

struct HttpResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl HttpResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Send one HTTP/1.1 request and read until the player closes the socket (it always sends `Connection: close`).
fn http_request(ip: Ipv4Addr, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Result<HttpResponse> {
    let addr = SocketAddr::new(IpAddr::V4(ip), SONOS_UPNP_PORT);
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    stream.set_nodelay(true)?;

    let mut req = format!("{method} {path} HTTP/1.1\r\nHOST: {ip}:{SONOS_UPNP_PORT}\r\nCONTENT-LENGTH: {}\r\n", body.len());
    for (k, v) in headers {
        req.push_str(k);
        req.push_str(": ");
        req.push_str(v);
        req.push_str("\r\n");
    }
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes())?;

    let mut raw = Vec::with_capacity(4096);
    stream.read_to_end(&mut raw)?;
    parse_http_response(&raw)
}

fn parse_http_response(raw: &[u8]) -> Result<HttpResponse> {
    let text = std::str::from_utf8(raw).map_err(|_| ProbeError::Http("non-UTF-8 response".into()))?;
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return Err(ProbeError::Http("no header terminator".into()));
    };
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let status = status_line
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| ProbeError::Http(format!("bad status line {status_line:?}")))?;
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect();
    Ok(HttpResponse { status, headers, body: body.to_owned() })
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Call a read-only SOAP action and return the response arguments by name.
fn soap(ip: Ipv4Addr, service: Service, action: &str, args: &[(&str, &str)]) -> Result<BTreeMap<String, String>> {
    assert!(action.starts_with("Get"), "the probe only issues Get* actions, got {action}");
    let urn = service.urn();
    let args_xml: String = args.iter().map(|(k, v)| format!("<{k}>{}</{k}>", xml_escape(v))).collect();
    let envelope = format!(
        r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" s:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:{action} xmlns:u="{urn}">{args_xml}</u:{action}></s:Body></s:Envelope>"#
    );
    let soap_action = format!("\"{urn}#{action}\"");
    let resp = http_request(
        ip,
        "POST",
        service.control_path(),
        &[("CONTENT-TYPE", "text/xml; charset=\"utf-8\""), ("SOAPACTION", &soap_action)],
        &envelope,
    )?;
    let doc = roxmltree::Document::parse(&resp.body)?;
    if resp.status != 200 {
        let code = doc
            .descendants()
            .find(|n| n.has_tag_name("errorCode"))
            .and_then(|n| n.text())
            .and_then(|t| t.parse().ok());
        return Err(ProbeError::UpnpFault { http: resp.status, code });
    }
    let response_name = format!("{action}Response");
    let response = doc
        .descendants()
        .find(|n| n.tag_name().name() == response_name)
        .ok_or(ProbeError::Shape("missing <ActionResponse>"))?;
    Ok(response
        .children()
        .filter(roxmltree::Node::is_element)
        .map(|n| (n.tag_name().name().to_owned(), n.text().unwrap_or_default().to_owned()))
        .collect())
}

#[derive(Debug)]
struct DiscoveredPlayer {
    uuid: String,
    room: String,
    ip: Ipv4Addr,
    since_start: Duration,
}

/// Browse `_sonos._tcp` for `window` and return every resolved player, keyed by UUID.
fn discover(window: Duration) -> Result<BTreeMap<String, DiscoveredPlayer>> {
    let started = Instant::now();
    let daemon = mdns_sd::ServiceDaemon::new()?;
    let events = daemon.browse("_sonos._tcp.local.")?;
    let mut players = BTreeMap::new();
    while let Some(left) = (started + window).checked_duration_since(Instant::now()) {
        let Ok(event) = events.recv_timeout(left) else { break };
        let mdns_sd::ServiceEvent::ServiceResolved(svc) = event else { continue };
        let Some(player) = player_from_service(&svc, started.elapsed()) else { continue };
        players.entry(player.uuid.clone()).or_insert(player);
    }
    let _ = daemon.shutdown();
    Ok(players)
}

fn player_from_service(svc: &mdns_sd::ResolvedService, since_start: Duration) -> Option<DiscoveredPlayer> {
    let uuid = svc.get_property_val_str("uuid")?.to_owned();
    // TXT `location` is the UPnP device description on :1400; the SRV port is the 1443 TLS API.
    let location = svc.get_property_val_str("location")?;
    let host = location.strip_prefix("http://")?.split(':').next()?;
    let ip: Ipv4Addr = host.parse().ok()?;
    let instance = svc.get_fullname().split("._sonos").next().unwrap_or_default();
    let room = instance.split_once('@').map_or(instance, |(_, r)| r).to_owned();
    Some(DiscoveredPlayer { uuid, room, ip, since_start })
}

#[derive(Debug)]
struct TopologyMember {
    uuid: String,
    ip: Ipv4Addr,
    zone_name: String,
    invisible: bool,
    satellite: bool,
    software: String,
    channel_map: Option<String>,
    ht_sat_chan_map: Option<String>,
}

#[derive(Debug)]
struct TopologyGroup {
    id: String,
    coordinator: String,
    members: Vec<TopologyMember>,
}

fn parse_zone_group_state(xml: &str) -> Result<Vec<TopologyGroup>> {
    let doc = roxmltree::Document::parse(xml)?;
    let groups = doc
        .descendants()
        .filter(|n| n.has_tag_name("ZoneGroup"))
        .map(|g| TopologyGroup {
            id: g.attribute("ID").unwrap_or_default().to_owned(),
            coordinator: g.attribute("Coordinator").unwrap_or_default().to_owned(),
            members: g
                .descendants()
                .filter(|m| m.has_tag_name("ZoneGroupMember") || m.has_tag_name("Satellite"))
                .filter_map(|m| topology_member(m))
                .collect(),
        })
        .collect();
    Ok(groups)
}

fn topology_member(node: roxmltree::Node<'_, '_>) -> Option<TopologyMember> {
    let location = node.attribute("Location")?;
    let host = location.strip_prefix("http://")?.split(':').next()?;
    Some(TopologyMember {
        uuid: node.attribute("UUID")?.to_owned(),
        ip: host.parse().ok()?,
        zone_name: node.attribute("ZoneName").unwrap_or_default().to_owned(),
        invisible: node.attribute("Invisible") == Some("1"),
        satellite: node.has_tag_name("Satellite"),
        software: node.attribute("SoftwareVersion").unwrap_or_default().to_owned(),
        channel_map: node.attribute("ChannelMapSet").map(str::to_owned),
        ht_sat_chan_map: node.attribute("HTSatChanMapSet").map(str::to_owned),
    })
}

/// Channel this player plays inside its bond, from whichever map names it (`LF,LF`, `RF,RF`, `LR`, `RR`, `SW`).
fn channel_of(m: &TopologyMember) -> Option<&str> {
    [m.channel_map.as_deref(), m.ht_sat_chan_map.as_deref()]
        .into_iter()
        .flatten()
        .flat_map(|map| map.split(';'))
        .find_map(|entry| entry.strip_prefix(m.uuid.as_str())?.strip_prefix(':'))
}

fn has_sub(m: &TopologyMember) -> bool {
    [m.channel_map.as_deref(), m.ht_sat_chan_map.as_deref()]
        .into_iter()
        .flatten()
        .any(|map| map.contains(":SW"))
}

/// Decode a GENA `LastChange` property: `<Event><InstanceID val="0"><Volume channel="Master" val="40"/>...`.
fn parse_last_change(propertyset: &str) -> Result<Vec<(String, Option<String>, String)>> {
    let outer = roxmltree::Document::parse(propertyset)?;
    let last_change = outer
        .descendants()
        .find(|n| n.has_tag_name("LastChange"))
        .and_then(|n| n.text())
        .ok_or(ProbeError::Shape("no <LastChange>"))?;
    let inner = roxmltree::Document::parse(last_change)?;
    let instance = inner
        .descendants()
        .find(|n| n.has_tag_name("InstanceID"))
        .ok_or(ProbeError::Shape("no <InstanceID>"))?;
    Ok(instance
        .children()
        .filter(roxmltree::Node::is_element)
        .map(|n| {
            (
                n.tag_name().name().to_owned(),
                n.attribute("channel").map(str::to_owned),
                n.attribute("val").unwrap_or_default().to_owned(),
            )
        })
        .collect())
}

#[derive(Debug, Default)]
struct Didl {
    title: Option<String>,
    creator: Option<String>,
    album: Option<String>,
    class: Option<String>,
    stream_content: Option<String>,
}

fn parse_didl(xml: &str) -> Result<Didl> {
    let doc = roxmltree::Document::parse(xml)?;
    let text_of = |local: &str| {
        doc.descendants()
            .find(|n| n.tag_name().name() == local)
            .and_then(|n| n.text())
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    Ok(Didl {
        title: text_of("title"),
        creator: text_of("creator"),
        album: text_of("album"),
        class: text_of("class"),
        stream_content: text_of("streamContent"),
    })
}

fn local_ip_towards(ip: Ipv4Addr) -> Result<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0")?;
    sock.connect((ip, SONOS_UPNP_PORT))?;
    match sock.local_addr()?.ip() {
        IpAddr::V4(v4) => Ok(v4),
        IpAddr::V6(_) => Err(ProbeError::Shape("no IPv4 route to the player")),
    }
}

fn read_notify(mut stream: TcpStream) -> Result<HttpResponse> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    let mut raw = Vec::with_capacity(8192);
    let mut buf = [0_u8; 8192];
    loop {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        let Some(head_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let head = String::from_utf8_lossy(&raw[..head_end]);
        let len: usize = head
            .lines()
            .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("content-length")))
            .and_then(|(_, v)| v.trim().parse().ok())
            .unwrap_or(0);
        if raw.len() >= head_end + 4 + len {
            break;
        }
    }
    stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
    // A NOTIFY has a request line, not a status line; reuse the parser by faking one.
    let text = String::from_utf8_lossy(&raw).replacen("NOTIFY ", "HTTP/1.1 200 ", 1);
    parse_http_response(text.as_bytes())
}

fn cmd_discover() -> Result<BTreeMap<String, DiscoveredPlayer>> {
    let players = discover(Duration::from_secs(3))?;
    println!("mDNS: {} players", players.len());
    for p in players.values() {
        println!("  +{:>5}ms {:<26} {:<15} {}", p.since_start.as_millis(), p.uuid, p.ip, p.room);
    }
    Ok(players)
}

fn cmd_read() -> Result<()> {
    let players = cmd_discover()?;
    let any = players.values().next().ok_or(ProbeError::Shape("no players discovered"))?;
    let t = Instant::now();
    let zgs = soap(any.ip, Service::ZoneGroupTopology, "GetZoneGroupState", &[])?;
    let zgs_xml = zgs.get("ZoneGroupState").ok_or(ProbeError::Shape("no ZoneGroupState"))?;
    let groups = parse_zone_group_state(zgs_xml)?;
    println!("topology: {} bytes in {:?}, {} groups", zgs_xml.len(), t.elapsed(), groups.len());
    for g in &groups {
        let coordinator = g.members.iter().find(|m| m.uuid == g.coordinator);
        let rooms: Vec<&str> = g.members.iter().filter(|m| !m.invisible).map(|m| m.zone_name.as_str()).collect();
        println!("  group {} coordinator={} visible rooms={rooms:?}", g.id, coordinator.map_or("?", |c| c.zone_name.as_str()));
        for m in &g.members {
            println!(
                "    {:<26} {:<15} {:<12} invisible={:<5} satellite={:<5} channel={:<6} sub_in_bond={:<5} sw={}",
                m.uuid,
                m.ip,
                m.zone_name,
                m.invisible,
                m.satellite,
                channel_of(m).unwrap_or("-"),
                has_sub(m),
                m.software
            );
        }
        let Some(c) = coordinator else { continue };
        let i0 = [("InstanceID", "0")];
        let state = soap(c.ip, Service::AvTransport, "GetTransportInfo", &i0)?;
        let media = soap(c.ip, Service::AvTransport, "GetMediaInfo", &i0)?;
        let pos = soap(c.ip, Service::AvTransport, "GetPositionInfo", &i0)?;
        let group_vol = soap(c.ip, Service::GroupRenderingControl, "GetGroupVolume", &i0)?;
        let didl = media.get("CurrentURIMetaData").filter(|s| !s.is_empty()).map(|s| parse_didl(s)).transpose()?;
        println!(
            "    => transport={} group_volume={} uri={} title={:?} track_meta={}",
            state["CurrentTransportState"],
            group_vol["CurrentVolume"],
            media["CurrentURI"],
            didl.and_then(|d| d.title),
            pos["TrackMetaData"].chars().take(40).collect::<String>()
        );
        for m in g.members.iter().filter(|m| !m.satellite) {
            let vol = soap(m.ip, Service::RenderingControl, "GetVolume", &[("InstanceID", "0"), ("Channel", "Master")])?;
            let mute = soap(m.ip, Service::RenderingControl, "GetMute", &[("InstanceID", "0"), ("Channel", "Master")])?;
            println!("       member {:<12} {:<15} volume={} mute={}", m.zone_name, m.ip, vol["CurrentVolume"], mute["CurrentMute"]);
        }
    }
    Ok(())
}

fn cmd_bench(ip: Ipv4Addr, n: usize) -> Result<()> {
    let mut samples = Vec::with_capacity(n);
    for _ in 0..n {
        let t = Instant::now();
        soap(ip, Service::RenderingControl, "GetVolume", &[("InstanceID", "0"), ("Channel", "Master")])?;
        samples.push(t.elapsed());
    }
    samples.sort();
    let pct = |p: usize| samples[(samples.len() * p / 100).min(samples.len() - 1)];
    println!(
        "bench {ip} GetVolume n={n}: min={:?} median={:?} p95={:?} max={:?}",
        samples[0],
        pct(50),
        pct(95),
        samples[samples.len() - 1]
    );
    Ok(())
}

fn cmd_gena(ip: Ipv4Addr, service: Service, wait: Duration) -> Result<()> {
    let local = local_ip_towards(ip)?;
    let listener = TcpListener::bind((local, 0))?;
    let port = listener.local_addr()?.port();
    let (tx, rx) = mpsc::channel();
    // Detached on purpose: the probe exits right after.
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let received = Instant::now();
            let _ = tx.send((received, conn.map_err(ProbeError::from).and_then(read_notify)));
        }
    });
    let callback = format!("<http://{local}:{port}/probe>");
    let t = Instant::now();
    let sub = http_request(
        ip,
        "SUBSCRIBE",
        service.event_path(),
        &[("CALLBACK", &callback), ("NT", "upnp:event"), ("TIMEOUT", "Second-60")],
        "",
    )?;
    let sid = sub.header("SID").ok_or_else(|| ProbeError::Http(format!("SUBSCRIBE {}", sub.status)))?.to_owned();
    println!("SUBSCRIBE {service:?} on {ip} -> {} SID={sid} TIMEOUT={:?} callback={callback}", sub.status, sub.header("TIMEOUT"));
    match rx.recv_timeout(wait) {
        Ok((received, Ok(notify))) => {
            println!(
                "NOTIFY after {:?} SEQ={:?} SID matches={} body={}B",
                received - t,
                notify.header("SEQ"),
                notify.header("SID") == Some(sid.as_str()),
                notify.body.len()
            );
            if notify.body.contains("LastChange") {
                for (name, channel, val) in parse_last_change(&notify.body)? {
                    let shown: String = val.chars().take(60).collect();
                    println!("  {name}{} = {shown}", channel.map(|c| format!("[{c}]")).unwrap_or_default());
                }
            }
        }
        Ok((_, Err(e))) => println!("NOTIFY read failed: {e:?}"),
        Err(_) => println!("NO NOTIFY within {wait:?} (firewall?)"),
    }
    let unsub = http_request(ip, "UNSUBSCRIBE", service.event_path(), &[("SID", &sid)], "")?;
    println!("UNSUBSCRIBE -> {}", unsub.status);
    Ok(())
}

/// Decode a saved AVTransport NOTIFY: propertyset -> LastChange (escaped once) -> DIDL (escaped twice).
fn cmd_parse_event(path: &str) -> Result<()> {
    let raw = std::fs::read_to_string(path)?;
    let body = raw.split_once("\n\n").map_or(raw.as_str(), |(_, b)| b);
    let t = Instant::now();
    let vars = parse_last_change(body)?;
    for (name, _, val) in &vars {
        if !val.starts_with("<DIDL-Lite") {
            continue;
        }
        println!("{name}: {:?}", parse_didl(val)?);
    }
    println!("{} variables decoded in {:?}", vars.len(), t.elapsed());
    Ok(())
}

fn parse_ip(s: Option<&String>) -> Ipv4Addr {
    s.and_then(|s| s.parse().ok()).unwrap_or(Ipv4Addr::new(192, 0, 2, 13))
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let started = Instant::now();
    let result = match args.get(1).map(String::as_str) {
        Some("discover") => cmd_discover().map(drop),
        Some("read") => cmd_read(),
        Some("bench") => cmd_bench(parse_ip(args.get(2)), args.get(3).and_then(|n| n.parse().ok()).unwrap_or(50)),
        Some("gena") => {
            let service = match args.get(3).map(String::as_str) {
                Some("avt") => Service::AvTransport,
                Some("grc") => Service::GroupRenderingControl,
                Some("zgt") => Service::ZoneGroupTopology,
                _ => Service::RenderingControl,
            };
            cmd_gena(parse_ip(args.get(2)), service, Duration::from_secs(10))
        }
        Some("parse-event") => cmd_parse_event(args.get(2).map_or("", String::as_str)),
        _ => {
            eprintln!("usage: probe discover | read | bench <ip> [n] | gena <ip> [rc|avt|grc|zgt] | parse-event <file>");
            return std::process::ExitCode::FAILURE;
        }
    };
    eprintln!("total {:?}", started.elapsed());
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:?}");
            std::process::ExitCode::FAILURE
        }
    }
}
