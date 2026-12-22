//! Cost of an SVG <text> element (it makes usvg load the system font database).
use std::time::Instant;
use gpui::{App, DevicePixels, SvgSize, size};
use gpui_platform::application;
fn rss_kb() -> u64 {
    let o = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8(o.stdout).unwrap().trim().parse().unwrap()
}
fn main() {
    application().run(|cx: &mut App| {
        let r = cx.svg_renderer();
        let plain = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40"><rect width="100" height="40" fill="#0a84ff"/></svg>"##;
        let text = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40"><text x="4" y="28" font-family="Helvetica" font-size="20">Sonos</text></svg>"##;
        for (name, bytes) in [("no text", &plain[..]), ("with <text>", &text[..]), ("with <text> again", &text[..])] {
            let (k0, t) = (rss_kb(), Instant::now());
            let svg = r.parse_svg(bytes).unwrap();
            let _ = r.render_parsed(&svg, SvgSize::Size(size(DevicePixels(200), DevicePixels(80)))).unwrap();
            println!("{name:<18} parse+raster {:>9.2?}  rss +{} KB", t.elapsed(), rss_kb() as i64 - k0 as i64);
        }
        cx.quit();
    });
}
