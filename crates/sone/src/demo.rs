//! A local household for trying the remote without speakers.
//! No Household handle, network writes or saved room selection.
use std::time::Instant;

use jiff::tz::TimeZone;
use sone_kit::vm::{Intent, Vm};
use sone_sonos::{
    Actions, Command, ControlKey, Group, GroupId, HouseholdState, Overlay, RoomId, Source, Target,
    Track, Transport, TransportOp, TransportState, Volume, VolumeChange,
};

use crate::{
    dispatch::{Desk, dispatch},
    present::{Now, present},
    scenes::{self, LIVING_ROOM, SKIP},
    ui_state::UiState,
};

const TRACKS: [&str; 3] = ["Harbour Lights", "Low Tide", "Sunday Drive"];

pub struct Demo {
    state: HouseholdState,
    ui: UiState,
    overlay: Overlay,
    // No speaker will confirm the optimistic controls. Keep the sample clock
    // fixed so the normal presenter retains edits until the demo is closed.
    now: Now,
}

impl Demo {
    pub fn new() -> Self {
        let now = Now {
            instant: Instant::now(),
            zone: TimeZone::system(),
        };
        let mut state = scenes::household();
        for group in &mut state.groups {
            if let Some(player) = &mut group.transport {
                player.actions = Actions::PLAY | Actions::PAUSE;
                if player.source != Source::LineIn {
                    player.source = Source::Queue;
                    player.actions |= SKIP;
                    player.track = Some(track(usize::from(!player.is_playing())));
                }
            }
        }
        Self {
            state,
            ui: scenes::ui(LIVING_ROOM, &now),
            overlay: Overlay::default(),
            now,
        }
    }

    pub fn vm(&self) -> Vm {
        present(&self.state, &self.overlay, &self.ui, &self.now)
    }

    pub fn input(&mut self, intent: Intent) {
        let commands = dispatch(
            intent,
            Desk {
                state: &self.state,
                overlay: &mut self.overlay,
                ui: &mut self.ui,
                now: &self.now,
            },
        );
        for command in commands {
            self.apply(command);
        }
    }

    /// Does what the speakers would. Sound settings stay in the overlay, which never expires here.
    fn apply(&mut self, command: Command) {
        match command {
            Command::Transport { room, op } => {
                if let Some(player) = self
                    .state
                    .groups
                    .iter_mut()
                    .find(|group| group.members.contains(&room))
                    .and_then(|group| group.transport.as_mut())
                {
                    playback(player, op);
                }
            }
            Command::PauseAll => {
                for group in &mut self.state.groups {
                    if let Some(player) = &mut group.transport {
                        player.state = TransportState::Paused;
                    }
                }
            }
            Command::Join { room, to } => self.join(&room, &to),
            Command::Leave { room } => self.leave(&room),
            Command::GroupAll { to } => {
                for room in self.room_ids() {
                    self.join(&room, &to);
                }
            }
            Command::UngroupAll => {
                for room in self.room_ids() {
                    let follows = self
                        .state
                        .group_of(&room)
                        .is_some_and(|group| group.coordinator != room);
                    if follows {
                        self.leave(&room);
                    }
                }
            }
            Command::Volume { target, change } => self.turn(&target, change),
            Command::Mute { target, on } => self.mute(&target, on),
            Command::GroupVolumeDragStart { .. }
            | Command::Bass { .. }
            | Command::Treble { .. }
            | Command::Balance { .. }
            | Command::Loudness { .. }
            | Command::Eq { .. }
            | Command::PlayMode { .. }
            | Command::Crossfade { .. }
            | Command::Sleep { .. }
            | Command::Rediscover
            | Command::Resync
            | Command::Activity(_) => {}
        }
    }

    fn room_ids(&self) -> Vec<RoomId> {
        self.state
            .rooms
            .iter()
            .map(|room| room.id.clone())
            .collect()
    }

    fn join(&mut self, room: &RoomId, to: &RoomId) {
        if self
            .state
            .group_of(to)
            .is_some_and(|group| group.members.contains(room))
        {
            return;
        }
        self.remove(room);
        if let Some(group) = self
            .state
            .groups
            .iter_mut()
            .find(|group| group.members.contains(to))
        {
            group.members.push(room.clone());
            group.mute = Some(false);
        }
        self.settle();
    }

    /// Takes `room` out on its own, paused, while the rooms it left carry on.
    fn leave(&mut self, room: &RoomId) {
        let Some(old) = self.state.group_of(room).cloned() else {
            return;
        };
        if old.members.len() < 2 {
            return;
        }
        self.remove(room);
        let mut transport = old.transport;
        if let Some(player) = &mut transport {
            player.state = TransportState::Paused;
        }
        self.state.groups.push(Group {
            id: GroupId::new(format!("{room}:1")),
            coordinator: room.clone(),
            members: vec![room.clone()],
            volume: None,
            mute: Some(false),
            transport,
        });
        self.settle();
    }

    fn remove(&mut self, room: &RoomId) {
        for group in &mut self.state.groups {
            group.members.retain(|member| member != room);
            if group.coordinator == *room
                && let Some(next) = group.members.first()
            {
                group.coordinator = next.clone();
            }
        }
        self.state.groups.retain(|group| !group.members.is_empty());
    }

    /// Averages each group's volume and keeps its rooms side by side in the tray.
    fn settle(&mut self) {
        for at in 0..self.state.groups.len() {
            self.average(at);
        }
        let state = &self.state;
        let mut order: Vec<_> = state
            .rooms
            .iter()
            .map(|room| {
                let lead = state.group_of(&room.id).map(|group| &group.coordinator);
                let lead_name = lead
                    .and_then(|id| state.room(id))
                    .map(|lead| lead.name.clone());
                let key = (lead_name, lead != Some(&room.id), room.name.clone());
                (key, room.id.clone())
            })
            .collect();
        order.sort();
        self.state.rooms.sort_by_key(|room| {
            order
                .iter()
                .position(|(_, id)| *id == room.id)
                .unwrap_or(usize::MAX)
        });
    }

    fn average(&mut self, at: usize) {
        let (mut sum, mut count) = (0u32, 0u32);
        for member in &self.state.groups[at].members {
            if let Some(rendering) = self.state.room(member).and_then(|r| r.rendering.as_ref()) {
                sum += u32::from(rendering.volume.into_inner());
                count += 1;
            }
        }
        let group = &mut self.state.groups[at];
        group.volume = (count > 0)
            .then(|| Volume::clamped(i32::try_from((sum + count / 2) / count).unwrap_or(0)));
        self.overlay
            .clear(&ControlKey::GroupVolume(group.coordinator.clone()));
    }

    fn turn(&mut self, target: &Target, change: VolumeChange) {
        let turned = |from: Volume| match change {
            VolumeChange::Set(volume) => volume,
            VolumeChange::Step(by) => from.saturating_step(by),
        };
        match target {
            Target::Room(id) => {
                for room in &mut self.state.rooms {
                    if room.id == *id
                        && let Some(rendering) = &mut room.rendering
                    {
                        rendering.volume = turned(rendering.volume);
                        self.overlay.clear(&ControlKey::Volume(id.clone()));
                    }
                }
                self.settle();
            }
            Target::Group(id) => {
                let Some(group) = self.state.group_of(id).cloned() else {
                    return;
                };
                let Some(from) = group.volume else { return };
                let to = turned(from);
                // Each room keeps its share of the group's volume.
                for room in &mut self.state.rooms {
                    if group.members.contains(&room.id)
                        && let Some(rendering) = &mut room.rendering
                    {
                        let volume = i32::from(rendering.volume.into_inner());
                        let from = i32::from(from.into_inner());
                        let to = i32::from(to.into_inner());
                        rendering.volume = Volume::clamped(if from == 0 {
                            to
                        } else {
                            (volume * to + from / 2) / from
                        });
                        self.overlay.clear(&ControlKey::Volume(room.id.clone()));
                    }
                }
                if let Some(held) = self.state.groups.iter_mut().find(|g| g.id == group.id) {
                    held.volume = Some(to);
                }
                self.overlay
                    .clear(&ControlKey::GroupVolume(group.coordinator));
            }
        }
    }

    fn mute(&mut self, target: &Target, on: bool) {
        let (rooms, key) = match target {
            Target::Room(id) => (vec![id.clone()], ControlKey::Mute(id.clone())),
            Target::Group(id) => {
                let Some(group) = self
                    .state
                    .groups
                    .iter_mut()
                    .find(|group| group.members.contains(id))
                else {
                    return;
                };
                group.mute = Some(on);
                (
                    group.members.clone(),
                    ControlKey::GroupMute(group.coordinator.clone()),
                )
            }
        };
        self.overlay.clear(&key);
        for room in &mut self.state.rooms {
            if rooms.contains(&room.id)
                && let Some(rendering) = &mut room.rendering
            {
                rendering.mute = on;
                self.overlay.clear(&ControlKey::Mute(room.id.clone()));
            }
        }
    }
}

fn track(index: usize) -> Track {
    Track {
        title: TRACKS[index].into(),
        artist: Some("The Quiet Hours".into()),
        album: None,
    }
}

fn playback(player: &mut Transport, op: TransportOp) {
    match op {
        TransportOp::PlayPause => {
            player.state = if player.is_playing() {
                TransportState::Paused
            } else {
                TransportState::Playing
            };
        }
        TransportOp::Previous | TransportOp::Next => {
            let Some(current) = &player.track else { return };
            let pos = TRACKS
                .iter()
                .position(|&name| name == current.title)
                .unwrap_or_default();
            let step = if op == TransportOp::Next {
                1
            } else {
                TRACKS.len() - 1
            };
            player.track = Some(track((pos + step) % TRACKS.len()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sone_kit::vm::{Center, Gesture, Member, Page};
    use sone_sonos::{Level, Volume};

    use crate::present::room_key;

    #[test]
    fn transport_and_room_settings_are_local_to_the_demo() {
        let mut demo = Demo::new();
        let initial = demo.vm().current;
        demo.input(Intent::PlayPause);
        demo.input(Intent::Next);
        assert_ne!(
            demo.vm().current.as_ref().map(|c| &c.line),
            initial.as_ref().map(|c| &c.line)
        );
        assert_eq!(
            demo.vm().current.map(|c| c.transport.center),
            Some(Center::Play)
        );
        demo.input(Intent::Previous);
        demo.input(Intent::PlayPause);
        assert_eq!(demo.vm().current, initial);
        demo.input(Intent::Volume(Gesture::Set(Volume::clamped(17))));
        demo.input(Intent::ToggleMute);
        demo.input(Intent::RoomAt(0));
        demo.input(Intent::TogglePage(Page::Sound));
        demo.input(Intent::SubLevel(Gesture::Set(Level::clamped(4))));
        assert_eq!(demo.vm().page, Page::Sound);
        assert_eq!(
            demo.vm().current.and_then(|c| c.sound.sub).map(|s| s.level),
            Some(Level::clamped(4))
        );
        demo.input(Intent::RoomAt(2));
        assert!(
            demo.vm()
                .current
                .is_some_and(|c| c.muted && c.volume.value == Some(Volume::clamped(17)))
        );
        assert_eq!(Demo::new().vm().current, initial);
    }

    fn ticked(demo: &Demo) -> Vec<String> {
        demo.vm()
            .rooms
            .into_iter()
            .flat_map(|sheet| sheet.rooms)
            .filter(|row| matches!(row.member, Member::In { .. }))
            .map(|row| row.name.to_string())
            .collect()
    }

    fn room_volumes(demo: &Demo) -> Vec<u8> {
        demo.state
            .rooms
            .iter()
            .filter_map(|room| Some(room.rendering.as_ref()?.volume.into_inner()))
            .collect()
    }

    #[test]
    fn rooms_group_and_part_in_the_demo() {
        let mut demo = Demo::new();
        demo.input(Intent::ToggleRooms);
        demo.input(Intent::GroupAll);
        assert_eq!(ticked(&demo), ["Bedroom", "Kitchen", "Living Room"]);
        assert_eq!(demo.vm().bracket, Some(0..3));

        let before = room_volumes(&demo);
        demo.input(Intent::Volume(Gesture::Set(Volume::clamped(10))));
        let after = room_volumes(&demo);
        assert!(
            before.iter().zip(&after).all(|(was, is)| is < was),
            "{before:?} then {after:?}"
        );

        let kitchen = room_key(&scenes::id(scenes::KITCHEN));
        demo.input(Intent::ToggleMember(kitchen));
        assert_eq!(ticked(&demo), ["Bedroom", "Living Room"]);
        demo.input(Intent::UngroupAll);
        assert_eq!(ticked(&demo), ["Living Room"]);
    }
}
