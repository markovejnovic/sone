//! The pages (design.md 2.3 and 6.2): the Sound page, in place of the operating rows,
//! top-anchored in the area `dial_kit::layout::page_layout` leaves.
//!
//! A page lays its rows out top to bottom in page coordinates (`x` 0 at the left margin) with
//! the layout's row gap and latch key height, so what the layout reserved is exactly what is drawn. The
//! content fades in over 120 ms when the page changes.

mod sound;

use dial_kit::{
    layout::{MARGIN, PageLayout},
    vm::{Current, Page},
};
use gpui::{AnyElement, IntoElement, ParentElement as _, Styled as _, div};

use crate::frame::{Frame, place};

/// The open page, its content at `opacity`.
pub fn page(
    frame: &Frame,
    current: &Current,
    page: Page,
    layout: &PageLayout,
    opacity: f32,
) -> AnyElement {
    let content = match page {
        Page::Keypad => Vec::new(),
        Page::Sound => sound::page(frame, current, layout),
    };
    place(div(), MARGIN, layout.page_y, frame.m.dw, layout.page_h)
        .opacity(opacity)
        .children(content)
        .into_any_element()
}
