//! Faceplate printing: brackets (design.md 5.4 and 5.8).
//!
//! Printing is ink on the face, not a control: `print` capitals and hairline brackets. Brackets
//! take coordinates in their parent's space (the keys they annotate) and position themselves.

use dial_kit::theme::Theme;
use gpui::{
    App, IntoElement, ParentElement as _, Pixels, RenderOnce, SharedString, Styled, Window, div, px,
};

use crate::{
    icon::{Icon, icon},
    legend::{Caps, caps},
};

/// A ∩ bracket printed 9 pt above a row of keys, with a label on it (`HOME THEATRE`).
#[derive(Debug, IntoElement)]
pub struct BracketAbove {
    label: SharedString,
    left: Pixels,
    right: Pixels,
    row_top: Pixels,
}

impl BracketAbove {
    /// Spans the keys from `left` to `right` (inset 6 at both ends) whose row starts at
    /// `row_top`.
    #[must_use]
    pub fn new(
        label: impl Into<SharedString>,
        left: Pixels,
        right: Pixels,
        row_top: Pixels,
    ) -> Self {
        Self {
            label: label.into(),
            left,
            right,
            row_top,
        }
    }
}

impl RenderOnce for BracketAbove {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        const INSET: f32 = 6.;
        const LABEL_BOX: f32 = 100.;
        let theme = cx.global::<Theme>();
        let (x0, x1) = (self.left + px(INSET), self.right - px(INSET));
        let middle = (x0 + x1) / 2.;
        div()
            .absolute()
            .top_0()
            .left_0()
            .child(
                div()
                    .absolute()
                    .left(x0)
                    .top(self.row_top - px(9.))
                    .w(x1 - x0)
                    .h(px(5.))
                    .border_t_1()
                    .border_l_1()
                    .border_r_1()
                    .border_color(theme.print)
                    .rounded_t(px(3.))
                    .opacity(0.85),
            )
            .child(
                div()
                    .absolute()
                    .left(middle - px(LABEL_BOX / 2.))
                    .top(self.row_top - px(14.))
                    .w(px(LABEL_BOX))
                    .flex()
                    .justify_center()
                    .child(div().px(px(5.)).bg(theme.display).child(caps(
                        Caps::Print,
                        &self.label,
                        theme.print,
                    ))),
            )
    }
}

/// The U printed under the tray from the first to the last key of the current room's group,
/// with the `link` glyph on it.
#[derive(Debug, IntoElement)]
pub struct TrayBracket {
    left: Pixels,
    right: Pixels,
    tray_bottom: Pixels,
}

impl TrayBracket {
    /// Spans the keys from `left` to `right` (inset 10 at both ends) of a tray ending at
    /// `tray_bottom`.
    #[must_use]
    pub const fn new(left: Pixels, right: Pixels, tray_bottom: Pixels) -> Self {
        Self {
            left,
            right,
            tray_bottom,
        }
    }
}

impl RenderOnce for TrayBracket {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        const INSET: f32 = 10.;
        let theme = cx.global::<Theme>();
        let (x0, x1) = (self.left + px(INSET), self.right - px(INSET));
        let middle = (x0 + x1) / 2.;
        div()
            .absolute()
            .top_0()
            .left_0()
            .child(
                div()
                    .absolute()
                    .left(x0)
                    .top(self.tray_bottom + px(3.))
                    .w(x1 - x0)
                    .h(px(5.))
                    .border_b_1()
                    .border_l_1()
                    .border_r_1()
                    .border_color(theme.print)
                    .rounded_b(px(3.))
                    .opacity(0.8),
            )
            .child(
                div()
                    .absolute()
                    .left(middle - px(9.))
                    .top(self.tray_bottom - px(1.))
                    .w(px(18.))
                    .h(px(12.))
                    .flex()
                    .justify_center()
                    .bg(theme.shell_bot)
                    .child(icon(Icon::Link, px(12.), theme.print)),
            )
    }
}
