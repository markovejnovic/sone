use std::cmp::Ordering;
use std::time::Duration;

use jiff::civil::Time;
use strum::IntoStaticStr;
use unicase::UniCase;

use crate::command::TransportOp;
use crate::model::{
    Actions, Group, Makeup, RoomId, Source, Surrounds, Tone, Transport, TransportState, TvInput,
    ValidModes, Volume,
};

#[derive(Clone, Copy, Debug)]
pub struct Placed<'a> {
    pub id: &'a RoomId,
    pub name: &'a str,
    pub coordinator: &'a RoomId,
}

pub fn tray_order<'a>(rooms: &[Placed<'a>]) -> Vec<RoomId> {
    let name_of = |id: &RoomId| {
        rooms
            .iter()
            .find(|room| room.id == id)
            .map(|room| room.name)
    };
    let key = |room: &Placed<'a>| {
        (
            UniCase::new(name_of(room.coordinator).unwrap_or(room.name)),
            room.coordinator.clone(),
            room.id != room.coordinator,
            UniCase::new(room.name),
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

pub fn makeup_label(makeup: &Makeup) -> String {
    let main = makeup.main.display_name();
    let pair = if makeup.pair { "2 " } else { "" };
    let surrounds = makeup
        .surrounds
        .as_ref()
        .map_or_else(String::new, |Surrounds { model, count }| {
            format!(" + {count} {}", model.display_name())
        });
    let sub = if makeup.sub { " + Sub" } else { "" };
    format!("{pair}{main}{surrounds}{sub}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, IntoStaticStr)]
#[strum(const_into_str)]
pub enum TransportAction {
    Play,
    Pause,
    Stop,
    Next,
    Previous,
}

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

pub const fn play_pause(transport: &Transport) -> Option<PlayPause> {
    let actions = transport.actions;
    if !is_playing(transport.state) {
        return if actions.contains(Actions::PLAY) {
            Some(PlayPause::Play)
        } else {
            None
        };
    }
    if actions.contains(Actions::PAUSE) {
        Some(PlayPause::Pause)
    } else if actions.contains(Actions::STOP) {
        Some(PlayPause::Stop)
    } else {
        None
    }
}

pub fn transport_action(op: TransportOp, transport: &Transport) -> Option<TransportAction> {
    let actions = transport.actions;
    match op {
        TransportOp::PlayPause => play_pause(transport).map(TransportAction::from),
        TransportOp::Previous if actions.contains(Actions::PREVIOUS) => {
            Some(TransportAction::Previous)
        }
        TransportOp::Next if actions.contains(Actions::NEXT) => Some(TransportAction::Next),
        TransportOp::Previous | TransportOp::Next => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PauseAll {
    pub writes: Vec<(RoomId, TransportAction)>,
    pub paused: Vec<RoomId>,
    pub skipped: Vec<RoomId>,
}

pub fn pause_all(groups: &[Group]) -> PauseAll {
    let mut plan = PauseAll::default();
    for group in groups {
        let Some(transport) = &group.transport else {
            continue;
        };
        if !is_playing(transport.state) {
            continue;
        }
        let members = group.members.iter().cloned();
        match transport_action(TransportOp::PlayPause, transport) {
            Some(action) => {
                plan.writes.push((group.coordinator.clone(), action));
                plan.paused.extend(members);
            }
            None => plan.skipped.extend(members),
        }
    }
    plan
}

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

pub const fn derived_valid_modes(source: &Source) -> ValidModes {
    match source {
        Source::Queue => ValidModes::all(),
        Source::Tv(_)
        | Source::LineIn
        | Source::Spotify
        | Source::AirPlay
        | Source::Radio
        | Source::Other(_)
        | Source::Nothing => ValidModes::empty(),
    }
}

pub const SLEEP_MAX: Duration = Duration::from_secs(24 * 3600 - 1);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a sleep timer duration (H:MM:SS)")]
pub struct SleepFormatError(pub String);

pub fn parse_sleep(text: &str) -> Result<Option<Duration>, SleepFormatError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let time = Time::strptime("%H:%M:%S", text).map_err(|_| SleepFormatError(text.to_owned()))?;
    Ok(Some(time.duration_since(Time::midnight()).unsigned_abs()))
}

pub fn format_sleep(duration: Duration) -> String {
    Time::midnight()
        .saturating_add(duration.min(SLEEP_MAX))
        .strftime("%-H:%M:%S")
        .to_string()
}

/// How loud the two speakers of a pair play against their room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stereo {
    pub left: Volume,
    pub right: Volume,
}

impl Stereo {
    /// How much quieter one step of balance makes the far speaker.
    const STEP: i32 = 10;

    pub fn balance(self) -> Tone {
        let steps_down = |channel: Volume| {
            let down = i32::from(Volume::MAX.into_inner()) - i32::from(channel.into_inner());
            (down + Self::STEP / 2) / Self::STEP
        };
        match self.left.cmp(&self.right) {
            Ordering::Greater => Tone::clamped(-steps_down(self.right)),
            Ordering::Less => Tone::clamped(steps_down(self.left)),
            Ordering::Equal => Tone::ZERO,
        }
    }
}

impl From<Tone> for Stereo {
    fn from(balance: Tone) -> Self {
        let steps = i32::from(balance.into_inner().unsigned_abs());
        let down = Volume::clamped(i32::from(Volume::MAX.into_inner()) - Self::STEP * steps);
        let (left, right) = match balance.cmp(&Tone::ZERO) {
            Ordering::Less => (Volume::MAX, down),
            Ordering::Greater => (down, Volume::MAX),
            Ordering::Equal => (Volume::MAX, Volume::MAX),
        };
        Self { left, right }
    }
}

/// What rooms sort by: their name whatever its case, then their id.
pub fn name_key<'a>(name: &'a str, id: &'a RoomId) -> impl Ord + 'a {
    (UniCase::new(name), id)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;
    use crate::model::{Model, PlayMode, PlayerId};

    fn room(id: &str) -> RoomId {
        RoomId::new(PlayerId::try_new(format!("RINCON_{id}")).unwrap())
    }

    #[rstest]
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

    #[rstest]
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
    #[case::home_theatre(Model::Playbar, false, Some(Surrounds { model: Model::Play1, count: 2 }), false, "Playbar + 2 Play:1")]
    #[case::pair_with_sub(Model::Five, true, None, true, "2 Five + Sub")]
    #[case::single(Model::OneSl, false, None, false, "One SL")]
    #[case::home_theatre_with_sub(Model::Playbar, false, Some(Surrounds { model: Model::Play1, count: 2 }), true, "Playbar + 2 Play:1 + Sub")]
    fn makeup_labels(
        #[case] main: Model,
        #[case] pair: bool,
        #[case] surrounds: Option<Surrounds>,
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
        Transport {
            state,
            actions: crate::wire::values::actions(actions),
            source: Source::Nothing,
            track: None,
            play_mode: PlayMode::default(),
            valid: ValidModes::empty(),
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

    #[rstest]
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
        assert_eq!(
            pause_all(&groups),
            PauseAll {
                writes: vec![
                    (room("K"), TransportAction::Pause),
                    (room("S"), TransportAction::Stop)
                ],
                paused: vec![room("K"), room("B"), room("S")],
                skipped: vec![room("L")],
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

    #[rstest]
    fn sleep_format_caps_at_the_maximum() {
        assert_eq!(format_sleep(Duration::from_hours(30)), "23:59:59");
    }

    #[rstest]
    #[case::centre(100, 100, 0)]
    #[case::centre_when_both_down(80, 80, 0)]
    #[case::left_3(100, 70, -3)]
    #[case::right_10(0, 100, 10)]
    #[case::rounds_to_the_nearest_step(100, 76, -2)]
    fn balance_from_channels(#[case] left: u8, #[case] right: u8, #[case] expected: i8) {
        let stereo = Stereo {
            left: Volume::try_new(left).unwrap(),
            right: Volume::try_new(right).unwrap(),
        };
        assert_eq!(stereo.balance(), Tone::try_new(expected).unwrap());
    }

    proptest! {
        #[test]
        fn sleep_round_trips(seconds in 0..=SLEEP_MAX.as_secs()) {
            let duration = Duration::from_secs(seconds);
            prop_assert_eq!(parse_sleep(&format_sleep(duration)), Ok(Some(duration)));
        }

        #[test]
        fn balance_round_trips(value in -10..=10_i8) {
            let tone = Tone::try_new(value).unwrap();
            prop_assert_eq!(Stereo::from(tone).balance(), tone);
        }
    }
}
