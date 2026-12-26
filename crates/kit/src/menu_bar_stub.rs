use gpui::{App, Window};

#[must_use]
pub const fn is_on(_cx: &App) -> bool {
    false
}

pub const fn enter(_window: &mut Window, _cx: &mut App) {}

pub fn close(window: &mut Window, _cx: &mut App) {
    window.remove_window();
}

pub const fn activation_changed(_window: &Window, _cx: &mut App) {}
