use std::{rc::Rc, time::Instant};

use gpui::{App, Bounds, Pixels, Size, Styled, Window, point, size};
use sone_kit::{
    layout::{
        Metrics, PageLayout, PageShape, TitleButtons, metrics, page_layout, tile_extra, with_tiles,
    },
    theme::Theme,
    vm::{Control, Current, Gesture, Intent, Page, Vm},
};

pub type OnIntent = Rc<dyn Fn(Intent, &mut Window, &mut App)>;

#[derive(Clone)]
pub struct Emit(OnIntent);

impl Emit {
    pub fn new(on_intent: OnIntent) -> Self {
        Self(on_intent)
    }

    pub fn send(&self, intent: Intent, window: &mut Window, cx: &mut App) {
        (self.0)(intent, window, cx);
    }

    pub fn press(&self, intent: Intent) -> impl Fn(&mut Window, &mut App) + 'static {
        let emit = self.clone();
        move |window, cx| emit.send(intent.clone(), window, cx)
    }

    pub fn gesture<T: 'static>(
        &self,
        intent: impl Fn(Gesture<T>) -> Intent + 'static,
    ) -> impl Fn(Gesture<T>, &mut Window, &mut App) + 'static {
        let emit = self.clone();
        move |gesture, window, cx| emit.send(intent(gesture), window, cx)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpenPage {
    pub page: Page,
    pub layout: PageLayout,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrangement {
    pub metrics: Metrics,
    pub display: Pixels,
    pub tray_y: Pixels,
    pub transport_y: Pixels,
    pub page: Option<OpenPage>,
    pub inline_sound: Option<PageLayout>,
}

pub fn arrange(window: Size<Pixels>, vm: &Vm) -> Arrangement {
    let rooms = vm.tray.len();
    // Everything above the room tiles is laid out as if they were one plain tray.
    let m = metrics(size(
        window.width,
        window.height - tile_extra(window.width, rooms),
    ));
    #[cfg(target_os = "android")]
    if let Some((sound, display)) = sone_kit::layout::inline_sound(&m, vm) {
        let tiled = with_tiles(m, window, rooms);
        return Arrangement {
            metrics: tiled,
            display,
            tray_y: tiled.tray_y(),
            transport_y: tiled.transport_y(),
            page: None,
            inline_sound: Some(sound),
        };
    }
    let page = vm.current.as_ref().and_then(|current| {
        let shape = PageShape::of(current, vm.page)?;
        Some(OpenPage {
            page: vm.page,
            layout: page_layout(&m, shape),
        })
    });
    let below = page.map_or(m, |page| page.layout.metrics);
    let metrics = with_tiles(below, window, rooms);
    Arrangement {
        metrics,
        display: metrics.display,
        tray_y: metrics.tray_y(),
        transport_y: metrics.transport_y(),
        page,
        inline_sound: None,
    }
}

pub struct Frame<'a> {
    pub vm: &'a Vm,
    pub theme: Theme,
    pub at: Arrangement,
    pub emit: Emit,
    pub buttons: TitleButtons,
}

impl Frame<'_> {
    pub const fn metrics(&self) -> &Metrics {
        &self.at.metrics
    }

    pub const fn current(&self) -> Option<&Current> {
        self.vm.current.as_ref()
    }

    pub fn flash(&self, control: Control) -> Option<Instant> {
        self.vm
            .flashes
            .iter()
            .filter(|flash| flash.control == control)
            .map(|flash| flash.since)
            .max()
    }

    pub fn page(&self) -> Option<Page> {
        self.at.page.map(|open| open.page)
    }
}

pub fn place<E: Styled>(element: E, bounds: Bounds<Pixels>) -> E {
    element
        .absolute()
        .left(bounds.origin.x)
        .top(bounds.origin.y)
        .w(bounds.size.width)
        .h(bounds.size.height)
}

pub const fn bounds(x: Pixels, y: Pixels, w: Pixels, h: Pixels) -> Bounds<Pixels> {
    Bounds {
        origin: point(x, y),
        size: size(w, h),
    }
}
