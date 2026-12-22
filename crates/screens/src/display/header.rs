//! The display's header in its title row (design.md 5.1): the room's name on the left, the
//! annunciator flags on the right, and `POLLING` rightmost while events are blocked.
//!
//! Up to three flags sit at the right, the highest priority rightmost. When they do not fit,
//! they drop from the left (the lowest priority first) until the room name keeps
//! `min(its width, 96)` beside the members (`+ Kitchen`, never cut); widths are measured by
//! shaping the text, as it will be drawn. A room's header leaves the row's right end to the
//! equalizer button.

use dial_kit::theme::Theme;
use dial_ui::{
    legend::{Caps, caps},
    tooltip::Tooltip,
};
use gpui::{
    AnyElement, Bounds, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::{
    display::{name, others_text},
    frame::place,
    text,
};

/// The status flag: its word (`POLLING`) and what it means, if it needs saying.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub word: &'static str,
    pub tooltip: Option<SharedString>,
}

const GAP_AFTER_NAME: f32 = 8.;
const GAP_BETWEEN_FLAGS: f32 = 7.;

/// What the header shows.
pub struct Header<'a> {
    pub name: SharedString,
    /// `+ Kitchen`, drawn after the name in Medium `ink-2`.
    pub others: Option<SharedString>,
    pub size: Pixels,
    pub line_height: Pixels,
    pub status: Option<Status>,
    /// Highest priority first; at most three.
    pub flags: &'a [SharedString],
}

impl Header<'_> {
    /// The header laid out in `bounds`, in display coordinates.
    pub fn draw(&self, bounds: Bounds<Pixels>, theme: &Theme, window: &Window) -> Div {
        // Whole points, as GPUI lays the words out, so the name is never given more than is left.
        let status = self.status.as_ref().map_or(px(0.), |status| {
            px(GAP_BETWEEN_FLAGS) + text::caps_width(status.word, Caps::Flag, window).ceil()
        });
        let widths: Vec<Pixels> = self.flags[..self.flags.len().min(3)]
            .iter()
            .map(|flag| text::caps_width(flag, Caps::Flag, window).ceil())
            .collect();
        let kept = self.fitting(bounds.size.width, status, &widths, window);
        // A gap follows each flag, but the last only when the status flag comes after it.
        let last_gap = if kept > 0 && self.status.is_none() {
            px(GAP_BETWEEN_FLAGS)
        } else {
            px(0.)
        };
        let flags_w = widths[..kept]
            .iter()
            .map(|width| *width + px(GAP_BETWEEN_FLAGS))
            .sum::<Pixels>()
            - last_gap;
        let name_w = bounds.size.width - px(GAP_AFTER_NAME) - status - flags_w;
        let flags = self.flags[..kept]
            .iter()
            .rev()
            .map(|flag| caps(Caps::Flag, flag.clone(), theme.ink_2).into_any_element());
        place(
            div(),
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
        )
        .flex()
        .items_center()
        .gap(px(GAP_AFTER_NAME))
        .child(
            name(
                &self.name,
                self.others.as_ref(),
                name_w,
                self.size,
                self.line_height,
                theme,
                window,
            )
            .flex_1(),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(GAP_BETWEEN_FLAGS))
                .children(flags)
                .children(
                    self.status
                        .as_ref()
                        .map(|status| status_flag(status, theme)),
                ),
        )
    }

    /// How many of the flags, `widths` wide, fit beside the name and the status flag, `status`
    /// wide with its gap.
    fn fitting(
        &self,
        available: Pixels,
        status: Pixels,
        widths: &[Pixels],
        window: &Window,
    ) -> usize {
        if widths.is_empty() {
            return 0;
        }
        let name = text::prose_width(&[(&self.name, FontWeight::SEMIBOLD)], self.size, window);
        // `name` never cuts the members, so they keep their whole (rounded) width.
        let members = self.others.as_ref().map_or(px(0.), |others| {
            text::prose_width(
                &[(&others_text(others), FontWeight::MEDIUM)],
                self.size,
                window,
            )
            .ceil()
        });
        let widths: Vec<f32> = widths.iter().copied().map(f32::from).collect();
        text::flags_that_fit(
            f32::from(available),
            f32::from(name),
            f32::from(members),
            f32::from(status),
            &widths,
        )
    }
}

/// The rightmost flag: its word, and its tooltip if it has one.
fn status_flag(status: &Status, theme: &Theme) -> AnyElement {
    let flag = caps(Caps::Flag, status.word, theme.ink_2);
    match status.tooltip.clone() {
        Some(text) => div()
            .id("status-flag")
            .child(flag)
            .tooltip(Tooltip::text(text))
            .into_any_element(),
        None => flag.into_any_element(),
    }
}
