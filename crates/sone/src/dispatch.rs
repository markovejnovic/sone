use std::time::Instant;

use sone_kit::vm::{Control, Digit, Direction, Gesture, Intent, Page, RoomKey};
use sone_sonos::{
    Actions, Command, ControlKey, Eq, HouseholdState, MembershipChange, Notice, Overlay, Room,
    RoomId, Shown, Source, Target, TransportOp, Volume, VolumeChange, VolumeStep,
};

use crate::{
    here::{Here, current_room, is_offline, plays, tray_group},
    present::{Now, room_key, rooms, unpausable},
    ui_state::{Burst, Entry, UiState},
};

/// What an intent may read and change.
#[derive(Debug)]
pub struct Desk<'a> {
    pub state: &'a HouseholdState,
    pub overlay: &'a mut Overlay,
    pub ui: &'a mut UiState,
    pub now: &'a Now,
}

pub fn dispatch(intent: Intent, desk: Desk<'_>) -> Vec<Command> {
    let Desk { state, ui, now, .. } = &desk;
    let (state, at) = (*state, now.instant);
    match intent {
        Intent::SelectRoom(key) => {
            let room = state.rooms.iter().find(|room| room_key(&room.id) == key);
            select(desk.ui, room);
        }
        Intent::StepRoom(direction) => {
            let room = room_beside(state, ui, direction);
            select(desk.ui, room);
        }
        Intent::RoomAt(index) => select(desk.ui, state.rooms.get(index)),
        Intent::Back => back(desk.ui),
        Intent::Digit(digit) => type_digit(desk.ui, digit, at),
        Intent::DeleteDigit => delete_digit(desk.ui, at),
        Intent::StartEntry => desk.ui.entry = Some(Entry::new(at)),
        Intent::ToggleMember(key) => return desk.toggle_member(&key),
        Intent::JoinRoom { room, to } => return desk.join_room(&room, &to),
        Intent::LeaveRoom(room) => return desk.leave_room(&room),
        Intent::ToggleAll => return desk.toggle_all(),
        Intent::RoomVolume(key, gesture) => return desk.room_volume(&key, gesture),
        Intent::RoomVolumeStep(key, by) => return desk.step_room_volume(&key, by),
        Intent::ToggleRoomMute(key) => return desk.toggle_room_mute(&key),
        Intent::SearchAgain => return vec![Command::Rediscover],
        Intent::PauseAll => return vec![Command::PauseAll],
        Intent::TogglePage(page) => return desk.edit(|edit| edit.toggle_page(page)),
        Intent::PlayPause => return desk.edit(Edit::play_pause),
        Intent::Previous => {
            return desk.edit(|edit| edit.skip(Actions::PREVIOUS, TransportOp::Previous));
        }
        Intent::Next => return desk.edit(|edit| edit.skip(Actions::NEXT, TransportOp::Next)),
        Intent::VolumeStep(by) => return desk.edit(|edit| edit.step_volume(by)),
        Intent::Volume(gesture) => return desk.edit(|edit| edit.volume(gesture)),
        Intent::CommitEntry => return desk.edit(Edit::commit_entry),
        Intent::ToggleMute => return desk.edit(Edit::toggle_mute),
        Intent::Bass(gesture) => {
            return desk.drag(gesture, |edit, value| {
                edit.set(ControlKey::Bass, value, |room| Command::Bass {
                    room,
                    value,
                })
            });
        }
        Intent::Treble(gesture) => {
            return desk.drag(gesture, |edit, value| {
                edit.set(ControlKey::Treble, value, |room| Command::Treble {
                    room,
                    value,
                })
            });
        }
        Intent::Balance(gesture) => {
            return desk.drag(gesture, |edit, value| {
                edit.set(ControlKey::Balance, value, |room| Command::Balance {
                    room,
                    value,
                })
            });
        }
        Intent::Loudness(on) => {
            return desk.edit(|edit| {
                edit.set(ControlKey::Loudness, on, |room| Command::Loudness {
                    room,
                    on,
                })
            });
        }
        Intent::Night(on) => {
            return desk.edit(|edit| edit.eq(ControlKey::Night, on, Eq::Night(on)));
        }
        Intent::Speech(on) => {
            return desk.edit(|edit| edit.eq(ControlKey::Speech, on, Eq::Speech(on)));
        }
        Intent::Surround(on) => {
            return desk.edit(|edit| edit.eq(ControlKey::Surround, on, Eq::Surround(on)));
        }
        Intent::Sub(on) => return desk.edit(|edit| edit.eq(ControlKey::Sub, on, Eq::Sub(on))),
        Intent::SurroundLevel(gesture) => {
            return desk.drag(gesture, |edit, value| {
                let eq = Eq::SurroundLevel(edit.here.surround_target(), value);
                edit.eq(ControlKey::SurroundLevel, value, eq)
            });
        }
        Intent::SubLevel(gesture) => {
            return desk.drag(gesture, |edit, value| {
                edit.eq(ControlKey::SubGain, value, Eq::SubGain(value))
            });
        }
    }
    Vec::new()
}

impl<'a> Desk<'a> {
    /// Edits the current room; without one that answers, nothing happens.
    fn edit(self, change: impl FnOnce(&mut Edit<'a>) -> Vec<Command>) -> Vec<Command> {
        let Some(here) = Here::current(self.state, self.ui).filter(|here| !here.offline()) else {
            return Vec::new();
        };
        change(&mut Edit {
            here,
            state: self.state,
            overlay: self.overlay,
            ui: self.ui,
            now: self.now,
        })
    }

    fn toggle_member(self, key: &RoomKey) -> Vec<Command> {
        let Some(here) = Here::current(self.state, self.ui).filter(|here| !here.offline()) else {
            return Vec::new();
        };
        let Some(room) = answering(self.state, key) else {
            return Vec::new();
        };
        if tray_group(self.state, &here.room.id) == tray_group(self.state, &room.id) {
            self.leave_room(key)
        } else {
            self.join_room(key, &room_key(&here.room.id))
        }
    }

    fn join_room(self, room: &RoomKey, to: &RoomKey) -> Vec<Command> {
        let state = self.state;
        let (Some(room), Some(to)) = (answering(state, room), answering(state, to)) else {
            return Vec::new();
        };
        let target = tray_group(state, &to.id);
        let source_group = tray_group(state, &room.id);
        if source_group == target {
            return Vec::new();
        }
        // Joining a playing coordinator to a stopped room replaces its
        // stream with silence. Bring the idle rooms to the music instead.
        // Dragging a follower still moves just that room out of its group.
        let source = Here::of(state, room);
        let splitting = state.membership.get(target) == Some(&MembershipChange::Leaving);
        let restoring = splitting && source.holds(target);
        let keep_playing = source.playing() && (splitting || !plays(state, target));
        if !state.membership.contains_key(&room.id)
            && *source_group == room.id
            && (restoring || keep_playing)
        {
            let idle = state
                .rooms
                .iter()
                .filter(|r| tray_group(state, &r.id) == target);
            if idle.clone().any(is_offline) {
                return Vec::new();
            }
            select(self.ui, Some(room));
            return idle
                .map(|idle| Command::Join {
                    room: idle.id.clone(),
                    to: room.id.clone(),
                })
                .collect();
        }
        select(self.ui, Some(to));
        vec![Command::Join {
            room: room.id.clone(),
            to: target.clone(),
        }]
    }

    fn leave_room(self, key: &RoomKey) -> Vec<Command> {
        let state = self.state;
        let Some(room) = answering(state, key) else {
            return Vec::new();
        };
        let lead = tray_group(state, &room.id);
        let mut others = state
            .rooms
            .iter()
            .filter(|other| other.id != room.id && tray_group(state, &other.id) == lead);
        let Some(first) = others.next() else {
            return Vec::new();
        };
        // Keep the selection with the rooms still playing together.
        if current_room(state, self.ui).is_some_and(|selected| selected.id == room.id) {
            select(
                self.ui,
                if *lead == room.id {
                    Some(first)
                } else {
                    state.room(lead)
                },
            );
        }
        // Pulling either end of a pair apart can undo an unconfirmed join.
        let moving = if *lead == room.id
            && others.next().is_none()
            && matches!(
                state.membership.get(&first.id),
                Some(MembershipChange::Joining { .. })
            ) {
            first
        } else {
            room
        };
        vec![Command::Leave {
            room: moving.id.clone(),
        }]
    }

    fn toggle_all(self) -> Vec<Command> {
        let Some(here) = Here::current(self.state, self.ui).filter(|here| !here.offline()) else {
            return Vec::new();
        };
        if !self.state.rooms.iter().all(|room| here.holds(&room.id)) {
            // A remembered selection can be idle when another room is playing.
            let mut playing = self.state.groups.iter().filter(|group| {
                group
                    .transport
                    .as_ref()
                    .is_some_and(sone_sonos::Transport::is_playing)
            });
            if !here.playing()
                && let Some(group) = playing.next()
                && playing.next().is_none()
                && let Some(lead) = self.state.room(&group.coordinator)
                && !is_offline(lead)
            {
                select(self.ui, Some(lead));
                return vec![Command::GroupAll {
                    to: lead.id.clone(),
                }];
            }
            return vec![Command::GroupAll { to: here.id() }];
        }
        // Each group's coordinator keeps playing, so the selection stays on it.
        self.ui.selected = Some(here.coordinator());
        vec![Command::UngroupAll]
    }

    fn room_volume(self, key: &RoomKey, gesture: Gesture<Volume>) -> Vec<Command> {
        let Some(room) = answering(self.state, key) else {
            return Vec::new();
        };
        let Gesture::Set(volume) = gesture else {
            // The group's ratios change with its rooms', so its next change snapshots them again.
            self.ui.burst = None;
            return Vec::new();
        };
        let id = room.id.clone();
        self.write_room_volume(id, volume, VolumeChange::Set(volume))
    }

    fn step_room_volume(self, key: &RoomKey, by: VolumeStep) -> Vec<Command> {
        let Some((room, rendering)) =
            answering(self.state, key).and_then(|room| Some((room, room.rendering.as_ref()?)))
        else {
            return Vec::new();
        };
        let id = room.id.clone();
        let from = self.overlay.shown(
            &ControlKey::Volume(id.clone()),
            rendering.volume,
            &self.state.busy,
            self.now.instant,
        );
        self.write_room_volume(id, from.saturating_step(by), VolumeChange::Step(by))
    }

    fn write_room_volume(self, room: RoomId, to: Volume, change: VolumeChange) -> Vec<Command> {
        self.ui.burst = None;
        self.overlay
            .set(ControlKey::Volume(room.clone()), to, self.now.instant);
        vec![Command::Volume {
            target: Target::Room(room),
            change,
        }]
    }

    fn toggle_room_mute(self, key: &RoomKey) -> Vec<Command> {
        let Some((room, rendering)) =
            answering(self.state, key).and_then(|room| Some((room, room.rendering.as_ref()?)))
        else {
            return Vec::new();
        };
        let id = room.id.clone();
        let control = ControlKey::Mute(id.clone());
        let on = !self
            .overlay
            .shown(&control, rendering.mute, &self.state.busy, self.now.instant);
        self.overlay.set(control, on, self.now.instant);
        vec![Command::Mute {
            target: Target::Room(id),
            on,
        }]
    }

    fn drag<T>(
        self,
        gesture: Gesture<T>,
        change: impl FnOnce(&mut Edit<'a>, T) -> Vec<Command>,
    ) -> Vec<Command> {
        match gesture {
            Gesture::Set(value) => self.edit(|edit| change(edit, value)),
            Gesture::Begin | Gesture::End => Vec::new(),
        }
    }
}

pub fn on_fault(control: &ControlKey, room: &RoomId, desk: Desk<'_>) {
    let Desk {
        state,
        overlay,
        ui,
        now,
    } = desk;
    overlay.clear(control);
    if matches!(control, ControlKey::GroupVolume(_)) {
        ui.burst = None;
    }
    let name = state
        .room(room)
        .map_or_else(|| "A room".to_owned(), |room| room.name.clone());
    if let Some(flashed) = flashed(control) {
        ui.flash(flashed, now.instant);
    }
    ui.say(format!("{name} didn’t respond"), now.instant);
}

pub fn on_notice(notice: &Notice, state: &HouseholdState, ui: &mut UiState, now: &Now) {
    let message = match notice {
        Notice::PausedAll { paused, skipped } => paused_all(paused, skipped, state),
        Notice::Grouped { .. } | Notice::Ungrouped => return,
    };
    ui.say(message, now.instant);
}

fn paused_all(paused: &[RoomId], skipped: &[RoomId], state: &HouseholdState) -> String {
    let tv = skipped
        .iter()
        .filter_map(|room| state.group_of(room)?.transport.as_ref())
        .any(|transport| matches!(transport.source, Source::Tv(_)));
    let unpaused = if tv {
        "TV can’t be paused".to_owned()
    } else {
        let names: Vec<&str> = skipped
            .iter()
            .filter_map(|room| Some(state.room(room)?.name.as_str()))
            .collect();
        format!("{} can’t be paused", names.join(", "))
    };
    match (paused.len(), skipped.is_empty()) {
        (0, true) => "Nothing is playing".to_owned(),
        (0, false) => unpaused,
        (n, true) => format!("Paused {}", rooms(n)),
        (n, false) => format!("Paused {}, {unpaused}", rooms(n)),
    }
}

const fn flashed(control: &ControlKey) -> Option<Control> {
    Some(match control {
        ControlKey::Bass(_) => Control::Bass,
        ControlKey::Treble(_) => Control::Treble,
        ControlKey::Balance(_) => Control::Balance,
        ControlKey::Loudness(_) => Control::Loudness,
        ControlKey::Night(_) => Control::Night,
        ControlKey::Speech(_) => Control::Speech,
        ControlKey::Surround(_) => Control::Surround,
        ControlKey::SurroundLevel(_) => Control::SurroundLevel,
        ControlKey::Sub(_) => Control::Sub,
        ControlKey::SubGain(_) => Control::SubLevel,
        ControlKey::Volume(_)
        | ControlKey::GroupVolume(_)
        | ControlKey::Mute(_)
        | ControlKey::GroupMute(_)
        | ControlKey::Transport(_)
        | ControlKey::PlayMode(_)
        | ControlKey::Crossfade(_)
        | ControlKey::Sleep(_)
        | ControlKey::Membership(_) => return None,
    })
}

/// The room `key` stands for, unless it has stopped answering.
fn answering<'a>(state: &'a HouseholdState, key: &RoomKey) -> Option<&'a Room> {
    state
        .rooms
        .iter()
        .find(|room| room_key(&room.id) == *key)
        .filter(|room| !is_offline(room))
}

fn select(ui: &mut UiState, room: Option<&Room>) {
    let Some(room) = room else {
        return;
    };
    if ui.selected.as_ref() != Some(&room.id) {
        ui.entry = None;
    }
    ui.selected = Some(room.id.clone());
}

fn room_beside<'a>(
    state: &'a HouseholdState,
    ui: &UiState,
    direction: Direction,
) -> Option<&'a Room> {
    let count = state.rooms.len();
    let current = current_room(state, ui)?;
    let at = state.rooms.iter().position(|room| room.id == current.id)?;
    state.rooms.get(match direction {
        Direction::Next => (at + 1) % count,
        Direction::Previous => (at + count - 1) % count,
    })
}

fn type_digit(ui: &mut UiState, digit: Digit, now: Instant) {
    ui.entry
        .get_or_insert_with(|| Entry::new(now))
        .push(digit, now);
}

fn delete_digit(ui: &mut UiState, now: Instant) {
    ui.entry = ui.entry.take().and_then(|entry| entry.pop(now));
}

fn back(ui: &mut UiState) {
    if ui.entry.take().is_some() {
        return;
    }
    ui.page = Page::Keypad;
}

struct Edit<'a> {
    here: Here<'a>,
    state: &'a HouseholdState,
    overlay: &'a mut Overlay,
    ui: &'a mut UiState,
    now: &'a Now,
}

impl Edit<'_> {
    fn toggle_page(&mut self, page: Page) -> Vec<Command> {
        self.ui.page = if self.ui.page == page {
            Page::Keypad
        } else {
            page
        };
        Vec::new()
    }

    /// Shows `value` at once and asks the room for it.
    fn set(
        &mut self,
        key: fn(RoomId) -> ControlKey,
        value: impl Into<Shown>,
        command: impl FnOnce(RoomId) -> Command,
    ) -> Vec<Command> {
        let room = self.here.id();
        self.show(key(room.clone()), value);
        vec![command(room)]
    }

    fn show(&mut self, key: ControlKey, value: impl Into<Shown>) {
        self.overlay.set(key, value, self.now.instant);
    }

    fn shown<T: Into<Shown> + TryFrom<Shown>>(&self, key: &ControlKey, confirmed: T) -> T {
        self.overlay
            .shown(key, confirmed, &self.state.busy, self.now.instant)
    }

    fn eq(
        &mut self,
        key: fn(RoomId) -> ControlKey,
        value: impl Into<Shown>,
        eq: Eq,
    ) -> Vec<Command> {
        self.set(key, value, |room| Command::Eq { room, eq })
    }

    fn play_pause(&mut self) -> Vec<Command> {
        let Some(transport) = self.here.transport() else {
            return Vec::new();
        };
        if let Some(message) = unpausable(transport) {
            self.ui.say(message, self.now.instant);
            return Vec::new();
        }
        if transport.play_pause().is_none() {
            return Vec::new();
        }
        vec![Command::Transport {
            room: self.here.id(),
            op: TransportOp::PlayPause,
        }]
    }

    fn skip(&self, needs: Actions, op: TransportOp) -> Vec<Command> {
        let offered = self
            .here
            .transport()
            .is_some_and(|transport| transport.actions.contains(needs));
        if !offered {
            return Vec::new();
        }
        vec![Command::Transport {
            room: self.here.id(),
            op,
        }]
    }

    fn shown_volume(&self) -> Option<Volume> {
        let confirmed = self.here.confirmed_volume()?;
        Some(self.shown(&self.here.volume_key(), confirmed))
    }

    fn step_volume(&mut self, by: VolumeStep) -> Vec<Command> {
        let Some(from) = self.shown_volume() else {
            return Vec::new();
        };
        self.write_volume(Some(from), from.saturating_step(by), VolumeChange::Step(by))
    }

    fn volume(&mut self, gesture: Gesture<Volume>) -> Vec<Command> {
        match gesture {
            Gesture::Begin => {
                self.ui.entry = None;
                self.ui.burst = None;
                Vec::new()
            }
            Gesture::End => Vec::new(),
            Gesture::Set(value) => self.set_volume(value),
        }
    }

    fn set_volume(&mut self, volume: Volume) -> Vec<Command> {
        let from = self.shown_volume();
        self.write_volume(from, volume, VolumeChange::Set(volume))
    }

    fn write_volume(
        &mut self,
        from: Option<Volume>,
        to: Volume,
        change: VolumeChange,
    ) -> Vec<Command> {
        self.ui.entry = None;
        self.show(self.here.volume_key(), to);
        let write = |change| Command::Volume {
            target: self.here.target(),
            change,
        };
        if !self.here.grouped() {
            return vec![write(change)];
        }
        let coordinator = self.here.coordinator();
        let snapshot = !self.ui.in_burst(&coordinator, self.now.instant)
            && from.is_none_or(|from| from.into_inner() > 0);
        self.ui.burst = Some(Burst {
            coordinator,
            last: self.now.instant,
        });
        if !snapshot {
            return vec![write(change)];
        }
        vec![
            Command::GroupVolumeDragStart {
                room: self.here.id(),
            },
            write(VolumeChange::Set(to)),
        ]
    }

    fn commit_entry(&mut self) -> Vec<Command> {
        let Some(entry) = self.ui.entry.take() else {
            return Vec::new();
        };
        entry
            .volume()
            .map_or_else(Vec::new, |volume| self.set_volume(volume))
    }

    fn toggle_mute(&mut self) -> Vec<Command> {
        let Some(confirmed) = self.here.confirmed_mute() else {
            return Vec::new();
        };
        let key = self.here.mute_key();
        let shown = self.shown(&key, confirmed);
        self.ui.entry = None;
        self.show(key, !shown);
        vec![Command::Mute {
            target: self.here.target(),
            on: !shown,
        }]
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rstest::rstest;
    use sone_sonos::{Level, Reach, SurroundTarget, Target, Tone};

    use super::*;
    use crate::{
        present::{
            present,
            tests::{BEDROOM, KITCHEN, LIVING_ROOM, grouped, household, id, noon, now, ui},
        },
        ui_state::GROUP_BURST,
    };

    fn volume(value: u8) -> Volume {
        Volume::try_new(value).unwrap()
    }

    fn digit(value: u8) -> Intent {
        Intent::Digit(Digit::try_new(value).unwrap())
    }

    const fn desk<'a>(
        state: &'a HouseholdState,
        overlay: &'a mut Overlay,
        ui: &'a mut UiState,
        now: &'a Now,
    ) -> Desk<'a> {
        Desk {
            state,
            overlay,
            ui,
            now,
        }
    }

    fn run(state: &HouseholdState, selected: &str, intents: Vec<Intent>) -> Vec<Command> {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(selected, &at);
        intents
            .into_iter()
            .flat_map(|intent| dispatch(intent, desk(state, &mut overlay, &mut ui, &at)))
            .collect()
    }

    #[rstest]
    #[case::step_room(LIVING_ROOM, Intent::VolumeStep(VolumeStep(1)), vec![Command::Volume { target: Target::Room(id(LIVING_ROOM)), change: VolumeChange::Step(VolumeStep(1)) }])]
    #[case::drag_room(LIVING_ROOM, Intent::Volume(Gesture::Set(volume(41))), vec![Command::Volume { target: Target::Room(id(LIVING_ROOM)), change: VolumeChange::Set(volume(41)) }])]
    #[case::drag_begin_alone(LIVING_ROOM, Intent::Volume(Gesture::Begin), vec![])]
    #[case::mute_room(LIVING_ROOM, Intent::ToggleMute, vec![Command::Mute { target: Target::Room(id(LIVING_ROOM)), on: true }])]
    #[case::play_kitchen(KITCHEN, Intent::PlayPause, vec![Command::Transport { room: id(KITCHEN), op: TransportOp::PlayPause }])]
    #[case::play_line_in(BEDROOM, Intent::PlayPause, vec![Command::Transport { room: id(BEDROOM), op: TransportOp::PlayPause }])]
    #[case::tv_cannot_pause(LIVING_ROOM, Intent::PlayPause, vec![])]
    #[case::next_offered(KITCHEN, Intent::Next, vec![Command::Transport { room: id(KITCHEN), op: TransportOp::Next }])]
    #[case::previous_not_offered(BEDROOM, Intent::Previous, vec![])]
    #[case::pause_all(KITCHEN, Intent::PauseAll, vec![Command::PauseAll])]
    #[case::search_again(KITCHEN, Intent::SearchAgain, vec![Command::Rediscover])]
    #[case::bass(LIVING_ROOM, Intent::Bass(Gesture::Set(Tone::clamped(3))), vec![Command::Bass { room: id(LIVING_ROOM), value: Tone::try_new(3).unwrap() }])]
    #[case::treble(LIVING_ROOM, Intent::Treble(Gesture::Set(Tone::clamped(-4))), vec![Command::Treble { room: id(LIVING_ROOM), value: Tone::try_new(-4).unwrap() }])]
    #[case::tone_begin(LIVING_ROOM, Intent::Bass(Gesture::Begin), vec![])]
    #[case::balance(BEDROOM, Intent::Balance(Gesture::Set(Tone::clamped(-3))), vec![Command::Balance { room: id(BEDROOM), value: Tone::try_new(-3).unwrap() }])]
    #[case::loudness(BEDROOM, Intent::Loudness(true), vec![Command::Loudness { room: id(BEDROOM), on: true }])]
    #[case::night(LIVING_ROOM, Intent::Night(false), vec![Command::Eq { room: id(LIVING_ROOM), eq: Eq::Night(false) }])]
    #[case::speech(LIVING_ROOM, Intent::Speech(true), vec![Command::Eq { room: id(LIVING_ROOM), eq: Eq::Speech(true) }])]
    #[case::surround(LIVING_ROOM, Intent::Surround(false), vec![Command::Eq { room: id(LIVING_ROOM), eq: Eq::Surround(false) }])]
    #[case::surround_level_tv(LIVING_ROOM, Intent::SurroundLevel(Gesture::Set(Level::clamped(4))), vec![Command::Eq { room: id(LIVING_ROOM), eq: Eq::SurroundLevel(SurroundTarget::Tv, Level::clamped(4)) }])]
    #[case::sub(BEDROOM, Intent::Sub(false), vec![Command::Eq { room: id(BEDROOM), eq: Eq::Sub(false) }])]
    #[case::sub_level(BEDROOM, Intent::SubLevel(Gesture::Set(Level::clamped(-2))), vec![Command::Eq { room: id(BEDROOM), eq: Eq::SubGain(Level::clamped(-2)) }])]
    #[case::open_sound(LIVING_ROOM, Intent::TogglePage(Page::Sound), vec![])]
    #[case::commit_without_entry(LIVING_ROOM, Intent::CommitEntry, vec![])]
    fn intent_sends_exactly(
        #[case] selected: &str,
        #[case] intent: Intent,
        #[case] expected: Vec<Command>,
    ) {
        assert_eq!(run(&household(), selected, vec![intent]), expected);
    }

    fn snapshot() -> Command {
        Command::GroupVolumeDragStart {
            room: id(LIVING_ROOM),
        }
    }

    fn group_volume(change: VolumeChange) -> Command {
        Command::Volume {
            target: Target::Group(id(LIVING_ROOM)),
            change,
        }
    }

    #[rstest]
    #[case::drag_begin(Intent::Volume(Gesture::Begin), vec![])]
    #[case::drag_end(Intent::Volume(Gesture::End), vec![])]
    #[case::mute(Intent::ToggleMute, vec![Command::Mute { target: Target::Group(id(LIVING_ROOM)), on: true }])]
    fn grouped_intent_sends_exactly(#[case] intent: Intent, #[case] expected: Vec<Command>) {
        assert_eq!(run(&grouped(), LIVING_ROOM, vec![intent]), expected);
    }

    #[rstest]
    #[case::key_steps(vec![Intent::VolumeStep(VolumeStep(-5)), Intent::VolumeStep(VolumeStep(-5))], vec![snapshot(), group_volume(VolumeChange::Set(volume(27))), group_volume(VolumeChange::Step(VolumeStep(-5)))])]
    #[case::ruler_drag(vec![Intent::Volume(Gesture::Begin), Intent::Volume(Gesture::Set(volume(50))), Intent::Volume(Gesture::Set(volume(52))), Intent::Volume(Gesture::End)], vec![snapshot(), group_volume(VolumeChange::Set(volume(50))), group_volume(VolumeChange::Set(volume(52)))])]
    #[case::typed(vec![digit(2), digit(5), Intent::CommitEntry], vec![snapshot(), group_volume(VolumeChange::Set(volume(25)))])]
    #[case::new_drag_mid_burst(vec![Intent::VolumeStep(VolumeStep(1)), Intent::Volume(Gesture::Begin), Intent::Volume(Gesture::Set(volume(40)))], vec![snapshot(), group_volume(VolumeChange::Set(volume(33))), snapshot(), group_volume(VolumeChange::Set(volume(40)))])]
    fn group_volume_bursts_snapshot_once(
        #[case] intents: Vec<Intent>,
        #[case] expected: Vec<Command>,
    ) {
        assert_eq!(run(&grouped(), LIVING_ROOM, intents), expected);
    }

    #[rstest]
    fn group_at_zero_keeps_the_ratios_it_had() {
        let mut state = grouped();
        state.groups[1].volume = Volume::try_new(0).ok();
        assert_eq!(
            run(&state, LIVING_ROOM, vec![Intent::VolumeStep(VolumeStep(1))]),
            [group_volume(VolumeChange::Step(VolumeStep(1)))]
        );
    }

    #[rstest]
    #[case::quiet_since(GROUP_BURST, true)]
    #[case::moments_later(Duration::from_millis(300), false)]
    fn group_volume_burst_ends_after_a_pause(#[case] after: Duration, #[case] snapshots: bool) {
        let at = now();
        let later = Now {
            instant: at.instant + after,
            ..now()
        };
        let state = grouped();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        dispatch(
            Intent::VolumeStep(VolumeStep(1)),
            desk(&state, &mut overlay, &mut ui, &at),
        );
        let commands = dispatch(
            Intent::VolumeStep(VolumeStep(1)),
            desk(&state, &mut overlay, &mut ui, &later),
        );
        assert_eq!(commands.contains(&snapshot()), snapshots, "{commands:?}");
    }

    #[rstest]
    fn failed_group_write_snapshots_again() {
        let at = now();
        let state = grouped();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        dispatch(
            Intent::VolumeStep(VolumeStep(1)),
            desk(&state, &mut overlay, &mut ui, &at),
        );
        let control = ControlKey::GroupVolume(id(LIVING_ROOM));
        on_fault(
            &control,
            &id(LIVING_ROOM),
            desk(&state, &mut overlay, &mut ui, &at),
        );
        let commands = dispatch(
            Intent::VolumeStep(VolumeStep(1)),
            desk(&state, &mut overlay, &mut ui, &at),
        );
        assert_eq!(commands.first(), Some(&snapshot()));
    }

    #[rstest]
    #[case::step(Intent::VolumeStep(VolumeStep(1)))]
    #[case::drag_begin(Intent::Volume(Gesture::Begin))]
    #[case::drag(Intent::Volume(Gesture::Set(volume(30))))]
    #[case::mute(Intent::ToggleMute)]
    fn volume_change_ends_typing(#[case] intent: Intent) {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        for intent in [Intent::StartEntry, digit(4), intent] {
            dispatch(intent, desk(&household(), &mut overlay, &mut ui, &at));
        }
        assert_eq!(ui.entry, None);
    }

    #[rstest]
    #[case::forty_one(vec![4, 1], 41)]
    #[case::clamped(vec![1, 2, 5], 100)]
    #[case::fourth_digit_ignored(vec![3, 0, 0, 7], 100)]
    #[case::zero(vec![0], 0)]
    fn typed_volume_is_one_clamped_set(#[case] digits: Vec<u8>, #[case] expected: u8) {
        let intents = digits
            .into_iter()
            .map(digit)
            .chain([Intent::CommitEntry])
            .collect();
        assert_eq!(
            run(&household(), LIVING_ROOM, intents),
            [Command::Volume {
                target: Target::Room(id(LIVING_ROOM)),
                change: VolumeChange::Set(volume(expected)),
            }]
        );
    }

    #[rstest]
    fn steps_add_to_the_shown_volume_before_any_echo() {
        let at = now();
        let state = household();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        for _ in 0..10 {
            dispatch(
                Intent::VolumeStep(VolumeStep(1)),
                desk(&state, &mut overlay, &mut ui, &at),
            );
        }
        assert_eq!(
            overlay.get(&ControlKey::Volume(id(LIVING_ROOM))),
            Some(Shown::Volume(volume(50)))
        );
    }

    #[rstest]
    #[case::room_volume(household(), Intent::VolumeStep(VolumeStep(3)), Some(43), false)]
    #[case::group_volume(grouped(), Intent::VolumeStep(VolumeStep(3)), Some(35), false)]
    #[case::room_mute(household(), Intent::ToggleMute, Some(40), true)]
    #[case::group_mute(grouped(), Intent::ToggleMute, Some(32), true)]
    fn write_shows_in_the_next_frame(
        #[case] state: HouseholdState,
        #[case] intent: Intent,
        #[case] value: Option<u8>,
        #[case] muted: bool,
    ) {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        dispatch(intent, desk(&state, &mut overlay, &mut ui, &at));
        let current = present(&state, &overlay, &ui, &at).current.unwrap();
        assert_eq!(
            (current.volume.value, current.muted),
            (value.map(volume), muted)
        );
    }

    #[rstest]
    fn space_on_tv_explains_instead_of_sending() {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        let commands = dispatch(
            Intent::PlayPause,
            desk(&household(), &mut overlay, &mut ui, &at),
        );
        assert_eq!(commands, []);
        assert_eq!(
            ui.message(at.instant).map(AsRef::as_ref),
            Some("TV can’t be paused, use Mute (M)")
        );
    }

    #[rstest]
    #[case::next(Direction::Next, BEDROOM)]
    #[case::previous(Direction::Previous, KITCHEN)]
    fn room_steps_wrap_in_tray_order(#[case] direction: Direction, #[case] expected: &str) {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        dispatch(
            Intent::StepRoom(direction),
            desk(&household(), &mut overlay, &mut ui, &at),
        );
        assert_eq!(ui.selected, Some(id(expected)));
    }

    #[rstest]
    fn escape_cancels_typing_then_page() {
        let at = now();
        let state = household();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        for intent in [Intent::TogglePage(Page::Sound), digit(3)] {
            dispatch(intent, desk(&state, &mut overlay, &mut ui, &at));
        }
        let mut back = || {
            dispatch(Intent::Back, desk(&state, &mut overlay, &mut ui, &at));
            (ui.entry.is_some(), ui.page)
        };
        assert_eq!(back(), (false, Page::Sound));
        assert_eq!(back(), (false, Page::Keypad));
    }

    #[rstest]
    fn offline_room_takes_no_commands() {
        let mut state = household();
        state.rooms[1].reach = Reach::Unreachable { since: noon() };
        assert_eq!(
            run(
                &state,
                KITCHEN,
                vec![Intent::VolumeStep(VolumeStep(1)), Intent::PlayPause]
            ),
            []
        );
    }

    #[rstest]
    #[case::volume(ControlKey::Volume(id(KITCHEN)), "Kitchen didn’t respond", None)]
    #[case::group_volume(ControlKey::GroupVolume(id(KITCHEN)), "Kitchen didn’t respond", None)]
    #[case::mute(ControlKey::Mute(id(BEDROOM)), "Bedroom didn’t respond", None)]
    #[case::night(
        ControlKey::Night(id(LIVING_ROOM)),
        "Living Room didn’t respond",
        Some(Control::Night)
    )]
    fn fault_snaps_back_and_says_what_failed(
        #[case] control: ControlKey,
        #[case] message: &str,
        #[case] flashed: Option<Control>,
    ) {
        let at = now();
        let state = household();
        let mut overlay = Overlay::default();
        overlay.set(control.clone(), volume(60), at.instant);
        let mut ui = ui(KITCHEN, &at);
        on_fault(
            &control,
            control.room(),
            desk(&state, &mut overlay, &mut ui, &at),
        );
        assert_eq!(overlay.get(&control), None);
        let flashes: Vec<Control> = ui.flashes.iter().map(|flash| flash.control).collect();
        assert_eq!(flashes, flashed.into_iter().collect::<Vec<_>>());
        assert_eq!(ui.message(at.instant).map(AsRef::as_ref), Some(message));
    }

    #[rstest]
    #[case::two_paused(vec![BEDROOM, KITCHEN], vec![], "Paused 2 rooms")]
    #[case::tv_skipped(vec![BEDROOM, KITCHEN], vec![LIVING_ROOM], "Paused 2 rooms, TV can’t be paused")]
    #[case::nothing(vec![], vec![], "Nothing is playing")]
    fn pause_all_reports_what_it_did(
        #[case] paused: Vec<&str>,
        #[case] skipped: Vec<&str>,
        #[case] message: &str,
    ) {
        let at = now();
        let mut ui = ui(LIVING_ROOM, &at);
        let notice = Notice::PausedAll {
            paused: paused.into_iter().map(id).collect(),
            skipped: skipped.into_iter().map(id).collect(),
        };
        on_notice(&notice, &household(), &mut ui, &at);
        assert_eq!(ui.message(at.instant).map(AsRef::as_ref), Some(message));
    }

    #[test]
    fn drop_selects_the_receiver_and_skips_unavailable_or_already_joined_rooms() {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(BEDROOM, &at);
        let join = Intent::JoinRoom {
            room: key(KITCHEN),
            to: key(LIVING_ROOM),
        };
        let mut drop_on = |state: &HouseholdState| {
            dispatch(join.clone(), desk(state, &mut overlay, &mut ui, &at))
        };
        assert_eq!(drop_on(&grouped()), []);
        let mut state = household();
        state.membership.insert(
            id(KITCHEN),
            MembershipChange::Joining {
                to: id(LIVING_ROOM),
            },
        );
        assert_eq!(drop_on(&state), []);
        state.membership.clear();
        state.rooms[1].reach = Reach::Unreachable { since: noon() };
        assert_eq!(drop_on(&state), []);
        assert_eq!(ui.selected, Some(id(BEDROOM)));
        assert_eq!(
            dispatch(join, desk(&household(), &mut overlay, &mut ui, &at)),
            [Command::Join {
                room: id(KITCHEN),
                to: id(LIVING_ROOM)
            }]
        );
        assert_eq!(ui.selected, Some(id(LIVING_ROOM)));
    }

    #[test]
    fn quick_regroup_uses_the_cards_even_before_the_speaker_confirms() {
        let mut state = grouped();
        state
            .membership
            .insert(id(KITCHEN), MembershipChange::Leaving);
        for (room, to) in [(KITCHEN, LIVING_ROOM), (LIVING_ROOM, KITCHEN)] {
            let drop = Intent::JoinRoom {
                room: key(room),
                to: key(to),
            };
            assert_eq!(
                run(&state, LIVING_ROOM, vec![drop]),
                [Command::Join {
                    room: id(KITCHEN),
                    to: id(LIVING_ROOM)
                }]
            );
        }
        let mut state = household();
        state.membership.insert(
            id(KITCHEN),
            MembershipChange::Joining {
                to: id(LIVING_ROOM),
            },
        );
        assert_eq!(
            run(&state, LIVING_ROOM, vec![Intent::LeaveRoom(key(KITCHEN))]),
            [Command::Leave { room: id(KITCHEN) }]
        );
    }

    #[test]
    fn quick_regroup_preserves_the_music_when_the_leader_was_pulled_out() {
        let mut state = grouped();
        state
            .membership
            .insert(id(LIVING_ROOM), MembershipChange::Leaving);
        let drop = Intent::JoinRoom {
            room: key(KITCHEN),
            to: key(LIVING_ROOM),
        };
        assert_eq!(
            run(&state, KITCHEN, vec![drop]),
            [Command::Join {
                room: id(LIVING_ROOM),
                to: id(KITCHEN)
            }]
        );
    }

    fn key(raw: &str) -> RoomKey {
        room_key(&id(raw))
    }

    #[rstest]
    #[case::detached_is_never_rejoined(household(), Intent::LeaveRoom(key(KITCHEN)), vec![])]
    #[case::no_self_drop(household(), Intent::JoinRoom { room: key(KITCHEN), to: key(KITCHEN) }, vec![])]
    #[case::moving_one_room(grouped(), Intent::JoinRoom { room: key(KITCHEN), to: key(BEDROOM) }, vec![Command::Join { room: id(KITCHEN), to: id(BEDROOM) }])]
    #[case::adds_the_room(grouped(), Intent::ToggleMember(key(BEDROOM)), vec![Command::Join { room: id(BEDROOM), to: id(LIVING_ROOM) }])]
    #[case::takes_the_room_out(grouped(), Intent::ToggleMember(key(KITCHEN)), vec![Command::Leave { room: id(KITCHEN) }])]
    #[case::alone_stays_alone(household(), Intent::ToggleMember(key(LIVING_ROOM)), vec![])]
    #[case::everything_groups(grouped(), Intent::ToggleAll, vec![Command::GroupAll { to: id(LIVING_ROOM) }])]
    #[case::room_mute(grouped(), Intent::ToggleRoomMute(key(KITCHEN)), vec![Command::Mute { target: Target::Room(id(KITCHEN)), on: true }])]
    #[case::room_step(grouped(), Intent::RoomVolumeStep(key(KITCHEN), VolumeStep(1)), vec![Command::Volume { target: Target::Room(id(KITCHEN)), change: VolumeChange::Step(VolumeStep(1)) }])]
    #[case::room_volume(grouped(), Intent::RoomVolume(key(KITCHEN), Gesture::Set(volume(18))), vec![Command::Volume { target: Target::Room(id(KITCHEN)), change: VolumeChange::Set(volume(18)) }])]
    fn tile_intent_sends_exactly(
        #[case] state: HouseholdState,
        #[case] intent: Intent,
        #[case] expected: Vec<Command>,
    ) {
        assert_eq!(run(&state, LIVING_ROOM, vec![intent]), expected);
    }

    #[rstest]
    #[case::pull_the_lead_out(LIVING_ROOM, Intent::LeaveRoom(key(LIVING_ROOM)), KITCHEN)]
    #[case::another_group_changes(BEDROOM, Intent::LeaveRoom(key(LIVING_ROOM)), BEDROOM)]
    #[case::the_lead_leaves(LIVING_ROOM, Intent::ToggleMember(key(LIVING_ROOM)), KITCHEN)]
    #[case::a_follower_leaves(KITCHEN, Intent::ToggleMember(key(KITCHEN)), LIVING_ROOM)]
    #[case::another_room_leaves(LIVING_ROOM, Intent::ToggleMember(key(KITCHEN)), LIVING_ROOM)]
    fn selection_stays_with_the_music(
        #[case] selected: &str,
        #[case] intent: Intent,
        #[case] then: &str,
    ) {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(selected, &at);
        dispatch(intent, desk(&grouped(), &mut overlay, &mut ui, &at));
        assert_eq!(ui.selected, Some(id(then)));
    }

    #[test]
    fn a_room_volume_makes_the_next_group_change_snapshot_again() {
        let step = || Intent::VolumeStep(VolumeStep(1));
        let commands = run(
            &grouped(),
            LIVING_ROOM,
            vec![
                step(),
                Intent::RoomVolume(key(KITCHEN), Gesture::Set(volume(10))),
                step(),
            ],
        );
        let snapshots = commands.iter().filter(|c| **c == snapshot()).count();
        assert_eq!(snapshots, 2, "{commands:?}");
    }

    #[test]
    fn everything_grouped_parts_again() {
        let mut state = grouped();
        let bedroom = id(BEDROOM);
        state.groups.retain(|group| group.coordinator != bedroom);
        state.groups[0].members.push(bedroom);
        assert_eq!(
            run(&state, LIVING_ROOM, vec![Intent::ToggleAll]),
            [Command::UngroupAll]
        );
    }
}
