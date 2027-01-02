use sone_sonos::{
    ControlKey, Group, HouseholdState, MembershipChange, Reach, Rendering, Room, RoomId, Source,
    SurroundTarget, Target, Transport, Volume,
};

use crate::ui_state::UiState;

#[must_use]
pub fn current_room<'a>(state: &'a HouseholdState, ui: &UiState) -> Option<&'a Room> {
    ui.selected
        .as_ref()
        .and_then(|id| state.room(id))
        .or_else(|| state.rooms.iter().find(|room| plays(state, &room.id)))
        .or_else(|| state.rooms.first())
}

#[must_use]
pub fn plays(state: &HouseholdState, room: &RoomId) -> bool {
    state
        .group_of(room)
        .and_then(|group| group.transport.as_ref())
        .is_some_and(Transport::is_playing)
}

/// The group visible on the cards, including moves still waiting for Sonos.
/// A departing coordinator leaves its other members together.
pub fn tray_group<'a>(state: &'a HouseholdState, room: &'a RoomId) -> &'a RoomId {
    let mut current = room;
    for _ in 0..=state.membership.len() {
        match state.membership.get(current) {
            Some(MembershipChange::Leaving) => return current,
            Some(MembershipChange::Joining { to }) => current = to,
            None => {
                return state
                    .group_of(current)
                    .and_then(|group| {
                        group
                            .members
                            .iter()
                            .find(|id| !state.membership.contains_key(*id))
                    })
                    .unwrap_or(current);
            }
        }
    }
    // A cycle has no stable destination.
    room
}

#[derive(Debug)]
pub struct Here<'a> {
    pub room: &'a Room,
    pub group: Option<&'a Group>,
    pub others: Vec<&'a Room>,
}

impl<'a> Here<'a> {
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

    #[must_use]
    pub fn size(&self) -> usize {
        self.group.map_or(1, |group| group.members.len())
    }

    #[must_use]
    pub fn grouped(&self) -> bool {
        self.size() > 1
    }

    /// Whether `room` plays with this one, or is this one.
    #[must_use]
    pub fn holds(&self, room: &RoomId) -> bool {
        self.room.id == *room || self.group.is_some_and(|group| group.members.contains(room))
    }

    #[must_use]
    pub fn id(&self) -> RoomId {
        self.room.id.clone()
    }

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

    #[must_use]
    pub fn target(&self) -> Target {
        if self.grouped() {
            Target::Group(self.id())
        } else {
            Target::Room(self.id())
        }
    }

    #[must_use]
    pub fn volume_key(&self) -> ControlKey {
        if self.grouped() {
            ControlKey::GroupVolume(self.coordinator())
        } else {
            ControlKey::Volume(self.id())
        }
    }

    #[must_use]
    pub fn mute_key(&self) -> ControlKey {
        if self.grouped() {
            ControlKey::GroupMute(self.coordinator())
        } else {
            ControlKey::Mute(self.id())
        }
    }

    #[must_use]
    pub fn confirmed_volume(&self) -> Option<Volume> {
        if self.grouped() {
            return self.group.and_then(|group| group.volume);
        }
        self.rendering().map(|rendering| rendering.volume)
    }

    #[must_use]
    pub fn confirmed_mute(&self) -> Option<bool> {
        if self.grouped() {
            return self.group.and_then(|group| group.mute);
        }
        self.rendering().map(|rendering| rendering.mute)
    }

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
