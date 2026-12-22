//! Fidelity probe for the "Calculator" design: the main screen's visual language drawn with
//! plain GPUI 0.3 (2-stop gradients, inset/outer BoxShadows, LED glow, pre-rasterised art,
//! per-glyph tracked legends, light tabular numerals). DIAL_DARK=1 for the dark tokens.
use std::{sync::Arc, time::Duration};

use calcprobe::force_draw;
use gpui::{
    App, AppContext as _, Bounds, BoxShadow, Context, DevicePixels, Div, FontFeatures, FontWeight, Hsla, IntoElement,
    Render, RenderImage, SvgSize, TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions, div, img,
    linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, size,
};
use gpui_platform::application;

#[derive(Clone, Copy)]
struct T { shell: (u32, u32), display: u32, edge: u32, in1: u32, in2: u32, ink: u32, ink2: u32, ink3: u32,
    key: (u32, u32), key_down: (u32, u32), key_edge: u32, sh1: u32, sh2: u32, hi: u32, fnk: (u32, u32), fn_ink: u32,
    acc: (u32, u32), acc_ink: u32, led_off: u32, led_on: u32, led_glow: u32, glow: u32, track: u32, fill: u32 }

const LIGHT: T = T { shell: (0xEEECE7, 0xE3E1DB), display: 0xF9F8F4, edge: 0x1E190F1A, in1: 0x281E0A1A, in2: 0x281E0A0D,
    ink: 0x1C1B19, ink2: 0x6E6A63, ink3: 0x8F8A82, key: (0xFFFFFF, 0xF4F2EE), key_down: (0xE2DFD8, 0xEAE8E2), key_edge: 0x281E0F1A,
    sh1: 0x3C2D1429, sh2: 0x3C2D1412, hi: 0xFFFFFFFF, fnk: (0xE6E3DD, 0xDCD9D2), fn_ink: 0x57534D, acc: (0xFFBA3D, 0xF09A12),
    acc_ink: 0x2B1D03, led_off: 0x281E0F21, led_on: 0xFF9F0A, led_glow: 0xFF9F0A8C, glow: 0xFFA61E57, track: 0x281E0F1A, fill: 0x1C1B19 };
const DARK: T = T { shell: (0x232322, 0x1A1A19), display: 0x0D0D0C, edge: 0xFFFAF012, in1: 0x000000BF, in2: 0x00000066,
    ink: 0xF3F1EC, ink2: 0xA29E96, ink3: 0x66625C, key: (0x3A3936, 0x302F2D), key_down: (0x252423, 0x2A2927), key_edge: 0xFFFAF012,
    sh1: 0x0000008C, sh2: 0x0000004D, hi: 0xFFFAF017, fnk: (0x2C2B29, 0x262523), fn_ink: 0xB3AFA7, acc: (0xFFC247, 0xF5A10F),
    acc_ink: 0x2B1D03, led_off: 0xFFFAF01F, led_on: 0xFFB224, led_glow: 0xFFB22499, glow: 0xFFAA2866, track: 0xFFFAF01A, fill: 0xF3F1EC };

fn c(x: u32) -> Hsla { rgb(x).into() }
fn ca(x: u32) -> Hsla { rgba(x).into() }
fn grad(a: u32, b: u32) -> gpui::Background { linear_gradient(180., linear_color_stop(c(a), 0.), linear_color_stop(c(b), 1.)) }

/// Uppercase legend with letter-spacing: GPUI 0.3 has no tracking, so lay glyphs out one by one.
fn tracked(s: &str, size: f32, em: f32, weight: FontWeight, color: Hsla) -> Div {
    let n = s.chars().count();
    div().flex().flex_row().text_size(px(size)).font_weight(weight).text_color(color).children(
        s.chars().enumerate().map(move |(i, ch)| div().when(i + 1 < n, |d| d.mr(px(size * em))).child(ch.to_string())))
}

fn key_raised(t: &T) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), ca(t.key_edge)).spread_radius(px(0.5)).inset(),
         BoxShadow::new(px(0.), px(1.), ca(t.hi)).inset(),
         BoxShadow::new(px(0.), px(1.), ca(t.sh1)).blur_radius(px(1.)),
         BoxShadow::new(px(0.), px(2.), ca(t.sh2)).blur_radius(px(5.))]
}
fn key_down(t: &T) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.), px(0.), ca(t.key_edge)).spread_radius(px(0.5)).inset(),
         BoxShadow::new(px(0.), px(1.5), ca(t.sh1)).blur_radius(px(3.)).inset(),
         BoxShadow::new(px(0.), px(1.), ca(t.hi))]
}
fn led(t: &T, on: bool) -> Div {
    let d = div().absolute().top(px(7.)).left(px(8.)).size(px(5.)).rounded_full().bg(if on { c(t.led_on) } else { ca(t.led_off) });
    if on { d.shadow(vec![BoxShadow::new(px(0.), px(0.), ca(t.led_glow)).blur_radius(px(6.))]) } else { d }
}

struct Main { t: T, art: Vec<Arc<RenderImage>>, icons: Vec<Arc<RenderImage>> }

impl Render for Main {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = self.t;
        let tnum = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
        let at = |x: f32, y: f32, w: f32, h: f32| div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h));
        let key = |x: f32, y: f32, w: f32, h: f32, down: bool| at(x, y, w, h).rounded(px(12.)).flex().items_center().justify_center()
            .bg(if down { grad(t.key_down.0, t.key_down.1) } else { grad(t.key.0, t.key.1) })
            .shadow(if down { key_down(&t) } else { key_raised(&t) });
        let icon = |i: usize, s: f32| img(self.icons[i].clone()).size(px(s));
        // display (296 x 232 at 12,38)
        let s_art = 180.3_f32;
        let display = at(12., 38., 296., 232.).rounded(px(14.)).bg(c(t.display)).shadow(vec![
                BoxShadow::new(px(0.), px(0.), ca(t.edge)).spread_radius(px(1.)).inset(),
                BoxShadow::new(px(0.), px(2.), ca(t.in1)).blur_radius(px(5.)).inset(),
                BoxShadow::new(px(0.), px(1.), ca(t.in2)).blur_radius(px(1.)).inset(),
                BoxShadow::new(px(0.), px(1.), ca(t.hi))])
            // floor glow: an ellipse whose only paint is a wide blurred shadow
            .child(div().absolute().left(px(3.9 + 80. * s_art / 160. - 72.)).top(px(21. + 84.6 * s_art / 160. - 4.)).w(px(144.)).h(px(8.))
                .rounded_full().opacity(0.61)
                .shadow(vec![BoxShadow::new(px(0.), px(0.), ca(t.glow)).blur_radius(px(26.)).spread_radius(px(10.))]))
            .child(img(self.art[0].clone()).absolute().left(px(3.9)).top(px(21.)).size(px(s_art)))
            .child(div().absolute().left(px(14.)).top(px(12.)).text_size(px(15.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD)
                .text_color(c(t.ink)).child("Living Room"))
            .child(div().absolute().right(px(14.)).top(px(15.)).flex().items_center().gap(px(4.))
                .child(div().size(px(5.)).rounded_full().bg(c(t.led_on)).shadow(vec![BoxShadow::new(px(0.), px(0.), ca(t.led_glow)).blur_radius(px(5.))]))
                .child(tracked("PLAYING", 9., 0.09, FontWeight::BOLD, c(t.ink))))
            .child(div().absolute().right(px(14.)).top(px(65.)).flex().flex_col().items_end()
                .child(div().text_size(px(77.)).line_height(px(77.)).font_weight(FontWeight::LIGHT).font_features(tnum.clone()).text_color(c(t.ink)).child("40"))
                .child(div().mt(px(2.)).child(tracked("VOLUME", 9., 0.12, FontWeight::BOLD, c(t.ink3)))))
            .child(div().absolute().left(px(14.)).top(px(180.)).flex().text_size(px(13.)).line_height(px(17.))
                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(c(t.ink)).child("Harbour Lights"))
                .child(div().text_color(c(t.ink2)).child(" · The Quiet Hours")))
            .child(div().absolute().left(px(14.)).top(px(206.)).w(px(268.)).h(px(4.)).rounded(px(2.)).bg(ca(t.track))
                .child(div().h_full().w(px(268. * 0.4)).rounded(px(2.)).bg(c(t.fill))))
            .children((0..=10).map(|i| div().absolute().left(px(14. + (i as f32 * 267. / 10.).round())).top(px(if i % 5 == 0 { 213. } else { 214. }))
                .w(px(1.)).h(px(if i % 5 == 0 { 5. } else { 3. })).bg(c(t.ink3)).opacity(0.7)));
        // tray (3 keys, 72 tall at y 280)
        let kw = (296. - 16.) / 3.;
        let names = ["Bedroom", "Kitchen", "Living Room"];
        let arts = [(2usize, 80.0f32, 26.0f32), (1, 66.0, 18.0), (0, 80.0, 21.0)];
        let tray = (0..3).map(|i| {
            let (ai, s, top) = arts[i];
            key(12. + i as f32 * (kw + 8.), 280., kw, 72., i == 2).flex_col().justify_end().pb(px(8.))
                .child(led(&t, i == 2))
                .child(img(self.art[ai].clone()).absolute().top(px(top - s * 0.25)).left(px((kw - s) / 2.)).size(px(s)))
                .child(div().text_size(px(11.)).line_height(px(13.)).font_weight(FontWeight::SEMIBOLD)
                    .text_color(if i == 2 { c(t.ink) } else { c(t.ink2) }).child(names[i]))
        });
        // function row (34 tall at y 364)
        let fns = ["GROUP", "SOUND", "MODE", "SLEEP"].into_iter().enumerate().map(|(i, l)| {
            at(12. + i as f32 * 76., 364., 68., 34.).rounded(px(10.)).flex().items_center().justify_center()
                .bg(grad(t.fnk.0, t.fnk.1))
                .shadow(vec![BoxShadow::new(px(0.), px(0.), ca(t.key_edge)).spread_radius(px(0.5)).inset(),
                             BoxShadow::new(px(0.), px(1.), ca(t.hi)).inset(),
                             BoxShadow::new(px(0.), px(1.), ca(t.sh1)).blur_radius(px(1.))])
                .child(div().absolute().top(px(6.)).left(px(7.)).size(px(4.)).rounded_full().bg(ca(t.led_off)))
                .child(tracked(l, 10., 0.07, FontWeight::SEMIBOLD, c(t.fn_ink)))
        });
        let play = at(88., 406., 144., 57.).rounded(px(12.)).flex().items_center().justify_center()
            .bg(grad(t.acc.0, t.acc.1))
            .shadow(vec![BoxShadow::new(px(0.), px(0.), rgba(0x96550059).into()).spread_radius(px(0.5)).inset(),
                         BoxShadow::new(px(0.), px(1.), rgba(0xFFFFFF73).into()).inset(),
                         BoxShadow::new(px(0.), px(1.), ca(t.sh1)).blur_radius(px(1.)),
                         BoxShadow::new(px(0.), px(3.), rgba(0xF0960A40).into()).blur_radius(px(8.))])
            .child(icon(1, 26.));
        div().size_full().relative().bg(grad(t.shell.0, t.shell.1))
            .child(div().absolute().right(px(16.)).top(px(13.)).child(tracked("dial", 11., 0.22, FontWeight::SEMIBOLD, c(0x7F7A72))))
            .child(display).children(tray).children(fns)
            .child(key(12., 406., 68., 57., false).child(icon(0, 22.)))
            .child(play)
            .child(key(240., 406., 68., 57., false).child(icon(2, 22.)))
            .child(key(12., 471., 68., 57., false).child(icon(3, 22.)))
            .child(key(88., 471., 144., 57., false).child(led(&t, false).top(px(26.)).left(px(14.)))
                .child(div().flex().items_center().gap(px(7.)).child(icon(5, 18.)).child(tracked("MUTE", 10.5, 0.08, FontWeight::SEMIBOLD, c(t.ink)))))
            .child(key(240., 471., 68., 57., false).child(icon(4, 22.)))
    }
}

const ICONS: [&str; 6] = [
    r#"<rect x="5" y="6" width="2.4" height="12" rx="1.1"/><path d="M19 7.1v9.8c0 .8-.9 1.2-1.5.8l-7.3-4.9c-.6-.4-.6-1.2 0-1.6l7.3-4.9c.6-.4 1.5 0 1.5.8z"/>"#,
    r#"<rect x="6.5" y="5" width="4" height="14" rx="1.4"/><rect x="13.5" y="5" width="4" height="14" rx="1.4"/>"#,
    r#"<rect x="16.6" y="6" width="2.4" height="12" rx="1.1"/><path d="M5 7.1v9.8c0 .8.9 1.2 1.5.8l7.3-4.9c.6-.4.6-1.2 0-1.6L6.5 6.3C5.9 5.9 5 6.3 5 7.1z"/>"#,
    r#"<rect x="5" y="10.9" width="14" height="2.2" rx="1.1"/>"#,
    r#"<rect x="5" y="10.9" width="14" height="2.2" rx="1.1"/><rect x="10.9" y="5" width="2.2" height="14" rx="1.1"/>"#,
    r#"<path d="M3.5 9.6h2.9l4.1-3.5c.5-.4 1.3-.1 1.3.6v10.6c0 .7-.8 1-1.3.6l-4.1-3.5H3.5c-.6 0-1-.4-1-1V10.6c0-.6.4-1 1-1z"/><path d="M15 8.8c1 .9 1.6 2 1.6 3.2s-.6 2.3-1.6 3.2M17.7 6.6c1.6 1.4 2.6 3.3 2.6 5.4s-1 4-2.6 5.4" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" fill="none"/>"#,
];

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "calc_keys.png".into());
    let dark = std::env::var("DIAL_DARK").is_ok();
    application().run(move |cx: &mut App| {
        let t = if dark { DARK } else { LIGHT };
        let r = cx.svg_renderer();
        let raster = |bytes: &[u8], device_px: i32| {
            let p = r.parse_svg(bytes).unwrap();
            r.render_parsed(&p, SvgSize::Size(size(DevicePixels(device_px), DevicePixels(device_px)))).unwrap()
        };
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/art/");
        let art = ["playbar", "one-sl", "five-pair"].iter().map(|n| {
            let b = std::fs::read(format!("{dir}{n}.svg")).unwrap();
            raster(&b, if *n == "playbar" { 361 } else { 160 })
        }).collect::<Vec<_>>();
        let ink = if dark { "#F3F1EC" } else { "#1C1B19" };
        let icons = ICONS.iter().enumerate().map(|(i, body)| {
            let fill = if i == 1 { "#2B1D03" } else { ink };
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" fill="{fill}" color="{fill}">{body}</svg>"#);
            raster(svg.as_bytes(), if i == 1 { 52 } else { 44 })
        }).collect::<Vec<_>>();
        let bounds = Bounds::centered(None, size(px(320.), px(540.)), cx);
        cx.open_window(WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: None, appears_transparent: true, traffic_light_position: Some(point(px(14.), px(14.))) }),
            ..Default::default()
        }, move |window, cx| {
            let out = out.clone();
            window.spawn(cx, async move |cx| {
                cx.background_executor().timer(Duration::from_millis(400)).await;
                cx.update(|window, cx| { force_draw(window, cx); println!("{:?}", calcprobe::shot(window, &out)); cx.quit(); }).ok();
            }).detach();
            cx.new(|_| Main { t, art, icons })
        }).detach_and_log_err(cx);
    });
}
