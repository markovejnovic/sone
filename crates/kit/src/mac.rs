#![expect(unsafe_code, reason = "AppKit is reached through raw views")]

use std::fmt;

use gpui::{Pixels, Size, Window, px, size};
use objc2::{Message as _, rc::Retained};
use objc2_app_kit::{NSView, NSWindow, NSWindowCollectionBehavior, NSWorkspace};
use objc2_foundation::NSSize;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Whether macOS asks apps to keep still.
#[must_use]
pub fn reduce_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

fn ns_view(window: &Window) -> Option<Retained<NSView>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    // SAFETY: gpui hands out the live NSView of a window that `window` borrows, and this runs
    // on the main thread, where gpui keeps every `Window`.
    let view: &NSView = unsafe { &*appkit.ns_view.as_ptr().cast::<NSView>() };
    Some(view.retain())
}

#[must_use]
pub fn ns_window(window: &Window) -> Option<Retained<NSWindow>> {
    ns_view(window)?.window()
}

pub fn limit_window(window: &Window, min: Size<Pixels>, max: Size<Pixels>) {
    let Some(ns) = ns_window(window) else {
        log::warn!("no NSWindow behind the window; its size limits stay unset");
        return;
    };
    ns.setContentMinSize(NSSize::new(min.width.to_f64(), min.height.to_f64()));
    ns.setContentMaxSize(NSSize::new(max.width.to_f64(), max.height.to_f64()));
    let mut behavior = ns.collectionBehavior();
    behavior.remove(NSWindowCollectionBehavior::FullScreenPrimary);
    behavior.insert(NSWindowCollectionBehavior::FullScreenNone);
    ns.setCollectionBehavior(behavior);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub content_min: Size<Pixels>,
    pub content_max: Size<Pixels>,
    pub collection_behavior: usize,
}

impl Report {
    #[must_use]
    pub const fn full_screen_none(&self) -> bool {
        self.collection_behavior & NSWindowCollectionBehavior::FullScreenNone.0 != 0
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "contentMinSize {}x{}, contentMaxSize {}x{}, collectionBehavior {:#x}{}",
            f32::from(self.content_min.width),
            f32::from(self.content_min.height),
            f32::from(self.content_max.width),
            f32::from(self.content_max.height),
            self.collection_behavior,
            if self.full_screen_none() {
                " (FullScreenNone)"
            } else {
                ""
            },
        )
    }
}

#[must_use]
pub fn report(window: &Window) -> Option<Report> {
    let ns = ns_window(window)?;
    Some(Report {
        content_min: points(ns.contentMinSize()),
        content_max: points(ns.contentMaxSize()),
        collection_behavior: ns.collectionBehavior().0,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a window measures far less than f32 holds exactly"
)]
const fn points(ns: NSSize) -> Size<Pixels> {
    size(px(ns.width as f32), px(ns.height as f32))
}
