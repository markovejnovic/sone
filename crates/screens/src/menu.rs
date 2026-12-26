//! The power button in the title strip and the menu under it: where Sone lives, searching the
//! network again, and the way out.

use gpui::{
    AnyElement, App, Bounds, Entity, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, Pixels, Styled as _, Window, div, px,
};
use sone_kit::{
    APP_NAME,
    layout::{EQUALIZER_GLYPH, MARGIN, TITLE_STRIP},
    status_icon,
    theme::Theme,
    vm::Intent,
};
use sone_ui::{
    icon::Icon,
    key::{Key, Kind, LEGEND_GAP},
    shadow,
};

use crate::frame::{Emit, place};

const WIDTH: Pixels = px(184.);
const ROW: Pixels = px(36.);
const SECONDARY_ROW: Pixels = px(28.);
const CHECKBOX: Pixels = px(16.);
/// Where a secondary row starts.
const INSET: Pixels = px(10.);
const SECONDARY: Kind = Kind::Glyph { open: false };

/// Whether the menu is down.
pub type Open = Entity<bool>;

pub fn open_state(window: &mut Window, cx: &mut App) -> Open {
    window.use_keyed_state("power-menu", cx, |_, _| false)
}

pub fn close(open: &Open, cx: &mut App) {
    open.update(cx, |open, cx| {
        *open = false;
        cx.notify();
    });
}

pub fn power(
    open: &Open,
    at: Bounds<Pixels>,
    theme: &Theme,
    emit: &Emit,
    window: &Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    // A menu does not outlive the window losing the keyboard.
    if !window.is_window_active() {
        open.update(cx, |open, _| *open = false);
    }
    let down = *open.read(cx);
    let toggle = open.clone();
    let key = Key::new("power", Kind::Glyph { open: down })
        .icon(Icon::Power)
        .icon_size(EQUALIZER_GLYPH)
        .tooltip("Options")
        .on_press(move |_, cx| {
            toggle.update(cx, |open, cx| {
                *open = !*open;
                cx.notify();
            });
        })
        .size_full();
    let mut elements = vec![place(div(), at).occlude().child(key).into_any_element()];
    if !down {
        return elements;
    }

    // Anything outside the menu, the power button included, only puts it away.
    let dismiss = open.clone();
    let outside = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| close(&dismiss, cx));
    let card = div()
        .absolute()
        .top(TITLE_STRIP)
        .right(MARGIN)
        .w(WIDTH)
        .flex()
        .flex_col()
        .gap(px(6.))
        .p(px(6.))
        .rounded(px(14.))
        .bg(theme.display)
        .border_1()
        .border_color(theme.key_edge)
        .shadow(vec![shadow::outer(0., 4., 12., theme.key_shadow_2)])
        .occlude()
        .child(
            div()
                .flex()
                .flex_col()
                .child(status_icon_row(open, cx))
                .child(
                    row(
                        "search-again",
                        SECONDARY,
                        "Search Again",
                        open,
                        emit.press(Intent::SearchAgain),
                    )
                    .h(SECONDARY_ROW)
                    .justify_start()
                    // Past the checkbox, so that the two legends line up.
                    .pl(INSET + CHECKBOX + LEGEND_GAP),
                ),
        )
        .child(row(
            "quit",
            Kind::Raised,
            format!("Quit {APP_NAME}"),
            open,
            |_, cx| cx.quit(),
        ));
    elements.push(outside.into_any_element());
    elements.push(card.into_any_element());
    elements
}

/// A checkbox for whether Sone lives in the menu bar.
fn status_icon_row(open: &Open, cx: &App) -> Key {
    let (icon, toggle): (Icon, fn(&mut Window, &mut App)) = if status_icon::is_on(cx) {
        (Icon::CheckboxOn, status_icon::turn_off)
    } else {
        (Icon::Checkbox, status_icon::turn_on)
    };
    let label = status_icon::ENTER_LABEL.unwrap_or_default();
    row("status-icon", SECONDARY, label, open, toggle)
        .icon(icon)
        .icon_size(CHECKBOX)
        .h(SECONDARY_ROW)
        .justify_start()
        .px(INSET)
}

fn row(
    id: &'static str,
    kind: Kind,
    label: impl Into<gpui::SharedString>,
    open: &Open,
    act: impl Fn(&mut Window, &mut App) + 'static,
) -> Key {
    let open = open.clone();
    Key::new(id, kind)
        .legend(label)
        .on_press(move |window, cx| {
            close(&open, cx);
            act(window, cx);
        })
        .w_full()
        .h(ROW)
}
