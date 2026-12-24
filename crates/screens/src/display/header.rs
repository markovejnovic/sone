use gpui::{
    AnyElement, Bounds, Div, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use sone_kit::theme::Theme;
use sone_ui::{
    legend::{Caps, caps},
    tooltip::Tooltip,
};

use crate::{
    display::{name, others_text},
    frame::place,
    text,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub word: &'static str,
    pub tooltip: Option<SharedString>,
}

const GAP_AFTER_NAME: f32 = 8.;
const GAP_BETWEEN_FLAGS: f32 = 7.;

pub struct Header<'a> {
    pub name: SharedString,
    pub others: Option<SharedString>,
    pub size: Pixels,
    pub line_height: Pixels,
    pub status: Option<Status>,
    pub flags: &'a [SharedString],
}

impl Header<'_> {
    pub fn draw(&self, bounds: Bounds<Pixels>, theme: &Theme, window: &Window) -> Div {
        let status = self.status.as_ref().map_or(px(0.), |status| {
            px(GAP_BETWEEN_FLAGS) + text::caps_width(status.word, Caps::Flag, window).ceil()
        });
        let widths: Vec<Pixels> = self.flags[..self.flags.len().min(3)]
            .iter()
            .map(|flag| text::caps_width(flag, Caps::Flag, window).ceil())
            .collect();
        let kept = self.fitting(bounds.size.width, status, &widths, window);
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
