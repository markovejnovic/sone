//! The mode on macOS: a status item in the menu bar, and the window hung under it with the app out
//! of the Dock. GPUI has no status item and cannot move or restyle a window, so those parts are
//! `AppKit`.

#![expect(
    unsafe_code,
    reason = "GPUI has no status item, so AppKit is called directly"
)]

use gpui::{ActivationPolicy, AnyWindowHandle, App, AsyncApp, Window};
use objc2::{
    DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSMenu, NSMenuItem,
    NSNormalWindowLevel, NSStatusBar, NSStatusBarButton, NSStatusItem, NSStatusWindowLevel,
    NSVariableStatusItemLength, NSWindow, NSWindowButton, NSWindowCollectionBehavior,
};
use objc2_foundation::{NSPoint, NSString, ns_string};

use super::Event;
use crate::{APP_NAME, mac};

pub struct Icon {
    item: Retained<NSStatusItem>,
    // AppKit only keeps a weak reference to a control's target.
    _target: Retained<Target>,
}

impl Icon {
    pub const ENTER_LABEL: Option<&'static str> = Some("Show in Menu Bar");
    pub const LEAVE_LABEL: &'static str = "Show in Dock";

    pub fn attach(window: &Window, cx: &mut App) -> Option<Self> {
        let (Some(mtm), Some(ns)) = (MainThreadMarker::new(), mac::ns_window(window)) else {
            log::warn!("no NSWindow to hang from the menu bar");
            return None;
        };
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let target = Target::new(mtm, item.clone(), cx.to_async(), window.window_handle());
        let Some(button) = item.button(mtm) else {
            log::warn!("the status item has no button");
            NSStatusBar::systemStatusBar().removeStatusItem(&item);
            return None;
        };
        let name = NSString::from_str(APP_NAME);
        match NSImage::imageWithSystemSymbolName_accessibilityDescription(
            ns_string!("hifispeaker.fill"),
            Some(&name),
        ) {
            Some(image) => button.setImage(Some(&image)),
            None => button.setTitle(&name),
        }
        // SAFETY: `Target` implements `clicked:` and outlives the button, both held by `Icon`.
        unsafe {
            button.setTarget(Some(&target));
            button.setAction(Some(sel!(clicked:)));
        }
        button.sendActionOn(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown);
        dress(&ns, true);
        cx.set_activation_policy(ActivationPolicy::Accessory);
        Some(Self {
            item,
            _target: target,
        })
    }

    pub fn detach(&self, window: &Window, cx: &mut App) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
        if let Some(ns) = mac::ns_window(window) {
            dress(&ns, false);
            move_window(cx, move || ns.center());
        }
        cx.set_activation_policy(ActivationPolicy::Regular);
    }

    pub fn spot(&self) -> Option<NSPoint> {
        self.anchor().map(|anchor| anchor.frame().origin)
    }

    pub fn place(&self, window: &Window, cx: &mut App) {
        stay_out_of_the_dock(cx);
        if let (Some(anchor), Some(ns)) = (self.anchor(), mac::ns_window(window)) {
            let top_left = under(&anchor, &ns);
            move_window(cx, move || ns.setFrameTopLeftPoint(top_left));
        }
    }

    #[expect(clippy::unused_self, reason = "other systems ask their icon")]
    pub fn is_shown(&self, window: &Window) -> bool {
        mac::ns_window(window).is_some_and(|ns| ns.isVisible())
    }

    /// Hiding the app, not only the window, hands the keyboard back to whoever had it.
    #[expect(clippy::unused_self, reason = "other systems ask their icon")]
    pub fn hide(&self, _window: &Window, cx: &App) {
        cx.hide();
    }

    #[expect(clippy::unused_self, reason = "other systems ask their icon")]
    pub fn focused(&self, cx: &mut App) {
        stay_out_of_the_dock(cx);
    }

    /// The status item's own window, once `AppKit` has put it in a menu bar at the top of a screen.
    fn anchor(&self) -> Option<Retained<NSWindow>> {
        let window = self.item.button(MainThreadMarker::new()?)?.window()?;
        let screen = window.screen()?.frame();
        (window.frame().origin.y > screen.origin.y + screen.size.height / 2.).then_some(window)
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

/// What tells a window hung from the menu bar apart from one on the desktop.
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
    item: Retained<NSStatusItem>,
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
        fn clicked(&self, button: &NSStatusBarButton) {
            let mtm = self.mtm();
            let event = NSApplication::sharedApplication(mtm).currentEvent();
            let secondary = event.is_some_and(|event| {
                event.r#type() == NSEventType::RightMouseDown
                    || event.modifierFlags().contains(NSEventModifierFlags::Control)
            });
            if secondary {
                self.menu(mtm, button);
            } else {
                self.report(Event::Toggle);
            }
        }

        #[unsafe(method(showInDock:))]
        fn show_in_dock(&self, _sender: Option<&AnyObject>) {
            self.report(Event::Leave);
        }

        #[unsafe(method(quit:))]
        fn quit(&self, _sender: Option<&AnyObject>) {
            self.report(Event::Quit);
        }
    }
);

impl Target {
    fn new(
        mtm: MainThreadMarker,
        item: Retained<NSStatusItem>,
        cx: AsyncApp,
        window: AnyWindowHandle,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars { item, cx, window });
        // SAFETY: NSObject's `init` has this signature.
        unsafe { msg_send![super(this), init] }
    }

    /// Passes `event` on outside the `AppKit` callback, where GPUI is free to be borrowed.
    fn report(&self, event: Event) {
        let Ivars { cx, window, .. } = self.ivars();
        let window = *window;
        cx.spawn(async move |cx| {
            if let Err(err) = window.update(cx, |_, window, cx| super::handle(event, window, cx)) {
                log::warn!("the status item found no window: {err}");
            }
        })
        .detach();
    }

    fn menu(&self, mtm: MainThreadMarker, button: &NSStatusBarButton) {
        let menu = NSMenu::new(mtm);
        menu.addItem(&self.menu_item(mtm, Icon::LEAVE_LABEL, sel!(showInDock:)));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&self.menu_item(mtm, &format!("Quit {APP_NAME}"), sel!(quit:)));
        // Popped up by hand from a mouse down, a menu leaves the button lit after it closes. Lent
        // to the status item for one click, it opens and lights the icon as AppKit's own do.
        let item = &self.ivars().item;
        item.setMenu(Some(&menu));
        // SAFETY: `performClick:` takes any sender, and none is given.
        unsafe { button.performClick(None) };
        item.setMenu(None);
    }

    fn menu_item(&self, mtm: MainThreadMarker, title: &str, action: Sel) -> Retained<NSMenuItem> {
        // SAFETY: every action passed here is a method of `Target` taking the sender, and
        // `Icon` keeps the target alive while its menu is open.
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
