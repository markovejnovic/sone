use gpui::{Font, FontWeight, Pixels, SharedString, TextRun, TruncateFrom, Window, font};
use sone_kit::vm::{Current, With};
use sone_ui::legend::{Caps, tnum};

pub const FAMILY: &str = ".SystemUIFont";

pub fn others(with: Option<&With>) -> Option<SharedString> {
    let with = with?;
    match with.count {
        0 => None,
        1 => Some(format!("+ {}", with.first).into()),
        count => Some(format!("+ {count}").into()),
    }
}

pub const NOTHING_PLAYING: &str = "Nothing playing";

pub fn caption(current: &Current) -> Option<&'static str> {
    if current.volume.entry.is_some() {
        Some("\u{23ce}")
    } else {
        current.offline().then_some("OFFLINE")
    }
}

/// How much of a room's name outlasts what stands beside it.
pub const NAME_KEEPS: f32 = 96.;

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
    use sone_kit::fixtures::Fixture;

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
    #[case::volume(Fixture::Main, None)]
    #[case::group(Fixture::Grouped, None)]
    #[case::offline(Fixture::Offline, Some("OFFLINE"))]
    #[case::typing(Fixture::Entry, Some("\u{23ce}"))]
    fn caption_names_the_numeral(#[case] fixture: Fixture, #[case] expected: Option<&str>) {
        assert_eq!(caption(&fixture.vm().current.unwrap()), expected);
    }
}
