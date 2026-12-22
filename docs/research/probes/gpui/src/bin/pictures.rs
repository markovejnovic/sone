//! Probe 3: which element draws full-colour vector art crisply at 2x, and what it costs.
use std::{borrow::Cow, sync::Arc, time::{Duration, Instant}};

use gpui::{
    App, AppContext as _, AssetSource, Bounds, Context, DevicePixels, Image, ImageFormat,
    IntoElement, ObjectFit, Render, RenderImage, SharedString, SvgSize, TaskExt as _,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, img, point, prelude::*, px, rgb,
    size, svg,
};
use gpui_platform::application;
use calcprobe::{force_draw, log};

const SPEAKER: &[u8] = include_bytes!("../../assets/speaker.svg");

struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(match path {
            "speaker.svg" => Some(Cow::Borrowed(SPEAKER)),
            _ => None,
        })
    }
    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(vec!["speaker.svg".into()])
    }
}

fn rss_kb() -> u64 {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok();
    out.and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

struct Pictures {
    image: Arc<Image>,
    exact: Arc<RenderImage>,
}

fn label(text: &'static str) -> impl IntoElement {
    div().text_xs().text_color(rgb(0x6e6e73)).child(text)
}

impl Render for Pictures {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let cell = |title: &'static str, el: gpui::AnyElement| {
            div().flex().flex_col().items_center().gap_1().child(el).child(label(title))
        };
        div()
            .size_full()
            .bg(rgb(0xe5e5ea))
            .pt(px(40.))
            .px_3()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(cell(
                        "svg() tinted",
                        svg().path("speaker.svg").size(px(120.)).text_color(rgb(0x0a84ff)).into_any_element(),
                    ))
                    .child(cell(
                        "img(Image svg) 120",
                        img(self.image.clone()).size(px(120.)).into_any_element(),
                    ))
                    .child(cell(
                        "img(\"speaker.svg\") 120",
                        img("speaker.svg").size(px(120.)).into_any_element(),
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(cell(
                        "img(Image svg) at 240 (2x intrinsic)",
                        img(self.image.clone()).size(px(240.)).into_any_element(),
                    ))
                    .child(cell(
                        "pre-rasterised RenderImage 240",
                        img(self.exact.clone())
                            .size(px(240.))
                            .object_fit(ObjectFit::Contain)
                            .into_any_element(),
                    )),
            )
    }
}

fn main() {
    let start = Instant::now();
    let out = std::env::args().nth(1).unwrap_or_else(|| "pictures.png".into());
    application().with_assets(Assets).run(move |cx: &mut App| {
        log(start, format!("rss at launch {} KB", rss_kb()));
        // Costs, measured directly on the renderer the elements use.
        let renderer = cx.svg_renderer();
        let t = Instant::now();
        let parsed = renderer.parse_svg(SPEAKER).expect("parse");
        log(start, format!("parse_svg: {:?}", t.elapsed()));
        for px_size in [240, 480, 960] {
            let t = Instant::now();
            let image = renderer
                .render_parsed(&parsed, SvgSize::Size(size(DevicePixels(px_size), DevicePixels(px_size))))
                .expect("raster");
            log(
                start,
                format!(
                    "render_parsed {px_size}x{px_size} device px: {:?} -> {:?}, {} KB BGRA",
                    t.elapsed(),
                    image.size(0),
                    image.as_bytes(0).map_or(0, |b| b.len()) / 1024
                ),
            );
        }
        let t = Instant::now();
        let single = renderer.render_single_frame(SPEAKER, 1.0).expect("raster");
        log(start, format!("render_single_frame(scale 1.0) as img() does: {:?} -> {:?}", t.elapsed(), single.size(0)));
        // 240pt at 2x = 480 device px.
        let exact = renderer
            .render_parsed(&parsed, SvgSize::Size(size(DevicePixels(480), DevicePixels(480))))
            .expect("raster");
        let image = Arc::new(Image::from_bytes(ImageFormat::Svg, SPEAKER.to_vec()));
        log(start, format!("rss before window {} KB", rss_kb()));

        let bounds = Bounds::centered(None, size(px(540.), px(480.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: None,
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(14.), px(14.))),
                }),
                ..Default::default()
            },
            move |window, cx| {
                let out = out.clone();
                window
                    .spawn(cx, async move |cx| {
                        let executor = cx.background_executor().clone();
                        cx.update(|_, _| log(start, format!("rss after first frame {} KB", rss_kb()))).ok();
                        if let Ok(first) = std::env::var("PROBE_FIRST_SHOT") {
                            // The frame drawn at open, before any asset load could finish.
                            cx.update(|window, _| calcprobe::shot(window, &first).map(|p| log(start, format!("first-frame shot {}", p.display())))).ok();
                        }
                        // img() sources load on the background executor; draw until they land.
                        for i in 0..4 {
                            executor.timer(Duration::from_millis(150)).await;
                            cx.update(|window, cx| {
                                let t = Instant::now();
                                force_draw(window, cx);
                                log(start, format!("forced draw {i}: {:?}", t.elapsed()));
                            })
                            .ok();
                        }
                        cx.update(|window, cx| {
                            log(start, format!("rss after images drawn {} KB", rss_kb()));
                            match calcprobe::shot(window, &out) {
                                Ok(p) => log(start, format!("shot {}", p.display())),
                                Err(e) => log(start, format!("shot failed: {e:#}")),
                            }
                            cx.quit();
                        })
                        .ok();
                    })
                    .detach();
                cx.new(|_| Pictures { image, exact })
            },
        )
        .detach_and_log_err(cx);
    });
}
