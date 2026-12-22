//! The tooltip every key, fader and lamp carries (design.md sections 3 and 5.3).
//!
//! System look: 11 / 14 Regular `ink` on `display`, a 1 pt `key-edge` hairline, radius 6. Text
//! is sentence case and names the action and its shortcut (`Mute (M)`). GPUI shows it after its
//! default delay.

use dial_kit::theme::Theme;
use gpui::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div, px,
};

use crate::shadow;

/// Wider text wraps, as the `POLLING` explanation does.
const MAX_WIDTH: f32 = 260.;

/// A tooltip's view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tooltip {
    text: SharedString,
}

impl Tooltip {
    /// A builder for `.tooltip(..)` that shows `text`.
    pub fn text(
        text: impl Into<SharedString>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, cx| cx.new(|_| Self { text: text.clone() }).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<Theme>();
        div()
            .max_w(px(MAX_WIDTH))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(theme.display)
            .border_1()
            .border_color(theme.key_edge)
            .shadow(vec![shadow::outer(0., 2., 6., theme.key_shadow_2)])
            .text_size(px(11.))
            .line_height(px(14.))
            .text_color(theme.ink)
            .child(self.text.clone())
    }
}
