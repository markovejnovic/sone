//! The household as the UI sees it: ids, ranged values, rooms, groups and what they play.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::SystemTime;

use crate::command::ControlKey;

/// A player's UPnP id, `RINCON_02AABBCC311101400`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerId(String);

/// Errors returned by [`PlayerId::new`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a Sonos player id (RINCON_ followed by letters, digits and underscores)")]
pub struct InvalidPlayerId(pub String);

impl PlayerId {
    const PREFIX: &str = "RINCON_";

    /// Validate a player id.
    ///
    /// Ids end up in callback paths and request lines, so anything but ASCII letters, digits and
    /// `_` after the prefix is refused.
    ///
    /// # Errors
    ///
    /// [`InvalidPlayerId`] when `id` lacks the `RINCON_` prefix or carries other characters.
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

/// A room: the id of its visible player.
///
/// The household only hands out ids it read from the topology; [`RoomId::new`] exists so the UI's
/// tests and fixtures can build a [`HouseholdState`] by hand.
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

/// A `ZoneGroup`'s `ID` attribute, `RINCON_02AABBCC311101400:100000001`.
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

/// A volume, `0..=100`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Volume(u8);

impl Volume {
    pub const MAX: Self = Self(100);

    /// `None` above 100.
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

    /// Add `by`, stopping at 0 and 100.
    #[must_use]
    pub fn saturating_step(self, by: i16) -> Self {
        Self::clamped(i32::from(self.0) + i32::from(by))
    }

    /// The nearest volume to `value`.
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

            /// `None` outside the range.
            #[must_use]
            pub const fn new(value: i8) -> Option<Self> {
                if value >= $min && value <= $max { Some(Self(value)) } else { None }
            }

            #[must_use]
            pub const fn get(self) -> i8 {
                self.0
            }

            /// The nearest value in range.
            #[must_use]
            pub fn clamped(value: i32) -> Self {
                let clamped = value.clamp($min, $max);
                Self(i8::try_from(clamped).unwrap_or(0))
            }
        }
    };
}

ranged_i8!(
    /// Bass, treble and balance, `-10..=10`. Balance is negative to the left.
    Tone,
    -10,
    10
);

ranged_i8!(
    /// Surround level and sub gain, `-15..=15`.
    Level,
    -15,
    15
);

/// A speaker model, from the player's device description.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Model {
    Five,
    OneSl,
    Playbar,
    Play1,
    Sub,
    /// Any other model, by its `modelNumber` and `displayName`.
    Other {
        number: String,
        name: String,
    },
}

impl Model {
    /// Recognise a model by its `displayName` (`Five`), else its `modelNumber` (`S24`).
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

    /// The name the Sonos app prints: `Five`, `One SL`, `Playbar`, `Play:1`, `Sub`.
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

/// Everything the UI draws from, published as one value after every batch of changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HouseholdState {
    pub phase: Phase,
    /// A search for the household runs: at launch, after [`Command::Rediscover`], or because it
    /// may have moved (the Mac slept or changed networks, or every room went unreachable). While
    /// `Ready` the rooms stay as they were until a household answers.
    ///
    /// [`Command::Rediscover`]: crate::Command::Rediscover
    pub searching: bool,
    pub events: Events,
    /// Visible rooms in tray order: groups together, groups by coordinator name, members by name.
    pub rooms: Vec<Room>,
    pub groups: Vec<Group>,
    /// Controls with a write pending or in flight.
    pub busy: BTreeSet<ControlKey>,
    /// Joins and leaves sent but not yet seen in the topology.
    pub membership: BTreeMap<RoomId, MembershipChange>,
}

impl HouseholdState {
    /// The state before anything was found, with the first search running.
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

    /// The group `room` belongs to.
    #[must_use]
    pub fn group_of(&self, room: &RoomId) -> Option<&Group> {
        self.groups
            .iter()
            .find(|group| group.members.contains(room))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    /// Looking for a player; nothing answered yet.
    Discovering,
    /// Nothing answered within the discovery time-out.
    NoneFound,
    /// The topology and a first read of every room are in.
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Events {
    /// Subscribed, waiting for the first NOTIFY.
    Starting,
    /// NOTIFYs arrive; nothing is polled.
    Live,
    /// No NOTIFY arrived within 3 s of subscribing (usually the macOS firewall); state is polled.
    Polling,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MembershipChange {
    /// Joining the group of `to`.
    Joining {
        to: RoomId,
    },
    Leaving,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    pub id: RoomId,
    pub name: String,
    pub makeup: Makeup,
    pub reach: Reach,
    /// `None` until the first read or event lands.
    pub rendering: Option<Rendering>,
}

impl Room {
    /// The tray's name order: without case, the id breaking ties so the order is total.
    #[must_use]
    pub fn cmp_by_name(&self, other: &Self) -> std::cmp::Ordering {
        crate::plan::by_name((&self.name, &self.id), (&other.name, &other.id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Ok,
    /// Two requests in a row failed to connect or timed out; probed every 5 s, then every 30 s.
    Unreachable {
        since: SystemTime,
    },
}

/// What is in a room, from the topology and each player's description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Makeup {
    pub main: Model,
    /// A stereo pair (`LF,LF` + `RF,RF`).
    pub pair: bool,
    /// Home-theatre satellites (`LR`, `RR`), by model and count.
    pub surrounds: Option<(Model, u8)>,
    /// `:SW` in the room's channel map.
    pub sub: bool,
}

impl Makeup {
    /// `Playbar + 2 Play:1`, `2 Five + Sub`, `One SL`.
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
    /// Stereo pairs only; derived from the LF and RF channel volumes.
    pub balance: Option<Tone>,
    /// The player reports `NightMode` (home-theatre primaries only).
    pub home_theatre: Option<HomeTheatre>,
    /// The room's map has `:SW`. Never inferred from `GetEQ`, which answers everywhere.
    pub sub: Option<SubSettings>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HomeTheatre {
    pub night: bool,
    /// Speech enhancement (`DialogLevel` above 0).
    pub speech: bool,
    pub surround: bool,
    /// `SurroundLevel`, used while the source is TV.
    pub surround_tv: Level,
    /// `MusicSurroundLevel`, used for everything else.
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
    /// Visible rooms, coordinator first, then by name.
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
    /// From `r:CurrentValidPlayModes`. When only polled, derived from the source (a queue: all; else none).
    pub valid: ValidModes,
    pub crossfade: bool,
    pub sleep: Option<SleepTimer>,
}

impl Transport {
    /// Whether the group plays; `Transitioning` (buffering) counts.
    #[must_use]
    pub const fn is_playing(&self) -> bool {
        crate::plan::is_playing(self.state)
    }

    /// What play/pause does (pause, else stop, a playing group; play one that is not), as the
    /// source's actions allow; `None` when it offers neither (a playing TV).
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

/// The coordinator's `CurrentTransportActions`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(clippy::struct_excessive_bools, reason = "one flag per action token")]
pub struct Actions {
    pub play: bool,
    pub pause: bool,
    pub stop: bool,
    pub next: bool,
    pub previous: bool,
}

/// What is playing. For radio `title` is the station and `artist` the stream text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
}

/// Shuffle and repeat, which Sonos keeps in one `PlayMode` value.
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

/// Which play-mode controls the source accepts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per play-mode token"
)]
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

/// Where the group's audio comes from, by the `AVTransportURI` scheme.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Tv(TvInput),
    LineIn,
    Spotify,
    AirPlay,
    Queue,
    Radio,
    /// An unrecognised source, by its URI scheme (`x-file-cifs`).
    Other(String),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TvInput {
    Optical,
    Hdmi,
}

/// A running sleep timer; re-read when `SleepTimerGeneration` changes and every 60 s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SleepTimer {
    pub ends_at: SystemTime,
    pub generation: u32,
}
