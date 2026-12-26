mod header;

use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, Bounds, Div, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, point, px, size,
};
use sone_kit::{
    APP_NAME,
    layout::{
        EQUALIZER_GLYPH, LevelLayout, MARGIN, MOBILE, Numeral, TITLE_STRIP, TitleRow, level_layout,
        message_layout, title_row,
    },
    theme::Theme,
    vm::{Art, Current, Intent, Line, Page, Phase, PictureState, SourceTag, VolumeReadout},
};
use sone_ui::{
    icon::{Icon, icon},
    key::{Key, Kind},
    legend::{Caps, caps, numeral},
    picture::Picture,
    ruler::{RULER_HEIGHT, Ruler, VolumeInput},
    shadow,
};
use sone_units::Volume;

use crate::{
    frame::{Frame, bounds, place},
    text,
};

const FACE_RADIUS: f32 = 18.;
const NAME_SIZE: f32 = 15.;
const NAME_LINE: f32 = 18.;
const SAME_NETWORK: &str = if cfg!(target_os = "macos") {
    "Check that this Mac and the speakers are on the same network."
} else if MOBILE {
    "Check that this phone and the speakers are on the same network."
} else {
    "Check that this computer and the speakers are on the same network."
};

pub fn display(frame: &Frame, window: &Window) -> Div {
    let theme = &frame.theme;
    let face = place(
        div(),
        bounds(
            px(0.),
            px(0.),
            frame.metrics().window.width,
            TITLE_STRIP + frame.metrics().display,
        ),
    )
    .rounded_b(px(FACE_RADIUS))
    .bg(theme.display)
    .overflow_hidden()
    .shadow(vec![
        shadow::inner(0., -1., 0., theme.display_edge),
        shadow::outer(0., 1., 0., theme.key_hi),
    ]);
    let row = title_row(frame.metrics().window.width, frame.buttons);
    match (frame.vm.phase, frame.current()) {
        (Phase::Blank, _) | (Phase::Ready, None) => face,
        (Phase::Discovering, _) => face.children(searching(frame, Search::Listening, &row, window)),
        (Phase::NoneFound, _) => face.children(searching(frame, Search::Gave, &row, window)),
        (Phase::Ready, Some(current)) => {
            let header = room_header(frame, current, &row, window);
            let body = (frame.page().is_none() && frame.vm.rooms.is_none())
                .then(|| body(frame).children(readout(frame, current, window)));
            let face = face.child(header).children(body);
            if frame.at.inline_sound.is_some() {
                // With the sound controls in view there is no equalizer, so its place is free.
                face.child(rooms_key(frame, row.equalizer))
            } else {
                face.child(rooms_key(frame, row.rooms)).child(equalizer(
                    frame,
                    current,
                    row.equalizer,
                ))
            }
        }
    }
}

fn polling_tooltip() -> SharedString {
    let (firewall, fix) = if cfg!(target_os = "macos") {
        (
            "the macOS firewall",
            " in System Settings › Network › Firewall",
        )
    } else if cfg!(windows) {
        (
            "Windows Firewall",
            " in Windows Security › Firewall & network protection",
        )
    } else {
        ("a firewall", "")
    };
    format!(
        "Live updates are blocked, probably by {firewall}. {APP_NAME} checks every 2 s instead. \
         Allow incoming connections for {APP_NAME}{fix}."
    )
    .into()
}

fn body(frame: &Frame) -> Div {
    place(
        div(),
        bounds(MARGIN, TITLE_STRIP, frame.metrics().dw, frame.at.display),
    )
}

fn room_header(frame: &Frame, current: &Current, row: &TitleRow, window: &Window) -> Div {
    let polling = frame.vm.polling.then(|| header::Status {
        word: "POLLING",
        tooltip: Some(polling_tooltip()),
    });
    header::Header {
        name: current.name.clone(),
        others: text::others(current.with.as_ref()),
        size: px(NAME_SIZE),
        line_height: px(NAME_LINE),
        status: polling,
        flags: &current.flags,
    }
    .draw(
        if frame.at.inline_sound.is_some() {
            Bounds::new(
                row.header.origin,
                size(
                    row.equalizer.left() - px(6.) - row.header.left(),
                    row.header.size.height,
                ),
            )
        } else {
            row.header
        },
        &frame.theme,
        window,
        |name| {
            let press = frame.emit.press(Intent::ToggleRooms);
            div()
                .id("rooms-title")
                .min_w(px(0.))
                .occlude()
                .cursor_pointer()
                .on_click(move |_, window, cx| press(window, cx))
                .child(name)
                .into_any_element()
        },
    )
}

fn rooms_key(frame: &Frame, bounds: Bounds<Pixels>) -> AnyElement {
    let open = frame.vm.rooms.is_some();
    let key = Key::new("rooms", Kind::Glyph { open })
        .icon(Icon::Link)
        .icon_size(EQUALIZER_GLYPH)
        .tooltip(if open {
            "Close Rooms (Esc)"
        } else {
            "Rooms (G)"
        })
        .on_press(frame.emit.press(Intent::ToggleRooms))
        .size_full();
    place(div(), bounds).occlude().child(key).into_any_element()
}

fn readout(frame: &Frame, current: &Current, window: &Window) -> Vec<AnyElement> {
    let theme = &frame.theme;
    let LevelLayout {
        art,
        numeral,
        line,
        ruler,
        mute,
        ..
    } = level_layout(frame.metrics().dw, frame.at.display, current.art.into());
    let entry = current.volume.entry.is_some();
    vec![
        picture(current, art).into_any_element(),
        numeral_and_caption(
            frame.metrics().dw,
            &current.volume,
            &numeral,
            current.muted,
            theme,
            window,
        )
        .into_any_element(),
        place(
            now_playing(&current.line, line.size.width, theme, window),
            line,
        )
        .into_any_element(),
        Ruler::new("ruler", ruler.size.width, current.volume.value)
            .muted(current.muted)
            .hide_fill(entry)
            .absolute()
            .left(ruler.origin.x)
            .top(ruler.origin.y)
            .h(RULER_HEIGHT)
            .into_any_element(),
        volume_input(frame, current, track(ruler), &numeral),
        mute_button(frame, current, mute),
    ]
}

fn mute_button(frame: &Frame, current: &Current, bounds: Bounds<Pixels>) -> AnyElement {
    let muted = current.muted;
    let (glyph, tooltip) = if muted {
        (Icon::SpeakerMute, "Unmute (M)")
    } else {
        (Icon::Speaker, "Mute (M)")
    };
    let key = Key::new("mute", Kind::Glyph { open: muted })
        .icon(glyph)
        .icon_size(EQUALIZER_GLYPH)
        .disabled(current.volume.value.is_none())
        .tooltip(tooltip)
        .on_press(frame.emit.press(Intent::ToggleMute))
        .size_full();
    place(div(), bounds).occlude().child(key).into_any_element()
}

fn equalizer(frame: &Frame, current: &Current, bounds: Bounds<Pixels>) -> AnyElement {
    let open = frame.page() == Some(Page::Sound) && !current.offline();
    let (w, h) = (bounds.size.width, bounds.size.height);
    let (glyph, lit_caps) = if open {
        let caps = icon(Icon::EqualizerCaps, EQUALIZER_GLYPH, frame.theme.led_ring)
            .absolute()
            .left((w - EQUALIZER_GLYPH) / 2.)
            .top((h - EQUALIZER_GLYPH) / 2.);
        (Icon::EqualizerTracks, Some(caps))
    } else {
        (Icon::Equalizer, None)
    };
    let tooltip = if open {
        "Close Sound (Esc)"
    } else {
        "Sound (S)"
    };
    let key = Key::new("equalizer", Kind::Glyph { open })
        .icon(glyph)
        .icon_size(EQUALIZER_GLYPH)
        .disabled(current.offline())
        .tooltip(tooltip)
        .on_press(frame.emit.press(Intent::TogglePage(Page::Sound)))
        .children(lit_caps)
        .size_full();
    place(div(), bounds).occlude().child(key).into_any_element()
}

fn picture(current: &Current, placement: sone_kit::layout::Placement) -> Picture {
    Picture::new("display-picture", current.art, placement)
        .state(current.picture)
        .member(current.behind)
}

pub fn current_picture(dw: Pixels, height: Pixels, current: &Current) -> Picture {
    let layout = level_layout(dw, height, current.art.into());
    picture(current, layout.art)
}

fn track(ruler: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        ruler.origin,
        size(ruler.size.width, px(sone_kit::layout::TRACK_HEIGHT)),
    )
}

fn volume_input(
    frame: &Frame,
    current: &Current,
    track: Bounds<Pixels>,
    numeral: &Numeral,
) -> AnyElement {
    let numeral_box = Bounds::new(
        point(numeral.right - numeral.width, numeral.top),
        size(numeral.width, numeral.size),
    );
    let (steps, starts) = (frame.emit.clone(), frame.emit.clone());
    VolumeInput::new("volume-input", current.volume.value)
        .track(track)
        .numeral(numeral_box)
        .on_volume(frame.emit.gesture(Intent::Volume))
        .on_step(move |by, window, cx| steps.send(Intent::VolumeStep(by), window, cx))
        .on_start_entry(move |window, cx| starts.send(Intent::StartEntry, window, cx))
        .into_any_element()
}

const CARET_W: f32 = 3.;
const CARET_GAP: f32 = 3.;

fn numeral_and_caption(
    dw: Pixels,
    readout: &VolumeReadout,
    numeral: &Numeral,
    muted: bool,
    theme: &Theme,
    window: &Window,
) -> Div {
    const CAPTION_INSET: f32 = 3.;
    let n = numeral.size;
    let ink = if muted && readout.entry.is_none() {
        theme.ink_3
    } else {
        theme.ink
    };
    let digits = match (&readout.entry, readout.value) {
        (Some(typed), _) => typed_volume(typed, numeral, theme, window),
        (None, Some(Volume::MAX)) => seated(
            Volume::MAX.to_string(),
            three_digits(numeral, window),
            n,
            ink,
            window,
        ),
        (None, Some(value)) => numeral_text(value.to_string(), n, ink),
        (None, None) => numeral_text("\u{2013}\u{2013}", n, theme.ink_3),
    };
    #[cfg(target_os = "android")]
    if numeral.centered {
        return div()
            .absolute()
            .left_0()
            .top(numeral.top)
            .w(dw)
            .flex()
            .flex_col()
            .items_center()
            .child(digits)
            .children(
                text::caption(readout)
                    .map(|caption| caps(Caps::Caption, caption, theme.ink_2).mt(px(2.))),
            );
    }
    div()
        .absolute()
        .right(dw - numeral.right)
        .top(numeral.top)
        .h(n)
        .flex()
        .items_start()
        .debug_selector(|| "numeral".into())
        .child(digits)
        .children(text::caption(readout).map(|caption| {
            caps(Caps::Caption, caption, theme.ink_2)
                .absolute()
                .right(px(CAPTION_INSET))
                .top(numeral.caption_top - numeral.top)
        }))
}

fn numeral_text(text: impl Into<SharedString>, size: Pixels, colour: gpui::Hsla) -> Div {
    numeral(text, size, FontWeight::LIGHT, colour)
}

fn three_digits(numeral: &Numeral, window: &Window) -> Pixels {
    let room = numeral.width - px(CARET_GAP + CARET_W);
    let natural = text::width("100", numeral.hundred, FontWeight::LIGHT, window);
    if natural <= room {
        numeral.hundred
    } else {
        numeral.hundred * (room / natural)
    }
}

fn seated(
    text: impl Into<SharedString>,
    size: Pixels,
    n: Pixels,
    colour: gpui::Hsla,
    window: &Window,
) -> Div {
    let drop = text::baseline(n, n, FontWeight::LIGHT, window)
        - text::baseline(size, size, FontWeight::LIGHT, window);
    numeral_text(text, size, colour).mt(drop)
}

fn typed_volume(typed: &SharedString, numeral: &Numeral, theme: &Theme, window: &Window) -> Div {
    const CARET_H_EM: f32 = 0.72;
    const CARET_FOOT_EM: f32 = 0.08;
    let n = numeral.size;
    let size = if typed.len() > 2 {
        three_digits(numeral, window)
    } else {
        n
    };
    let caret_h = size * CARET_H_EM;
    let caret_top =
        text::baseline(n, n, FontWeight::LIGHT, window) + size * CARET_FOOT_EM - caret_h;
    div()
        .flex()
        .items_start()
        .child(seated(typed.clone(), size, n, theme.ink, window))
        .child(
            div()
                .flex_none()
                .ml(px(CARET_GAP))
                .mt(caret_top)
                .w(px(CARET_W))
                .h(caret_h)
                .rounded(px(CARET_W / 2.))
                .bg(theme.led_on)
                .debug_selector(|| "caret".into()),
        )
}

pub fn name(
    room: &SharedString,
    others: Option<&SharedString>,
    width: Pixels,
    size: Pixels,
    line_height: Pixels,
    theme: &Theme,
    window: &Window,
) -> Div {
    let others = others.map(others_text);
    let others_w = others.as_ref().map_or(px(0.), |others| {
        text::prose_width(&[(others, FontWeight::MEDIUM)], size, window).ceil()
    });
    // The room's name comes first: what it is grouped with gets whatever is left.
    let kept =
        text::prose_width(&[(room, FontWeight::SEMIBOLD)], size, window).min(px(text::NAME_KEEPS));
    let room_w = (width - others_w).max(kept);
    let room = text::fit(room, room_w, size, FontWeight::SEMIBOLD, window);
    div()
        .flex()
        .min_w(px(0.))
        .whitespace_nowrap()
        .text_size(size)
        .line_height(line_height)
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.ink)
                .child(room),
        )
        .children(others.map(|others| {
            div()
                .min_w(px(0.))
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.ink_2)
                .child(others)
        }))
}

pub fn others_text(others: &SharedString) -> SharedString {
    format!(" {others}").into()
}

fn now_playing(line: &Line, width: Pixels, theme: &Theme, window: &Window) -> Div {
    const SIZE: f32 = 13.;
    const TAG_GAP: f32 = 6.;
    const MARK: f32 = 14.;
    const AIRPLAY: &str = "AIRPLAY";
    let base = || {
        div()
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_size(px(SIZE))
            .line_height(px(17.))
    };
    let plain = |text: SharedString, ink| {
        base()
            .text_color(ink)
            .child(div().min_w(px(0.)).truncate().child(text))
    };
    let (tag, title, rest) = match line {
        Line::Playing { tag, title, rest } => (tag, title, rest),
        Line::Nothing => return plain(text::NOTHING_PLAYING.into(), theme.ink_2),
        Line::Message(message) => return plain(message.clone(), theme.ink),
        Line::Offline(status) => return plain(status.clone(), theme.ink_2),
    };
    let tag_w = tag.map_or(px(0.), |tag| match tag {
        SourceTag::Spotify => px(MARK + TAG_GAP),
        SourceTag::AirPlay => text::caps_width(AIRPLAY, Caps::Tag, window).ceil() + px(TAG_GAP),
    });
    let title_w = text::prose_width(&[(title, FontWeight::SEMIBOLD)], px(SIZE), window);
    let left = width - tag_w - title_w.ceil();
    let fits = left >= px(0.);
    let rest = rest.as_ref().filter(|rest| {
        let width = |text: &str| text::prose_width(&[(text, FontWeight::NORMAL)], px(SIZE), window);
        let cut: String = rest.chars().take(1).chain(['\u{2026}']).collect();
        left >= px(REST_GAP) + width(rest).min(width(&cut))
    });
    let title = div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.ink)
        .debug_selector(|| "now-playing-title".into())
        .child(title.clone());
    base()
        .text_color(theme.ink_2)
        .children(tag.map(|tag| {
            match tag {
                SourceTag::Spotify => icon(Icon::Spotify, px(MARK), theme.ink_2)
                    .mr(px(TAG_GAP))
                    .into_any_element(),
                SourceTag::AirPlay => caps(Caps::Tag, AIRPLAY, theme.ink_2)
                    .mr(px(TAG_GAP))
                    .into_any_element(),
            }
        }))
        .child(if fits {
            title.flex_none()
        } else {
            title.flex_1().min_w(px(0.)).truncate()
        })
        .children(rest.map(|rest| {
            div()
                .flex_1()
                .min_w(px(0.))
                .ml(px(REST_GAP))
                .truncate()
                .debug_selector(|| "now-playing-rest".into())
                .child(rest.clone())
        }))
}

const REST_GAP: f32 = 7.;

const BREATH: Duration = Duration::from_millis(1600);
const BREATH_LOW: f32 = 0.4;
const BREATH_FPS: f32 = 30.;

fn breath(t: f32) -> f32 {
    let wave = 0.5f32.mul_add((t * std::f32::consts::TAU).cos(), 0.5);
    (1. - BREATH_LOW).mul_add(wave, BREATH_LOW)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Search {
    Listening,
    Gave,
}

fn searching(frame: &Frame, search: Search, row: &TitleRow, window: &Window) -> Vec<AnyElement> {
    let theme = &frame.theme;
    let layout = message_layout(frame.metrics().dw, frame.at.display, Art::Generic.into());
    let (title, lines) = match search {
        Search::Listening => (
            "Looking for speakers",
            [
                "Listening for Sonos players on this network.",
                "Usually under a second.",
            ],
        ),
        Search::Gave => (
            "No speakers found",
            ["Nothing answered in 10 seconds.", SAME_NETWORK],
        ),
    };
    let header = header::Header {
        name: title.into(),
        others: None,
        size: px(NAME_SIZE),
        line_height: px(NAME_LINE),
        status: None,
        flags: &[],
    };
    let [first, second] = lines;
    let message = place(div(), layout.column)
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(6.))
        .text_color(theme.ink_2)
        .child(div().text_size(px(12.5)).line_height(px(17.)).child(first))
        .child(div().text_size(px(11.)).line_height(px(15.)).child(second));
    let picture =
        Picture::new("display-picture", Art::Generic, layout.art).state(PictureState::Offline);
    let picture = match search {
        Search::Listening => div()
            .child(picture)
            .with_animation(
                "searching-breath",
                Animation::new(BREATH).repeat().with_max_fps(BREATH_FPS),
                |picture, t| picture.opacity(breath(t)),
            )
            .into_any_element(),
        Search::Gave => picture.into_any_element(),
    };
    let body = body(frame).child(picture).child(message);
    vec![
        header
            .draw(
                row.header_wide,
                theme,
                window,
                IntoElement::into_any_element,
            )
            .into_any_element(),
        body.into_any_element(),
    ]
}
