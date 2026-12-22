//! What GPUI 0.3 can draw: one sheet of samples, saved with render_to_image.
use std::{f32::consts::PI, sync::Arc, time::{Duration, Instant}};

use gpui::{
    App, AppContext as _, BoxShadow, Bounds, Context, DevicePixels, FontWeight, IntoElement,
    PathBuilder, Render, RenderImage, SvgSize, TaskExt as _, Transformation, Window,
    WindowBounds, WindowOptions, canvas, checkerboard, div, img, linear_color_stop,
    linear_gradient, pattern_slash, point, prelude::*, px, radians, rgb, rgba, size, svg,
};
use gpui_platform::application;
use calcprobe::{force_draw, log};

const SPEAKER: &[u8] = include_bytes!("../../assets/speaker.svg");
const ARROW: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 2 20 14h-5v8H9v-8H4z"/></svg>"#;

struct Sheet {
    picture: Arc<RenderImage>,
}

fn tile(label: &'static str, body: impl IntoElement) -> impl IntoElement {
    div()
        .w(px(150.))
        .h(px(130.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .child(div().h(px(84.)).flex().items_center().justify_center().child(body))
        .child(div().text_xs().text_color(rgb(0x3a3a3c)).child(label))
}

impl Render for Sheet {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let blue = rgb(0x0a84ff);
        div()
            .size_full()
            .bg(rgb(0xf2f2f7))
            .p_2()
            .flex()
            .flex_wrap()
            .child(tile(
                "linear_gradient (2 stops)",
                div().size(px(80.)).rounded_xl().bg(linear_gradient(
                    135.,
                    linear_color_stop(rgb(0xff9f0a), 0.),
                    linear_color_stop(rgb(0xff375f), 1.),
                )),
            ))
            .child(tile(
                "shadow blur+offset",
                div().size(px(70.)).rounded_lg().bg(rgb(0xffffff)).shadow(vec![
                    BoxShadow::new(px(0.), px(8.), rgba(0x00000040).into()).blur_radius(px(16.)),
                ]),
            ))
            .child(tile(
                "inset shadow",
                div().size(px(70.)).rounded_lg().bg(rgb(0xe5e5ea)).shadow(vec![
                    BoxShadow::new(px(0.), px(3.), rgba(0x00000055).into()).blur_radius(px(6.)).inset(),
                ]),
            ))
            .child(tile(
                "coloured glow (spread)",
                div().size(px(56.)).rounded_full().bg(blue).shadow(vec![
                    BoxShadow::new(px(0.), px(0.), rgba(0x0a84ff99).into()).blur_radius(px(18.)).spread_radius(px(4.)),
                ]),
            ))
            .child(tile(
                "per-corner radii, borders",
                div()
                    .size(px(70.))
                    .rounded_tl(px(30.))
                    .rounded_br(px(30.))
                    .border_l(px(6.))
                    .border_t(px(1.))
                    .border_color(blue)
                    .bg(rgb(0xffffff)),
            ))
            .child(tile(
                "dashed border",
                div().size(px(70.)).rounded_lg().border_2().border_dashed().border_color(rgb(0x8e8e93)),
            ))
            .child(tile(
                "overflow_hidden + rounded",
                div()
                    .size(px(70.))
                    .rounded(px(24.))
                    .overflow_hidden()
                    .bg(rgb(0xffffff))
                    .child(div().size_full().bg(rgb(0xff3b30)).opacity(0.9)),
            ))
            .child(tile(
                "opacity 0.4 on a group",
                div()
                    .opacity(0.4)
                    .flex()
                    .gap_1()
                    .child(div().size(px(30.)).bg(rgb(0xff3b30)))
                    .child(div().size(px(30.)).bg(rgb(0x34c759)))
                    .child(div().size(px(30.)).bg(blue)),
            ))
            .child(tile(
                "svg() rotate/scale",
                div()
                    .flex()
                    .gap_2()
                    .child(svg().data(ARROW).size(px(36.)).text_color(blue))
                    .child(
                        svg()
                            .data(ARROW)
                            .size(px(36.))
                            .text_color(blue)
                            .with_transformation(Transformation::rotate(radians(PI / 4.)).with_scaling(size(0.8, 0.8))),
                    ),
            ))
            .child(tile(
                "img() rounded + grayscale",
                div()
                    .flex()
                    .gap_2()
                    .child(img(self.picture.clone()).size(px(64.)).rounded(px(16.)).bg(rgb(0xd1d1d6)))
                    .child(img(self.picture.clone()).size(px(64.)).grayscale(true)),
            ))
            .child(tile(
                "paths: gradient fill, dashed stroke",
                canvas(|_, _, _| {}, |b, _, window, _| {
                    let o = b.origin;
                    let mut p = PathBuilder::fill();
                    p.move_to(point(o.x + px(10.), o.y + px(70.)));
                    p.cubic_bezier_to(point(o.x + px(120.), o.y + px(70.)), point(o.x + px(40.), o.y), point(o.x + px(90.), o.y));
                    p.line_to(point(o.x + px(120.), o.y + px(70.)));
                    p.close();
                    if let Ok(p) = p.build() {
                        window.paint_path(p, linear_gradient(90., linear_color_stop(rgb(0x5e5ce6), 0.), linear_color_stop(rgb(0x64d2ff), 1.)));
                    }
                    let mut s = PathBuilder::stroke(px(3.)).dash_array(&[px(6.), px(4.)]);
                    s.move_to(point(o.x + px(10.), o.y + px(80.)));
                    s.line_to(point(o.x + px(120.), o.y + px(80.)));
                    if let Ok(s) = s.build() {
                        window.paint_path(s, rgb(0x1c1c1e));
                    }
                })
                .w(px(130.))
                .h(px(84.)),
            ))
            .child(tile(
                "patterns",
                div()
                    .flex()
                    .gap_2()
                    .child(div().size(px(50.)).rounded_md().bg(pattern_slash(rgba(0x0a84ff66), 4., 8.)))
                    .child(div().size(px(50.)).rounded_md().bg(checkerboard(rgba(0x0000001a), 8.))),
            ))
            .child(tile(
                "text weights, tabular nums",
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().text_3xl().font_weight(FontWeight::LIGHT).child("40"))
                    .child(div().text_sm().font_weight(FontWeight::BOLD).child("Living Room"))
                    .child(div().text_xs().line_clamp(1).w(px(120.)).text_ellipsis().child("A very long track title that will not fit")),
            ))
    }
}

fn main() {
    let start = Instant::now();
    let out = std::env::args().nth(1).unwrap_or_else(|| "drawing.png".into());
    application().run(move |cx: &mut App| {
        let r = cx.svg_renderer();
        let picture = r
            .parse_svg(SPEAKER)
            .and_then(|s| r.render_parsed(&s, SvgSize::Size(size(DevicePixels(128), DevicePixels(128)))))
            .expect("picture");
        let bounds = Bounds::centered(None, size(px(620.), px(420.)), cx);
        cx.open_window(
            WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), titlebar: None, ..Default::default() },
            move |window, cx| {
                let out = out.clone();
                window
                    .spawn(cx, async move |cx| {
                        cx.background_executor().timer(Duration::from_millis(200)).await;
                        cx.update(|w, cx| {
                            force_draw(w, cx);
                            match calcprobe::shot(w, &out) {
                                Ok(p) => log(start, format!("shot {}", p.display())),
                                Err(e) => log(start, format!("shot failed {e:#}")),
                            }
                            cx.quit();
                        })
                        .ok();
                    })
                    .detach();
                cx.new(|_| Sheet { picture })
            },
        )
        .detach_and_log_err(cx);
    });
}
