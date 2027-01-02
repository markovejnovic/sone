pub const APP_NAME: &str = "Sone";
/// The name of the `.desktop` file, which gives the window its icon on Linux.
pub const APP_ID: &str = "com.markovejnovic.sone";
pub const PRIVACY_URL: &str = "https://github.com/markovejnovic/sone/blob/main/PRIVACY.md";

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
pub mod status_icon;
pub mod theme;
pub mod vm;

use gpui_platform as _;

/// `cmd-` and a key on Apple's systems, `ctrl-` and it elsewhere.
///
/// `KeyBinding::new` refuses gpui's own `secondary-`, which only `KeyBinding::load` resolves.
#[macro_export]
macro_rules! secondary {
    ($key:literal) => {
        if cfg!(target_vendor = "apple") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}
