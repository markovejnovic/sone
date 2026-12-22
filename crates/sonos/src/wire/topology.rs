//! `ZoneGroupState`: players, rooms, groups and bonds, by the rules of sonos.md section 4.2.
//!
//! Every `ZoneGroupMember` and every `Satellite` nested in one is a player. A member without
//! `Invisible="1"` is a room, named for its visible player. A pair is a `ChannelMapSet` with
//! `LF,LF` and `RF,RF`; a sub is `:SW` in either map; surrounds are the `Satellite` elements
//! whose own `HTSatChanMapSet` entry is `LR` or `RR` (a soundbar's bonded sub can be a satellite
//! too, at `SW`).
//! Player addresses come from `Location`, host and port, so tests can point them at 127.0.0.1.
//! Players list members in their own order, so everything is sorted by id: two players describing
//! the same household produce equal values.

use std::net::{Ipv4Addr, SocketAddrV4};

use log::warn;
use roxmltree::Node;

use crate::model::{GroupId, PlayerId, RoomId};

const UPNP_PORT: u16 = 1400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topology {
    /// Every player, hidden ones included.
    pub players: Vec<Player>,
    pub rooms: Vec<RoomTopology>,
    pub groups: Vec<GroupTopology>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    pub id: PlayerId,
    pub addr: SocketAddrV4,
    pub software: String,
    pub satellite: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomTopology {
    pub id: RoomId,
    pub name: String,
    pub group: GroupId,
    /// The visible player's address.
    pub addr: SocketAddrV4,
    pub pair: bool,
    /// Home-theatre surrounds; a satellite at `SW` is the sub, not one of these.
    pub satellites: Vec<PlayerId>,
    pub sub: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupTopology {
    pub id: GroupId,
    pub coordinator: RoomId,
    /// Visible members, by id.
    pub members: Vec<RoomId>,
}

#[derive(Debug, thiserror::Error)]
pub enum TopologyError {
    #[error("unparsable ZoneGroupState: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("no <ZoneGroups> in the ZoneGroupState")]
    NoZoneGroups,
}

/// Parse the (unescaped) `ZoneGroupState` document; a member or group that breaks the rules is
/// skipped with a warning.
pub fn parse(xml: &str) -> Result<Topology, TopologyError> {
    let doc = roxmltree::Document::parse(xml)?;
    let zone_groups =
        super::xml::descendant(doc.root(), "ZoneGroups").ok_or(TopologyError::NoZoneGroups)?;
    let mut topology = Topology {
        players: Vec::new(),
        rooms: Vec::new(),
        groups: Vec::new(),
    };
    for group in zone_groups
        .children()
        .filter(|node| node.has_tag_name("ZoneGroup"))
    {
        parse_group(group, &mut topology);
    }
    topology.players.sort_by(|a, b| a.id.cmp(&b.id));
    topology.rooms.sort_by(|a, b| a.id.cmp(&b.id));
    for room in &mut topology.rooms {
        room.satellites.sort();
    }
    topology
        .groups
        .sort_by(|a, b| a.coordinator.cmp(&b.coordinator));
    for group in &mut topology.groups {
        group.members.sort();
    }
    Ok(topology)
}

fn parse_group(group: Node<'_, '_>, topology: &mut Topology) {
    let id = GroupId::new(group.attribute("ID").unwrap_or_default());
    let Some(coordinator) = group
        .attribute("Coordinator")
        .and_then(|id| PlayerId::new(id).ok())
    else {
        warn!("skipping zone group {id:?}: no valid Coordinator");
        return;
    };
    let mut rooms = Vec::new();
    for member in group
        .children()
        .filter(|node| node.has_tag_name("ZoneGroupMember"))
    {
        let Some(visible) = player(member, false) else {
            continue;
        };
        let satellites: Vec<(Player, bool)> = member
            .children()
            .filter(|node| node.has_tag_name("Satellite"))
            .filter_map(|satellite| {
                let player = player(satellite, true)?;
                let surround = is_surround(&player.id, [member, satellite]);
                Some((player, surround))
            })
            .collect();
        if member.attribute("Invisible") != Some("1") {
            let surrounds: Vec<&Player> = satellites
                .iter()
                .filter(|(_, surround)| *surround)
                .map(|(player, _)| player)
                .collect();
            rooms.push(room(member, &visible, &id, &surrounds));
        }
        topology.players.push(visible);
        topology
            .players
            .extend(satellites.into_iter().map(|(player, _)| player));
    }
    let coordinator = RoomId::new(coordinator);
    if !rooms.iter().any(|room| room.id == coordinator) {
        if !rooms.is_empty() {
            warn!("skipping zone group {id:?}: coordinator {coordinator} is not a visible member");
        }
        return;
    }
    topology.groups.push(GroupTopology {
        id,
        coordinator,
        members: rooms.iter().map(|room| room.id.clone()).collect(),
    });
    topology.rooms.extend(rooms);
}

fn player(node: Node<'_, '_>, satellite: bool) -> Option<Player> {
    let uuid = node.attribute("UUID").unwrap_or_default();
    let Ok(id) = PlayerId::new(uuid) else {
        warn!("skipping a topology member with UUID {uuid:?}");
        return None;
    };
    let location = node.attribute("Location").unwrap_or_default();
    let Some(addr) = location_addr(location) else {
        warn!("skipping {id}: unusable Location {location:?}");
        return None;
    };
    let software = node
        .attribute("SoftwareVersion")
        .unwrap_or_default()
        .to_owned();
    Some(Player {
        id,
        addr,
        software,
        satellite,
    })
}

/// A satellite is a surround unless an `HTSatChanMapSet` (its own or its primary's) puts it at
/// `SW`; one no map lists counts as a surround.
fn is_surround<'a, 'input: 'a>(
    satellite: &PlayerId,
    nodes: impl IntoIterator<Item = Node<'a, 'input>>,
) -> bool {
    let prefix = format!("{satellite}:");
    let channel = nodes
        .into_iter()
        .filter_map(|node| node.attribute("HTSatChanMapSet"))
        .flat_map(|map| map.split(';'))
        .find_map(|entry| entry.strip_prefix(&prefix));
    channel.is_none_or(|channel| channel.split(',').any(|part| part != "SW"))
}

fn room(
    member: Node<'_, '_>,
    player: &Player,
    group: &GroupId,
    satellites: &[&Player],
) -> RoomTopology {
    let channel_map = member.attribute("ChannelMapSet").unwrap_or_default();
    let ht_map = member.attribute("HTSatChanMapSet").unwrap_or_default();
    let own_left = format!("{}:LF,LF", player.id);
    let pair = channel_map.split(';').any(|entry| entry == own_left)
        && channel_map
            .split(';')
            .any(|entry| entry.ends_with(":RF,RF"));
    let sub = [channel_map, ht_map]
        .iter()
        .flat_map(|map| map.split(';'))
        .any(|entry| entry.ends_with(":SW"));
    RoomTopology {
        id: RoomId::new(player.id.clone()),
        name: member.attribute("ZoneName").unwrap_or_default().to_owned(),
        group: group.clone(),
        addr: player.addr,
        pair,
        satellites: satellites
            .iter()
            .map(|satellite| satellite.id.clone())
            .collect(),
        sub,
    }
}

/// `http://192.0.2.13:1400/xml/device_description.xml` → `192.0.2.13:1400`.
pub fn location_addr(location: &str) -> Option<SocketAddrV4> {
    let authority = location.strip_prefix("http://")?.split('/').next()?;
    match authority.split_once(':') {
        Some((host, port)) => Some(SocketAddrV4::new(host.parse().ok()?, port.parse().ok()?)),
        None => Some(SocketAddrV4::new(
            authority.parse::<Ipv4Addr>().ok()?,
            UPNP_PORT,
        )),
    }
}

#[cfg(test)]
mod tests {
    use rstest::{fixture, rstest};

    use super::*;
    use crate::wire::soap;
    use crate::wire::tests::fixture_text;

    fn room_id(id: &str) -> RoomId {
        RoomId::new(PlayerId::new(id).unwrap())
    }

    #[fixture]
    fn household() -> Topology {
        parse(&fixture_text("zgs.xml")).unwrap()
    }

    #[rstest]
    fn finds_seven_players_three_rooms_three_groups(household: Topology) {
        let names: Vec<&str> = household
            .rooms
            .iter()
            .map(|room| room.name.as_str())
            .collect();
        assert_eq!(
            (household.players.len(), names, household.groups.len()),
            (7, vec!["Gallery", "Library", "Studio Loft"], 3)
        );
    }

    #[rstest]
    #[case::gallery_pair_with_sub(
        "RINCON_02AABBCC111501400",
        "Gallery",
        true,
        0,
        true,
        "192.0.2.15:1400"
    )]
    #[case::library_single(
        "RINCON_02AABBCC211301400",
        "Library",
        false,
        0,
        false,
        "192.0.2.13:1400"
    )]
    #[case::studio_loft_home_theatre_without_sub(
        "RINCON_02AABBCC311101400",
        "Studio Loft",
        false,
        2,
        false,
        "192.0.2.11:1400"
    )]
    fn rooms_carry_their_bonds(
        household: Topology,
        #[case] id: &str,
        #[case] name: &str,
        #[case] pair: bool,
        #[case] satellites: usize,
        #[case] sub: bool,
        #[case] addr: &str,
    ) {
        let room = household
            .rooms
            .iter()
            .find(|room| room.id == room_id(id))
            .unwrap();
        assert_eq!(
            (
                room.name.as_str(),
                room.pair,
                room.satellites.len(),
                room.sub,
                room.addr.to_string()
            ),
            (name, pair, satellites, sub, addr.to_owned())
        );
    }

    /// A soundbar's bonded sub listed as a satellite at `SW` is the sub, not a third surround:
    /// counting it labelled the room `Playbar + 3 Play:1`.
    #[rstest]
    #[case::sub_as_satellite("RINCON_S1:SW", true, 2)]
    #[case::three_surrounds("RINCON_S1:LR", false, 3)]
    fn satellites_at_sw_are_the_sub(
        #[case] third: &str,
        #[case] sub: bool,
        #[case] surrounds: usize,
    ) {
        let satellite = |id: &str, channel: &str| {
            format!(
                r#"<Satellite UUID="{id}" Location="http://10.0.0.2:1400/" ZoneName="TV" Invisible="1" HTSatChanMapSet="RINCON_A1:LF,RF;{id}:{channel}"/>"#
            )
        };
        let (third_id, third_channel) = third.split_once(':').unwrap();
        let xml = format!(
            r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_A1" ID="RINCON_A1:1"><ZoneGroupMember UUID="RINCON_A1" Location="http://10.0.0.1:1400/" ZoneName="TV" HTSatChanMapSet="RINCON_A1:LF,RF;RINCON_L1:LR;RINCON_R1:RR;{third}">{}{}{}</ZoneGroupMember></ZoneGroup></ZoneGroups></ZoneGroupState>"#,
            satellite("RINCON_L1", "LR"),
            satellite("RINCON_R1", "RR"),
            satellite(third_id, third_channel),
        );
        let topology = parse(&xml).unwrap();
        let room = &topology.rooms[0];
        assert_eq!(
            (room.sub, room.satellites.len(), topology.players.len()),
            (sub, surrounds, 4)
        );
    }

    #[rstest]
    fn each_group_is_led_by_its_visible_room(household: Topology) {
        let studio_loft = household
            .groups
            .iter()
            .find(|g| g.id.as_str() == "RINCON_02AABBCC311101400:100000001")
            .unwrap();
        assert_eq!(studio_loft.coordinator, room_id("RINCON_02AABBCC311101400"));
        assert_eq!(
            studio_loft.members,
            vec![room_id("RINCON_02AABBCC311101400")]
        );
    }

    #[test]
    fn the_soap_envelope_unescapes_to_the_same_topology() {
        // The capture ends with curl's `[HTTP 200 0.031851s]` line.
        let raw = fixture_text("zgs_raw.xml");
        let envelope = raw.lines().next().unwrap();
        let args = soap::parse_response(200, envelope, "GetZoneGroupState").unwrap();
        let unescaped = parse(&fixture_text("zgs.xml")).unwrap();
        assert_eq!(
            parse(args.get("ZoneGroupState").unwrap()).unwrap(),
            unescaped
        );
    }

    /// Each player lists the members of a group in its own order; the household must not see a
    /// change (and re-read everything) when the same topology arrives from another player.
    #[test]
    fn member_order_does_not_matter() {
        let member = |id: &str, invisible: &str| {
            format!(
                r#"<ZoneGroupMember UUID="{id}" Location="http://10.0.0.1:1400/" ZoneName="Studio Loft" ChannelMapSet="RINCON_A1:LF,LF;RINCON_B1:RF,RF"{invisible}/>"#
            )
        };
        let document = |members: [String; 2]| {
            format!(
                r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_A1" ID="RINCON_A1:1">{}</ZoneGroup></ZoneGroups></ZoneGroupState>"#,
                members.concat()
            )
        };
        let (left, right) = (
            member("RINCON_A1", ""),
            member("RINCON_B1", r#" Invisible="1""#),
        );
        let from_left = parse(&document([left.clone(), right.clone()])).unwrap();
        assert_eq!(parse(&document([right, left])).unwrap(), from_left);
    }

    /// The same goes for a soundbar's surrounds, which a satellite lists itself first: the
    /// topology read from it must equal the host's, or the host's first event looks like a change
    /// and moves the room's first surround (the one described for its makeup).
    #[test]
    fn satellite_order_does_not_matter() {
        let satellite = |id: &str, channel: &str| {
            format!(
                r#"<Satellite UUID="{id}" Location="http://10.0.0.2:1400/" ZoneName="TV" Invisible="1" HTSatChanMapSet="RINCON_A1:LF,RF;{id}:{channel}"/>"#
            )
        };
        let document = |satellites: [String; 2]| {
            format!(
                r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_A1" ID="RINCON_A1:1"><ZoneGroupMember UUID="RINCON_A1" Location="http://10.0.0.1:1400/" ZoneName="TV" HTSatChanMapSet="RINCON_A1:LF,RF;RINCON_L1:LR;RINCON_R1:RR">{}</ZoneGroupMember></ZoneGroup></ZoneGroups></ZoneGroupState>"#,
                satellites.concat()
            )
        };
        let (left, right) = (satellite("RINCON_L1", "LR"), satellite("RINCON_R1", "RR"));
        let from_host = parse(&document([left.clone(), right.clone()])).unwrap();
        assert_eq!(parse(&document([right, left])).unwrap(), from_host);
    }

    #[test]
    fn addresses_keep_their_port() {
        let xml = r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_A1" ID="RINCON_A1:1"><ZoneGroupMember UUID="RINCON_A1" Location="http://127.0.0.1:41234/xml/device_description.xml" ZoneName="Test"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#;
        assert_eq!(
            parse(xml).unwrap().rooms[0].addr,
            "127.0.0.1:41234".parse().unwrap()
        );
    }

    #[rstest]
    #[case::bad_uuid(r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_A1" ID="g"><ZoneGroupMember UUID="evil\r\nX: y" Location="http://1.2.3.4:1400/" ZoneName="A"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#)]
    #[case::bad_location(r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_A1" ID="g"><ZoneGroupMember UUID="RINCON_A1" Location="ftp://x" ZoneName="A"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#)]
    #[case::invisible_coordinator(r#"<ZoneGroupState><ZoneGroups><ZoneGroup Coordinator="RINCON_B1" ID="g"><ZoneGroupMember UUID="RINCON_A1" Location="http://1.2.3.4:1400/" ZoneName="A"/></ZoneGroup></ZoneGroups></ZoneGroupState>"#)]
    fn broken_groups_are_skipped(#[case] xml: &str) {
        let topology = parse(xml).unwrap();
        assert_eq!((topology.rooms.len(), topology.groups.len()), (0, 0));
    }

    #[rstest]
    #[case::not_xml("<ZoneGroupState")]
    #[case::no_groups("<ZoneGroupState/>")]
    fn malformed_documents_are_errors(#[case] xml: &str) {
        assert!(parse(xml).is_err());
    }

    #[rstest]
    #[case::with_port(
        "http://192.0.2.13:1400/xml/device_description.xml",
        Some("192.0.2.13:1400")
    )]
    #[case::without_port("http://192.0.2.13/xml", Some("192.0.2.13:1400"))]
    #[case::https("https://192.0.2.13:1443/", None)]
    #[case::hostname("http://sonos.local:1400/", None)]
    #[case::bad_port("http://192.0.2.13:99999/", None)]
    fn locations(#[case] location: &str, #[case] addr: Option<&str>) {
        assert_eq!(location_addr(location), addr.map(|a| a.parse().unwrap()));
    }
}
