use std::collections::{BTreeMap, BTreeSet};
use std::time::SystemTime;

use bitflags::bitflags;
use nutype::nutype;
use strum::EnumString;

use crate::command::ControlKey;

#[nutype(
    validate(with = check_player_id, error = InvalidPlayerId),
    derive(Clone, Debug, Display, Deref, PartialEq, Eq, Hash, PartialOrd, Ord)
)]
pub struct PlayerId(String);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a Sonos player id (RINCON_ followed by letters, digits and underscores)")]
pub struct InvalidPlayerId(pub String);

fn check_player_id(id: &str) -> Result<(), InvalidPlayerId> {
    let valid = id.strip_prefix("RINCON_").is_some_and(|rest| {
        !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    });
    if valid {
        Ok(())
    } else {
        Err(InvalidPlayerId(id.to_owned()))
    }
}

#[nutype(derive(Clone, Debug, Display, Deref, PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct RoomId(PlayerId);

impl RoomId {
    #[must_use]
    pub fn player(&self) -> &PlayerId {
        self
    }
}

#[nutype(derive(Clone, Debug, Deref, PartialEq, Eq, Hash, PartialOrd, Ord))]
pub struct GroupId(String);

// rustfmt indents the attribute further on every run.
#[rustfmt::skip]
macro_rules! ranged {
    ($name:ident($inner:ty), $min:literal, $max:literal) => {
        #[nutype(
            const_fn,
            validate(greater_or_equal = $min, less_or_equal = $max),
            derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)
        )]
        pub struct $name($inner);

        impl $name {
            pub const MIN: Self = Self::literal($min);
            pub const MAX: Self = Self::literal($max);
            pub const ZERO: Self = Self::literal(0);

            const fn literal(value: $inner) -> Self {
                match Self::try_new(value) {
                    Ok(value) => value,
                    Err(_) => unreachable!(),
                }
            }

            #[must_use]
            pub fn clamped(value: i32) -> Self {
                <$inner>::try_from(value.clamp($min, $max))
                    .ok()
                    .and_then(|value| Self::try_new(value).ok())
                    .unwrap_or(Self::ZERO)
            }
        }
    };
}

ranged!(Volume(u8), 0, 100);
ranged!(Tone(i8), -10, 10);
ranged!(Level(i8), -15, 15);

impl Volume {
    #[must_use]
    pub fn saturating_step(self, by: i16) -> Self {
        Self::clamped(i32::from(self.into_inner()) + i32::from(by))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Model {
    Five,
    OneSl,
    Playbar,
    Play1,
    Sub,
    Other { number: String, name: String },
}

impl Model {
    #[must_use]
    pub fn from_description(model_number: &str, display_name: &str) -> Self {
        match (display_name, model_number) {
            ("Five", _) | (_, "S24") => Self::Five,
            ("One SL", _) | (_, "S22") => Self::OneSl,
            ("Playbar", _) | (_, "S9") => Self::Playbar,
            ("Play:1", _) | (_, "S1") => Self::Play1,
            ("Sub", _) | (_, "Sub") => Self::Sub,
            _ => Self::Other {
                number: model_number.to_owned(),
                name: display_name.to_owned(),
            },
        }
    }

    #[must_use]
    pub fn display_name(&self) -> &str {
        match self {
            Self::Five => "Five",
            Self::OneSl => "One SL",
            Self::Playbar => "Playbar",
            Self::Play1 => "Play:1",
            Self::Sub => "Sub",
            Self::Other { name, .. } => name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HouseholdState {
    pub phase: Phase,
    pub searching: bool,
    pub events: Events,
    pub rooms: Vec<Room>,
    pub groups: Vec<Group>,
    pub busy: BTreeSet<ControlKey>,
    pub membership: BTreeMap<RoomId, MembershipChange>,
}

impl HouseholdState {
    #[must_use]
    pub const fn discovering() -> Self {
        Self {
            phase: Phase::Discovering,
            searching: true,
            events: Events::Starting,
            rooms: Vec::new(),
            groups: Vec::new(),
            busy: BTreeSet::new(),
            membership: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn room(&self, id: &RoomId) -> Option<&Room> {
        self.rooms.iter().find(|room| room.id == *id)
    }

    #[must_use]
    pub fn group_of(&self, room: &RoomId) -> Option<&Group> {
        self.groups
            .iter()
            .find(|group| group.members.contains(room))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Discovering,
    NoneFound,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Events {
    Starting,
    Live,
    Polling,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MembershipChange {
    Joining { to: RoomId },
    Leaving,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub id: RoomId,
    pub name: String,
    pub makeup: Makeup,
    pub reach: Reach,
    pub rendering: Option<Rendering>,
}

impl Room {
    #[must_use]
    pub fn cmp_by_name(&self, other: &Self) -> std::cmp::Ordering {
        crate::plan::by_name((&self.name, &self.id), (&other.name, &other.id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Ok,
    Unreachable { since: SystemTime },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Makeup {
    pub main: Model,
    pub pair: bool,
    pub surrounds: Option<(Model, u8)>,
    pub sub: bool,
}

impl Makeup {
    #[must_use]
    pub fn label(&self) -> String {
        crate::plan::makeup_label(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rendering {
    pub volume: Volume,
    pub mute: bool,
    pub bass: Tone,
    pub treble: Tone,
    pub loudness: bool,
    pub balance: Option<Tone>,
    pub home_theatre: Option<HomeTheatre>,
    pub sub: Option<SubSettings>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomeTheatre {
    pub night: bool,
    pub speech: bool,
    pub surround: bool,
    pub surround_tv: Level,
    pub surround_music: Level,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubSettings {
    pub on: bool,
    pub gain: Level,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: GroupId,
    pub coordinator: RoomId,
    pub members: Vec<RoomId>,
    pub volume: Option<Volume>,
    pub mute: Option<bool>,
    pub transport: Option<Transport>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transport {
    pub state: TransportState,
    pub actions: Actions,
    pub source: Source,
    pub track: Option<Track>,
    pub play_mode: PlayMode,
    pub valid: ValidModes,
    pub crossfade: bool,
    pub sleep: Option<SleepTimer>,
}

impl Transport {
    #[must_use]
    pub const fn is_playing(&self) -> bool {
        crate::plan::is_playing(self.state)
    }

    #[must_use]
    pub const fn play_pause(&self) -> Option<crate::plan::PlayPause> {
        crate::plan::play_pause(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, EnumString)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum TransportState {
    Playing,
    #[strum(serialize = "PAUSED_PLAYBACK")]
    Paused,
    Stopped,
    Transitioning,
}

bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Actions: u8 {
        const PLAY = 1 << 0;
        const PAUSE = 1 << 1;
        const STOP = 1 << 2;
        const NEXT = 1 << 3;
        const PREVIOUS = 1 << 4;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PlayMode {
    pub shuffle: bool,
    pub repeat: Repeat,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ValidModes: u8 {
        const SHUFFLE = 1 << 0;
        const REPEAT = 1 << 1;
        const REPEAT_ONE = 1 << 2;
        const CROSSFADE = 1 << 3;
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Tv(TvInput),
    LineIn,
    Spotify,
    AirPlay,
    Queue,
    Radio,
    Other(String),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TvInput {
    Optical,
    Hdmi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SleepTimer {
    pub ends_at: SystemTime,
    pub generation: u32,
}
