//! NSWindow access for what GPUI 0.3 does not expose: a maximum content size, an aspect
//! ratio, the zoom button and full screen.
#![allow(unsafe_code)]

use gpui::Window;
use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWindow, NSWindowButton, NSWindowCollectionBehavior};
use objc2_foundation::{NSRect, NSSize};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The NSWindow behind a GPUI window.
pub fn ns_window(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return None;
    };
    // SAFETY: `ns_view` is the window's live GPUIView (an NSView subclass); GPUI keeps it alive
    // while `window` is borrowed, and we are on the main thread inside a GPUI callback.
    let view: &NSView = unsafe { &*appkit.ns_view.as_ptr().cast::<NSView>() };
    view.window()
}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub min: (f64, f64),
    pub max: (f64, f64),
}

/// Caps user resizing at `max` points of content, keeps `window_min_size` as is, and turns the
/// green button into a plain zoom (to at most `max`) instead of full screen.
pub fn limit_window(window: &Window, max: (f64, f64)) {
    let Some(w) = ns_window(window) else { return };
    w.setContentMaxSize(NSSize::new(max.0, max.1));
    // Full screen ignores contentMaxSize; take the window out of it so the green button zooms.
    let mut behavior = w.collectionBehavior();
    behavior.remove(NSWindowCollectionBehavior::FullScreenPrimary);
    behavior.insert(NSWindowCollectionBehavior::FullScreenNone);
    w.setCollectionBehavior(behavior);
}

/// Keeps the content's aspect ratio during user resizing.
pub fn keep_aspect(window: &Window, ratio: (f64, f64)) {
    if let Some(w) = ns_window(window) {
        w.setContentAspectRatio(NSSize::new(ratio.0, ratio.1));
    }
}

/// Greys out the green traffic light.
pub fn disable_zoom_button(window: &Window) {
    if let Some(w) = ns_window(window)
        && let Some(button) = w.standardWindowButton(NSWindowButton::ZoomButton)
    {
        button.setEnabled(false);
    }
}

pub fn zoom(window: &Window) {
    if let Some(w) = ns_window(window) {
        w.zoom(None);
    }
}

pub fn set_frame_size(window: &Window, width: f64, height: f64) {
    if let Some(w) = ns_window(window) {
        let mut frame = w.frame();
        frame.size = NSSize::new(width, height);
        w.setFrame_display(frame, true);
    }
}

#[derive(Debug)]
pub struct Report {
    pub frame: NSRect,
    pub content: NSRect,
    pub content_min: NSSize,
    pub content_max: NSSize,
    pub aspect: NSSize,
    pub scale: f64,
    pub zoomable: bool, // isZoomed
    pub zoom_button_enabled: Option<bool>,
    pub collection_behavior: usize,
    pub style_mask: usize,
    /// Close button frame in its superview (the titlebar container), AppKit coordinates.
    pub close_button: Option<NSRect>,
    pub titlebar_height: f64,
}

pub fn report(window: &Window) -> Option<Report> {
    let w = ns_window(window)?;
    let frame = w.frame();
    Some(Report {
        frame,
        content: w.contentRectForFrameRect(frame),
        content_min: w.contentMinSize(),
        content_max: w.contentMaxSize(),
        aspect: w.contentAspectRatio(),
        scale: w.backingScaleFactor(),
        zoomable: w.isZoomed(),
        zoom_button_enabled: w
            .standardWindowButton(NSWindowButton::ZoomButton)
            .map(|b| b.isEnabled()),
        collection_behavior: w.collectionBehavior().0,
        style_mask: w.styleMask().0,
        close_button: w.standardWindowButton(NSWindowButton::CloseButton).map(|b| b.frame()),
        titlebar_height: frame.size.height - w.contentLayoutRect().size.height,
    })
}

pub fn fmt_rect(r: NSRect) -> String {
    format!(
        "({:.0},{:.0} {:.0}x{:.0})",
        r.origin.x, r.origin.y, r.size.width, r.size.height
    )
}
