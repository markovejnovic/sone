use std::fmt;

use gpui::{Pixels, Size, Window};

pub const fn limit_window(_window: &Window, _max: Size<Pixels>) {}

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

pub fn on_wake(woke: impl Fn() + Send + 'static) -> WakeObserver {
    drop(woke);
    WakeObserver
}

#[must_use = "dropping the observer stops the wake calls"]
#[derive(Debug)]
pub struct WakeObserver;
