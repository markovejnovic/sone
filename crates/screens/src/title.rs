use gpui::{
    AnyElement, CursorStyle, Decorations, Div, InteractiveElement as _, IntoElement as _,
    MouseButton, ParentElement as _, Pixels, ResizeEdge, Size, Styled as _, Window,
    WindowControlArea, div, px,
};
use sone_kit::layout::{BUTTON_GLYPH, TITLE_STRIP, TitleButtons, drawn_buttons};
use sone_ui::{
    icon::Icon,
    key::{Key, Kind},
};

use crate::frame::{Frame, bounds, place};

const EDGE: Pixels = px(5.);
const CORNER: Pixels = px(12.);

/// Who draws the buttons of `window`: a Wayland compositor may leave them to the app, as GNOME's
/// does.
pub fn buttons(window: &Window) -> TitleButtons {
    match window.window_decorations() {
        Decorations::Server => TitleButtons::SYSTEM,
        Decorations::Client { .. } => TitleButtons::Drawn,
    }
}

pub fn strip(frame: &Frame) -> Div {
    let strip = div()
        .absolute()
        .top_0()
        .left_0()
        .w(frame.metrics().window.width)
        .h(TITLE_STRIP)
        .window_control_area(WindowControlArea::Drag);
    match frame.buttons {
        TitleButtons::Overlaid | TitleButtons::Outside => strip,
        TitleButtons::Drawn => strip.on_mouse_down(MouseButton::Left, |_, window, _| {
            window.start_window_move();
        }),
    }
}

/// What Sone draws of a window that the system gives no frame, and nothing for any other.
#[derive(Default)]
pub struct Drawn {
    pub buttons: Vec<AnyElement>,
    /// These go over everything else in the window.
    pub edges: Vec<AnyElement>,
}

pub fn drawn(buttons: TitleButtons, window: Size<Pixels>) -> Drawn {
    match buttons {
        TitleButtons::Overlaid | TitleButtons::Outside => Drawn::default(),
        TitleButtons::Drawn => Drawn {
            buttons: close_and_minimize().into(),
            edges: edges(window).into(),
        },
    }
}

fn close_and_minimize() -> [AnyElement; 2] {
    let at = drawn_buttons();
    let close =
        button("close-window", Icon::Close, "Close").on_press(|window, _| window.remove_window());
    let minimize = button("minimize-window", Icon::Minus, "Minimize")
        .on_press(|window, _| window.minimize_window());
    [(at.close, close), (at.minimize, minimize)]
        .map(|(at, key)| place(div(), at).occlude().child(key).into_any_element())
}

fn button(id: &'static str, icon: Icon, tooltip: &'static str) -> Key {
    Key::new(id, Kind::Glyph { open: false })
        .icon(icon)
        .icon_size(BUTTON_GLYPH)
        .tooltip(tooltip)
        .size_full()
}

/// What a drag resizes the window by, for one the system gives no frame.
fn edges(window: Size<Pixels>) -> [AnyElement; 8] {
    let (w, h) = (window.width, window.height);
    let (right, bottom) = (w - EDGE, h - EDGE);
    let (across, down) = (w - CORNER * 2., h - CORNER * 2.);
    let (far_x, far_y) = (w - CORNER, h - CORNER);
    [
        (ResizeEdge::Top, bounds(CORNER, px(0.), across, EDGE)),
        (ResizeEdge::Bottom, bounds(CORNER, bottom, across, EDGE)),
        (ResizeEdge::Left, bounds(px(0.), CORNER, EDGE, down)),
        (ResizeEdge::Right, bounds(right, CORNER, EDGE, down)),
        (ResizeEdge::TopLeft, bounds(px(0.), px(0.), CORNER, CORNER)),
        (ResizeEdge::TopRight, bounds(far_x, px(0.), CORNER, CORNER)),
        (
            ResizeEdge::BottomLeft,
            bounds(px(0.), far_y, CORNER, CORNER),
        ),
        (
            ResizeEdge::BottomRight,
            bounds(far_x, far_y, CORNER, CORNER),
        ),
    ]
    .map(|(edge, at)| {
        place(div(), at)
            .occlude()
            .cursor(cursor(edge))
            .on_mouse_down(MouseButton::Left, move |_, window, _| {
                window.start_window_resize(edge);
            })
            .into_any_element()
    })
}

const fn cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}
