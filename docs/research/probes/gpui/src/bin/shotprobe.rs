//! Probe 8: a screenshot of GPUI's content without screen capture, with a locked screen too.
use std::time::{Duration, Instant};

use gpui::{App, AppContext as _, Bounds, Context, IntoElement, Render, TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions, div, point, prelude::*, px, rgb, size};
use gpui_platform::application;
use calcprobe::{force_draw, is_visible, log, renders, RENDERS};

struct V;
impl Render for V {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        RENDERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        div().size_full().pt(px(44.)).px_4().flex().flex_col().gap_2().bg(rgb(0xf2f2f7)).text_color(rgb(0x1c1c1e))
            .child(div().text_2xl().child("Living Room"))
            .child("Playbar + Sub + 2 surrounds")
            .child(div().h(px(8.)).w_full().rounded_full().bg(rgb(0xd1d1d6)).child(div().h_full().w(px(120.)).rounded_full().bg(rgb(0x0a84ff))))
    }
}

fn main() {
    let start = Instant::now();
    let out = std::env::args().nth(1).unwrap_or_else(|| "shot.png".into());
    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(320.), px(240.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: None, appears_transparent: true, traffic_light_position: Some(point(px(14.), px(14.))) }),
                ..Default::default()
            },
            move |window, cx| {
                let out = out.clone();
                window.spawn(cx, async move |cx| {
                    cx.background_executor().timer(Duration::from_millis(500)).await;
                    cx.update(|window, cx| {
                        log(start, format!("visible: {}, renders so far: {}", is_visible(window), renders()));
                        let t = Instant::now();
                        force_draw(window, cx);
                        log(start, format!("force_draw took {:?}, renders now {}", t.elapsed(), renders()));
                        let t = Instant::now();
                        match calcprobe::shot(window, &out) {
                            Ok(p) => log(start, format!("shot {} in {:?}", p.display(), t.elapsed())),
                            Err(e) => log(start, format!("shot failed: {e:#}")),
                        }
                        cx.quit();
                    }).ok();
                }).detach();
                cx.new(|_| V)
            },
        ).detach_and_log_err(cx);
    });
}
