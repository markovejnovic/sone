//! The current room as both [`crate::present`] and [`crate::dispatch`] see it, and the household
//! rules both apply to it.
//!
//! [`Here`] is the one definition of whether a room is grouped, who `-`, `+` and `MUTE` act on,
//! and which overlay key its volume and mute go by. Dispatch builds one per intent and the
//! presenter one per frame, so the key a write sets is the key the next frame reads.
//! What a group playing means, and what play/pause does, are dial-sonos's
//! ([`Transport::is_playing`], [`Transport::play_pause`]).

use dial_sonos::{
    ControlKey, Group, HouseholdState, Reach, Rendering, Room, RoomId, Source, SurroundTarget,
    Target, Transport, Volume,
};

use crate::ui_state::UiState;

/// The room the screen shows: the one the user picked while it exists, else the first playing
/// room, else the first in tray order.
#[must_use]
pub fn current_room<'a>(state: &'a HouseholdState, ui: &UiState) -> Option<&'a Room> {
    ui.selected
        .as_ref()
        .and_then(|id| state.room(id))
        .or_else(|| state.rooms.iter().find(|room| plays(state, &room.id)))
        .or_else(|| state.rooms.first())
}

/// Whether `room`'s group is playing.
#[must_use]
pub fn plays(state: &HouseholdState, room: &RoomId) -> bool {
    state
        .group_of(room)
        .and_then(|group| group.transport.as_ref())
        .is_some_and(Transport::is_playing)
}

/// A room, its group, and what its controls go by.
#[derive(Debug)]
pub struct Here<'a> {
    pub room: &'a Room,
    pub group: Option<&'a Group>,
    /// The other members, in the group's order (coordinator first, then by name).
    pub others: Vec<&'a Room>,
}

impl<'a> Here<'a> {
    /// The room the screen shows ([`current_room`]), if there is one.
    #[must_use]
    pub fn current(state: &'a HouseholdState, ui: &UiState) -> Option<Self> {
        current_room(state, ui).map(|room| Self::of(state, room))
    }

    #[must_use]
    pub fn of(state: &'a HouseholdState, room: &'a Room) -> Self {
        let group = state.group_of(&room.id);
        let others = group.map_or_else(Vec::new, |group| {
            group
                .members
                .iter()
                .filter(|member| **member != room.id)
                .filter_map(|member| state.room(member))
                .collect()
        });
        Self {
            room,
            group,
            others,
        }
    }

    /// How many rooms play together, this one included.
    #[must_use]
    pub fn size(&self) -> usize {
        self.group.map_or(1, |group| group.members.len())
    }

    /// Two or more rooms play together: the numeral, `-`, `+` and `MUTE` act on the group.
    #[must_use]
    pub fn grouped(&self) -> bool {
        self.size() > 1
    }

    #[must_use]
    pub fn id(&self) -> RoomId {
        self.room.id.clone()
    }

    /// What group-scoped overlay keys go by: the group's coordinator, else the room itself.
    #[must_use]
    pub fn coordinator(&self) -> RoomId {
        self.group
            .map_or_else(|| self.id(), |group| group.coordinator.clone())
    }

    #[must_use]
    pub const fn offline(&self) -> bool {
        is_offline(self.room)
    }

    #[must_use]
    pub const fn rendering(&self) -> Option<&'a Rendering> {
        self.room.rendering.as_ref()
    }

    #[must_use]
    pub fn transport(&self) -> Option<&'a Transport> {
        self.group.and_then(|group| group.transport.as_ref())
    }

    #[must_use]
    pub fn source(&self) -> Option<&'a Source> {
        self.transport().map(|transport| &transport.source)
    }

    #[must_use]
    pub fn playing(&self) -> bool {
        self.transport().is_some_and(Transport::is_playing)
    }

    /// Who `-`, `+` and `MUTE` act on.
    #[must_use]
    pub fn target(&self) -> Target {
        if self.grouped() {
            Target::Group(self.id())
        } else {
            Target::Room(self.id())
        }
    }

    /// The overlay key of the volume the numeral shows.
    #[must_use]
    pub fn volume_key(&self) -> ControlKey {
        if self.grouped() {
            ControlKey::GroupVolume(self.coordinator())
        } else {
            ControlKey::Volume(self.id())
        }
    }

    /// The overlay key of the mute `MUTE` shows.
    #[must_use]
    pub fn mute_key(&self) -> ControlKey {
        if self.grouped() {
            ControlKey::GroupMute(self.coordinator())
        } else {
            ControlKey::Mute(self.id())
        }
    }

    /// The device's value under [`Self::volume_key`], once read.
    #[must_use]
    pub fn confirmed_volume(&self) -> Option<Volume> {
        if self.grouped() {
            return self.group.and_then(|group| group.volume);
        }
        self.rendering().map(|rendering| rendering.volume)
    }

    /// The device's value under [`Self::mute_key`], once read.
    #[must_use]
    pub fn confirmed_mute(&self) -> Option<bool> {
        if self.grouped() {
            return self.group.and_then(|group| group.mute);
        }
        self.rendering().map(|rendering| rendering.mute)
    }

    /// The surround level the Sound page shows and writes: the TV one while the source is TV.
    #[must_use]
    pub fn surround_target(&self) -> SurroundTarget {
        match self.source() {
            Some(Source::Tv(_)) => SurroundTarget::Tv,
            Some(
                Source::LineIn
                | Source::Spotify
                | Source::AirPlay
                | Source::Queue
                | Source::Radio
                | Source::Other(_)
                | Source::Nothing,
            )
            | None => SurroundTarget::Music,
        }
    }
}

#[must_use]
pub const fn is_offline(room: &Room) -> bool {
    match room.reach {
        Reach::Ok => false,
        Reach::Unreachable { .. } => true,
    }
}
