//! The raster cache inside a real (test) window: live resizes, scale changes and pictures
//! prepared ahead, on GPUI's test clock.

use std::{
    sync::{Mutex, PoisonError},
    thread::{self, ThreadId},
    time::Duration,
};

use dial_kit::{shot::force_draw, theme::Theme, vm::Art};
use dial_ui::picture::{MAX_BYTES, Picture, Pictures, RasterKey, SETTLE};
use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, point, px, size,
};

/// The raster cache's log lines, with the thread that logged them: a GPUI test runs its app,
/// background executor included, on its own thread.
struct Recorder(Mutex<Vec<(ThreadId, String)>>);

static RECORDER: Recorder = Recorder(Mutex::new(Vec::new()));

impl log::Log for Recorder {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.target() == "dial_ui::picture"
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = (thread::current().id(), record.args().to_string());
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line);
    }

    fn flush(&self) {}
}

/// This thread's `rasterised` lines since the last call, which a test makes first.
fn rasterised() -> Vec<String> {
    if log::set_logger(&RECORDER).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
    let me = thread::current().id();
    let mut lines = RECORDER.0.lock().unwrap_or_else(PoisonError::into_inner);
    let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut *lines)
        .into_iter()
        .partition(|(thread, _)| *thread == me);
    *lines = others;
    drop(lines);
    mine.into_iter()
        .map(|(_, line)| line)
        .filter(|line| line.contains("rasterised"))
        .collect()
}

/// A picture whose square is a share of the window's width, so a resize changes its size.
struct Stage {
    share: f32,
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let square = window.viewport_size().width * self.share;
        div().size_full().child(dial_ui::picture::Picture::place(
            "picture",
            Art::OneSl,
            square,
            point(px(10.), px(10.)),
        ))
    }
}

fn open(cx: &mut TestAppContext, share: f32) -> &mut VisualTestContext {
    cx.update(|cx| cx.set_global(Theme::dark()));
    cx.add_window_view(|_, _| Stage { share }).1
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(force_draw);
    cx.run_until_parked();
}

fn rasters(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.try_global::<Pictures>().map_or(0, Pictures::len))
}

fn bytes(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.try_global::<Pictures>().map_or(0, Pictures::bytes))
}

fn width(cx: &mut VisualTestContext) -> f32 {
    cx.update(|window, _| f32::from(window.viewport_size().width))
}

/// A One SL with a Sub behind it, drawn once `shown`.
struct Shelf {
    shown: bool,
}

impl Shelf {
    fn picture() -> Picture {
        Picture::place("shelf", Art::OneSl, px(120.), point(px(10.), px(10.)))
            .member(Some(Art::Sub))
    }
}

impl Render for Shelf {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.shown.then(Self::picture))
    }
}

/// A picture prepared ahead of the frame that shows it is rasterised in the background, art and
/// member, and that frame rasterises nothing.
#[gpui::test]
fn a_prepared_picture_costs_its_frame_nothing(cx: &mut TestAppContext) {
    rasterised();
    cx.update(|cx| cx.set_global(Theme::dark()));
    let (shelf, cx) = cx.add_window_view(|_, _| Shelf { shown: false });
    draw(cx);
    cx.update(|window, cx| Shelf::picture().prepare(window, cx));
    assert_eq!(rasters(cx), 0, "preparing rasterises nothing on the spot");
    cx.run_until_parked();
    assert_eq!(rasters(cx), 2);
    shelf.update(cx, |shelf, cx| {
        shelf.shown = true;
        cx.notify();
    });
    draw(cx);
    assert_eq!(rasters(cx), 2);
    let lines = rasterised();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines.iter().all(|line| line.contains("in the background")),
        "{lines:?}"
    );
}

/// While the window is being resized the picture borrows the raster it has, scaled; once the
/// size has held still for SETTLE it re-renders by itself, and the new size is rasterised once,
/// in the background, and drawn when it lands.
#[gpui::test]
fn a_live_resize_rasterises_once_it_settles(cx: &mut TestAppContext) {
    rasterised();
    let cx = open(cx, 1. / 8.);
    draw(cx);
    assert_eq!(rasters(cx), 1);
    let wider = width(cx) + 200.;
    cx.simulate_resize(size(px(wider), px(600.)));
    draw(cx);
    assert_eq!(rasters(cx), 1, "a live resize borrows the raster it has");
    cx.executor()
        .advance_clock(SETTLE.saturating_sub(Duration::from_millis(1)));
    assert_eq!(rasters(cx), 1);
    cx.executor().advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert_eq!(
        rasters(cx),
        2,
        "the settled size is rasterised without a new event"
    );
    let lines = rasterised();
    let made: Vec<bool> = lines
        .iter()
        .map(|line| line.contains("in the frame"))
        .collect();
    assert_eq!(
        made,
        [true, false],
        "only the first is the frame's: {lines:?}"
    );
}

/// A scale-factor change needs new device sizes: the new one is rasterised beside the old.
#[gpui::test]
fn a_scale_change_rasterises_the_new_size(cx: &mut TestAppContext) {
    let share = 1. / 32.;
    let cx = open(cx, share);
    draw(cx);
    let scale = cx.update(|window, _| window.scale_factor());
    cx.simulate_scale_factor_change(scale * 2.);
    draw(cx);
    assert_eq!(rasters(cx), 2);
    let square = px(width(cx) * share);
    let side = RasterKey::new("one-sl", square, scale * 2.).map_or(0, |key| key.px);
    assert!(bytes(cx) > 4 * usize::try_from(side).unwrap().pow(2));
}

/// Resizing through several settled sizes of a large picture keeps the cache within `MAX_BYTES`,
/// though the sizes it passes through come to more.
#[gpui::test]
fn a_resize_session_stays_within_the_byte_budget(cx: &mut TestAppContext) {
    let share = 0.5;
    let cx = open(cx, share);
    draw(cx);
    let scale = cx.update(|window, _| window.scale_factor());
    let mut made = 0;
    for width in [500., 560., 620., 680., 740.] {
        cx.simulate_resize(size(px(width), px(600.)));
        draw(cx);
        cx.executor().advance_clock(SETTLE);
        cx.run_until_parked();
        let side = RasterKey::new("one-sl", px(width * share), scale).map_or(0, |key| key.px);
        made += 4 * usize::try_from(side).unwrap().pow(2);
        assert!(bytes(cx) <= MAX_BYTES, "{} bytes at {width}", bytes(cx));
    }
    assert!(made > MAX_BYTES, "the session must outgrow the budget");
    assert!(rasters(cx) >= 1, "the picture on screen is kept");
}
