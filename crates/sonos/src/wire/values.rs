//! The text forms of state variables, shared by SOAP responses and GENA events.

use crate::model::{Actions, Level, PlayMode, Repeat, Tone, TransportState, ValidModes, Volume};

pub fn flag(text: &str) -> Option<bool> {
    match text.trim() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

pub fn volume(text: &str) -> Option<Volume> {
    Volume::new(text.trim().parse().ok()?)
}

pub fn tone(text: &str) -> Option<Tone> {
    Tone::new(text.trim().parse().ok()?)
}

pub fn level(text: &str) -> Option<Level> {
    Level::new(text.trim().parse().ok()?)
}

pub fn transport_state(text: &str) -> Option<TransportState> {
    match text.trim() {
        "PLAYING" => Some(TransportState::Playing),
        "PAUSED_PLAYBACK" => Some(TransportState::Paused),
        "STOPPED" => Some(TransportState::Stopped),
        "TRANSITIONING" => Some(TransportState::Transitioning),
        _ => None,
    }
}

/// `Set, Stop, Play`: unknown tokens (`Set`, `X_DLNA_SeekTime`) are ignored.
pub fn actions(text: &str) -> Actions {
    let mut actions = Actions::default();
    for token in text.split(',').map(str::trim) {
        match token {
            "Play" => actions.play = true,
            "Pause" => actions.pause = true,
            "Stop" => actions.stop = true,
            "Next" => actions.next = true,
            "Previous" => actions.previous = true,
            _ => {}
        }
    }
    actions
}

pub fn play_mode(text: &str) -> Option<PlayMode> {
    let (shuffle, repeat) = match text.trim() {
        "NORMAL" => (false, Repeat::Off),
        "REPEAT_ALL" => (false, Repeat::All),
        "REPEAT_ONE" => (false, Repeat::One),
        "SHUFFLE_NOREPEAT" => (true, Repeat::Off),
        "SHUFFLE" => (true, Repeat::All),
        "SHUFFLE_REPEAT_ONE" => (true, Repeat::One),
        _ => return None,
    };
    Some(PlayMode { shuffle, repeat })
}

/// `SHUFFLE,REPEAT,REPEATONE,CROSSFADE`; empty for TV, line-in and Spotify Connect.
pub fn valid_modes(text: &str) -> ValidModes {
    let mut valid = ValidModes::NONE;
    for token in text.split(',').map(str::trim) {
        match token {
            "SHUFFLE" => valid.shuffle = true,
            "REPEAT" => valid.repeat = true,
            "REPEATONE" | "REPEAT_ONE" => valid.repeat_one = true,
            "CROSSFADE" => valid.crossfade = true,
            _ => {}
        }
    }
    valid
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::tv("Set, Play", Actions { play: true, ..Actions::default() })]
    #[case::line_in("Set, Stop, Play", Actions { play: true, stop: true, ..Actions::default() })]
    #[case::queue(
        "Set, Stop, Pause, Play, X_DLNA_SeekTime, Next, Previous, X_DLNA_SeekTrackNr",
        Actions { play: true, pause: true, stop: true, next: true, previous: true }
    )]
    #[case::empty("", Actions::default())]
    fn actions_parse(#[case] text: &str, #[case] expected: Actions) {
        assert_eq!(actions(text), expected);
    }

    #[rstest]
    #[case::normal("NORMAL", false, Repeat::Off)]
    #[case::repeat_all("REPEAT_ALL", false, Repeat::All)]
    #[case::repeat_one("REPEAT_ONE", false, Repeat::One)]
    #[case::shuffle_only("SHUFFLE_NOREPEAT", true, Repeat::Off)]
    #[case::shuffle_repeat("SHUFFLE", true, Repeat::All)]
    #[case::shuffle_repeat_one("SHUFFLE_REPEAT_ONE", true, Repeat::One)]
    fn play_modes_round_trip(#[case] text: &str, #[case] shuffle: bool, #[case] repeat: Repeat) {
        let mode = PlayMode { shuffle, repeat };
        assert_eq!(play_mode(text), Some(mode));
        assert_eq!(super::super::actions::play_mode_to_wire(mode), text);
    }

    #[rstest]
    #[case::empty("", ValidModes::NONE)]
    #[case::queue("SHUFFLE,REPEAT,REPEATONE,CROSSFADE", ValidModes::ALL)]
    fn valid_modes_parse(#[case] text: &str, #[case] expected: ValidModes) {
        assert_eq!(valid_modes(text), expected);
    }

    #[rstest]
    #[case::volume_over_100(volume("101").is_none())]
    #[case::negative_volume(volume("-1").is_none())]
    #[case::tone_out_of_range(tone("11").is_none())]
    #[case::level_in_range(level("-15").is_some())]
    #[case::flag_two(flag("2").is_none())]
    #[case::unknown_state(transport_state("NO_MEDIA_PRESENT").is_none())]
    fn out_of_range_values_are_none(#[case] holds: bool) {
        assert!(holds);
    }
}
