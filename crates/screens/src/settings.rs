//! Settings replace the remote, so playback controls cannot receive a stray click. A phone has
//! none.
use std::time::Duration;

use gpui::{
    App, Div, Entity, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, SharedString, Styled as _, Window, div, px, relative,
};
use sone_kit::{
    layout::{EQUALIZER_GLYPH, KNOB_RADIUS, KNOB_WIDTH, MARGIN, TITLE_STRIP, title_row},
    status_icon,
    theme::Theme,
    updates::{self, Failure, Updates},
    vm::Intent,
};
use sone_ui::{
    icon::{Icon, icon},
    key::{Key, Kind, gradient},
    motion, shadow,
};

use crate::{
    frame::{Frame, place},
    text, title,
};

const LATEST: &str = "https://github.com/markovejnovic/sone/releases/latest";
const GLYPH: Pixels = px(18.);
const LAMP: Pixels = px(7.);

pub type Open = Entity<bool>;

pub fn state(window: &mut Window, cx: &mut App) -> Open {
    window.use_keyed_state("settings", cx, |_, _| false)
}

pub fn toggle(state: &Open, cx: &mut App) {
    state.update(cx, |shown, cx| {
        *shown = !*shown;
        cx.notify();
    });
}

/// Opens Settings, with a lamp on it while something in there needs the user.
pub fn gear(frame: &Frame, state: &Open, cx: &App) -> Div {
    let lit = updates::current(cx)
        .and_then(|updates| updates.failure.as_ref())
        .is_some_and(Failure::stands_out);
    if !lit {
        return button(frame, state, Icon::Settings, "Settings");
    }
    let reach = EQUALIZER_GLYPH / 2. - px(1.5);
    let lamp = lamp(frame.theme.led_on)
        .debug_selector(|| "settings-lamp".into())
        .absolute()
        .left(relative(0.5))
        .top(relative(0.5))
        .ml(reach - LAMP / 2.)
        .mt(-reach - LAMP / 2.);
    button(frame, state, Icon::Settings, "Sone couldn’t update itself").child(lamp)
}

fn button(frame: &Frame, state: &Open, glyph: Icon, tip: &str) -> Div {
    let state = state.clone();
    let key = Key::new("settings-toggle", Kind::Glyph { open: false })
        .icon(glyph)
        .icon_size(EQUALIZER_GLYPH)
        .tooltip(format!("{tip} ({},)", text::SECONDARY))
        .on_press(move |_, cx| toggle(&state, cx))
        .size_full();
    let at = title_row(frame.metrics().window.width, frame.buttons);
    place(div(), at.corner).occlude().child(key)
}

fn lamp(colour: Hsla) -> Div {
    div().size(LAMP).rounded_full().bg(colour)
}

fn group(theme: &Theme, rows: Vec<Key>) -> Div {
    let rule = || div().h(px(1.)).ml(px(38.)).mr(px(7.)).bg(theme.key_edge);
    let group = div()
        .flex()
        .flex_col()
        .rounded(Kind::Plate.radius())
        .p(px(4.))
        .bg(theme.display)
        .border_1()
        .border_color(theme.key_edge);
    rows.into_iter().enumerate().fold(group, |group, (i, row)| {
        group.children((i > 0).then(rule)).child(row)
    })
}

fn row(theme: &Theme, id: &'static str, glyph: Icon, text: &'static str) -> Key {
    bare_row(id, icon(glyph, GLYPH, theme.ink_2), label(theme, text)).h(px(36.))
}

fn bare_row(id: &'static str, glyph: impl IntoElement, text: Div) -> Key {
    Key::new(id, Kind::Glyph { open: false })
        .w_full()
        .pl(px(12.))
        .pr(px(7.))
        .justify_start()
        .gap(px(8.))
        .child(glyph)
        .child(text.flex_1().min_w(px(0.)))
}

fn label(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .truncate()
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.ink)
        .child(text.into())
}

fn switch(theme: &Theme, id: &'static str, on: bool, window: &mut Window, cx: &mut App) -> Div {
    const INSET: f32 = 2.;
    const HEIGHT: f32 = INSET + KNOB_WIDTH + INSET;

    let slide = motion::watch(id, on, window, cx);
    let t = motion::ease_out(slide.progress(Duration::from_millis(110), window, cx));
    let position = if on { t } else { 1. - t };
    let off_track = theme.ink_3.blend(theme.ink_4);
    let track = if position > 0. {
        let tint = 0.55 * position;
        gradient(
            off_track.blend(theme.acc_top.opacity(tint)),
            off_track.blend(theme.acc_bot.opacity(tint)),
        )
    } else {
        off_track.into()
    };
    let cap = div()
        .absolute()
        .left(window.pixel_snap(px(KNOB_WIDTH.mul_add(position, INSET))))
        .top(px(INSET))
        .size(px(KNOB_WIDTH))
        .rounded(px(KNOB_RADIUS))
        .bg(gradient(
            theme.ink,
            theme.ink.blend(theme.ink_2.opacity(0.2)),
        ))
        .shadow(vec![shadow::outer(0., 1., 2., theme.key_shadow_1)])
        .flex()
        .items_center()
        .justify_center()
        .child(div().w(px(1.)).h(px(8.)).bg(theme.ink_3));
    div()
        .debug_selector(|| id.into())
        .relative()
        .flex_none()
        .w(px(HEIGHT + KNOB_WIDTH))
        .h(px(HEIGHT))
        .rounded(px(KNOB_RADIUS + INSET))
        .bg(track)
        .child(cap)
}

fn update_rows(theme: &Theme, updates: Updates, window: &mut Window, cx: &mut App) -> Vec<Key> {
    let on = updates.automatic;
    let switch = row(theme, "updates", Icon::Update, "Update Automatically")
        .child(switch(theme, "updates-switch", on, window, cx))
        .on_press(move |window, cx| {
            cx.global_mut::<Updates>().automatic = !on;
            window.refresh();
        });
    let mut rows = vec![switch];
    rows.extend(updates.failure.map(|failure| failure_row(theme, &failure)));
    rows
}

fn failure_row(theme: &Theme, failure: &Failure) -> Key {
    let (what, then) = match failure {
        Failure::Check => (
            "Couldn’t check for updates".into(),
            "Sone tries again every hour",
        ),
        Failure::Signature => (
            "Couldn’t verify an update".into(),
            "Not signed by Sone, so not installed",
        ),
        Failure::Install(version) => (
            format!("Couldn’t install Sone {version}"),
            "Get it from GitHub",
        ),
    };
    let colour = if failure.stands_out() {
        theme.led_on
    } else {
        theme.ink_3
    };
    let then = div()
        .truncate()
        .text_size(px(11.))
        .line_height(px(15.))
        .text_color(theme.ink_2)
        .child(then);
    let row = bare_row(
        "update-failure",
        div()
            .flex_none()
            .w(GLYPH)
            .flex()
            .justify_center()
            .child(lamp(colour)),
        div()
            .debug_selector(|| "update-failure".into())
            .child(label(theme, what).line_height(px(18.)))
            .child(then),
    )
    .h(px(46.));
    match failure {
        Failure::Check | Failure::Signature => row,
        Failure::Install(_) => row.on_press(|_, cx| cx.open_url(LATEST)),
    }
}

fn about(theme: &Theme) -> Div {
    let version = div()
        .debug_selector(|| "settings-version".into())
        .text_color(theme.ink_2)
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(concat!("Sone ", env!("CARGO_PKG_VERSION")));
    let github = div().debug_selector(|| "settings-github".into()).child(
        Key::new("github", Kind::Glyph { open: false })
            .size(px(24.))
            .icon(Icon::Github)
            .icon_size(px(16.))
            .tooltip("View Sone on GitHub")
            .on_press(|_, cx| cx.open_url("https://github.com/markovejnovic/sone")),
    );
    div()
        .flex()
        .justify_center()
        .items_center()
        .gap(px(3.))
        .mb(px(12.))
        .child(version)
        .child(github)
}

pub fn card(frame: &Frame, state: &Open, window: &mut Window, cx: &mut App) -> Div {
    let theme = &frame.theme;
    let in_bar = status_icon::is_on(cx);
    let title_row = title_row(frame.metrics().window.width, frame.buttons);
    let heading = place(div(), title_row.header)
        .text_size(px(15.))
        .line_height(px(18.))
        .font_weight(FontWeight::BOLD)
        .text_color(theme.ink)
        .child("Sone Settings");
    let menu_bar = status_icon::SUPPORTED.then(|| {
        row(theme, "status-icon", Icon::MenuBar, "Show in Menu Bar")
            .child(switch(theme, "menu-bar-switch", in_bar, window, cx))
            .on_press(move |window, cx| {
                if in_bar {
                    status_icon::turn_off(window, cx);
                } else {
                    status_icon::turn_on(window, cx);
                }
                window.refresh();
            })
    });
    let updates = updates::current(cx)
        .cloned()
        .map(|updates| update_rows(theme, updates, window, cx));
    let preferences: Vec<_> = menu_bar
        .into_iter()
        .chain(updates.into_iter().flatten())
        .collect();
    let preferences = (!preferences.is_empty())
        .then(|| group(theme, preferences).debug_selector(|| "settings-preferences".into()));
    let close = state.clone();
    let emit = frame.emit.clone();
    let shortcut = |key| {
        div()
            .text_size(px(13.))
            .text_color(theme.ink_2)
            .child(format!("{}{key}", text::SECONDARY))
    };
    let search = row(theme, "search-again", Icon::Retry, "Rescan Network")
        .child(shortcut('R'))
        .on_press(move |window, cx| {
            toggle(&close, cx);
            emit.send(Intent::SearchAgain, window, cx);
        });
    let quit = row(theme, "quit", Icon::Power, "Quit Sone")
        .child(shortcut('Q'))
        .on_press(|_, cx| cx.quit());
    let actions = group(theme, vec![search, quit]).debug_selector(|| "settings-actions".into());
    let body = div()
        .absolute()
        .top(TITLE_STRIP + px(12.))
        .bottom(MARGIN)
        .left(MARGIN)
        .right(MARGIN)
        .flex()
        .flex_col()
        .children(preferences)
        .child(div().flex_1())
        .child(about(theme))
        .child(actions);
    div()
        .relative()
        .size_full()
        .child(title::strip(frame))
        .child(heading)
        .child(body)
        .child(button(frame, state, Icon::SettingsClose, "Close Settings"))
}
