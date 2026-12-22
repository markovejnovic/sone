//! The title strip (design.md section 1): the window's drag area over the display's title row.

use dial_kit::layout::TITLE_STRIP;
use gpui::{Div, InteractiveElement as _, Styled as _, WindowControlArea, div};

use crate::frame::Frame;

/// The strip across the top of the window; the equalizer button over it takes its own clicks.
pub fn strip(frame: &Frame) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .w(frame.m.window.width)
        .h(TITLE_STRIP)
        .window_control_area(WindowControlArea::Drag)
}
