//! Theme, layout, view model, fixtures, window shell and screenshots for dial.
//!
//! The bottom of dial's GPUI stack: dial-ui draws components with [`theme`] and [`layout`],
//! dial-screens renders a [`vm::Vm`], and the binary opens everything through [`shell::open`].

/// The app's name, as the window, its menus and the bundle show it.
pub const APP_NAME: &str = "Sone";

pub mod fixtures;
pub mod layout;
#[cfg(target_os = "macos")]
pub mod mac;
#[cfg(not(target_os = "macos"))]
#[path = "mac_stub.rs"]
pub mod mac;
pub mod memory;
pub mod persist;
pub mod shell;
pub mod shot;
pub mod theme;
pub mod vm;

// Linked so the `shot` feature can switch on its `test-support` (offscreen renders) for the
// binary that opens the window.
use gpui_platform as _;
