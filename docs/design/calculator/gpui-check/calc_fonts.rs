//! Which font families GPUI 0.3 can resolve on this Mac: the system font at several weights,
//! the hidden ".SF NS Rounded" by name, and the same file loaded with add_fonts.
use std::{borrow::Cow, sync::Arc, time::Duration};

use gpui::{App, AppContext as _, Bounds, Context, FontFeatures, FontWeight, IntoElement, Render, TaskExt as _, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb, size};
use gpui_platform::application;
use calcprobe::force_draw;

struct V;
fn row(fam: &'static str, w: FontWeight, label: &'static str) -> impl IntoElement {
    div().flex().items_baseline().gap_3()
        .child(div().w(px(220.)).text_size(px(11.)).text_color(rgb(0x666666)).child(label))
        .child(div().font_family(fam).font_weight(w).text_size(px(40.))
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
            .child("40 Living Room 1170"))
}
impl Render for V {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().p_4().flex().flex_col().gap_1().bg(rgb(0xffffff)).text_color(rgb(0x111111))
            .child(row(".SystemUIFont", FontWeight::THIN, "system THIN"))
            .child(row(".SystemUIFont", FontWeight::LIGHT, "system LIGHT"))
            .child(row(".SystemUIFont", FontWeight::NORMAL, "system NORMAL"))
            .child(row(".SystemUIFont", FontWeight::SEMIBOLD, "system SEMIBOLD"))
            .child(row(".SF NS Rounded", FontWeight::LIGHT, ".SF NS Rounded LIGHT"))
            .child(row(".SF NS Rounded", FontWeight::SEMIBOLD, ".SF NS Rounded SEMIBOLD"))
            .child(row("SF Pro Rounded", FontWeight::LIGHT, "SF Pro Rounded LIGHT"))
            .child(row("SF Pro Rounded", FontWeight::SEMIBOLD, "SF Pro Rounded SEMIBOLD"))
            .child(row(".SF NS Mono", FontWeight::NORMAL, ".SF NS Mono"))
            .child(row("SF Mono", FontWeight::NORMAL, "SF Mono"))
            .child(row("Helvetica", FontWeight::NORMAL, "Helvetica (control)"))
    }
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "calc_fonts.png".into());
    let add = std::env::var("ADD_ROUNDED").is_ok();
    application().run(move |cx: &mut App| {
        if add {
            let bytes = std::fs::read("/System/Library/Fonts/SFNSRounded.ttf").unwrap();
            println!("add_fonts: {:?}", cx.text_system().add_fonts(vec![Cow::Owned(bytes)]));
        }
        let names = cx.text_system().all_font_names();
        println!("names containing Rounded/SF: {:?}", names.iter().filter(|n| n.contains("Rounded") || n.starts_with(".SF") || n.starts_with("SF ")).collect::<Vec<_>>());
        let bounds = Bounds::centered(None, size(px(900.), px(640.)), cx);
        cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() }, move |window, cx| {
            let out = out.clone();
            window.spawn(cx, async move |cx| {
                cx.background_executor().timer(Duration::from_millis(400)).await;
                cx.update(|window, cx| { force_draw(window, cx); println!("{:?}", calcprobe::shot(window, &out)); cx.quit(); }).ok();
            }).detach();
            cx.new(|_| V)
        }).detach_and_log_err(cx);
    });
}
