use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::SystemTime;

use crate::command::ControlKey;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerId(String);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a Sonos player id (RINCON_ followed by letters, digits and underscores)")]
pub struct InvalidPlayerId(pub String);

impl PlayerId {
    const PREFIX: &str = "RINCON_";

    pub fn new(id: impl Into<String>) -> Result<Self, InvalidPlayerId> {
        let id = id.into();
        let valid = id.strip_prefix(Self::PREFIX).is_some_and(|rest| {
            !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        });
        if valid {
            Ok(Self(id))
        } else {
            Err(InvalidPlayerId(id))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomId(PlayerId);

impl RoomId {
    #[must_use]
    pub const fn new(visible_player: PlayerId) -> Self {
        Self(visible_player)
    }

    #[must_use]
    pub const fn player(&self) -> &PlayerId {
        &self.0
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for RoomId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GroupId(String);

impl GroupId {
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Volume(u8);

impl Volume {
    pub const MAX: Self = Self(100);

    #[must_use]
    pub const fn new(volume: u8) -> Option<Self> {
        if volume <= Self::MAX.0 {
            Some(Self(volume))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    #[must_use]
    pub fn saturating_step(self, by: i16) -> Self {
        Self::clamped(i32::from(self.0) + i32::from(by))
    }

    #[must_use]
    pub fn clamped(value: i32) -> Self {
        let clamped = value.clamp(0, i32::from(Self::MAX.0));
        Self(u8::try_from(clamped).unwrap_or(Self::MAX.0))
    }
}

macro_rules! ranged_i8 {
    ($(#[$doc:meta])* $name:ident, $min:literal, $max:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(i8);

        impl $name {
            pub const MIN: Self = Self($min);
            pub const MAX: Self = Self($max);
            pub const ZERO: Self = Self(0);

            #[must_use]
            pub const fn new(value: i8) -> Option<Self> {
                if value >= $min && value <= $max { Some(Self(value)) } else { None }
            }

            #[must_use]
            pub const fn get(self) -> i8 {
                self.0
            }

            #[must_use]
            pub fn clamped(value: i32) -> Self {
                let clamped = value.clamp($min, $max);
                Self(i8::try_from(clamped).unwrap_or(0))
            }
        }
    };
}

ranged_i8!(Tone, -10, 10);

ranged_i8!(Level, -15, 15);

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransportState {
    Playing,
    Paused,
    Stopped,
    Transitioning,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(clippy::struct_excessive_bools)]
pub struct Actions {
    pub play: bool,
    pub pause: bool,
    pub stop: bool,
    pub next: bool,
    pub previous: bool,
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(clippy::struct_excessive_bools)]
pub struct ValidModes {
    pub shuffle: bool,
    pub repeat: bool,
    pub repeat_one: bool,
    pub crossfade: bool,
}

impl ValidModes {
    pub const ALL: Self = Self {
        shuffle: true,
        repeat: true,
        repeat_one: true,
        crossfade: true,
    };
    pub const NONE: Self = Self {
        shuffle: false,
        repeat: false,
        repeat_one: false,
        crossfade: false,
    };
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
