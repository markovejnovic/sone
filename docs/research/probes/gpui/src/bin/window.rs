//! Probe 1, 2, 6, 8: window bootstrap and limits, light/dark, redraw behaviour, screenshots.
use std::{sync::atomic::Ordering, time::Duration, time::Instant};

use gpui::{
    Animation, AnimationExt as _, App, AppContext as _, Bounds, Context, IntoElement, Render,
    Subscription, TaskExt as _, TitlebarOptions, Window, WindowAppearance, WindowBounds,
    WindowOptions, div, ease_in_out, point, prelude::*, px, rgb, size,
};
use gpui_platform::application;
use calcprobe::{RENDERS, log, mac, paint_counter, paints};

const CONTENT: (f32, f32) = (320., 520.);
const MIN: (f32, f32) = (300., 480.);
const MAX: (f64, f64) = (380., 640.);

struct Probe {
    start: Instant,
    appearance: WindowAppearance,
    animating: bool,
    _appearance_sub: Subscription,
}

impl Probe {
    fn new(window: &mut Window, cx: &mut Context<Self>, start: Instant) -> Self {
        let sub = cx.observe_window_appearance(window, |this, window, cx| {
            this.appearance = window.appearance();
            log(this.start, format!("observe_window_appearance fired: {:?}", this.appearance));
            cx.notify();
        });
        Self {
            start,
            appearance: window.appearance(),
            animating: false,
            _appearance_sub: sub,
        }
    }
}

impl Render for Probe {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        RENDERS.fetch_add(1, Ordering::Relaxed);
        let dark = matches!(
            self.appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let (bg, fg) = if dark {
            (rgb(0x1c1c1e), rgb(0xf2f2f7))
        } else {
            (rgb(0xf2f2f7), rgb(0x1c1c1e))
        };
        let dot = div().size(px(24.)).rounded_full().bg(rgb(0xff9f0a));
        // A retargetable transition: the spring keeps its velocity if the target changes mid-way.
        let _spring = div().size(px(8.)).with_spring(
            "spring-dot",
            gpui::SpringAnimation::new(gpui::SpringConfig::new(300., 30., 1.)).to(px(if self.animating { 200. } else { 0. })),
            |el, x| el.ml(x),
        );
        let dot = if self.animating {
            dot.with_animation(
                "slide",
                Animation::new(Duration::from_millis(1000)).with_easing(ease_in_out),
                |dot, t| dot.ml(px(200. * t)),
            )
            .into_any_element()
        } else {
            dot.into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .pt(px(44.))
            .px_4()
            .bg(bg)
            .text_color(fg)
            .child(paint_counter())
            .child(div().text_xl().child("Living Room"))
            .child(format!("appearance: {:?}", self.appearance))
            .child(dot)
    }
}

fn main() {
    let start = Instant::now();
    application().run(move |cx: &mut App| {
        log(start, format!("app running; system appearance {:?}", cx.window_appearance()));
        let bounds = Bounds::centered(None, size(px(CONTENT.0), px(CONTENT.1)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(MIN.0), px(MIN.1))),
                titlebar: Some(TitlebarOptions {
                    title: Some("dial probe".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(14.), px(14.))),
                }),
                ..Default::default()
            },
            move |window, cx| {
                log(start, "open_window build closure");
                mac::limit_window(window, MAX);
                let view = cx.new(|cx| Probe::new(window, cx, start));
                let probe = view.downgrade();
                window
                    .spawn(cx, async move |cx| script(probe, cx, start).await)
                    .detach();
                view
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

fn report(window: &Window, start: Instant, label: &str) {
    if let Some(r) = mac::report(window) {
        log(
            start,
            format!(
                "{label}: close button {:?} titlebar h {:.0} | frame {} content {} min {:?} max {:?} aspect {:?} scale {} zoomed {} zoom_btn {:?} coll 0x{:x} style 0x{:x} | gpui bounds {:?} viewport {:?}",
                r.close_button.map(mac::fmt_rect),
                r.titlebar_height,
                mac::fmt_rect(r.frame),
                mac::fmt_rect(r.content),
                (r.content_min.width, r.content_min.height),
                (r.content_max.width, r.content_max.height),
                (r.aspect.width, r.aspect.height),
                r.scale,
                r.zoomable,
                r.zoom_button_enabled,
                r.collection_behavior,
                r.style_mask,
                window.bounds().size,
                window.viewport_size(),
            ),
        );
    }
}

async fn script(
    probe: gpui::WeakEntity<Probe>,
    cx: &mut gpui::AsyncWindowContext,
    start: Instant,
) {
    let executor = cx.background_executor().clone();
    let wait = |ms| executor.timer(Duration::from_millis(ms));
    wait(700).await;
    cx.update(|window, _| report(window, start, "initial")).ok();

    // Programmatic resizes past the max.
    cx.update(|window, _| window.resize(size(px(900.), px(900.)))).ok();
    wait(400).await;
    cx.update(|window, _| report(window, start, "after Window::resize(900x900)")).ok();
    cx.update(|window, _| mac::set_frame_size(window, 1000., 1000.)).ok();
    wait(400).await;
    cx.update(|window, _| report(window, start, "after setFrame:display: 1000x1000")).ok();
    cx.update(|window, _| mac::zoom(window)).ok();
    wait(800).await;
    cx.update(|window, _| report(window, start, "after zoom:")).ok();
    cx.update(|window, _| window.resize(size(px(CONTENT.0), px(CONTENT.1)))).ok();
    wait(400).await;
    cx.update(|window, _| {
        mac::keep_aspect(window, (CONTENT.0 as f64, CONTENT.1 as f64));
        mac::disable_zoom_button(window);
        report(window, start, "after setContentAspectRatio + zoom button disabled");
    })
    .ok();
    cx.update(|window, _| window.resize(size(px(100.), px(100.)))).ok();
    wait(400).await;
    cx.update(|window, _| report(window, start, "after Window::resize(100x100) (below min)")).ok();
    cx.update(|window, _| window.resize(size(px(CONTENT.0), px(CONTENT.1)))).ok();
    wait(400).await;

    // Light/dark: force the app appearance; the window's observer should fire each time.
    for forced in [Some(WindowAppearance::Dark), Some(WindowAppearance::Light), None] {
        cx.update(|_, cx| cx.set_window_appearance(forced)).ok();
        wait(400).await;
        cx.update(|window, cx| {
            log(
                start,
                format!(
                    "forced {forced:?}: window.appearance() {:?}, cx.window_appearance() {:?}",
                    window.appearance(),
                    cx.window_appearance()
                ),
            )
        })
        .ok();
    }

    // Idle: nothing changes, so nothing should render or paint.
    let (r0, p0) = (calcprobe::renders(), paints());
    wait(3000).await;
    log(
        start,
        format!(
            "idle 3 s: renders +{}, paints +{}",
            calcprobe::renders() - r0,
            paints() - p0
        ),
    );

    // A one-shot 1 s animation, then idle again.
    probe
        .update(cx, |p, cx| {
            p.animating = true;
            cx.notify();
        })
        .ok();
    let (r0, p0) = (calcprobe::renders(), paints());
    wait(1300).await;
    log(
        start,
        format!(
            "during 1 s animation (+0.3 s): renders +{}, paints +{}",
            calcprobe::renders() - r0,
            paints() - p0
        ),
    );
    let (r0, p0) = (calcprobe::renders(), paints());
    wait(3000).await;
    log(
        start,
        format!(
            "3 s after animation ended: renders +{}, paints +{}",
            calcprobe::renders() - r0,
            paints() - p0
        ),
    );

    if let Ok(path) = std::env::var("PROBE_SHOT") {
        cx.update(|window, cx| match {
            calcprobe::force_draw(window, cx);
            calcprobe::shot(window, &path)
        } {
            Ok(p) => log(start, format!("shot saved {}", p.display())),
            Err(e) => log(start, format!("shot failed: {e:#}")),
        })
        .ok();
    }
    if std::env::var("PROBE_STAY").is_err() {
        cx.update(|_, cx| cx.quit()).ok();
    }
}
