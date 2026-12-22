//! AppKit access for what GPUI 0.3 does not expose: a maximum content size, turning full
//! screen off, the number of frame buffers, and hearing that the Mac woke.
//!
//! `unsafe` here reaches the NSView behind a GPUI window and its layer (docs/architecture.md
//! section 7, docs/research/gpui.md section 2), and adds and removes the wake observer.
#![allow(
    unsafe_code,
    reason = "the pointer cast from GPUI's raw window handle to its NSView, messages to its \
              layer, and the observer calls"
)]

use std::{fmt, ptr::NonNull};

use block2::RcBlock;
use gpui::{Pixels, Size, Window, px, size};
use objc2::{
    Message as _, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSView, NSWindow, NSWindowCollectionBehavior, NSWorkspace, NSWorkspaceDidWakeNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The NSView GPUI draws a window into, if GPUI has one for it.
fn ns_view(window: &Window) -> Option<Retained<NSView>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    // SAFETY: `ns_view` is the window's live GPUIView (an NSView subclass); GPUI keeps it alive
    // while `window` is borrowed, and GPUI callbacks run on the main thread.
    let view: &NSView = unsafe { &*appkit.ns_view.as_ptr().cast::<NSView>() };
    Some(view.retain())
}

/// The NSWindow behind a GPUI window, if GPUI has one for it.
#[must_use]
pub fn ns_window(window: &Window) -> Option<Retained<NSWindow>> {
    ns_view(window)?.window()
}

/// Holds the window's Metal layer to two frame buffers instead of GPUI's three.
///
/// dial draws a still screen most of the time, where a third buffer only costs memory: each is
/// the window's size in device pixels, 2.4 MB at 320 x 470.
pub fn two_frame_buffers(window: &Window) {
    /// The fewest a `CAMetalLayer` takes.
    const FRAME_BUFFERS: usize = 2;
    let Some(view) = ns_view(window) else {
        log::warn!("no NSView behind the window; it keeps three frame buffers");
        return;
    };
    // SAFETY: `layer` is an NSView property, read on the main thread.
    let layer: Option<Retained<AnyObject>> = unsafe { msg_send![&*view, layer] };
    let Some(layer) = layer else {
        log::warn!("the window's view has no layer; it keeps three frame buffers");
        return;
    };
    // GPUI's backing layer is a CAMetalLayer; check rather than assume, since only that class
    // has the property.
    // SAFETY: `respondsToSelector:` is NSObject's, safe on any object.
    let metal: bool =
        unsafe { msg_send![&*layer, respondsToSelector: sel!(setMaximumDrawableCount:)] };
    if !metal {
        log::warn!("the window's layer is not a CAMetalLayer; it keeps three frame buffers");
        return;
    }
    // SAFETY: the layer is a CAMetalLayer, whose `maximumDrawableCount` takes 2 or 3; set on the
    // main thread between frames.
    unsafe {
        let () = msg_send![&*layer, setMaximumDrawableCount: FRAME_BUFFERS];
    }
}

/// Caps user resizing and zoom at `max` points of content, and turns the green button into a
/// zoom instead of full screen (which ignores the maximum).
///
/// AppKit applies the limit only to the user: programmatic resizes must clamp themselves.
pub fn limit_window(window: &Window, max: Size<Pixels>) {
    let Some(ns) = ns_window(window) else {
        log::warn!("no NSWindow behind the window; its maximum size stays unset");
        return;
    };
    ns.setContentMaxSize(NSSize::new(max.width.to_f64(), max.height.to_f64()));
    let mut behavior = ns.collectionBehavior();
    behavior.remove(NSWindowCollectionBehavior::FullScreenPrimary);
    behavior.insert(NSWindowCollectionBehavior::FullScreenNone);
    ns.setCollectionBehavior(behavior);
}

/// The window's limits as AppKit reports them, for `DIAL_TRACE`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub content_min: Size<Pixels>,
    pub content_max: Size<Pixels>,
    /// `NSWindowCollectionBehavior` bits.
    pub collection_behavior: usize,
}

impl Report {
    /// Whether full screen is off, so the green button zooms to the maximum.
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

/// Reads the window's limits back from AppKit.
#[must_use]
pub fn report(window: &Window) -> Option<Report> {
    let ns = ns_window(window)?;
    Some(Report {
        content_min: points(ns.contentMinSize()),
        content_max: points(ns.contentMaxSize()),
        collection_behavior: ns.collectionBehavior().0,
    })
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "content sizes are a few hundred points; Pixels is f32"
)]
const fn points(ns: NSSize) -> Size<Pixels> {
    size(px(ns.width as f32), px(ns.height as f32))
}

/// Calls `woke` each time the Mac wakes from sleep, until the observer is dropped.
///
/// `woke` runs on the main thread, outside any GPUI update: hand the news on (a channel) rather
/// than touching the app from it.
pub fn on_wake(woke: impl Fn() + Send + 'static) -> WakeObserver {
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| woke());
    // SAFETY: the name is AppKit's own constant, no object or queue narrows it, and the block
    // captures only what is `Send`; without a queue it runs where NSWorkspace posts, the main
    // thread.
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceDidWakeNotification),
            None,
            None,
            &block,
        )
    };
    WakeObserver { center, token }
}

/// The registration [`on_wake`] made; dropping it removes it.
#[must_use = "dropping the observer stops the wake calls"]
pub struct WakeObserver {
    center: Retained<NSNotificationCenter>,
    token: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

impl fmt::Debug for WakeObserver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WakeObserver").finish_non_exhaustive()
    }
}

impl Drop for WakeObserver {
    fn drop(&mut self) {
        // SAFETY: `token` is the observer `addObserverForName:` returned for this centre.
        unsafe { self.center.removeObserver(self.token.as_ref()) };
    }
}
