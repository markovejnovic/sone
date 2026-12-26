use std::fmt;

use gpui::{Pixels, Size, Window};

#[must_use]
pub const fn reduce_motion() -> bool {
    false
}

pub const fn limit_window(_window: &Window, _min: Size<Pixels>, _max: Size<Pixels>) {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report;

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("no AppKit window")
    }
}

#[must_use]
pub const fn report(_window: &Window) -> Option<Report> {
    None
}
