//! What the UI asks of the household, and what the household tells the UI.

use std::sync::Arc;
use std::time::Duration;

use crate::model::{HouseholdState, Level, PlayMode, RoomId, Tone, Volume};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Routed to the room's coordinator.
    Transport {
        room: RoomId,
        op: TransportOp,
    },
    Volume {
        target: Target,
        change: Change<Volume>,
    },
    Mute {
        target: Target,
        on: bool,
    },
    /// `SnapshotGroupVolume` once, before the next group-volume write.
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
    /// `to`: any member of the target group.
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
    /// Look for the household again, showing [`crate::Phase::Discovering`] if none was found.
    Rediscover,
    /// The Mac woke or its network changed: look for the household again without a word, then
    /// subscribe afresh and re-read every room. The household notices both by itself within 30 s;
    /// this makes it immediate.
    Resync,
    /// Sets the polling cadence. The window coming forward also checks the route to the
    /// household, and probes once each room not heard from for a minute.
    Activity(Activity),
}

/// Who a volume or mute change is for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Room(RoomId),
    /// Any member; the actor finds the coordinator.
    Group(RoomId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Change<T> {
    Set(T),
    /// Relative to the device's value; steps sent in a burst are summed.
    Step(i16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransportOp {
    /// Pause (or Stop) when playing, Play otherwise, as the source's actions allow.
    PlayPause,
    Previous,
    Next,
}

/// Home-theatre and sub settings, written with `SetEQ`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Eq {
    Night(bool),
    Speech(bool),
    Surround(bool),
    SurroundLevel(SurroundTarget, Level),
    Sub(bool),
    SubGain(Level),
}

/// Which surround level a change writes: `SurroundLevel` for TV, `MusicSurroundLevel` otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SurroundTarget {
    Tv,
    Music,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SleepSet {
    /// Stop playing after this long from now (at most 23:59:59).
    For(Duration),
    /// Add to the running timer's remaining time.
    Extend(Duration),
    Off,
}

/// How visible the app is, which sets how often a household without events is polled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Activity {
    /// The window is key: poll every 2 s.
    Key,
    /// Visible but not key: poll every 10 s.
    Visible,
    /// Hidden or occluded: never poll.
    Hidden,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Update {
    State(Arc<HouseholdState>),
    /// A write failed; the UI drops its optimistic value for `control` and says so.
    Fault {
        control: ControlKey,
        room: RoomId,
        fault: Fault,
    },
    Notice(Notice),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fault {
    /// The player did not accept a connection (two in a row also mark the room unreachable).
    Unreachable,
    /// The player answered with a SOAP fault: its UPnP `errorCode`, or the HTTP status when the
    /// body carries none. 712 is a play mode the source does not support.
    Refused { code: u16 },
    /// No complete answer within the I/O time-out, or an answer that was not HTTP.
    TimedOut,
    /// The change never took effect: a join or leave the topology did not show within 3 s, or a
    /// transport operation the source does not offer.
    NotApplied,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// Room names paused, and room names left playing because their source offers no pause or stop.
    PausedAll {
        paused: Vec<String>,
        skipped: Vec<String>,
    },
    /// Every join of a [`Command::GroupAll`] shows in the topology (or none was needed); `rooms`
    /// is the group's size. Not sent when a join fails: its [`Fault::NotApplied`] says so.
    Grouped { rooms: usize },
    /// Every leave of a [`Command::UngroupAll`] shows in the topology. Not sent when nothing was
    /// grouped, nor when a leave fails.
    Ungrouped,
}

/// One control of one room, the key of busy controls, overlay entries and write slots.
///
/// Group-scoped keys (`GroupVolume`, `GroupMute`, `PlayMode`, `Crossfade`, `Sleep`, `Transport`)
/// carry the coordinator.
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
    /// The room (or, for group-scoped keys, the coordinator) the control belongs to.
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
