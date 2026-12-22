//! Pure household decisions over plain values: tray order, makeup labels, which transport action
//! a key sends, the pause-all plan, sources from URIs, and the sleep timer's `H:MM:SS`.

use std::cmp::Ordering;
use std::time::Duration;

use crate::command::TransportOp;
use crate::model::{
    Group, Makeup, RoomId, Source, Tone, Transport, TransportState, TvInput, ValidModes, Volume,
};

/// A visible room as the ordering sees it.
#[derive(Clone, Copy, Debug)]
pub struct Placed<'a> {
    pub id: &'a RoomId,
    pub name: &'a str,
    /// The coordinator of the room's group.
    pub coordinator: &'a RoomId,
}

/// Tray order: groups together, groups by coordinator name, the coordinator first, then the
/// other members by name. Names compare without case; ids break ties so the order is total.
pub fn tray_order(rooms: &[Placed<'_>]) -> Vec<RoomId> {
    let name_of = |id: &RoomId| {
        rooms
            .iter()
            .find(|room| room.id == id)
            .map(|room| room.name)
    };
    let key = |room: &Placed<'_>| {
        let leader = name_of(room.coordinator)
            .unwrap_or(room.name)
            .to_lowercase();
        (
            leader,
            room.coordinator.clone(),
            room.id != room.coordinator,
            room.name.to_lowercase(),
            room.id.clone(),
        )
    };
    let mut keyed: Vec<_> = rooms
        .iter()
        .map(|room| (key(room), room.id.clone()))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    keyed.into_iter().map(|(_, id)| id).collect()
}

/// `Playbar + 2 Play:1`, `2 Five + Sub`, `One SL`.
pub fn makeup_label(makeup: &Makeup) -> String {
    let main = makeup.main.display_name();
    let pair = if makeup.pair { "2 " } else { "" };
    let surrounds = makeup
        .surrounds
        .as_ref()
        .map_or_else(String::new, |(model, count)| {
            format!(" + {count} {}", model.display_name())
        });
    let sub = if makeup.sub { " + Sub" } else { "" };
    format!("{pair}{main}{surrounds}{sub}")
}

/// An `AVTransport` action without arguments beyond the instance (and `Play`'s speed).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransportAction {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
}

impl TransportAction {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::Stop => "Stop",
            Self::Next => "Next",
            Self::Previous => "Previous",
        }
    }
}

/// What play/pause does to a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayPause {
    Play,
    Pause,
    Stop,
}

impl From<PlayPause> for TransportAction {
    fn from(play_pause: PlayPause) -> Self {
        match play_pause {
            PlayPause::Play => Self::Play,
            PlayPause::Pause => Self::Pause,
            PlayPause::Stop => Self::Stop,
        }
    }
}

pub const fn is_playing(state: TransportState) -> bool {
    match state {
        TransportState::Playing | TransportState::Transitioning => true,
        TransportState::Paused | TransportState::Stopped => false,
    }
}

/// Pause a playing group if its source offers it, else stop it; play one that is not playing.
/// `None` when the source offers neither (a playing TV).
pub const fn play_pause(transport: &Transport) -> Option<PlayPause> {
    let actions = transport.actions;
    if !is_playing(transport.state) {
        return if actions.play {
            Some(PlayPause::Play)
        } else {
            None
        };
    }
    if actions.pause {
        Some(PlayPause::Pause)
    } else if actions.stop {
        Some(PlayPause::Stop)
    } else {
        None
    }
}

/// What a transport key sends, gated on the source's actions ([`play_pause`] for play/pause);
/// `None` when the source offers none.
pub fn transport_action(op: TransportOp, transport: &Transport) -> Option<TransportAction> {
    let actions = transport.actions;
    match op {
        TransportOp::PlayPause => play_pause(transport).map(TransportAction::from),
        TransportOp::Previous if actions.previous => Some(TransportAction::Previous),
        TransportOp::Next if actions.next => Some(TransportAction::Next),
        TransportOp::Previous | TransportOp::Next => None,
    }
}

/// The writes for pause-all and the room names for its notice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PauseAll {
    /// One per playing coordinator that can be paused or stopped.
    pub writes: Vec<(RoomId, TransportAction)>,
    /// Every room in a group that will be paused or stopped.
    pub paused: Vec<String>,
    /// Every room in a playing group whose source offers neither (TV).
    pub skipped: Vec<String>,
}

/// For each playing group: `Pause` if offered, else `Stop`, else skip it.
pub fn pause_all<'a>(groups: &[Group], name_of: impl Fn(&RoomId) -> Option<&'a str>) -> PauseAll {
    let mut plan = PauseAll::default();
    for group in groups {
        let Some(transport) = &group.transport else {
            continue;
        };
        if !is_playing(transport.state) {
            continue;
        }
        let names = group.members.iter().filter_map(&name_of).map(str::to_owned);
        match transport_action(TransportOp::PlayPause, transport) {
            Some(action) => {
                plan.writes.push((group.coordinator.clone(), action));
                plan.paused.extend(names);
            }
            None => plan.skipped.extend(names),
        }
    }
    plan
}

/// The source behind an `AVTransportURI`, by its scheme.
pub fn classify_source(uri: &str) -> Source {
    let uri = uri.trim();
    if uri.is_empty() {
        return Source::Nothing;
    }
    let Some((scheme, rest)) = uri.split_once(':') else {
        return Source::Other(uri.to_owned());
    };
    match scheme {
        "x-sonos-htastream" if rest.ends_with(":hdmi") => Source::Tv(TvInput::Hdmi),
        "x-sonos-htastream" => Source::Tv(TvInput::Optical),
        "x-rincon-stream" => Source::LineIn,
        "x-sonos-vli" if rest.contains(",spotify:") => Source::Spotify,
        "x-sonos-vli" if rest.contains(",airplay:") => Source::AirPlay,
        "x-rincon-queue" => Source::Queue,
        "x-sonosapi-stream" | "x-sonosapi-radio" | "x-sonosapi-hls" | "x-rincon-mp3radio"
        | "aac" | "hls-radio" => Source::Radio,
        other => Source::Other(other.to_owned()),
    }
}

/// Play modes a polled source accepts: a queue takes all of them, anything else none.
pub const fn derived_valid_modes(source: &Source) -> ValidModes {
    match source {
        Source::Queue => ValidModes::ALL,
        Source::Tv(_)
        | Source::LineIn
        | Source::Spotify
        | Source::AirPlay
        | Source::Radio
        | Source::Other(_)
        | Source::Nothing => ValidModes::NONE,
    }
}

/// The longest sleep timer a player accepts, `23:59:59`.
pub const SLEEP_MAX: Duration = Duration::from_secs(24 * 3600 - 1);

/// Errors returned by [`parse_sleep`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a sleep timer duration (H:MM:SS)")]
pub struct SleepFormatError(pub String);

/// A `RemainingSleepTimerDuration`: `""` is no timer, else `H:MM:SS`.
pub fn parse_sleep(text: &str) -> Result<Option<Duration>, SleepFormatError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let invalid = || SleepFormatError(text.to_owned());
    let mut parts = text.split(':').map(|part| part.parse::<u64>().ok());
    let (Some(Some(hours)), Some(Some(minutes)), Some(Some(seconds)), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid());
    };
    if minutes >= 60 || seconds >= 60 {
        return Err(invalid());
    }
    let total = hours
        .checked_mul(3600)
        .and_then(|h| h.checked_add(minutes * 60 + seconds))
        .ok_or_else(invalid)?;
    Ok(Some(Duration::from_secs(total)))
}

/// `H:MM:SS` for `ConfigureSleepTimer`, rounded to the second and capped at [`SLEEP_MAX`].
pub fn format_sleep(duration: Duration) -> String {
    let total = duration.min(SLEEP_MAX).as_secs();
    format!(
        "{}:{:02}:{:02}",
        total / 3600,
        total % 3600 / 60,
        total % 60
    )
}

/// The balance a pair's LF and RF channel volumes encode: `L n` turns RF down to `100 - 10n`,
/// `R n` turns LF down to `100 - 10n`; equal channels are centre.
pub fn balance(lf: Volume, rf: Volume) -> Tone {
    let steps_down = |channel: Volume| (100 - i32::from(channel.get()) + 5) / 10;
    match lf.cmp(&rf) {
        Ordering::Greater => Tone::clamped(-steps_down(rf)),
        Ordering::Less => Tone::clamped(steps_down(lf)),
        Ordering::Equal => Tone::ZERO,
    }
}

/// The LF and RF channel volumes that set `balance`.
pub fn balance_channels(balance: Tone) -> (Volume, Volume) {
    let down = Volume::clamped(100 - 10 * i32::from(balance.get().unsigned_abs()));
    match balance.get().cmp(&0) {
        Ordering::Less => (Volume::MAX, down),
        Ordering::Greater => (down, Volume::MAX),
        Ordering::Equal => (Volume::MAX, Volume::MAX),
    }
}

/// Case-insensitive name order with the id as the tie-break.
pub fn by_name(a: (&str, &RoomId), b: (&str, &RoomId)) -> Ordering {
    a.0.to_lowercase()
        .cmp(&b.0.to_lowercase())
        .then_with(|| a.1.cmp(b.1))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;
    use crate::model::{Actions, Model, PlayMode, PlayerId};

    fn room(id: &str) -> RoomId {
        RoomId::new(PlayerId::new(format!("RINCON_{id}")).unwrap())
    }

    #[test]
    fn tray_keeps_groups_together_by_coordinator_name() {
        let (bed, kit, liv, office) = (room("B"), room("K"), room("L"), room("O"));
        let rooms = [
            Placed {
                id: &kit,
                name: "Kitchen",
                coordinator: &liv,
            },
            Placed {
                id: &office,
                name: "office",
                coordinator: &office,
            },
            Placed {
                id: &liv,
                name: "Living Room",
                coordinator: &liv,
            },
            Placed {
                id: &bed,
                name: "Bedroom",
                coordinator: &liv,
            },
        ];
        assert_eq!(tray_order(&rooms), vec![liv.clone(), bed, kit, office]);
    }

    #[test]
    fn tray_sorts_single_rooms_by_name() {
        let (bed, kit, liv) = (room("B"), room("K"), room("L"));
        let rooms = [
            Placed {
                id: &liv,
                name: "Living Room",
                coordinator: &liv,
            },
            Placed {
                id: &kit,
                name: "Kitchen",
                coordinator: &kit,
            },
            Placed {
                id: &bed,
                name: "Bedroom",
                coordinator: &bed,
            },
        ];
        assert_eq!(tray_order(&rooms), vec![bed, kit, liv]);
    }

    #[rstest]
    #[case::home_theatre(Model::Playbar, false, Some((Model::Play1, 2)), false, "Playbar + 2 Play:1")]
    #[case::pair_with_sub(Model::Five, true, None, true, "2 Five + Sub")]
    #[case::single(Model::OneSl, false, None, false, "One SL")]
    #[case::home_theatre_with_sub(Model::Playbar, false, Some((Model::Play1, 2)), true, "Playbar + 2 Play:1 + Sub")]
    fn makeup_labels(
        #[case] main: Model,
        #[case] pair: bool,
        #[case] surrounds: Option<(Model, u8)>,
        #[case] sub: bool,
        #[case] label: &str,
    ) {
        assert_eq!(
            Makeup {
                main,
                pair,
                surrounds,
                sub
            }
            .label(),
            label
        );
    }

    fn transport(state: TransportState, actions: &str) -> Transport {
        let has = |token| actions.split(',').any(|a| a.trim() == token);
        Transport {
            state,
            actions: Actions {
                play: has("Play"),
                pause: has("Pause"),
                stop: has("Stop"),
                next: has("Next"),
                previous: has("Previous"),
            },
            source: Source::Nothing,
            track: None,
            play_mode: PlayMode::default(),
            valid: ValidModes::NONE,
            crossfade: false,
            sleep: None,
        }
    }

    #[rstest]
    #[case::playing_queue_pauses(
        TransportState::Playing,
        "Set, Stop, Pause, Play",
        TransportOp::PlayPause,
        Some(TransportAction::Pause)
    )]
    #[case::playing_without_pause_stops(
        TransportState::Playing,
        "Set, Stop, Play",
        TransportOp::PlayPause,
        Some(TransportAction::Stop)
    )]
    #[case::playing_tv_is_refused(
        TransportState::Playing,
        "Set, Play",
        TransportOp::PlayPause,
        None
    )]
    #[case::transitioning_counts_as_playing(
        TransportState::Transitioning,
        "Pause, Play",
        TransportOp::PlayPause,
        Some(TransportAction::Pause)
    )]
    #[case::paused_plays(
        TransportState::Paused,
        "Set, Stop, Play",
        TransportOp::PlayPause,
        Some(TransportAction::Play)
    )]
    #[case::stopped_without_play_is_refused(
        TransportState::Stopped,
        "Set",
        TransportOp::PlayPause,
        None
    )]
    #[case::next_when_offered(
        TransportState::Playing,
        "Play, Next",
        TransportOp::Next,
        Some(TransportAction::Next)
    )]
    #[case::next_when_not_offered(TransportState::Playing, "Set, Play", TransportOp::Next, None)]
    #[case::previous_when_offered(
        TransportState::Paused,
        "Previous",
        TransportOp::Previous,
        Some(TransportAction::Previous)
    )]
    fn transport_keys_follow_the_actions(
        #[case] state: TransportState,
        #[case] actions: &str,
        #[case] op: TransportOp,
        #[case] expected: Option<TransportAction>,
    ) {
        assert_eq!(transport_action(op, &transport(state, actions)), expected);
    }

    #[test]
    fn pause_all_pauses_what_it_can_and_names_what_it_skips() {
        let group = |id: &str, members: &[&str], state, actions| Group {
            id: crate::model::GroupId::new(id),
            coordinator: room(members[0]),
            members: members.iter().map(|m| room(m)).collect(),
            volume: None,
            mute: None,
            transport: Some(transport(state, actions)),
        };
        let groups = [
            group("g1", &["L"], TransportState::Playing, "Set, Play"),
            group(
                "g2",
                &["K", "B"],
                TransportState::Playing,
                "Set, Stop, Pause, Play",
            ),
            group("g3", &["O"], TransportState::Paused, "Set, Stop, Play"),
            group("g4", &["S"], TransportState::Playing, "Set, Stop, Play"),
        ];
        let names = [
            ("L", "Living Room"),
            ("K", "Kitchen"),
            ("B", "Bedroom"),
            ("O", "Office"),
            ("S", "Study"),
        ];
        let plan = pause_all(&groups, |id| {
            names
                .iter()
                .find(|(key, _)| id.as_str().ends_with(key))
                .map(|(_, name)| *name)
        });
        assert_eq!(
            plan,
            PauseAll {
                writes: vec![
                    (room("K"), TransportAction::Pause),
                    (room("S"), TransportAction::Stop)
                ],
                paused: vec!["Kitchen".into(), "Bedroom".into(), "Study".into()],
                skipped: vec!["Living Room".into()],
            }
        );
    }

    #[rstest]
    #[case::tv_optical(
        "x-sonos-htastream:RINCON_02AABBCC311101400:spdif",
        Source::Tv(TvInput::Optical)
    )]
    #[case::tv_hdmi(
        "x-sonos-htastream:RINCON_02AABBCC311101400:hdmi",
        Source::Tv(TvInput::Hdmi)
    )]
    #[case::line_in("x-rincon-stream:RINCON_02AABBCC121601400:0", Source::LineIn)]
    #[case::spotify_connect(
        "x-sonos-vli:RINCON_02AABBCC211301400:2,spotify:00000000000000000000000000000001",
        Source::Spotify
    )]
    #[case::airplay("x-sonos-vli:RINCON_02AABBCC211301400:1,airplay:1234", Source::AirPlay)]
    #[case::queue("x-rincon-queue:RINCON_02AABBCC211301400#0", Source::Queue)]
    #[case::radio("x-sonosapi-stream:s12345?sid=254&flags=8224&sn=0", Source::Radio)]
    #[case::mp3_radio("x-rincon-mp3radio://example.com/stream", Source::Radio)]
    #[case::file("x-file-cifs://nas/music/a.flac", Source::Other("x-file-cifs".into()))]
    #[case::empty("", Source::Nothing)]
    fn sources_from_uris(#[case] uri: &str, #[case] source: Source) {
        assert_eq!(classify_source(uri), source);
    }

    #[rstest]
    #[case::none("", None)]
    #[case::thirty_minutes("0:30:00", Some(Duration::from_mins(30)))]
    #[case::hours("1:05:09", Some(Duration::from_secs(3909)))]
    #[case::max("23:59:59", Some(SLEEP_MAX))]
    fn sleep_parses(#[case] text: &str, #[case] expected: Option<Duration>) {
        assert_eq!(parse_sleep(text), Ok(expected));
    }

    #[rstest]
    #[case::two_parts("30:00")]
    #[case::minutes_past_59("0:60:00")]
    #[case::not_digits("a:bb:cc")]
    #[case::four_parts("0:00:00:00")]
    #[case::overflow("99999999999999999999:00:00")]
    fn sleep_rejects(#[case] text: &str) {
        assert_eq!(parse_sleep(text), Err(SleepFormatError(text.to_owned())));
    }

    #[test]
    fn sleep_format_caps_at_the_maximum() {
        assert_eq!(format_sleep(Duration::from_hours(30)), "23:59:59");
    }

    #[rstest]
    #[case::centre(100, 100, 0)]
    #[case::centre_when_both_down(80, 80, 0)]
    #[case::left_3(100, 70, -3)]
    #[case::right_10(0, 100, 10)]
    #[case::rounds_to_the_nearest_step(100, 76, -2)]
    fn balance_from_channels(#[case] lf: u8, #[case] rf: u8, #[case] expected: i8) {
        assert_eq!(
            balance(Volume::new(lf).unwrap(), Volume::new(rf).unwrap()),
            Tone::new(expected).unwrap()
        );
    }

    proptest! {
        #[test]
        fn sleep_round_trips(seconds in 0..=SLEEP_MAX.as_secs()) {
            let duration = Duration::from_secs(seconds);
            prop_assert_eq!(parse_sleep(&format_sleep(duration)), Ok(Some(duration)));
        }

        #[test]
        fn balance_round_trips(value in -10..=10_i8) {
            let tone = Tone::new(value).unwrap();
            let (lf, rf) = balance_channels(tone);
            prop_assert_eq!(balance(lf, rf), tone);
        }
    }
}
