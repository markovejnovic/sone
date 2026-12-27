//! What the user sees and sets of Sone replacing itself with newer releases.

use gpui::{App, Global, SharedString};

/// Absent from a build that a store updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Updates {
    /// As the switch in Settings says.
    Automatic(bool),
    /// This newer version is out, but Sone may not write over the copy that is running.
    ByHand(SharedString),
}

impl Global for Updates {}

#[must_use]
pub fn current(cx: &App) -> Option<&Updates> {
    cx.try_global()
}
