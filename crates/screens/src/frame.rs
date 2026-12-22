//! One frame's shared facts: the view model, the theme, the layout, and where intents go.
//!
//! [`arrange`] decides the sizes a frame is drawn at and where the display, the tray and the
//! transport row go for a window size and the open page; every part of the screen positions
//! itself from that and from [`Metrics`], in window coordinates.

use std::{rc::Rc, time::Instant};

use dial_kit::{
    layout::{Metrics, PageLayout, PageShape, page_layout},
    theme::Theme,
    vm::{Control, Current, Gesture, Intent, Page, Vm},
};
use gpui::{App, Pixels, Styled, Window};

/// The caller's intent handler.
pub type OnIntent = Rc<dyn Fn(Intent, &mut Window, &mut App)>;

/// Where a screen's intents go.
#[derive(Clone)]
pub struct Emit(OnIntent);

impl Emit {
    pub fn new(on_intent: OnIntent) -> Self {
        Self(on_intent)
    }

    pub fn send(&self, intent: Intent, window: &mut Window, cx: &mut App) {
        (self.0)(intent, window, cx);
    }

    /// A key's press handler that sends `intent`.
    pub fn press(&self, intent: Intent) -> impl Fn(&mut Window, &mut App) + 'static {
        let emit = self.clone();
        move |window, cx| emit.send(intent.clone(), window, cx)
    }

    /// A continuous control's handler that wraps each gesture in an intent.
    pub fn gesture<T: 'static>(
        &self,
        intent: impl Fn(Gesture<T>) -> Intent + 'static,
    ) -> impl Fn(Gesture<T>, &mut Window, &mut App) + 'static {
        let emit = self.clone();
        move |gesture, window, cx| emit.send(intent(gesture), window, cx)
    }
}

/// A page open in the display's body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenPage {
    pub page: Page,
    pub layout: PageLayout,
}

/// Where the main parts of one frame sit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrangement {
    /// The sizes the frame is drawn at: the window's, or the keys and tray a page made smaller.
    pub metrics: Metrics,
    /// The display's body height, under the title strip.
    pub display: Pixels,
    pub tray_y: Pixels,
    pub transport_y: Pixels,
    pub page: Option<OpenPage>,
}

/// Lays out the screen for `vm` (design.md sections 2.2 and 2.3); a page shows only with a
/// current room.
pub fn arrange(m: Metrics, vm: &Vm) -> Arrangement {
    let page = vm.current.as_ref().and_then(|current| {
        let shape = PageShape::of(current, vm.page)?;
        Some(OpenPage {
            page: vm.page,
            layout: page_layout(&m, shape),
        })
    });
    let metrics = page.map_or(m, |page| page.layout.metrics);
    Arrangement {
        metrics,
        display: metrics.display,
        tray_y: metrics.tray_y(),
        transport_y: metrics.transport_y(),
        page,
    }
}

/// Everything the parts of one frame draw from.
pub struct Frame<'a> {
    pub vm: &'a Vm,
    pub theme: Theme,
    /// The arrangement's sizes.
    pub m: Metrics,
    pub at: Arrangement,
    pub emit: Emit,
}

impl Frame<'_> {
    pub const fn current(&self) -> Option<&Current> {
        self.vm.current.as_ref()
    }

    /// When `control` last failed to write, while it still flashes.
    pub fn flash(&self, control: &Control) -> Option<Instant> {
        self.vm
            .flashes
            .iter()
            .filter(|flash| flash.control == *control)
            .map(|flash| flash.since)
            .max()
    }

    /// The open page, if one shows.
    pub fn page(&self) -> Option<Page> {
        self.at.page.map(|open| open.page)
    }
}

/// `element` absolutely positioned at (`x`, `y`), `w` x `h`, in its parent's coordinates.
pub fn place<E: Styled>(element: E, x: Pixels, y: Pixels, w: Pixels, h: Pixels) -> E {
    element.absolute().left(x).top(y).w(w).h(h)
}
