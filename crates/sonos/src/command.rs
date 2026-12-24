use std::sync::Arc;
use std::time::Duration;

use ureq::http::StatusCode;

use crate::model::{HouseholdState, Level, PlayMode, RoomId, Tone, Volume, VolumeStep};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Transport {
        room: RoomId,
        op: TransportOp,
    },
    Volume {
        target: Target,
        change: VolumeChange,
    },
    Mute {
        target: Target,
        on: bool,
    },
    GroupVolumeDragStart {
        room: RoomId,
    },
    Bass {
        room: RoomId,
        value: Tone,
    },
    Treble {
        room: RoomId,
        value: Tone,
    },
    Balance {
        room: RoomId,
        value: Tone,
    },
    Loudness {
        room: RoomId,
        on: bool,
    },
    Eq {
        room: RoomId,
        eq: Eq,
    },
    PlayMode {
        room: RoomId,
        mode: PlayMode,
    },
    Crossfade {
        room: RoomId,
        on: bool,
    },
    Sleep {
        room: RoomId,
        set: SleepSet,
    },
    Join {
        room: RoomId,
        to: RoomId,
    },
    Leave {
        room: RoomId,
    },
    GroupAll {
        to: RoomId,
    },
    UngroupAll,
    PauseAll,
    Rediscover,
    Resync,
    Activity(Activity),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Room(RoomId),
    Group(RoomId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VolumeChange {
    Set(Volume),
    Step(VolumeStep),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransportOp {
    PlayPause,
    Previous,
    Next,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Eq {
    Night(bool),
    Speech(bool),
    Surround(bool),
    SurroundLevel(SurroundTarget, Level),
    Sub(bool),
    SubGain(Level),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurroundTarget {
    Tv,
    Music,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SleepSet {
    For(Duration),
    Extend(Duration),
    Off,
}

/// How closely the window is watched, least first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Activity {
    Hidden,
    Visible,
    Key,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    State(Arc<HouseholdState>),
    Fault {
        control: ControlKey,
        room: RoomId,
        fault: Fault,
    },
    Notice(Notice),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fault {
    Unreachable,
    Refused(Refusal),
    TimedOut,
    NotApplied,
}

/// Why a player said no.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refusal {
    Upnp(UpnpCode),
    /// The answer named no `UPnP` error.
    Http(StatusCode),
}

/// The `errorCode` of a `UPnP` fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UpnpCode(pub u16);

impl UpnpCode {
    /// A player answers this to a question about hardware it does not have.
    pub const INVALID_ARGS: Self = Self(402);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    PausedAll {
        paused: Vec<RoomId>,
        skipped: Vec<RoomId>,
    },
    Grouped {
        rooms: usize,
    },
    Ungrouped,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ControlKey {
    Volume(RoomId),
    GroupVolume(RoomId),
    Mute(RoomId),
    GroupMute(RoomId),
    Bass(RoomId),
    Treble(RoomId),
    Balance(RoomId),
    Loudness(RoomId),
    Night(RoomId),
    Speech(RoomId),
    Surround(RoomId),
    SurroundLevel(RoomId),
    Sub(RoomId),
    SubGain(RoomId),
    PlayMode(RoomId),
    Crossfade(RoomId),
    Sleep(RoomId),
    Transport(RoomId),
    Membership(RoomId),
}

impl ControlKey {
    #[must_use]
    pub const fn room(&self) -> &RoomId {
        match self {
            Self::Volume(room)
            | Self::GroupVolume(room)
            | Self::Mute(room)
            | Self::GroupMute(room)
            | Self::Bass(room)
            | Self::Treble(room)
            | Self::Balance(room)
            | Self::Loudness(room)
            | Self::Night(room)
            | Self::Speech(room)
            | Self::Surround(room)
            | Self::SurroundLevel(room)
            | Self::Sub(room)
            | Self::SubGain(room)
            | Self::PlayMode(room)
            | Self::Crossfade(room)
            | Self::Sleep(room)
            | Self::Transport(room)
            | Self::Membership(room) => room,
        }
    }
}
