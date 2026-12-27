//! What the user sees and sets of Sone replacing itself with newer releases.

use gpui::{App, Global, SharedString};

/// Absent from a build that a store updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Updates {
    /// As the switch in Settings says.
    pub automatic: bool,
    pub failure: Option<Failure>,
}

impl Global for Updates {}

/// Why this Sone may be out of date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// GitHub could not be asked for a newer version.
    Check,
    /// The answer is not signed with Sone's key.
    Signature,
    /// This version is out, but Sone could not write it over the copy that is running.
    Install(SharedString),
}

impl Failure {
    /// Whether to point it out outside Settings. A failed check is most often a computer that is
    /// offline, and the next one makes up for it.
    #[must_use]
    pub const fn stands_out(&self) -> bool {
        match self {
            Self::Check => false,
            Self::Signature | Self::Install(_) => true,
        }
    }
}

#[must_use]
pub fn current(cx: &App) -> Option<&Updates> {
    cx.try_global()
}
