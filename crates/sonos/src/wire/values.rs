use crate::model::{Actions, Level, PlayMode, Repeat, Tone, TransportState, ValidModes, Volume};

pub fn flag(text: &str) -> Option<bool> {
    match text.trim() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

pub fn volume(text: &str) -> Option<Volume> {
    Volume::try_new(text.trim().parse().ok()?).ok()
}

pub fn tone(text: &str) -> Option<Tone> {
    Tone::try_new(text.trim().parse().ok()?).ok()
}

pub fn level(text: &str) -> Option<Level> {
    Level::try_new(text.trim().parse().ok()?).ok()
}

pub fn transport_state(text: &str) -> Option<TransportState> {
    text.trim().parse().ok()
}

pub fn actions(text: &str) -> Actions {
    text.split(',')
        .map(|token| match token.trim() {
            "Play" => Actions::PLAY,
            "Pause" => Actions::PAUSE,
            "Stop" => Actions::STOP,
            "Next" => Actions::NEXT,
            "Previous" => Actions::PREVIOUS,
            // `Set`, seeking and others Sone has no key for.
            _ => Actions::empty(),
        })
        .collect()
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

impl From<PlayMode> for &'static str {
    fn from(mode: PlayMode) -> Self {
        match (mode.shuffle, mode.repeat) {
            (false, Repeat::Off) => "NORMAL",
            (false, Repeat::All) => "REPEAT_ALL",
            (false, Repeat::One) => "REPEAT_ONE",
            (true, Repeat::Off) => "SHUFFLE_NOREPEAT",
            (true, Repeat::All) => "SHUFFLE",
            (true, Repeat::One) => "SHUFFLE_REPEAT_ONE",
        }
    }
}

pub fn valid_modes(text: &str) -> ValidModes {
    text.split(',')
        .map(|token| match token.trim() {
            "SHUFFLE" => ValidModes::SHUFFLE,
            "REPEAT" => ValidModes::REPEAT,
            "REPEATONE" | "REPEAT_ONE" => ValidModes::REPEAT_ONE,
            "CROSSFADE" => ValidModes::CROSSFADE,
            _ => ValidModes::empty(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::tv("Set, Play", Actions::PLAY)]
    #[case::line_in("Set, Stop, Play", Actions::PLAY | Actions::STOP)]
    #[case::queue(
        "Set, Stop, Pause, Play, X_DLNA_SeekTime, Next, Previous, X_DLNA_SeekTrackNr",
        Actions::all()
    )]
    #[case::empty("", Actions::empty())]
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
        assert_eq!(<&str>::from(mode), text);
    }

    #[rstest]
    #[case::empty("", ValidModes::empty())]
    #[case::queue("SHUFFLE,REPEAT,REPEATONE,CROSSFADE", ValidModes::all())]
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
