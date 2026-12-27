use gpui::{Font, FontWeight, Pixels, SharedString, TextRun, TruncateFrom, Window, font};
use sone_kit::vm::{Caption, VolumeReadout, With};
use sone_ui::legend::{Caps, tnum};

pub const FAMILY: &str = ".SystemUIFont";
/// How the key of [`sone_kit::secondary`] reads in front of another.
pub const SECONDARY: &str = if cfg!(target_vendor = "apple") {
    "⌘"
} else {
    "Ctrl+"
};

pub fn others(with: Option<&With>) -> Option<SharedString> {
    let with = with?;
    match with.count {
        0 => None,
        1 => Some(format!("+ {}", with.first).into()),
        count => Some(format!("+ {count}").into()),
    }
}

pub const NOTHING_PLAYING: &str = "Nothing playing";

pub const fn caption(readout: &VolumeReadout) -> Option<&'static str> {
    if readout.entry.is_some() {
        return Some("\u{23ce}");
    }
    match readout.caption {
        Some(Caption::GroupVolume) => Some("GROUP VOLUME"),
        Some(Caption::Offline) => Some("OFFLINE"),
        None => None,
    }
}

/// How much of a room's name outlasts what stands beside it.
pub const NAME_KEEPS: f32 = 96.;

pub fn flags_that_fit(
    available: f32,
    name: f32,
    members: f32,
    status: f32,
    flags: &[f32],
) -> usize {
    const AFTER_NAME: f32 = 8.;
    const BETWEEN: f32 = 7.;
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

pub fn system(weight: FontWeight) -> Font {
    Font {
        weight,
        features: tnum(),
        ..font(FAMILY)
    }
}

fn prose(weight: FontWeight) -> Font {
    Font {
        weight,
        ..font(FAMILY)
    }
}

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

pub fn width(text: &str, size: Pixels, weight: FontWeight, window: &Window) -> Pixels {
    width_of(&[(text, weight)], size, window)
}

pub fn width_of(parts: &[(&str, FontWeight)], size: Pixels, window: &Window) -> Pixels {
    shaped_width(parts, size, system, window)
}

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

pub fn caps_width(text: &str, role: Caps, window: &Window) -> Pixels {
    let glyphs = u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
    let tracking = role.size() * role.em() * f32::from(glyphs.saturating_sub(1));
    width(text, role.size(), role.weight(), window) + tracking
}

pub fn baseline(size: Pixels, line_height: Pixels, weight: FontWeight, window: &Window) -> Pixels {
    let line = window
        .text_system()
        .shape_line("0".into(), size, &[run("0", weight)], None);
    (line_height - line.ascent - line.descent) / 2. + line.ascent
}

pub fn count(n: usize) -> f32 {
    f32::from(u16::try_from(n).unwrap_or(u16::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;
    use sone_units::Volume;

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
        let readout = VolumeReadout {
            value: Some(Volume::MAX),
            caption,
            entry: entry.map(SharedString::new_static),
        };
        assert_eq!(self::caption(&readout), expected);
    }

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
