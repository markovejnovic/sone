//! The words the display shows that the view model leaves to the screen, and text measuring.
//!
//! The view model names the room, its members and its caption once; the words for them (`+
//! Kitchen`, `GROUP VOLUME`) are plain functions here, so they are tested without a window.

use dial_kit::vm::{Caption, Level, With};
use dial_ui::legend::{Caps, tnum};
use gpui::{Font, FontWeight, Pixels, SharedString, TextRun, TruncateFrom, Window, font};

/// The system font, as everything in dial is set.
pub const FAMILY: &str = ".SystemUIFont";

/// The part after the room name that counts the other members: `+ Kitchen` for one other room,
/// `+ 2` for more.
pub fn others(with: Option<&With>) -> Option<SharedString> {
    let with = with?;
    match with.count {
        0 => None,
        1 => Some(format!("+ {}", with.first).into()),
        count => Some(format!("+ {count}").into()),
    }
}

/// The now-playing line when nothing plays.
pub const NOTHING_PLAYING: &str = "Nothing playing";

/// The caption under the numeral, if it has one: the plain volume, muted or not, has none.
pub const fn caption(level: &Level) -> Option<&'static str> {
    if level.entry.is_some() {
        // Return sets what was typed; the key's symbol says so without words.
        return Some("\u{23ce}");
    }
    match level.caption {
        Some(Caption::GroupVolume) => Some("GROUP VOLUME"),
        Some(Caption::Offline) => Some("OFFLINE"),
        None => None,
    }
}

/// How many of the flags fit in the header, highest priority first (design.md 5.1): flags drop
/// from the lowest priority until the name keeps `min(its width, 96)` beside the members.
///
/// `available` is the header's width, `name` the room name's natural width, `members` that of
/// ` + Kitchen` (never cut), `status` the rightmost status flag's (0 without one), `flags` each
/// flag's; the gaps are 8 after the name and 7 between flags.
pub fn flags_that_fit(
    available: f32,
    name: f32,
    members: f32,
    status: f32,
    flags: &[f32],
) -> usize {
    const NAME_KEEPS: f32 = 96.;
    const AFTER_NAME: f32 = 8.;
    const BETWEEN: f32 = 7.;
    // The last flag is followed by a gap only when the status flag comes after it.
    let room = available - name.min(NAME_KEEPS) - members - AFTER_NAME - status
        + if status > 0. { 0. } else { BETWEEN };
    flags
        .iter()
        .scan(0., |used, width| {
            *used += width + BETWEEN;
            Some(*used)
        })
        .take_while(|used| *used <= room)
        .count()
}

/// The system font at `weight`, with tabular figures.
pub fn system(weight: FontWeight) -> Font {
    Font {
        weight,
        features: tnum(),
        ..font(FAMILY)
    }
}

/// The system font at `weight` as running text (names, titles) is set: proportional figures.
fn prose(weight: FontWeight) -> Font {
    Font {
        weight,
        ..font(FAMILY)
    }
}

/// A run of `text` in the system font at `weight`, for shaping.
pub fn run(text: &str, weight: FontWeight) -> TextRun {
    run_in(text, system(weight))
}

const fn run_in(text: &str, font: Font) -> TextRun {
    TextRun {
        len: text.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// The width of `text` set in the system font at `size` and `weight`, with tabular figures.
pub fn width(text: &str, size: Pixels, weight: FontWeight, window: &Window) -> Pixels {
    width_of(&[(text, weight)], size, window)
}

/// The width of runs of text set one after another at `size`, with tabular figures.
pub fn width_of(parts: &[(&str, FontWeight)], size: Pixels, window: &Window) -> Pixels {
    shaped_width(parts, size, system, window)
}

/// The width of runs of running text (a room name, a title) set one after another at `size`.
pub fn prose_width(parts: &[(&str, FontWeight)], size: Pixels, window: &Window) -> Pixels {
    shaped_width(parts, size, prose, window)
}

fn shaped_width(
    parts: &[(&str, FontWeight)],
    size: Pixels,
    font: fn(FontWeight) -> Font,
    window: &Window,
) -> Pixels {
    let text: String = parts.iter().map(|(text, _)| *text).collect();
    let runs: Vec<TextRun> = parts
        .iter()
        .map(|(text, weight)| run_in(text, font(*weight)))
        .collect();
    window
        .text_system()
        .shape_line(text.into(), size, &runs, None)
        .width
}

/// `text` as running text at `size` and `weight`, cut short with `…` where GPUI would cut it to
/// fit `width`; whole when it fits.
///
/// An element that truncates keeps the whole width it was given, so whatever follows a cut name
/// would sit after a gap; a name cut here first is only as wide as its letters.
pub fn fit(
    text: &SharedString,
    width: Pixels,
    size: Pixels,
    weight: FontWeight,
    window: &Window,
) -> SharedString {
    let font = prose(weight);
    let runs = [run_in(text, font.clone())];
    let mut wrapper = window.text_system().line_wrapper(font, size);
    wrapper
        .truncate_line(text.clone(), width, "\u{2026}", &runs, TruncateFrom::End)
        .0
}

/// The width of a tracked legend in `role`, as `dial_ui::legend` sets it.
pub fn caps_width(text: &str, role: Caps, window: &Window) -> Pixels {
    let glyphs = u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
    let tracking = role.size() * role.em() * f32::from(glyphs.saturating_sub(1));
    width(text, role.size(), role.weight(), window) + tracking
}

/// Where the baseline of a line of `size` digits falls in a line `line_height` tall, as GPUI
/// paints it.
pub fn baseline(size: Pixels, line_height: Pixels, weight: FontWeight, window: &Window) -> Pixels {
    // The shaped line's descent is the positive one paint centres with; the font's own metrics
    // (and `TextSystem::baseline_offset`) carry CoreText's negative descent on macOS.
    let line = window
        .text_system()
        .shape_line("0".into(), size, &[run("0", weight)], None);
    (line_height - line.ascent - line.descent) / 2. + line.ascent
}

/// Points as GPUI stores them, from a count.
pub fn count(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    fn with(first: &'static str, count: usize) -> With {
        With {
            first: SharedString::new_static(first),
            count,
        }
    }

    #[rstest]
    #[case::alone(None, None)]
    #[case::one_other(Some(with("Kitchen", 1)), Some("+ Kitchen"))]
    #[case::two_others(Some(with("Kitchen", 2)), Some("+ 2"))]
    #[case::no_others(Some(with("Kitchen", 0)), None)]
    fn members_read_by_name_then_by_count(
        #[case] with: Option<With>,
        #[case] expected: Option<&str>,
    ) {
        assert_eq!(others(with.as_ref()).as_deref(), expected);
    }

    #[rstest]
    #[case::volume(None, None, None)]
    #[case::group(Some(Caption::GroupVolume), None, Some("GROUP VOLUME"))]
    #[case::offline(Some(Caption::Offline), None, Some("OFFLINE"))]
    #[case::typing(None, Some("3"), Some("\u{23ce}"))]
    fn caption_names_the_numeral(
        #[case] caption: Option<Caption>,
        #[case] entry: Option<&'static str>,
        #[case] expected: Option<&str>,
    ) {
        let level = Level {
            value: Some(40),
            caption,
            entry: entry.map(SharedString::new_static),
        };
        assert_eq!(self::caption(&level), expected);
    }

    /// A 268 pt header is a 320 pt window's; a status flag with its dot is about 60 pt,
    /// ` + Kitchen` about 65. Without a status flag the last flag needs no gap after it.
    #[rstest]
    #[case::all_fit(268., 88., 0., 60., &[42., 50.], 2)]
    #[case::lowest_drops_first(248., 88., 0., 60., &[42., 50.], 1)]
    #[case::long_name_keeps_only_96(300., 180., 0., 60., &[42., 50.], 2)]
    #[case::none_fit(150., 88., 0., 60., &[42.], 0)]
    #[case::three_flags_cap(400., 60., 0., 60., &[30., 30., 30.], 3)]
    #[case::exact_fit(268., 88., 0., 60., &[105.], 1)]
    #[case::just_over(268., 88., 0., 60., &[105.5], 0)]
    #[case::members_keep_their_width(268., 82., 65., 60., &[50., 35.], 0)]
    #[case::grouped_short_name(268., 30., 65., 60., &[50., 50.], 1)]
    #[case::exact_fit_without_status(150., 88., 0., 0., &[54.], 1)]
    #[case::just_over_without_status(150., 88., 0., 0., &[54.5], 0)]
    fn flags_drop_from_the_lowest_priority(
        #[case] available: f32,
        #[case] name: f32,
        #[case] members: f32,
        #[case] status: f32,
        #[case] flags: &[f32],
        #[case] kept: usize,
    ) {
        assert_eq!(
            flags_that_fit(available, name, members, status, flags),
            kept
        );
    }
}
