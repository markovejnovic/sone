//! What each [`Intent`] does: overlay entries, household [`Command`]s and window state
//! (docs/architecture.md sections 3.2 and 4.5, design.md sections 6-9).
//!
//! Pure like [`crate::present`]: [`dispatch`] mutates only the overlay and the [`UiState`] it is
//! handed and returns the commands for `Root` to send, so every intent's exact commands are
//! unit tests. [`on_fault`] and [`on_notice`] are the way back: a failed write drops its
//! optimistic value, flashes its control and says so.
//!
//! Every user change to a value the household confirms (volume, mute, tone, EQ) goes into the
//! overlay first, so the next frame shows it without a round trip. Transport is never
//! optimistic. dial sends no grouping, play-mode or sleep-timer commands: groups are made in
//! another app, and dial only shows them.

use std::time::Instant;

use dial_kit::vm::{Control, Direction, Gesture, Intent, Page};
use dial_sonos::{
    Change, Command, ControlKey, Eq, HouseholdState, Notice, Overlay, RoomId, Shown, Source, Tone,
    TransportOp, Volume,
};

use crate::{
    here::{Here, current_room},
    present::{Now, room_key, rooms, unpausable},
    ui_state::{Burst, ENTRY_DIGITS, Entry, UiState},
};

/// Applies `intent` to the overlay and `ui`, and returns the commands for the household.
pub fn dispatch(
    intent: Intent,
    state: &HouseholdState,
    overlay: &mut Overlay,
    ui: &mut UiState,
    now: &Now,
) -> Vec<Command> {
    match intent {
        Intent::SelectRoom(key) => {
            if let Some(room) = state.rooms.iter().find(|room| room_key(&room.id) == key) {
                select(ui, &room.id);
            }
            Vec::new()
        }
        Intent::StepRoom(direction) => {
            step_room(state, ui, direction);
            Vec::new()
        }
        Intent::RoomAt(index) => {
            if let Some(room) = state.rooms.get(index) {
                select(ui, &room.id);
            }
            Vec::new()
        }
        Intent::Back => {
            back(ui);
            Vec::new()
        }
        Intent::Digit(digit) => {
            type_digit(ui, digit, now.instant);
            Vec::new()
        }
        Intent::DeleteDigit => {
            delete_digit(ui, now.instant);
            Vec::new()
        }
        Intent::StartEntry => {
            ui.entry = Some(Entry {
                digits: String::new(),
                last_key: now.instant,
            });
            Vec::new()
        }
        Intent::SearchAgain => vec![Command::Rediscover],
        Intent::PauseAll => vec![Command::PauseAll],
        intent => {
            let Some(here) = Here::current(state, ui) else {
                return Vec::new();
            };
            let mut edit = Edit {
                here: &here,
                state,
                overlay,
                ui,
                now,
            };
            edit.apply(&intent)
        }
    }
}

/// Drops the optimistic value of a failed write, flashes its control and says what failed.
pub fn on_fault(
    control: &ControlKey,
    room: &RoomId,
    state: &HouseholdState,
    overlay: &mut Overlay,
    ui: &mut UiState,
    now: &Now,
) {
    overlay.clear(control);
    if matches!(control, ControlKey::GroupVolume(_)) {
        // The failed write may have carried the burst's snapshot; the next one takes it again.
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

/// Puts a household notice on the message line.
pub fn on_notice(notice: &Notice, state: &HouseholdState, ui: &mut UiState, now: &Now) {
    let message = match notice {
        Notice::PausedAll { paused, skipped } => paused_all(paused, skipped, state),
        // Only GROUP ALL and UNGROUP ALL bring these, and dial sends neither.
        Notice::Grouped { .. } | Notice::Ungrouped => return,
    };
    ui.say(message, now.instant);
}

/// `Paused 2 rooms`, `Paused 2 rooms, TV can’t be paused`, `Nothing is playing`.
fn paused_all(paused: &[String], skipped: &[String], state: &HouseholdState) -> String {
    let tv = skipped.iter().any(|name| {
        state
            .rooms
            .iter()
            .filter(|room| room.name == *name)
            .filter_map(|room| state.group_of(&room.id)?.transport.as_ref())
            .any(|transport| matches!(transport.source, Source::Tv(_)))
    });
    let unpaused = if tv {
        "TV can’t be paused".to_owned()
    } else {
        format!("{} can’t be paused", skipped.join(", "))
    };
    match (paused.len(), skipped.is_empty()) {
        (0, true) => "Nothing is playing".to_owned(),
        (0, false) => unpaused,
        (n, true) => format!("Paused {}", rooms(n)),
        (n, false) => format!("Paused {}, {unpaused}", rooms(n)),
    }
}

/// The LED or fader cap that shows `control`, for the flash (design.md section 10), if any.
///
/// The display's numeral, ruler and mute button have neither, nor has the play key, so a failed
/// volume, mute or transport write only snaps back and says so.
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
        // The volume, the mute button and the play key have no LED; dial sends none of the
        // others.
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

fn select(ui: &mut UiState, room: &RoomId) {
    if ui.selected.as_ref() != Some(room) {
        ui.entry = None;
    }
    ui.selected = Some(room.clone());
}

/// The previous or next room in tray order, wrapping.
fn step_room(state: &HouseholdState, ui: &mut UiState, direction: Direction) {
    let count = state.rooms.len();
    if count == 0 {
        return;
    }
    let at = current_room(state, ui)
        .and_then(|current| state.rooms.iter().position(|room| room.id == current.id))
        .unwrap_or(0);
    let next = match direction {
        Direction::Next => (at + 1) % count,
        Direction::Previous => (at + count - 1) % count,
    };
    if let Some(room) = state.rooms.get(next) {
        select(ui, &room.id);
    }
}

/// Types one more digit of a volume; a fourth is ignored.
fn type_digit(ui: &mut UiState, digit: u8, now: Instant) {
    let Some(digit) = char::from_digit(u32::from(digit), 10) else {
        return;
    };
    let entry = ui.entry.get_or_insert_with(|| Entry {
        digits: String::new(),
        last_key: now,
    });
    if entry.digits.len() < ENTRY_DIGITS {
        entry.digits.push(digit);
    }
    entry.last_key = now;
}

/// Removes the last typed digit; removing the only one cancels typing.
fn delete_digit(ui: &mut UiState, now: Instant) {
    let Some(entry) = &mut ui.entry else {
        return;
    };
    entry.digits.pop();
    entry.last_key = now;
    if entry.digits.is_empty() {
        ui.entry = None;
    }
}

/// Esc: cancel typing, else close the page.
fn back(ui: &mut UiState) {
    if ui.entry.take().is_some() {
        return;
    }
    ui.page = Page::Keypad;
}

/// One intent applied to the current room.
struct Edit<'a, 'b> {
    here: &'b Here<'a>,
    state: &'b HouseholdState,
    overlay: &'b mut Overlay,
    ui: &'b mut UiState,
    now: &'b Now,
}

impl Edit<'_, '_> {
    fn apply(&mut self, intent: &Intent) -> Vec<Command> {
        if self.here.offline() {
            return Vec::new();
        }
        let room = self.here.id();
        match *intent {
            Intent::TogglePage(page) => {
                self.ui.page = if self.ui.page == page {
                    Page::Keypad
                } else {
                    page
                };
                Vec::new()
            }
            Intent::PlayPause => self.play_pause(),
            Intent::Previous => self.skip(TransportOp::Previous),
            Intent::Next => self.skip(TransportOp::Next),
            Intent::VolumeStep(by) => self.step_volume(by),
            Intent::Volume(gesture) => self.volume(gesture),
            Intent::CommitEntry => self.commit_entry(),
            Intent::ToggleMute => self.toggle_mute(),
            Intent::Bass(Gesture::Set(value)) => {
                self.tone(ControlKey::Bass(room.clone()), value, |value| {
                    Command::Bass { room, value }
                })
            }
            Intent::Treble(Gesture::Set(value)) => {
                self.tone(ControlKey::Treble(room.clone()), value, |value| {
                    Command::Treble { room, value }
                })
            }
            Intent::Balance(Gesture::Set(value)) => {
                self.tone(ControlKey::Balance(room.clone()), value, |value| {
                    Command::Balance { room, value }
                })
            }
            Intent::Loudness(on) => {
                self.set(ControlKey::Loudness(room.clone()), on);
                vec![Command::Loudness { room, on }]
            }
            Intent::Night(on) => self.eq(ControlKey::Night(room), on, Eq::Night(on)),
            Intent::Speech(on) => self.eq(ControlKey::Speech(room), on, Eq::Speech(on)),
            Intent::Surround(on) => self.eq(ControlKey::Surround(room), on, Eq::Surround(on)),
            Intent::Sub(on) => self.eq(ControlKey::Sub(room), on, Eq::Sub(on)),
            Intent::SurroundLevel(Gesture::Set(value)) => {
                let level = dial_sonos::Level::clamped(i32::from(value));
                let eq = Eq::SurroundLevel(self.here.surround_target(), level);
                self.eq(ControlKey::SurroundLevel(room), level, eq)
            }
            Intent::SubLevel(Gesture::Set(value)) => {
                let level = dial_sonos::Level::clamped(i32::from(value));
                self.eq(ControlKey::SubGain(room), level, Eq::SubGain(level))
            }
            Intent::Bass(Gesture::Begin | Gesture::End)
            | Intent::Treble(Gesture::Begin | Gesture::End)
            | Intent::Balance(Gesture::Begin | Gesture::End)
            | Intent::SurroundLevel(Gesture::Begin | Gesture::End)
            | Intent::SubLevel(Gesture::Begin | Gesture::End)
            | Intent::Digit(_)
            | Intent::DeleteDigit
            | Intent::StartEntry
            | Intent::SelectRoom(_)
            | Intent::StepRoom(_)
            | Intent::RoomAt(_)
            | Intent::Back
            | Intent::SearchAgain
            | Intent::PauseAll => Vec::new(),
        }
    }

    fn set(&mut self, key: ControlKey, value: impl Into<Shown>) {
        self.overlay.set(key, value, self.now.instant);
    }

    /// `key`'s value as drawn, for a change to start from.
    fn shown<T: Into<Shown> + TryFrom<Shown>>(&self, key: &ControlKey, confirmed: T) -> T {
        self.overlay
            .shown(key, confirmed, &self.state.busy, self.now.instant)
    }

    /// Bass, treble or balance: shown at once, written with `command`.
    fn tone(
        &mut self,
        key: ControlKey,
        value: i8,
        command: impl FnOnce(Tone) -> Command,
    ) -> Vec<Command> {
        let value = Tone::clamped(i32::from(value));
        self.set(key, value);
        vec![command(value)]
    }

    fn eq(&mut self, key: ControlKey, value: impl Into<Shown>, eq: Eq) -> Vec<Command> {
        self.set(key, value);
        vec![Command::Eq {
            room: self.here.id(),
            eq,
        }]
    }

    /// Play or pause the group, as the centre key would; a source that offers neither pause nor
    /// stop says so instead.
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

    fn skip(&self, op: TransportOp) -> Vec<Command> {
        let offered = self.here.transport().is_some_and(|transport| match op {
            TransportOp::Previous => transport.actions.previous,
            TransportOp::Next => transport.actions.next,
            TransportOp::PlayPause => false,
        });
        if !offered {
            return Vec::new();
        }
        vec![Command::Transport {
            room: self.here.id(),
            op,
        }]
    }

    /// The volume as drawn, for steps to add to.
    fn shown_volume(&self) -> Option<Volume> {
        let confirmed = self.here.confirmed_volume()?;
        Some(self.shown(&self.here.volume_key(), confirmed))
    }

    fn step_volume(&mut self, by: i16) -> Vec<Command> {
        let Some(from) = self.shown_volume() else {
            return Vec::new();
        };
        self.write_volume(Some(from), from.saturating_step(by), Change::Step(by))
    }

    fn volume(&mut self, gesture: Gesture<u8>) -> Vec<Command> {
        match gesture {
            // A new gesture snapshots the members again, with its first move: a press that
            // never moves writes nothing.
            Gesture::Begin => {
                self.ui.entry = None;
                self.ui.burst = None;
                Vec::new()
            }
            Gesture::End => Vec::new(),
            Gesture::Set(value) => self.set_volume(Volume::clamped(i32::from(value))),
        }
    }

    fn set_volume(&mut self, volume: Volume) -> Vec<Command> {
        let from = self.shown_volume();
        self.write_volume(from, volume, Change::Set(volume))
    }

    /// Shows `to` at once and sends `change` to the room, or to the group when grouped; any
    /// change to the volume ends a typed one.
    ///
    /// The group scales its members by the ratios of the last `SnapshotGroupVolume`, so each
    /// burst of group writes snapshots them first, unless the group is at 0 and has no ratios
    /// left to record (the snapshot from before it went down still holds them).
    fn write_volume(
        &mut self,
        from: Option<Volume>,
        to: Volume,
        change: Change<Volume>,
    ) -> Vec<Command> {
        self.ui.entry = None;
        self.set(self.here.volume_key(), to);
        let write = |change| Command::Volume {
            target: self.here.target(),
            change,
        };
        if !self.here.grouped() {
            return vec![write(change)];
        }
        let coordinator = self.here.coordinator();
        let snapshot = !self.ui.in_burst(&coordinator, self.now.instant)
            && from.is_none_or(|from| from.get() > 0);
        self.ui.burst = Some(Burst {
            coordinator,
            last: self.now.instant,
        });
        if !snapshot {
            return vec![write(change)];
        }
        // dial-sonos sends the snapshot only in front of a `SetGroupVolume`, so the burst's
        // first write sets the volume its step would reach.
        vec![
            Command::GroupVolumeDragStart {
                room: self.here.id(),
            },
            write(Change::Set(to)),
        ]
    }

    /// Return: one `Set` of the typed volume, clamped to 100.
    fn commit_entry(&mut self) -> Vec<Command> {
        let Some(entry) = self.ui.entry.take() else {
            return Vec::new();
        };
        let Ok(typed) = entry.digits.parse::<i32>() else {
            return Vec::new();
        };
        self.set_volume(Volume::clamped(typed))
    }

    fn toggle_mute(&mut self) -> Vec<Command> {
        let Some(confirmed) = self.here.confirmed_mute() else {
            return Vec::new();
        };
        let key = self.here.mute_key();
        let shown = self.shown(&key, confirmed);
        self.ui.entry = None;
        self.set(key, !shown);
        vec![Command::Mute {
            target: self.here.target(),
            on: !shown,
        }]
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "hand-made states and their assertions")]
mod tests {
    use std::time::Duration;

    use dial_sonos::{Reach, SurroundTarget, Target};
    use rstest::rstest;

    use super::*;
    use crate::{
        present::{
            present,
            tests::{BEDROOM, KITCHEN, LIVING_ROOM, grouped, household, id, noon, now, ui},
        },
        ui_state::GROUP_BURST,
    };

    fn volume(value: u8) -> Volume {
        Volume::new(value).unwrap()
    }

    fn run(state: &HouseholdState, selected: &str, intents: Vec<Intent>) -> Vec<Command> {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(selected, &at);
        intents
            .into_iter()
            .flat_map(|intent| dispatch(intent, state, &mut overlay, &mut ui, &at))
            .collect()
    }

    #[rstest]
    #[case::step_room(LIVING_ROOM, Intent::VolumeStep(1), vec![Command::Volume { target: Target::Room(id(LIVING_ROOM)), change: Change::Step(1) }])]
    #[case::drag_room(LIVING_ROOM, Intent::Volume(Gesture::Set(41)), vec![Command::Volume { target: Target::Room(id(LIVING_ROOM)), change: Change::Set(volume(41)) }])]
    #[case::drag_begin_alone(LIVING_ROOM, Intent::Volume(Gesture::Begin), vec![])]
    #[case::mute_room(LIVING_ROOM, Intent::ToggleMute, vec![Command::Mute { target: Target::Room(id(LIVING_ROOM)), on: true }])]
    #[case::play_kitchen(KITCHEN, Intent::PlayPause, vec![Command::Transport { room: id(KITCHEN), op: TransportOp::PlayPause }])]
    #[case::play_line_in(BEDROOM, Intent::PlayPause, vec![Command::Transport { room: id(BEDROOM), op: TransportOp::PlayPause }])]
    #[case::tv_cannot_pause(LIVING_ROOM, Intent::PlayPause, vec![])]
    #[case::next_offered(KITCHEN, Intent::Next, vec![Command::Transport { room: id(KITCHEN), op: TransportOp::Next }])]
    #[case::previous_not_offered(BEDROOM, Intent::Previous, vec![])]
    #[case::pause_all(KITCHEN, Intent::PauseAll, vec![Command::PauseAll])]
    #[case::search_again(KITCHEN, Intent::SearchAgain, vec![Command::Rediscover])]
    #[case::bass(LIVING_ROOM, Intent::Bass(Gesture::Set(3)), vec![Command::Bass { room: id(LIVING_ROOM), value: Tone::new(3).unwrap() }])]
    #[case::treble(LIVING_ROOM, Intent::Treble(Gesture::Set(-4)), vec![Command::Treble { room: id(LIVING_ROOM), value: Tone::new(-4).unwrap() }])]
    #[case::tone_begin(LIVING_ROOM, Intent::Bass(Gesture::Begin), vec![])]
    #[case::balance(BEDROOM, Intent::Balance(Gesture::Set(-3)), vec![Command::Balance { room: id(BEDROOM), value: Tone::new(-3).unwrap() }])]
    #[case::loudness(BEDROOM, Intent::Loudness(true), vec![Command::Loudness { room: id(BEDROOM), on: true }])]
    #[case::night(LIVING_ROOM, Intent::Night(false), vec![Command::Eq { room: id(LIVING_ROOM), eq: Eq::Night(false) }])]
    #[case::speech(LIVING_ROOM, Intent::Speech(true), vec![Command::Eq { room: id(LIVING_ROOM), eq: Eq::Speech(true) }])]
    #[case::surround(LIVING_ROOM, Intent::Surround(false), vec![Command::Eq { room: id(LIVING_ROOM), eq: Eq::Surround(false) }])]
    #[case::surround_level_tv(LIVING_ROOM, Intent::SurroundLevel(Gesture::Set(4)), vec![Command::Eq { room: id(LIVING_ROOM), eq: Eq::SurroundLevel(SurroundTarget::Tv, dial_sonos::Level::new(4).unwrap()) }])]
    #[case::sub(BEDROOM, Intent::Sub(false), vec![Command::Eq { room: id(BEDROOM), eq: Eq::Sub(false) }])]
    #[case::sub_level(BEDROOM, Intent::SubLevel(Gesture::Set(-2)), vec![Command::Eq { room: id(BEDROOM), eq: Eq::SubGain(dial_sonos::Level::new(-2).unwrap()) }])]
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

    fn group_volume(change: Change<Volume>) -> Command {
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

    /// Sonos scales a group's members by the ratios of the last `SnapshotGroupVolume`; a group
    /// write that skips it after a member moved on its own jumps that member back. Every way of
    /// changing the group volume therefore snapshots once per burst, with a set it can carry.
    #[rstest]
    #[case::key_steps(vec![Intent::VolumeStep(-5), Intent::VolumeStep(-5)], vec![snapshot(), group_volume(Change::Set(volume(27))), group_volume(Change::Step(-5))])]
    #[case::ruler_drag(vec![Intent::Volume(Gesture::Begin), Intent::Volume(Gesture::Set(50)), Intent::Volume(Gesture::Set(52)), Intent::Volume(Gesture::End)], vec![snapshot(), group_volume(Change::Set(volume(50))), group_volume(Change::Set(volume(52)))])]
    #[case::typed(vec![Intent::Digit(2), Intent::Digit(5), Intent::CommitEntry], vec![snapshot(), group_volume(Change::Set(volume(25)))])]
    #[case::new_drag_mid_burst(vec![Intent::VolumeStep(1), Intent::Volume(Gesture::Begin), Intent::Volume(Gesture::Set(40))], vec![snapshot(), group_volume(Change::Set(volume(33))), snapshot(), group_volume(Change::Set(volume(40)))])]
    fn group_volume_bursts_snapshot_once(
        #[case] intents: Vec<Intent>,
        #[case] expected: Vec<Command>,
    ) {
        assert_eq!(run(&grouped(), LIVING_ROOM, intents), expected);
    }

    #[test]
    fn group_at_zero_keeps_the_ratios_it_had() {
        let mut state = grouped();
        state.groups[1].volume = Volume::new(0);
        assert_eq!(
            run(&state, LIVING_ROOM, vec![Intent::VolumeStep(1)]),
            [group_volume(Change::Step(1))]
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
        dispatch(Intent::VolumeStep(1), &state, &mut overlay, &mut ui, &at);
        let commands = dispatch(Intent::VolumeStep(1), &state, &mut overlay, &mut ui, &later);
        assert_eq!(commands.contains(&snapshot()), snapshots, "{commands:?}");
    }

    #[test]
    fn failed_group_write_snapshots_again() {
        let at = now();
        let state = grouped();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        dispatch(Intent::VolumeStep(1), &state, &mut overlay, &mut ui, &at);
        let control = ControlKey::GroupVolume(id(LIVING_ROOM));
        on_fault(
            &control,
            &id(LIVING_ROOM),
            &state,
            &mut overlay,
            &mut ui,
            &at,
        );
        let commands = dispatch(Intent::VolumeStep(1), &state, &mut overlay, &mut ui, &at);
        assert_eq!(commands.first(), Some(&snapshot()));
    }

    /// A typed volume hides the numeral and the ruler fill; any other change to the volume
    /// would then happen unseen.
    #[rstest]
    #[case::step(Intent::VolumeStep(1))]
    #[case::drag_begin(Intent::Volume(Gesture::Begin))]
    #[case::drag(Intent::Volume(Gesture::Set(30)))]
    #[case::mute(Intent::ToggleMute)]
    fn volume_change_ends_typing(#[case] intent: Intent) {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        for intent in [Intent::StartEntry, Intent::Digit(4), intent] {
            dispatch(intent, &household(), &mut overlay, &mut ui, &at);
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
            .map(Intent::Digit)
            .chain([Intent::CommitEntry])
            .collect();
        assert_eq!(
            run(&household(), LIVING_ROOM, intents),
            [Command::Volume {
                target: Target::Room(id(LIVING_ROOM)),
                change: Change::Set(volume(expected)),
            }]
        );
    }

    #[test]
    fn steps_add_to_the_shown_volume_before_any_echo() {
        let at = now();
        let state = household();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        for _ in 0..10 {
            dispatch(Intent::VolumeStep(1), &state, &mut overlay, &mut ui, &at);
        }
        assert_eq!(
            overlay.get(&ControlKey::Volume(id(LIVING_ROOM))),
            Some(Shown::Volume(volume(50)))
        );
    }

    /// The key a write puts in the overlay is the key the next frame reads, grouped or not, so
    /// the change shows before any echo arrives.
    #[rstest]
    #[case::room_volume(household(), Intent::VolumeStep(3), Some(43), false)]
    #[case::group_volume(grouped(), Intent::VolumeStep(3), Some(35), false)]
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
        dispatch(intent, &state, &mut overlay, &mut ui, &at);
        let current = present(&state, &overlay, &ui, &at).current.unwrap();
        assert_eq!((current.level.value, current.muted), (value, muted));
    }

    #[test]
    fn space_on_tv_explains_instead_of_sending() {
        let at = now();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        let commands = dispatch(Intent::PlayPause, &household(), &mut overlay, &mut ui, &at);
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
            &household(),
            &mut overlay,
            &mut ui,
            &at,
        );
        assert_eq!(ui.selected, Some(id(expected)));
    }

    #[test]
    fn escape_cancels_typing_then_page() {
        let at = now();
        let state = household();
        let mut overlay = Overlay::default();
        let mut ui = ui(LIVING_ROOM, &at);
        for intent in [Intent::TogglePage(Page::Sound), Intent::Digit(3)] {
            dispatch(intent, &state, &mut overlay, &mut ui, &at);
        }
        let mut back = || {
            dispatch(Intent::Back, &state, &mut overlay, &mut ui, &at);
            (ui.entry.is_some(), ui.page)
        };
        assert_eq!(back(), (false, Page::Sound));
        assert_eq!(back(), (false, Page::Keypad));
    }

    #[test]
    fn offline_room_takes_no_commands() {
        let mut state = household();
        state.rooms[1].reach = Reach::Unreachable { since: noon() };
        assert_eq!(
            run(
                &state,
                KITCHEN,
                vec![Intent::VolumeStep(1), Intent::PlayPause]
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
        on_fault(&control, control.room(), &state, &mut overlay, &mut ui, &at);
        assert_eq!(overlay.get(&control), None);
        let flashes: Vec<Control> = ui
            .flashes
            .iter()
            .map(|flash| flash.control.clone())
            .collect();
        assert_eq!(flashes, flashed.into_iter().collect::<Vec<_>>());
        assert_eq!(ui.message(at.instant).map(AsRef::as_ref), Some(message));
    }

    #[rstest]
    #[case::two_paused(vec!["Bedroom", "Kitchen"], vec![], "Paused 2 rooms")]
    #[case::tv_skipped(vec!["Bedroom", "Kitchen"], vec!["Living Room"], "Paused 2 rooms, TV can’t be paused")]
    #[case::nothing(vec![], vec![], "Nothing is playing")]
    fn pause_all_reports_what_it_did(
        #[case] paused: Vec<&str>,
        #[case] skipped: Vec<&str>,
        #[case] message: &str,
    ) {
        let at = now();
        let mut ui = ui(LIVING_ROOM, &at);
        let notice = Notice::PausedAll {
            paused: paused.into_iter().map(str::to_owned).collect(),
            skipped: skipped.into_iter().map(str::to_owned).collect(),
        };
        on_notice(&notice, &household(), &mut ui, &at);
        assert_eq!(ui.message(at.instant).map(AsRef::as_ref), Some(message));
    }
}
