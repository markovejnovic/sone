//! The doc's screenshot and picture snippets, verbatim, to prove they compile and run.
use std::{sync::Arc, time::Duration};
use gpui::{App, AppContext as _, Bounds, Context, DevicePixels, IntoElement, Render, RenderImage, SvgSize, TaskExt as _, Window, WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, size};
use gpui_platform::application;
use std::rc::Rc;
use gpui::{Pixels, HitboxBehavior, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, canvas, relative, rgba};
#[allow(dead_code)]
mod doc_slider {
use super::*;
type OnChange = Rc<dyn Fn(f32, &mut Window, &mut App)>;

fn slider(id: &'static str, value: f32, window: &mut Window, cx: &mut App, on_change: OnChange)
    -> impl IntoElement
{
    let dragging = window.use_keyed_state(id, cx, |_, _| false);   // survives re-renders
    div()
        .relative().flex_shrink_0().h(px(28.)).w_full().flex().items_center().cursor_pointer()
        .child(div().h(px(6.)).w_full().rounded_full().bg(rgba(0x7878801f))
            .child(div().h_full().w(relative(value)).rounded_full().bg(rgb(0x0a84ff))))
        .child(div().absolute().top(px(3.)).left(relative(value)).ml(px(-11.)).size(px(22.))
            .rounded_full().bg(rgb(0xffffff)).shadow_md())
        .child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _| {
                    let at = move |x: Pixels| ((x - bounds.left()) / bounds.size.width).clamp(0., 1.);
                    window.on_mouse_event({
                        let (dragging, on_change) = (dragging.clone(), on_change.clone());
                        move |e: &MouseDownEvent, phase, window, cx| {
                            if phase.bubble() && e.button == MouseButton::Left && hitbox.is_hovered(window) {
                                dragging.update(cx, |d, _| *d = true);
                                on_change(at(e.position.x), window, cx);
                                cx.stop_propagation();
                            }
                        }
                    });
                    window.on_mouse_event({
                        let dragging = dragging.clone();
                        move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase.bubble() && *dragging.read(cx) && e.pressed_button == Some(MouseButton::Left) {
                                on_change(at(e.position.x), window, cx);
                            }
                        }
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase.bubble() && *dragging.read(cx) { dragging.update(cx, |d, _| *d = false); }
                    });
                },
            )
            .absolute().top_0().left_0().size_full(),
        )
}


}


pub fn force_draw(window: &mut Window, cx: &mut App) {
    window.refresh();
    let arena = window.draw(cx);   // public; returns ArenaClearNeeded
    arena.clear(cx);
}

#[cfg(feature = "shot")]
pub fn shot(window: &mut Window, cx: &mut App, path: &std::path::Path) -> anyhow::Result<()> {
    force_draw(window, cx);
    window.render_to_image()?.save(path)?;   // image::RgbaImage; gpui builds `image` with png
    Ok(())
}

fn picture(cx: &App, svg: &[u8], points: f32, scale: f32) -> anyhow::Result<Arc<RenderImage>> {
    let r = cx.svg_renderer();
    let parsed = r.parse_svg(svg)?;
    let px_ = (points * scale).round() as i32;
    Ok(r.render_parsed(&parsed, SvgSize::Size(size(DevicePixels(px_), DevicePixels(px_))))?)
}

struct V(Arc<RenderImage>);
impl Render for V {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(0xffffff)).flex().items_center().justify_center().child(img(self.0.clone()).size(px(160.)))
    }
}

fn main() {
    application().run(|cx: &mut App| {
        let pic = picture(cx, include_bytes!("../../assets/speaker.svg"), 160., 2.).unwrap();
        let bounds = Bounds::centered(None, size(px(240.), px(240.)), cx);
        cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() }, move |window, cx| {
            if let Ok(path) = std::env::var("DIAL_SHOT") {
                window.spawn(cx, async move |cx| {
                    cx.background_executor().timer(Duration::from_millis(300)).await;   // let async work land
                    cx.update(|window, cx| { shot(window, cx, std::path::Path::new(&path)).ok(); cx.quit(); }).ok();
                }).detach();
            }
            cx.new(|_| V(pic))
        }).detach_and_log_err(cx);
    });
}
