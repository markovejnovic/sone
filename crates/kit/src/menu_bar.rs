//! The menu bar mode: the one window hangs under a status item and the app leaves the Dock.
//! GPUI has no status item and cannot move or restyle a window, so those parts are `AppKit`.

#![expect(
    unsafe_code,
    reason = "GPUI has no status item, so AppKit is called directly"
)]

use std::time::Duration;

use gpui::{ActivationPolicy, AnyWindowHandle, App, AsyncApp, Global, Window};
use objc2::{
    DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSMenu, NSMenuItem,
    NSNormalWindowLevel, NSStatusBar, NSStatusItem, NSStatusWindowLevel,
    NSVariableStatusItemLength, NSWindow, NSWindowButton, NSWindowCollectionBehavior,
};
use objc2_foundation::{NSPoint, NSString, ns_string};

use crate::{APP_NAME, mac, persist};

struct MenuBar {
    item: Retained<NSStatusItem>,
    // AppKit only keeps a weak reference to a control's target.
    _target: Retained<Target>,
}

impl Global for MenuBar {}

impl Drop for MenuBar {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

#[must_use]
pub fn is_on(cx: &App) -> bool {
    cx.has_global::<MenuBar>()
}

/// Moves the app from the Dock to the menu bar, leaving the window as it is, shown or not.
pub fn enter(window: &mut Window, cx: &mut App) {
    if is_on(cx) {
        return;
    }
    let (Some(mtm), Some(ns)) = (MainThreadMarker::new(), mac::ns_window(window)) else {
        log::warn!("no NSWindow to hang from the menu bar");
        return;
    };
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    let target = Target::new(mtm, cx.to_async(), window.window_handle());
    let Some(button) = item.button(mtm) else {
        log::warn!("the status item has no button");
        NSStatusBar::systemStatusBar().removeStatusItem(&item);
        return;
    };
    let name = NSString::from_str(APP_NAME);
    match NSImage::imageWithSystemSymbolName_accessibilityDescription(
        ns_string!("hifispeaker.fill"),
        Some(&name),
    ) {
        Some(image) => button.setImage(Some(&image)),
        None => button.setTitle(&name),
    }
    // SAFETY: `Target` implements `clicked:` and outlives the button, both held by `MenuBar`.
    unsafe {
        button.setTarget(Some(&target));
        button.setAction(Some(sel!(clicked:)));
    }
    button.sendActionOn(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown);
    dress(&ns, true);
    cx.set_activation_policy(ActivationPolicy::Accessory);
    cx.set_global(MenuBar {
        item,
        _target: target,
    });
}

/// The user asking for the mode: remembered, and the window drops from its new place.
pub fn turn_on(window: &mut Window, cx: &mut App) {
    enter(window, cx);
    if !is_on(cx) {
        return;
    }
    persist::update(|saved| saved.menu_bar = true);
    let window = window.window_handle();
    cx.spawn(async move |cx| {
        // AppKit places a new status item a few turns of the run loop after making it.
        for _ in 0..50 {
            if cx.update(|cx| placed_item(cx).is_some()) {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(10))
                .await;
        }
        if let Err(err) = window.update(cx, |_, window, cx| show(window, cx)) {
            log::warn!("could not show the window: {err}");
        }
    })
    .detach();
}

fn turn_off(window: &mut Window, cx: &mut App) {
    if !is_on(cx) {
        return;
    }
    drop(cx.remove_global::<MenuBar>());
    persist::update(|saved| saved.menu_bar = false);
    if let Some(ns) = mac::ns_window(window) {
        dress(&ns, false);
        move_window(cx, move || ns.center());
    }
    cx.set_activation_policy(ActivationPolicy::Regular);
    cx.activate(true);
    window.activate_window();
}

/// Drops the window under the status item and gives it the keyboard.
pub fn show(window: &mut Window, cx: &mut App) {
    let Some(ns) = mac::ns_window(window) else {
        return;
    };
    if !is_on(cx) {
        return;
    }
    stay_out_of_the_dock(cx);
    if let Some(anchor) = placed_item(cx) {
        let top_left = under(&anchor, &ns);
        move_window(cx, move || ns.setFrameTopLeftPoint(top_left));
    }
    cx.activate(true);
    window.activate_window();
}

/// Closing hides the window in this mode, and ends it, and so the app, otherwise.
pub fn close(window: &mut Window, cx: &mut App) {
    if is_on(cx) {
        cx.hide();
    } else {
        window.remove_window();
    }
}

/// A menu bar window goes away as soon as anything else takes the keyboard.
pub fn activation_changed(window: &Window, cx: &mut App) {
    if !is_on(cx) {
        return;
    }
    if window.is_window_active() {
        stay_out_of_the_dock(cx);
    } else {
        cx.hide();
    }
}

/// Opening a running app again, from Finder say, makes macOS put it back in the Dock.
fn stay_out_of_the_dock(cx: &mut App) {
    cx.set_activation_policy(ActivationPolicy::Accessory);
}

/// `AppKit` reports a move to GPUI from inside the call, so it has to wait until the app is free.
/// Queued before `activate_window`, so the window is in place when it appears.
fn move_window(cx: &App, act: impl FnOnce() + 'static) {
    cx.foreground_executor()
        .spawn(async move { act() })
        .detach();
}

/// The status item's own window, once `AppKit` has put it in a menu bar at the top of a screen.
fn placed_item(cx: &App) -> Option<Retained<NSWindow>> {
    let button = cx
        .try_global::<MenuBar>()?
        .item
        .button(MainThreadMarker::new()?)?;
    button.window().filter(|window| {
        window.screen().is_some_and(|screen| {
            let screen = screen.frame();
            window.frame().origin.y > screen.origin.y + screen.size.height / 2.
        })
    })
}

/// Where the window's top left corner goes to hang centred under the status item.
fn under(anchor: &NSWindow, ns: &NSWindow) -> NSPoint {
    let icon = anchor.frame();
    let width = ns.frame().size.width;
    let mut x = icon.origin.x + (icon.size.width - width) / 2.;
    if let Some(screen) = anchor.screen() {
        let visible = screen.visibleFrame();
        x = x
            .min(visible.origin.x + visible.size.width - width)
            .max(visible.origin.x);
    }
    NSPoint::new(x, icon.origin.y)
}

/// What tells a window hanging from the menu bar apart from one on the desktop.
fn dress(ns: &NSWindow, hanging: bool) {
    for kind in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        if let Some(button) = ns.standardWindowButton(kind) {
            button.setHidden(hanging);
        }
    }
    ns.setMovable(!hanging);
    ns.setLevel(if hanging {
        NSStatusWindowLevel
    } else {
        NSNormalWindowLevel
    });
    // Over a full screen app and on whichever Space is in front, rather than switching to ours.
    let over_spaces = NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::MoveToActiveSpace;
    let mut behavior = ns.collectionBehavior();
    behavior.set(over_spaces, hanging);
    behavior.set(NSWindowCollectionBehavior::FullScreenNone, !hanging);
    ns.setCollectionBehavior(behavior);
}

struct Ivars {
    cx: AsyncApp,
    window: AnyWindowHandle,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and `Target` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SoneStatusTarget"]
    #[ivars = Ivars]
    struct Target;

    impl Target {
        #[unsafe(method(clicked:))]
        fn clicked(&self, _sender: Option<&AnyObject>) {
            let mtm = self.mtm();
            let event = NSApplication::sharedApplication(mtm).currentEvent();
            let secondary = event.is_some_and(|event| {
                event.r#type() == NSEventType::RightMouseDown
                    || event.modifierFlags().contains(NSEventModifierFlags::Control)
            });
            if secondary {
                self.menu(mtm);
                return;
            }
            self.later(|window, cx| {
                if mac::ns_window(window).is_some_and(|ns| ns.isVisible()) {
                    cx.hide();
                } else {
                    show(window, cx);
                }
            });
        }

        #[unsafe(method(showInDock:))]
        fn show_in_dock(&self, _sender: Option<&AnyObject>) {
            self.later(turn_off);
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: Option<&AnyObject>) {
            self.later(|_, cx| cx.quit());
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker, cx: AsyncApp, window: AnyWindowHandle) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { cx, window });
        // SAFETY: NSObject's `init` has this signature.
        unsafe { msg_send![super(this), init] }
    }

    /// Runs `act` outside the `AppKit` callback, where GPUI is free to be borrowed.
    fn later(&self, act: impl FnOnce(&mut Window, &mut App) + 'static) {
        let Ivars { cx, window } = self.ivars();
        let window = *window;
        cx.spawn(async move |cx| {
            if let Err(err) = window.update(cx, |_, window, cx| act(window, cx)) {
                log::warn!("the status item found no window: {err}");
            }
        })
        .detach();
    }

    fn menu(&self, mtm: MainThreadMarker) {
        let Some(button) = self.ivars().cx.update(|cx| {
            cx.try_global::<MenuBar>()
                .and_then(|bar| bar.item.button(mtm))
        }) else {
            return;
        };
        let menu = NSMenu::new(mtm);
        menu.addItem(&self.menu_item(mtm, "Show in Dock", sel!(showInDock:)));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&self.menu_item(mtm, &format!("Quit {APP_NAME}"), sel!(quit:)));
        let below = NSPoint::new(0., button.bounds().size.height + 4.);
        menu.popUpMenuPositioningItem_atLocation_inView(None, below, Some(&button));
    }

    fn menu_item(&self, mtm: MainThreadMarker, title: &str, action: Sel) -> Retained<NSMenuItem> {
        // SAFETY: every action passed here is a method of `Target` taking the sender, and
        // `MenuBar` keeps the target alive while its menu is open.
        unsafe {
            let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(action),
                ns_string!(""),
            );
            item.setTarget(Some(self));
            item
        }
    }
}
