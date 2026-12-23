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

use gpui_platform as _;
