use std::time::{Duration, Instant};

use gpui::SharedString;
use sone_kit::vm::{Control, Flash, Page};
use sone_sonos::RoomId;

pub const MESSAGE_FOR: Duration = Duration::from_secs(3);
pub const ENTRY_IDLE: Duration = Duration::from_secs(4);
pub const BLANK_FOR: Duration = Duration::from_millis(400);
pub const FLASH_FOR: Duration = Duration::from_millis(700);
pub const ENTRY_DIGITS: usize = 3;
pub const GROUP_BURST: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub digits: String,
    pub last_key: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Burst {
    pub coordinator: RoomId,
    pub last: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub text: SharedString,
    pub since: Instant,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UiState {
    pub selected: Option<RoomId>,
    pub page: Page,
    pub entry: Option<Entry>,
    pub message: Option<Message>,
    pub flashes: Vec<Flash>,
    pub burst: Option<Burst>,
    pub launched: Instant,
}

impl UiState {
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

    pub fn say(&mut self, text: impl Into<SharedString>, now: Instant) {
        self.message = Some(Message {
            text: text.into(),
            since: now,
        });
    }

    pub fn flash(&mut self, control: Control, now: Instant) {
        self.flashes.retain(|flash| flash.control != control);
        self.flashes.push(Flash {
            control,
            since: now,
        });
    }

    #[must_use]
    pub fn in_burst(&self, coordinator: &RoomId, now: Instant) -> bool {
        self.burst.as_ref().is_some_and(|burst| {
            burst.coordinator == *coordinator
                && now.saturating_duration_since(burst.last) < GROUP_BURST
        })
    }

    #[must_use]
    pub fn message(&self, now: Instant) -> Option<&SharedString> {
        self.message
            .as_ref()
            .filter(|message| now < message.since + MESSAGE_FOR)
            .map(|message| &message.text)
    }

    #[must_use]
    pub fn blank(&self, now: Instant) -> bool {
        now < self.launched + BLANK_FOR
    }

    pub fn expire(&mut self, now: Instant) {
        self.message
            .take_if(|message| now >= message.since + MESSAGE_FOR);
        self.entry
            .take_if(|entry| now >= entry.last_key + ENTRY_IDLE);
        self.flashes.retain(|flash| now < flash.since + FLASH_FOR);
    }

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
