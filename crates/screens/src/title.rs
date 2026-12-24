use gpui::{Div, InteractiveElement as _, Styled as _, WindowControlArea, div};
use sone_kit::layout::TITLE_STRIP;

use crate::frame::Frame;

pub fn strip(frame: &Frame) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .w(frame.metrics().window.width)
        .h(TITLE_STRIP)
        .window_control_area(WindowControlArea::Drag)
}
