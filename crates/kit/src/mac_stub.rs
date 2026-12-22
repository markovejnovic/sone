//! What `mac.rs` does, on platforms without AppKit (iOS): the window is the screen, so there is
//! no size to limit and no layer to reach, and there is no Mac to wake.

use std::fmt;

use gpui::{Pixels, Size, Window};

/// Nothing to limit: an iOS window is the screen.
pub const fn limit_window(_window: &Window, _max: Size<Pixels>) {}

/// Leaves the frame buffers as GPUI sets them.
pub const fn two_frame_buffers(_window: &Window) {}

/// The window's limits, never available here.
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

/// Never calls `woke`; coming back to the foreground takes its place on iOS.
pub fn on_wake(woke: impl Fn() + Send + 'static) -> WakeObserver {
    drop(woke);
    WakeObserver
}

/// Stands in for the AppKit observer.
#[must_use = "dropping the observer stops the wake calls"]
#[derive(Debug)]
pub struct WakeObserver;
