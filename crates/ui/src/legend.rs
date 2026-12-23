use std::{fmt, sync::Arc};

use gpui::{
    App, Div, FontFeatures, FontWeight, Hsla, IntoElement, ParentElement as _, Pixels, RenderOnce,
    SharedString, StyleRefinement, Styled, TextRun, Window, div, font, px,
};

pub fn tracked(
    text: impl Into<SharedString>,
    size: Pixels,
    em: f32,
    weight: FontWeight,
    colour: Hsla,
) -> Tracked {
    Tracked {
        text: text.into(),
        size,
        em,
        weight,
        colour,
        leading: (size * 1.2).ceil(),
        base: div(),
    }
}

#[derive(IntoElement)]
pub struct Tracked {
    text: SharedString,
    size: Pixels,
    em: f32,
    weight: FontWeight,
    colour: Hsla,
    leading: Pixels,
    base: Div,
}

impl Tracked {
    #[must_use]
    pub const fn leading(mut self, leading: Pixels) -> Self {
        self.leading = leading;
        self
    }
}

impl fmt::Debug for Tracked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tracked")
            .field("text", &self.text)
            .field("size", &self.size)
            .field("em", &self.em)
            .field("weight", &self.weight)
            .finish_non_exhaustive()
    }
}

impl Styled for Tracked {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Tracked {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let run = TextRun {
            len: self.text.len(),
            font: gpui::Font {
                weight: self.weight,
                features: tnum(),
                ..font(".SystemUIFont")
            },
            color: self.colour,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(self.text.clone(), self.size, &[run], None);
        let gap = self.size * self.em;
        let mut glyphs = 0f32;
        let cells: Vec<Div> = self
            .text
            .char_indices()
            .map(|(at, glyph)| {
                let left = line.x_for_index(at) + gap * glyphs;
                glyphs += 1.;
                div()
                    .absolute()
                    .top_0()
                    .left(left)
                    .child(SharedString::from(glyph.to_string()))
            })
            .collect();
        let width = line.width() + gap * (glyphs - 1.).max(0.);
        self.base
            .flex_none()
            .w(width)
            .h(self.leading)
            .whitespace_nowrap()
            .text_size(self.size)
            .line_height(self.leading)
            .font_weight(self.weight)
            .font_features(tnum())
            .text_color(self.colour)
            .children(cells)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Caps {
    Key,
    KeyLong,
    Flag,
    Caption,
    Tag,
    Print,
    Fader,
    End,
}

impl Caps {
    #[must_use]
    pub fn key_for(text: &str) -> Self {
        if text.chars().count() >= 8 {
            Self::KeyLong
        } else {
            Self::Key
        }
    }

    #[must_use]
    pub const fn size(self) -> Pixels {
        px(match self {
            Self::Key => 10.5,
            Self::KeyLong => 9.5,
            Self::Fader => 10.,
            Self::Flag | Self::Caption | Self::Tag => 9.,
            Self::Print | Self::End => 8.5,
        })
    }

    #[must_use]
    pub const fn em(self) -> f32 {
        match self {
            Self::Key | Self::Fader => 0.08,
            Self::KeyLong => 0.04,
            Self::Flag => 0.09,
            Self::Caption => 0.12,
            Self::Tag | Self::End => 0.10,
            Self::Print => 0.14,
        }
    }

    #[must_use]
    pub const fn weight(self) -> FontWeight {
        match self {
            Self::Key | Self::KeyLong | Self::Fader => FontWeight::SEMIBOLD,
            Self::Flag | Self::Caption | Self::Tag | Self::Print | Self::End => FontWeight::BOLD,
        }
    }

    #[must_use]
    pub const fn line_height(self) -> Pixels {
        px(match self {
            Self::Key | Self::KeyLong | Self::Flag | Self::Caption | Self::Tag | Self::Fader => 12.,
            Self::Print | Self::End => 10.,
        })
    }
}

pub fn caps(role: Caps, text: impl Into<SharedString>, colour: Hsla) -> Tracked {
    tracked(text, role.size(), role.em(), role.weight(), colour).leading(role.line_height())
}

#[must_use]
pub fn tnum() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

pub fn numeral(
    text: impl Into<SharedString>,
    size: Pixels,
    weight: FontWeight,
    colour: Hsla,
) -> Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(size)
        .line_height(size)
        .font_weight(weight)
        .font_features(tnum())
        .text_color(colour)
        .child(text.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::mute("MUTE", Caps::Key)]
    #[case::seven("LINE-IN", Caps::Key)]
    #[case::loudness("LOUDNESS", Caps::KeyLong)]
    #[case::tv_audio("TV AUDIO", Caps::KeyLong)]
    fn long_legends_set_smaller(#[case] text: &str, #[case] expected: Caps) {
        assert_eq!(Caps::key_for(text), expected);
    }
}
