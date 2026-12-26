//! For systems without the mode yet. No `Icon` can exist, so nothing past `attach` can run.

#![expect(
    clippy::empty_enums,
    clippy::uninhabited_references,
    reason = "an `Icon` that cannot exist is the point"
)]

use gpui::{App, Window};

pub enum Icon {}

impl Icon {
    pub const ENTER_LABEL: Option<&'static str> = None;
    pub const LEAVE_LABEL: &'static str = "";

    pub const fn attach(_window: &Window, _cx: &mut App) -> Option<Self> {
        None
    }

    pub const fn detach(&self, _window: &Window, _cx: &mut App) {
        match *self {}
    }

    pub const fn spot(&self) -> Option<()> {
        match *self {}
    }

    pub const fn place(&self, _window: &Window, _cx: &mut App) {
        match *self {}
    }

    pub const fn is_shown(&self, _window: &Window) -> bool {
        match *self {}
    }

    pub const fn hide(&self, _window: &Window, _cx: &App) {
        match *self {}
    }

    pub const fn focused(&self, _cx: &mut App) {
        match *self {}
    }
}
