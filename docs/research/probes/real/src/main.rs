//! A realistic one-room screen for measuring size, memory, CPU and launch time:
//! text, a full-colour SVG picture, mono SVG icons, a volume slider and a switch.
use std::{
    sync::{Arc, atomic::{AtomicU64, Ordering}},
    time::{Duration, Instant},
};

use gpui::{
    App, AppContext as _, Bounds, Context, DevicePixels, HitboxBehavior, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Render, RenderImage,
    SvgSize, TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions, canvas, div,
    img, point, prelude::*, px, relative, rgb, rgba, size, svg,
};
use gpui_platform::application;

static RENDERS: AtomicU64 = AtomicU64::new(0);
const SPEAKER: &[u8] = include_bytes!("../assets/speaker.svg");
const PLAY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5z"/></svg>"#;
const NEXT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 6v12l8.5-6zM12.5 6v12l8.5-6z"/></svg>"#;
const PREV: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M20 6v12l-8.5-6zM11.5 6v12L3 12z"/></svg>"#;

struct Room {
    picture: Arc<RenderImage>,
    volume: f32,
    loudness: bool,
    #[cfg(feature = "component")]
    slider: gpui::Entity<gpui_component::slider::SliderState>,
}

fn icon(data: &'static [u8]) -> impl IntoElement {
    div()
        .id(data.as_ptr() as usize)
        .size(px(48.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(rgba(0x0000000d)))
        .active(|s| s.bg(rgba(0x0000001a)))
        .child(svg().data(data).size(px(24.)).text_color(rgb(0x1c1c1e)))
}

impl Room {
    #[cfg(not(feature = "component"))]
    fn volume_control(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dragging = window.use_keyed_state("volume-drag", cx, |_, _| false);
        let weak = cx.entity().downgrade();
        let value = self.volume;
        div()
            .relative()
            .flex_shrink_0()
            .h(px(28.))
            .w_full()
            .flex()
            .items_center()
            .child(
                div().h(px(6.)).w_full().rounded_full().bg(rgba(0x7878801f)).child(
                    div().h_full().w(relative(value)).rounded_full().bg(rgb(0x0a84ff)),
                ),
            )
            .child(
                div().absolute().top(px(3.)).left(relative(value)).ml(px(-11.)).size(px(22.))
                    .rounded_full().bg(rgb(0xffffff)).shadow_md(),
            )
            .child(
                canvas(
                    |b, w, _| w.insert_hitbox(b, HitboxBehavior::Normal),
                    move |b, hitbox, w, _| {
                        let at = move |x: Pixels| ((x - b.left()) / b.size.width).clamp(0., 1.);
                        let set = {
                            let weak = weak.clone();
                            move |v: f32, cx: &mut App| {
                                weak.update(cx, |r, cx| {
                                    r.volume = v;
                                    cx.notify();
                                })
                                .ok();
                            }
                        };
                        w.on_mouse_event({
                            let dragging = dragging.clone();
                            let set = set.clone();
                            move |e: &MouseDownEvent, ph, w, cx| {
                                if ph.bubble() && e.button == MouseButton::Left && hitbox.is_hovered(w) {
                                    dragging.update(cx, |d, _| *d = true);
                                    set(at(e.position.x), cx);
                                }
                            }
                        });
                        w.on_mouse_event({
                            let dragging = dragging.clone();
                            move |e: &MouseMoveEvent, ph, _, cx| {
                                if ph.bubble() && *dragging.read(cx) && e.pressed_button == Some(MouseButton::Left) {
                                    set(at(e.position.x), cx);
                                }
                            }
                        });
                        w.on_mouse_event(move |_: &MouseUpEvent, _, _, cx| {
                            if *dragging.read(cx) {
                                dragging.update(cx, |d, _| *d = false);
                            }
                        });
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
    }

    #[cfg(not(feature = "component"))]
    fn loudness_control(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.loudness;
        div()
            .id("loudness")
            .w(px(42.))
            .h(px(24.))
            .p(px(2.))
            .rounded_full()
            .bg(if on { rgb(0x34c759) } else { rgb(0xd1d1d6) })
            .on_click(cx.listener(|r, _, _, cx| {
                r.loudness = !r.loudness;
                cx.notify();
            }))
            .child(div().size(px(20.)).rounded_full().bg(rgb(0xffffff)).shadow_sm().when(on, |d| d.ml(px(18.))))
    }

    #[cfg(feature = "component")]
    fn volume_control(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        gpui_component::slider::Slider::new(&self.slider)
    }

    #[cfg(feature = "component")]
    fn loudness_control(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        gpui_component::switch::Switch::new("loudness")
            .checked(self.loudness)
            .on_click(cx.listener(|r, checked: &bool, _, cx| {
                r.loudness = *checked;
                cx.notify();
            }))
    }
}

impl Render for Room {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        RENDERS.fetch_add(1, Ordering::Relaxed);
        div()
            .size_full()
            .bg(rgb(0xf2f2f7))
            .text_color(rgb(0x1c1c1e))
            .pt(px(44.))
            .px_5()
            .pb_5()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_2xl().font_weight(gpui::FontWeight::SEMIBOLD).child("Living Room"))
            .child(div().text_sm().text_color(rgb(0x6e6e73)).child("Playbar · Sub · 2 surrounds"))
            .child(
                div().flex().justify_center().child(img(self.picture.clone()).size(px(160.))),
            )
            .child(div().text_center().child("Teardrop — Massive Attack"))
            .child(
                div().flex().justify_center().gap_2()
                    .child(icon(PREV)).child(icon(PLAY)).child(icon(NEXT)),
            )
            .child(self.volume_control(window, cx))
            .child(
                div().flex().items_center().justify_between()
                    .child("Loudness")
                    .child(self.loudness_control(cx)),
            )
    }
}

fn main() {
    let start = Instant::now();
    let quit_after = std::env::var("PROBE_QUIT_AFTER_MS").ok().and_then(|v| v.parse::<u64>().ok());
    application().run(move |cx: &mut App| {
        eprintln!("run callback: {:?} since main", start.elapsed());
        #[cfg(feature = "component")]
        gpui_component::init(cx);
        // 160pt picture at 2x.
        let renderer = cx.svg_renderer();
        let picture = renderer
            .parse_svg(SPEAKER)
            .and_then(|svg| renderer.render_parsed(&svg, SvgSize::Size(size(DevicePixels(320), DevicePixels(320)))))
            .expect("picture");
        let bounds = Bounds::centered(None, size(px(320.), px(560.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(300.), px(520.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Living Room".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(14.), px(14.))),
                }),
                ..Default::default()
            },
            move |window, cx| {
                eprintln!("window built: {:?} since main", start.elapsed());
                window
                    .spawn(cx, async move |cx| {
                        eprintln!(
                            "first turn after open: {:?} since main, renders {}",
                            start.elapsed(),
                            RENDERS.load(Ordering::Relaxed)
                        );
                        if let Some(ms) = quit_after {
                            cx.background_executor().timer(Duration::from_millis(ms)).await;
                            cx.update(|_, cx| cx.quit()).ok();
                        }
                    })
                    .detach();
                let room = cx.new(|_cx| Room {
                    picture,
                    volume: 0.4,
                    loudness: true,
                    #[cfg(feature = "component")]
                    slider: _cx.new(|_| {
                        gpui_component::slider::SliderState::new().min(0.).max(100.).default_value(40.)
                    }),
                });
                #[cfg(feature = "component")]
                {
                    cx.new(|cx| gpui_component::Root::new(room, window, cx))
                }
                #[cfg(not(feature = "component"))]
                {
                    room
                }
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
