//! What the window remembers that the household does not: the selected room, the open page, a
//! volume being typed, the feedback message, the controls flashing after a failed
//! write and the group volume the user is changing.
//!
//! Everything here is a plain value with deadlines in [`Instant`]s, so [`crate::present`] and
//! [`crate::dispatch`] stay pure and testable; `Root` arms one timer for the earliest
//! [`UiState::next_deadline`] and calls [`UiState::expire`] when it fires.

use std::time::{Duration, Instant};

use dial_kit::vm::{Control, Flash, Page};
use dial_sonos::RoomId;
use gpui::SharedString;

/// How long a feedback message replaces the now-playing line.
pub const MESSAGE_FOR: Duration = Duration::from_secs(3);
/// A typed volume is dropped after this long without a keystroke.
pub const ENTRY_IDLE: Duration = Duration::from_secs(4);
/// The display stays blank this long after launch, while discovery usually finishes.
pub const BLANK_FOR: Duration = Duration::from_millis(400);
/// A fault flash is two 160 ms blinks; after this it is dropped from the view model.
pub const FLASH_FOR: Duration = Duration::from_millis(700);
/// The most digits a typed volume takes: `100`.
pub const ENTRY_DIGITS: usize = 3;
/// Group-volume writes this close together are one burst, which takes one `SnapshotGroupVolume`.
/// Key repeat (80 ms), scroll notches and a drag's moves come well inside it.
pub const GROUP_BURST: Duration = Duration::from_secs(1);

/// A volume being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// At most [`ENTRY_DIGITS`] ASCII digits; empty right after a double-click on the numeral.
    pub digits: String,
    pub last_key: Instant,
}

/// A run of group-volume writes from one interaction: a drag, a held key, a scroll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Burst {
    /// The group's coordinator.
    pub coordinator: RoomId,
    /// When the burst last wrote.
    pub last: Instant,
}

/// A feedback message on the now-playing line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub text: SharedString,
    pub since: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiState {
    /// The room the user picked, if it still exists; see [`crate::here::current_room`].
    pub selected: Option<RoomId>,
    pub page: Page,
    pub entry: Option<Entry>,
    pub message: Option<Message>,
    pub flashes: Vec<Flash>,
    /// The group volume being changed; `None` once the members' ratios may have moved, so the
    /// next group-volume write snapshots them again.
    pub burst: Option<Burst>,
    pub launched: Instant,
}

impl UiState {
    /// The state at launch, with the room remembered from the last run, if any.
    #[must_use]
    pub const fn new(selected: Option<RoomId>, launched: Instant) -> Self {
        Self {
            selected,
            page: Page::Keypad,
            entry: None,
            message: None,
            flashes: Vec::new(),
            burst: None,
            launched,
        }
    }

    /// Shows `text` on the now-playing line for [`MESSAGE_FOR`].
    pub fn say(&mut self, text: impl Into<SharedString>, now: Instant) {
        self.message = Some(Message {
            text: text.into(),
            since: now,
        });
    }

    /// Flashes `control` twice.
    pub fn flash(&mut self, control: Control, now: Instant) {
        self.flashes.retain(|flash| flash.control != control);
        self.flashes.push(Flash {
            control,
            since: now,
        });
    }

    /// Whether a group-volume write to `coordinator`'s group at `now` continues the last burst.
    #[must_use]
    pub fn in_burst(&self, coordinator: &RoomId, now: Instant) -> bool {
        self.burst.as_ref().is_some_and(|burst| {
            burst.coordinator == *coordinator
                && now.saturating_duration_since(burst.last) < GROUP_BURST
        })
    }

    /// The message to show, while it lasts.
    #[must_use]
    pub fn message(&self, now: Instant) -> Option<&SharedString> {
        self.message
            .as_ref()
            .filter(|message| now < message.since + MESSAGE_FOR)
            .map(|message| &message.text)
    }

    /// Whether the first [`BLANK_FOR`] after launch is still running.
    #[must_use]
    pub fn blank(&self, now: Instant) -> bool {
        now < self.launched + BLANK_FOR
    }

    /// Drops the message, the typed volume and the flashes whose time is up.
    pub fn expire(&mut self, now: Instant) {
        self.message
            .take_if(|message| now >= message.since + MESSAGE_FOR);
        self.entry
            .take_if(|entry| now >= entry.last_key + ENTRY_IDLE);
        self.flashes.retain(|flash| now < flash.since + FLASH_FOR);
    }

    /// The earliest instant after `now` at which something here changes on its own.
    #[must_use]
    pub fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let blank = self.launched + BLANK_FOR;
        [
            self.message
                .as_ref()
                .map(|message| message.since + MESSAGE_FOR),
            self.entry.as_ref().map(|entry| entry.last_key + ENTRY_IDLE),
            self.flashes
                .iter()
                .map(|flash| flash.since + FLASH_FOR)
                .min(),
            (now < blank).then_some(blank),
        ]
        .into_iter()
        .flatten()
        .filter(|at| *at > now)
        .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn launched() -> Instant {
        Instant::now()
    }

    #[rstest]
    #[case::before(Duration::from_millis(2999), true)]
    #[case::at(MESSAGE_FOR, false)]
    fn message_lasts_three_seconds(#[case] after: Duration, #[case] shown: bool) {
        let start = launched();
        let mut ui = UiState::new(None, start);
        ui.say("Kitchen didn’t respond", start);
        assert_eq!(ui.message(start + after).is_some(), shown);
    }

    #[test]
    fn expire_drops_only_what_is_due() {
        let start = launched();
        let mut ui = UiState::new(None, start);
        ui.say("Paused 2 rooms", start);
        ui.entry = Some(Entry {
            digits: "4".into(),
            last_key: start + Duration::from_secs(2),
        });
        ui.expire(start + MESSAGE_FOR);
        assert_eq!(ui.message, None);
        assert!(ui.entry.is_some(), "the entry was typed 2 s later");
        ui.expire(start + Duration::from_secs(6));
        assert_eq!(ui.entry, None);
    }

    #[test]
    fn next_deadline_is_the_earliest_future_one() {
        let start = launched();
        let mut ui = UiState::new(None, start);
        assert_eq!(ui.next_deadline(start), Some(start + BLANK_FOR));
        ui.say("Nothing is playing", start + Duration::from_secs(1));
        assert_eq!(
            ui.next_deadline(start + Duration::from_secs(1)),
            Some(start + Duration::from_secs(4))
        );
        ui.expire(start + Duration::from_secs(4));
        assert_eq!(ui.next_deadline(start + Duration::from_secs(4)), None);
    }
}
