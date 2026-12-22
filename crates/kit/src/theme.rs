//! The colour tokens of design.md section 4: dial is dark only.
//!
//! The palette is written out in full; nothing is derived at runtime. Hex values are `RRGGBB`
//! (opaque) or `RRGGBBAA`, exactly as the design table prints them. The shell sets the [`Theme`]
//! global once; components read it with `cx.global::<Theme>()`.

use gpui::{Global, Hsla, rgb, rgba};

/// One colour per token of design.md section 4; field `ink_2` is token `ink-2`.
///
/// Pairs such as `shell-top` / `shell-bot` are the two stops of a 180° gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub shell_top: Hsla,
    pub shell_bot: Hsla,
    pub display: Hsla,
    pub display_edge: Hsla,
    pub display_inset_1: Hsla,
    pub display_inset_2: Hsla,
    pub ink: Hsla,
    pub ink_2: Hsla,
    pub ink_3: Hsla,
    pub ink_4: Hsla,
    pub print: Hsla,
    pub sel: Hsla,
    pub key_top: Hsla,
    pub key_bot: Hsla,
    pub key_hover_top: Hsla,
    pub key_hover_bot: Hsla,
    pub key_down_top: Hsla,
    pub key_down_bot: Hsla,
    pub key_edge: Hsla,
    pub key_hi: Hsla,
    pub key_shadow_1: Hsla,
    pub key_shadow_2: Hsla,
    /// A glyph button on the display under the pointer.
    pub glyph_hover: Hsla,
    /// A glyph button on the display held down, or open.
    pub glyph_down: Hsla,
    pub plate: Hsla,
    pub acc_top: Hsla,
    pub acc_bot: Hsla,
    pub acc_ink: Hsla,
    pub acc_edge: Hsla,
    pub acc_shadow: Hsla,
    /// The accent key's top inner highlight (`#FFFFFF73`, design.md section 5.3).
    pub acc_hi: Hsla,
    /// The pressed accent key's inner shadow (`#96550066`, design.md section 5.3).
    pub acc_down_shadow: Hsla,
    pub led_on: Hsla,
    pub led_ring: Hsla,
    pub glow: Hsla,
    pub glow_mute: Hsla,
    pub track: Hsla,
    pub fill: Hsla,
    pub groove_1: Hsla,
    pub groove_2: Hsla,
    pub focus: Hsla,
}

impl Global for Theme {}

impl Theme {
    #[must_use]
    pub fn dark() -> Self {
        Self {
            shell_top: solid(0x232322),
            shell_bot: solid(0x1A1A19),
            display: solid(0x0D0D0C),
            display_edge: alpha(0xFFFAF012),
            display_inset_1: alpha(0x000000BF),
            display_inset_2: alpha(0x00000066),
            ink: solid(0xF3F1EC),
            ink_2: solid(0xADA9A1),
            ink_3: solid(0x66625C),
            ink_4: alpha(0xF3F1EC1A),
            print: solid(0xADA9A1),
            sel: alpha(0xF3F1ECC7),
            key_top: solid(0x3A3936),
            key_bot: solid(0x302F2D),
            key_hover_top: solid(0x41403D),
            key_hover_bot: solid(0x363533),
            key_down_top: solid(0x252423),
            key_down_bot: solid(0x2A2927),
            key_edge: alpha(0xFFFAF012),
            key_hi: alpha(0xFFFAF017),
            key_shadow_1: alpha(0x0000008C),
            key_shadow_2: alpha(0x0000004D),
            glyph_hover: alpha(0xFFFAF00F),
            glyph_down: alpha(0xFFFAF01C),
            plate: alpha(0xFFFAF006),
            acc_top: solid(0xFFC247),
            acc_bot: solid(0xF5A10F),
            acc_ink: solid(0x2B1D03),
            acc_edge: alpha(0x00000066),
            acc_shadow: alpha(0xF0960A40),
            acc_hi: alpha(0xFFFFFF73),
            acc_down_shadow: alpha(0x96550066),
            led_on: solid(0xFFB224),
            led_ring: solid(0xFFB224),
            glow: alpha(0xFFAA287A),
            glow_mute: alpha(0xA09C943D),
            track: alpha(0xFFFAF01A),
            fill: solid(0xF3F1EC),
            groove_1: alpha(0x000000B3),
            groove_2: alpha(0xFFFFFF0D),
            focus: alpha(0xFFB22499),
        }
    }
}

/// An opaque `0xRRGGBB` colour.
fn solid(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// A `0xRRGGBBAA` colour.
fn alpha(hex: u32) -> Hsla {
    rgba(hex).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    /// `0xRRGGBBAA` of a theme colour, each channel rounded to the nearest byte.
    fn hex(colour: Hsla) -> u32 {
        let c = colour.to_rgb();
        [c.r, c.g, c.b, c.a]
            .into_iter()
            .fold(0, |acc, channel| (acc << 8) | byte(channel))
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rounded and clamped to 0..=255 first"
    )]
    fn byte(channel: f32) -> u32 {
        (channel * 255.).round().clamp(0., 255.) as u32
    }

    #[rstest]
    #[case::ink_2(Theme::dark().ink_2, 0xADA9A1FF)]
    #[case::sel(Theme::dark().sel, 0xF3F1ECC7)]
    #[case::key_hi(Theme::dark().key_hi, 0xFFFAF017)]
    #[case::glyph_down(Theme::dark().glyph_down, 0xFFFAF01C)]
    #[case::led_ring(Theme::dark().led_ring, 0xFFB224FF)]
    #[case::glow(Theme::dark().glow, 0xFFAA287A)]
    #[case::plate(Theme::dark().plate, 0xFFFAF006)]
    #[case::display_inset_1(Theme::dark().display_inset_1, 0x000000BF)]
    #[case::focus(Theme::dark().focus, 0xFFB22499)]
    fn token_matches_the_design_table(#[case] colour: Hsla, #[case] expected: u32) {
        assert_eq!(
            hex(colour),
            expected,
            "{:#010x} != {expected:#010x}",
            hex(colour)
        );
    }
}
