//! The display (design.md sections 2.4, 5.1, 6.3 and 7): the face across the window's top and
//! what it shows.
//!
//! The face runs the window's full width and up behind the title strip. Its title row, right of
//! the traffic lights, holds the room's name and flags and the equalizer button; its body, under
//! the strip, the picture, the volume numeral, the now-playing line and the ruler, or nothing
//! while a page shows there. Before rooms: nothing for the first 400 ms, then the discovery
//! message. The volume's pointer input covers the body.

mod header;

use std::time::Duration;

use dial_kit::{
    APP_NAME,
    layout::{
        Content, EQUALIZER_GLYPH, MARGIN, Numeral, Readout, TITLE_STRIP, TitleRow, display_layout,
        title_row,
    },
    theme::Theme,
    vm::{Art, Current, Intent, Level, Line, Page, Phase, PictureState, SourceTag},
};
use dial_ui::{
    icon::{Icon, icon},
    key::{Key, Kind},
    legend::{Caps, caps, numeral},
    picture::{Picture, drawing},
    ruler::{RULER_HEIGHT, Ruler, VolumeInput},
    shadow,
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, Bounds, Div, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, SharedString, Styled as _, Window, div, point, px,
    size,
};

use crate::{
    frame::{Frame, place},
    text,
};

/// The radius of the face's bottom corners.
const FACE_RADIUS: f32 = 18.;
/// The room name's size and line height in the title row.
const NAME_SIZE: f32 = 15.;
const NAME_LINE: f32 = 18.;

/// The display face with its content, in window coordinates.
pub fn display(frame: &Frame, window: &Window) -> Div {
    let theme = &frame.theme;
    let face = place(
        div(),
        px(0.),
        px(0.),
        frame.m.window.width,
        TITLE_STRIP + frame.at.display,
    )
    .rounded_b(px(FACE_RADIUS))
    .bg(theme.display)
    .overflow_hidden()
    .shadow(vec![
        shadow::inner(0., -1., 0., theme.display_edge),
        shadow::outer(0., 1., 0., theme.key_hi),
    ]);
    let row = title_row(frame.m.window.width);
    match (frame.vm.phase, frame.current()) {
        (Phase::Blank, _) | (Phase::Ready, None) => face,
        (Phase::Discovering, _) => face.children(searching(frame, Search::Listening, &row, window)),
        (Phase::NoneFound, _) => face.children(searching(frame, Search::Gave, &row, window)),
        (Phase::Ready, Some(current)) => {
            let header = room_header(frame, current, &row, window);
            let body = frame
                .page()
                .is_none()
                .then(|| body(frame).children(readout(frame, current, window)));
            face.child(header)
                .children(body)
                .child(equalizer(frame, current, row.equalizer))
        }
    }
}

/// What `POLLING` means, for its tooltip.
fn polling_tooltip() -> SharedString {
    format!(
        "Live updates are blocked, probably by the macOS firewall. {APP_NAME} checks every 2 s \
         instead. Allow incoming connections for {APP_NAME} in System Settings › Network › \
         Firewall."
    )
    .into()
}

/// The body's container: under the title strip, the keypad's width, in body coordinates.
fn body(frame: &Frame) -> Div {
    place(div(), MARGIN, TITLE_STRIP, frame.m.dw, frame.at.display)
}

/// The room's name, its members and flags in the title row, and `POLLING` while events are
/// blocked.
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
    .draw(row.header, &frame.theme, window)
}

/// The body's readout: picture, numeral, line and ruler.
fn readout(frame: &Frame, current: &Current, window: &Window) -> Vec<AnyElement> {
    let theme = &frame.theme;
    let layout = display_layout(
        frame.m.dw,
        frame.at.display,
        drawing(current.art),
        None,
        Content::Level,
    );
    let Readout::Level {
        numeral,
        line,
        ruler,
        mute,
    } = layout.readout
    else {
        return Vec::new();
    };
    let entry = current.level.entry.is_some();
    vec![
        picture(current, layout.art).into_any_element(),
        numeral_and_caption(
            frame.m.dw,
            &current.level,
            &numeral,
            current.muted,
            theme,
            window,
        )
        .into_any_element(),
        place(
            now_playing(&current.line, line.size.width, theme, window),
            line.origin.x,
            line.origin.y,
            line.size.width,
            line.size.height,
        )
        .into_any_element(),
        Ruler::new("ruler", ruler.size.width, current.level.value)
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

/// The mute button at `bounds`, right of the ruler: held down with the crossed speaker while
/// muted. It acts on the group when grouped, and blocks the volume input under it.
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
        .disabled(!current.volume_controls)
        .tooltip(tooltip)
        .on_press(frame.emit.press(Intent::ToggleMute))
        .size_full();
    place(
        div(),
        bounds.origin.x,
        bounds.origin.y,
        bounds.size.width,
        bounds.size.height,
    )
    .occlude()
    .child(key)
    .into_any_element()
}

/// The equalizer button at `bounds`: it opens and closes the Sound page, and its caps light
/// while the page shows. It blocks the window drag and the volume input under it.
fn equalizer(frame: &Frame, current: &Current, bounds: Bounds<Pixels>) -> AnyElement {
    let open = frame.page() == Some(Page::Sound) && current.equalizer;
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
        .disabled(!current.equalizer)
        .tooltip(tooltip)
        .on_press(frame.emit.press(Intent::TogglePage(Page::Sound)))
        .children(lit_caps)
        .size_full();
    place(div(), bounds.origin.x, bounds.origin.y, w, h)
        .occlude()
        .child(key)
        .into_any_element()
}

fn picture(current: &Current, placement: dial_kit::layout::Placement) -> Picture {
    Picture::new("display-picture", current.art, placement)
        .state(current.picture)
        .member(current.behind)
}

/// The picture a display body `dw` wide and `height` tall draws for `current`.
pub fn current_picture(dw: Pixels, height: Pixels, current: &Current) -> Picture {
    let layout = display_layout(dw, height, drawing(current.art), None, Content::Level);
    picture(current, layout.art)
}

/// The 4 pt track of a ruler laid out at `ruler`.
fn track(ruler: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(ruler.origin, size(ruler.size.width, px(4.)))
}

/// The volume's pointer layer over the whole body; inert while the room has no volume or its
/// volume keys are off.
fn volume_input(
    frame: &Frame,
    current: &Current,
    track: Bounds<Pixels>,
    numeral: &Numeral,
) -> AnyElement {
    let value = current.level.value.filter(|_| current.volume_controls);
    let numeral_box = Bounds::new(
        point(numeral.right - numeral.width, numeral.top),
        size(numeral.width, numeral.size),
    );
    let (steps, starts) = (frame.emit.clone(), frame.emit.clone());
    VolumeInput::new("volume-input", value)
        .track(track)
        .numeral(numeral_box)
        .on_volume(frame.emit.gesture(Intent::Volume))
        .on_step(move |by, window, cx| steps.send(Intent::VolumeStep(by), window, cx))
        .on_start_entry(move |window, cx| starts.send(Intent::StartEntry, window, cx))
        .into_any_element()
}

/// The caret's width and its gap after the typed digits (design.md 5.9).
const CARET_W: f32 = 3.;
const CARET_GAP: f32 = 3.;

/// The numeral and its caption, right-aligned at `numeral.right`: the digits in a box `N` tall
/// and the caption at `numeral.caption_top`, wherever the digits sit in their box.
fn numeral_and_caption(
    dw: Pixels,
    level: &Level,
    numeral: &Numeral,
    muted: bool,
    theme: &Theme,
    window: &Window,
) -> Div {
    /// CSS tracks after the last capital too, and the mock pads the caption 2 more.
    const CAPTION_INSET: f32 = 3.;
    let n = numeral.size;
    let ink = if muted && level.entry.is_none() {
        theme.ink_3
    } else {
        theme.ink
    };
    let digits = match (&level.entry, level.value) {
        (Some(typed), _) => typed_volume(typed, numeral, theme, window),
        (None, Some(value @ 100..)) => seated(
            value.to_string(),
            three_digits(numeral, window),
            n,
            ink,
            window,
        ),
        (None, Some(value)) => numeral_text(value.to_string(), n, ink),
        (None, None) => numeral_text("\u{2013}\u{2013}", n, theme.ink_3),
    };
    div()
        .absolute()
        .right(dw - numeral.right)
        .top(numeral.top)
        .h(n)
        .flex()
        .items_start()
        .debug_selector(|| "numeral".into())
        .child(digits)
        .children(text::caption(level).map(|caption| {
            caps(Caps::Caption, caption, theme.ink_2)
                .absolute()
                .right(px(CAPTION_INSET))
                .top(numeral.caption_top - numeral.top)
        }))
}

fn numeral_text(text: impl Into<SharedString>, size: Pixels, colour: gpui::Hsla) -> Div {
    numeral(text, size, FontWeight::LIGHT, colour)
}

/// The size three digits (`100`, or a third typed digit) are set at: `numeral.hundred`, or less
/// if they and the caret would not fit the two-digit box the picture is sized around.
///
/// `100` and a typed `100` share it, so setting a typed `100` only takes the caret away.
fn three_digits(numeral: &Numeral, window: &Window) -> Pixels {
    let room = numeral.width - px(CARET_GAP + CARET_W);
    let natural = text::width("100", numeral.hundred, FontWeight::LIGHT, window);
    if natural <= room {
        numeral.hundred
    } else {
        numeral.hundred * (room / natural)
    }
}

/// Digits at `size` in a box `n` tall, their baseline on the baseline of `n`-sized digits.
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

/// Typed digits and the caret after them (design.md 5.9); a third digit sets smaller, as `100`.
fn typed_volume(typed: &SharedString, numeral: &Numeral, theme: &Theme, window: &Window) -> Div {
    /// The mock sets the caret 0.72 em tall with its foot 0.08 em under the baseline.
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

/// The room's name with the other members after it in Medium `ink-2`, at most `width` wide; a
/// long name is cut short with `…` before the members are, and the members follow its last letter.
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
    let room = text::fit(room, width - others_w, size, FontWeight::SEMIBOLD, window);
    div()
        .flex()
        .min_w(px(0.))
        .whitespace_nowrap()
        .text_size(size)
        .line_height(line_height)
        .child(
            div()
                .min_w(px(0.))
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.ink)
                .child(room),
        )
        .children(others.map(|others| {
            div()
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.ink_2)
                .child(others)
        }))
}

/// The members after the name, with the space that parts them: ` + Kitchen`.
pub fn others_text(others: &SharedString) -> SharedString {
    format!(" {others}").into()
}

/// The now-playing line (design.md 6.3), `width` wide: the source's mark or tag, the title in
/// Semibold `ink`, the rest in `ink-2`; a message in `ink`.
///
/// Each part is one weight, so GPUI ellipsises it by the font it is drawn in. The rest stands
/// [`REST_GAP`] after the title, told apart by weight and colour rather than a separator. A title
/// too long for the line takes all of it; the rest shows only where it fits after the title whole
/// or cut to at least its first letter and `…`, so a cut never leaves a lone ellipsis that reads
/// as the title's.
fn now_playing(line: &Line, width: Pixels, theme: &Theme, window: &Window) -> Div {
    const SIZE: f32 = 13.;
    const TAG_GAP: f32 = 6.;
    /// Spotify's mark, about the title's cap height and a half.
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
    // GPUI rounds a text element's width up to a whole point.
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

/// The gap between the now-playing line's title and the rest: a little over two spaces at 13 pt.
const REST_GAP: f32 = 7.;

/// Discovery's breathing picture: one cycle, its dimmest, and frames enough for a smooth fade.
const BREATH: Duration = Duration::from_millis(1600);
const BREATH_LOW: f32 = 0.4;
const BREATH_FPS: f32 = 30.;

/// The breathing picture's opacity `t` of the way through a cycle: full, down to its dimmest,
/// back.
fn breath(t: f32) -> f32 {
    let wave = 0.5f32.mul_add((t * std::f32::consts::TAU).cos(), 0.5);
    (1. - BREATH_LOW).mul_add(wave, BREATH_LOW)
}

/// Which discovery message shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Search {
    /// 400 ms to 10 s: still listening.
    Listening,
    /// Nothing answered in 10 s.
    Gave,
}

/// The discovery message: its title and status in the title row, the generic speaker greyed out
/// and two lines beside it in the body.
fn searching(frame: &Frame, search: Search, row: &TitleRow, window: &Window) -> Vec<AnyElement> {
    let theme = &frame.theme;
    let layout = display_layout(
        frame.m.dw,
        frame.at.display,
        drawing(Art::Generic),
        None,
        Content::Message,
    );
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
            [
                "Nothing answered in 10 seconds.",
                "Check that this Mac and the speakers are on the same network.",
            ],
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
    let Readout::Message(column) = layout.readout else {
        return Vec::new();
    };
    let [first, second] = lines;
    let message = place(
        div(),
        column.origin.x,
        column.origin.y,
        column.size.width,
        column.size.height,
    )
    .flex()
    .flex_col()
    .justify_center()
    .gap(px(6.))
    .text_color(theme.ink_2)
    .child(div().text_size(px(12.5)).line_height(px(17.)).child(first))
    .child(div().text_size(px(11.)).line_height(px(15.)).child(second));
    let picture =
        Picture::new("display-picture", Art::Generic, layout.art).state(PictureState::Offline);
    // While listening the grey speaker breathes, the one thing on screen that moves.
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
            .draw(row.header_wide, theme, window)
            .into_any_element(),
        body.into_any_element(),
    ]
}
