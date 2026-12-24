mod sound;

use gpui::{AnyElement, IntoElement, ParentElement as _, Styled as _, div};
use sone_kit::{
    layout::{MARGIN, PageLayout, SOUND_INSET},
    vm::{Current, Page},
};

use crate::frame::{Frame, place};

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
    place(
        div(),
        MARGIN + SOUND_INSET,
        layout.page_y,
        frame.m.dw - SOUND_INSET * 2.,
        layout.page_h,
    )
    .opacity(opacity)
    .children(content)
    .into_any_element()
}
