//! Probe 4: hand-made controls on plain GPUI, driven by synthetic input.
use std::{
    cell::Cell,
    f32::consts::PI,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt as _, App, AppContext as _, Bounds, Context, FocusHandle,
    HitboxBehavior, IntoElement, KeyBinding, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, PlatformInput, Point, Render,
    SharedString, TaskExt as _, TitlebarOptions, Window, WindowBounds, WindowOptions, actions,
    canvas, div, ease_out_quint, point, prelude::*, px, relative, rgb, rgba, size,
};
use gpui_platform::application;
use calcprobe::{force_draw, log};

actions!(dial, [VolumeUp, VolumeDown, ToggleMute, PlayPause, FocusNext, FocusPrev]);

type OnChange = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// Records an element's bounds each frame (for tests and for value-from-position math).
fn track_bounds(cell: Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    canvas(move |bounds, _, _| cell.set(bounds), |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full()
}

/// A horizontal slider, 0..=1. Press anywhere on it to jump, drag to change. The drag lives in
/// keyed element state, not in a per-frame hitbox, so it survives the re-render every change
/// causes and follows the pointer outside the slider and the window until release.
fn slider(
    id: &'static str,
    value: f32,
    accent: gpui::Rgba,
    window: &mut Window,
    cx: &mut App,
    on_change: OnChange,
) -> impl IntoElement {
    let value = value.clamp(0., 1.);
    let dragging = window.use_keyed_state(id, cx, |_, _| false);
    div()
        .relative()
        .flex_shrink_0()
        .h(px(28.))
        .w_full()
        .flex()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .relative()
                .h(px(6.))
                .w_full()
                .rounded_full()
                .bg(rgba(0x7878801f))
                .child(div().absolute().left_0().top_0().h_full().w(relative(value)).rounded_full().bg(accent)),
        )
        .child(
            div()
                .absolute()
                .top(px(3.))
                .left(relative(value))
                .ml(px(-11.))
                .size(px(22.))
                .rounded_full()
                .bg(rgb(0xffffff))
                .shadow_md()
                .border_1()
                .border_color(rgba(0x0000001a)),
        )
        .child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |bounds, hitbox, window, _| {
                    // Inset by the thumb radius so 0 and 1 sit under the thumb's centre.
                    let inset = px(0.);
                    let at = move |x: Pixels| ((x - bounds.left() - inset) / (bounds.size.width - inset * 2.)).clamp(0., 1.);
                    window.on_mouse_event({
                        let dragging = dragging.clone();
                        let on_change = on_change.clone();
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
                        if phase.bubble() && *dragging.read(cx) {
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

/// A rotary knob over -10..=10, turned by dragging vertically (1 step per 6 px), drawn with
/// paths: a 270 degree track and a value arc from the centre.
fn knob(id: &'static str, value: f32, window: &mut Window, cx: &mut App, on_change: OnChange) -> impl IntoElement {
    let drag = window.use_keyed_state(id, cx, |_, _| None::<(Pixels, f32)>);
    div().size(px(64.)).flex_shrink_0().cursor_ns_resize().child(
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let c = bounds.center();
                let r = bounds.size.width / 2. - px(5.);
                let ang = |v: f32| (-135. + (v + 10.) / 20. * 270.) * PI / 180.; // 0 = up, clockwise
                let pt = |a: f32| point(c.x + r * a.sin(), c.y - r * a.cos());
                let arc = |from: f32, to: f32, width: f32| {
                    let mut p = PathBuilder::stroke(px(width));
                    p.move_to(pt(from));
                    p.arc_to(point(r, r), px(0.), (to - from).abs() > PI, to > from, pt(to));
                    p.build().ok()
                };
                if let Some(p) = arc(ang(-10.), ang(10.), 5.) {
                    window.paint_path(p, rgba(0x78788033));
                }
                if value.abs() > 0.01
                    && let Some(p) = arc(ang(0.), ang(value), 5.)
                {
                    window.paint_path(p, rgb(0xff9f0a));
                }
                let a = ang(value);
                let dot = point(c.x + (r - px(10.)) * a.sin(), c.y - (r - px(10.)) * a.cos());
                let mut p = PathBuilder::fill();
                p.move_to(point(dot.x + px(3.), dot.y));
                p.arc_to(point(px(3.), px(3.)), px(0.), false, true, point(dot.x - px(3.), dot.y));
                p.arc_to(point(px(3.), px(3.)), px(0.), false, true, point(dot.x + px(3.), dot.y));
                if let Ok(p) = p.build() {
                    window.paint_path(p, rgb(0x1c1c1e));
                }

                window.on_mouse_event({
                    let drag = drag.clone();
                    move |e: &MouseDownEvent, phase, window, cx| {
                        if phase.bubble() && e.button == MouseButton::Left && hitbox.is_hovered(window) {
                            drag.update(cx, |d, _| *d = Some((e.position.y, value)));
                            cx.stop_propagation();
                        }
                    }
                });
                window.on_mouse_event({
                    let drag = drag.clone();
                    move |e: &MouseMoveEvent, phase, window, cx| {
                        if let (true, Some((y0, v0))) = (phase.bubble(), *drag.read(cx)) {
                            let v = (v0 + (y0 - e.position.y) / px(6.)).round().clamp(-10., 10.);
                            on_change(v, window, cx);
                        }
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.bubble() && drag.read(cx).is_some() {
                        drag.update(cx, |d, _| *d = None);
                    }
                });
            },
        )
        .size_full(),
    )
}

struct Controls {
    focus: FocusHandle,
    volume: f32,
    bass: f32,
    loudness: bool,
    repeat: usize,
    muted: bool,
    playing: bool,
    slider_bounds: Rc<Cell<Bounds<Pixels>>>,
    knob_bounds: Rc<Cell<Bounds<Pixels>>>,
    switch_bounds: Rc<Cell<Bounds<Pixels>>>,
    play_bounds: Rc<Cell<Bounds<Pixels>>>,
    seg_bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Controls {
    fn summary(&self) -> String {
        format!(
            "volume {:.0} bass {} loudness {} repeat {} muted {} playing {}",
            self.volume * 100.,
            self.bass,
            self.loudness,
            ["off", "all", "one"][self.repeat],
            self.muted,
            self.playing
        )
    }
}

fn switch(id: &'static str, on: bool, cx: &mut Context<Controls>, toggle: fn(&mut Controls)) -> impl IntoElement {
    let travel = 18.;
    div()
        .id(id)
        .tab_index(0)
        .w(px(42.))
        .h(px(24.))
        .p(px(2.))
        .rounded_full()
        .bg(if on { rgb(0x34c759) } else { rgb(0xd1d1d6) })
        .focus_visible(|s| s.border_2().border_color(rgb(0x0a84ff)))
        .on_click(cx.listener(move |this, _, _, cx| {
            toggle(this);
            cx.notify();
        }))
        .child(
            div()
                .size(px(20.))
                .rounded_full()
                .bg(rgb(0xffffff))
                .shadow_sm()
                // Keyed on the state, so each flip replays the slide.
                .with_animation(
                    (id, on as u64),
                    Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
                    move |knob, t| {
                        let x = if on { travel * t } else { travel * (1. - t) };
                        knob.ml(px(x))
                    },
                ),
        )
}

impl Render for Controls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        let set_volume: OnChange = Rc::new({
            let weak = weak.clone();
            move |v, _, cx| {
                weak.update(cx, |this, cx| {
                    this.volume = v;
                    cx.notify();
                })
                .ok();
            }
        });
        let set_bass: OnChange = Rc::new(move |v, _, cx| {
            weak.update(cx, |this, cx| {
                this.bass = v;
                cx.notify();
            })
            .ok();
        });
        let segments = ["Off", "All", "One"];
        div()
            .key_context("Dial")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &VolumeUp, _, cx| {
                this.volume = (this.volume + 0.01).min(1.);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &VolumeDown, _, cx| {
                this.volume = (this.volume - 0.01).max(0.);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleMute, _, cx| {
                this.muted = !this.muted;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &PlayPause, _, cx| {
                this.playing = !this.playing;
                cx.notify();
            }))
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrev, window, cx| window.focus_prev(cx))
            .size_full()
            .bg(rgb(0xf2f2f7))
            .text_color(rgb(0x1c1c1e))
            .pt(px(40.))
            .px_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_lg().child(SharedString::from(self.summary())))
            .child(
                div()
                    .relative()
                    .flex_shrink_0()
                    .child(slider("volume", self.volume, rgb(0x0a84ff), window, cx, set_volume))
                    .child(track_bounds(self.slider_bounds.clone())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(div().relative().child(knob("bass", self.bass, window, cx, set_bass)).child(track_bounds(self.knob_bounds.clone())))
                    .child(div().relative().child(switch("loudness", self.loudness, cx, |c| c.loudness = !c.loudness)).child(track_bounds(self.switch_bounds.clone())))
                    .child(
                        div()
                            .id("play")
                            .relative()
                            .tab_index(0)
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(0xffffff))
                            .hover(|s| s.bg(rgb(0xe5e5ea)))
                            .active(|s| s.bg(rgb(0xd1d1d6)))
                            .focus_visible(|s| s.border_2().border_color(rgb(0x0a84ff)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.playing = !this.playing;
                                cx.notify();
                            }))
                            .child(if self.playing { "Pause" } else { "Play" })
                            .child(track_bounds(self.play_bounds.clone())),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_shrink_0()
                    .flex()
                    .p(px(2.))
                    .rounded_lg()
                    .bg(rgba(0x7676801f))
                    .children(segments.iter().enumerate().map(|(i, name)| {
                        let selected = self.repeat == i;
                        div()
                            .id(("repeat", i))
                            .flex_1()
                            .py_1()
                            .flex()
                            .justify_center()
                            .rounded_md()
                            .text_sm()
                            .when(selected, |d| d.bg(rgb(0xffffff)).shadow_sm())
                            .when(!selected, |d| d.hover(|s| s.bg(rgba(0x0000000d))))
                            .active(|s| s.opacity(0.6))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.repeat = i;
                                cx.notify();
                            }))
                            .child(*name)
                    }))
                    .child(track_bounds(self.seg_bounds.clone())),
            )
            .child(format!("focused: {:?}", window.focused(cx).map(|f| format!("{f:?}"))))
    }
}

fn mouse(window: &mut Window, cx: &mut App, input: PlatformInput) {
    force_draw(window, cx);
    window.dispatch_event(input, cx);
}
fn down(p: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: p, modifiers: Modifiers::default(), click_count: 1, first_mouse: false })
}
fn up(p: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: p, modifiers: Modifiers::default(), click_count: 1 })
}
fn moved(p: Point<Pixels>, pressed: bool) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent { position: p, pressed_button: pressed.then_some(MouseButton::Left), modifiers: Modifiers::default() })
}

fn main() {
    let start = Instant::now();
    let out = std::env::args().nth(1).unwrap_or_else(|| "controls.png".into());
    application().run(move |cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("up", VolumeUp, Some("Dial")),
            KeyBinding::new("down", VolumeDown, Some("Dial")),
            KeyBinding::new("m", ToggleMute, Some("Dial")),
            KeyBinding::new("space", PlayPause, Some("Dial")),
            KeyBinding::new("tab", FocusNext, None),
            KeyBinding::new("shift-tab", FocusPrev, None),
        ]);
        let bounds = Bounds::centered(None, size(px(340.), px(300.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: None, appears_transparent: true, traffic_light_position: Some(point(px(14.), px(14.))) }),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| Controls {
                    focus: cx.focus_handle(),
                    volume: 0.4,
                    bass: 0.,
                    loudness: false,
                    repeat: 0,
                    muted: false,
                    playing: true,
                    slider_bounds: Rc::default(),
                    knob_bounds: Rc::default(),
                    switch_bounds: Rc::default(),
                    play_bounds: Rc::default(),
                    seg_bounds: Rc::default(),
                });
                let focus = view.read(cx).focus.clone();
                focus.focus(window, cx);
                let v = view.clone();
                let out = out.clone();
                window
                    .spawn(cx, async move |cx| {
                        let ex = cx.background_executor().clone();
                        ex.timer(Duration::from_millis(300)).await;
                        let say = |cx: &mut gpui::AsyncWindowContext, what: &str| {
                            let s = v.read_with(cx, |c, _| c.summary());
                            log(start, format!("{what:<44} -> {s}"));
                        };
                        cx.update(|window, cx| force_draw(window, cx)).ok();
                        let b = v.read_with(cx, |c, _| c.slider_bounds.get());
                        log(start, format!("slider bounds {b:?}"));
                        let y = b.center().y;
                        let x = |f: f32| b.left() + b.size.width * f;
                        cx.update(|w, cx| mouse(w, cx, down(point(x(0.25), y)))).ok();
                        say(cx, "mouse down at 25%");
                        cx.update(|w, cx| mouse(w, cx, moved(point(x(0.75), y), true))).ok();
                        say(cx, "drag to 75%");
                        cx.update(|w, cx| mouse(w, cx, moved(point(x(0.6), y + px(150.)), true))).ok();
                        say(cx, "drag to 60% but 150px below the slider");
                        cx.update(|w, cx| mouse(w, cx, moved(point(x(1.4), y + px(150.)), true))).ok();
                        say(cx, "drag past the right end, outside");
                        cx.update(|w, cx| mouse(w, cx, up(point(x(1.4), y + px(150.))))).ok();
                        cx.update(|w, cx| mouse(w, cx, moved(point(x(0.1), y), false))).ok();
                        say(cx, "released, then hover at 10% (no change)");
                        let (kb, swb, pb, sb) = v.read_with(cx, |c, _| (c.knob_bounds.get(), c.switch_bounds.get(), c.play_bounds.get(), c.seg_bounds.get()));
                        log(start, format!("knob {kb:?}\nswitch {swb:?}\nplay {pb:?}\nsegments {sb:?}"));
                        let knob_c = kb.center();
                        cx.update(|w, cx| mouse(w, cx, down(knob_c))).ok();
                        cx.update(|w, cx| mouse(w, cx, moved(point(knob_c.x, knob_c.y - px(30.)), true))).ok();
                        say(cx, "knob: press, drag up 30px");
                        cx.update(|w, cx| mouse(w, cx, moved(point(knob_c.x + px(200.), knob_c.y + px(200.)), true))).ok();
                        say(cx, "knob: drag down 200px, away");
                        cx.update(|w, cx| mouse(w, cx, up(knob_c))).ok();
                        // Switch: right of knob.
                        let sw = swb.center();
                        cx.update(|w, cx| mouse(w, cx, down(sw))).ok();
                        cx.update(|w, cx| mouse(w, cx, up(sw))).ok();
                        say(cx, "click switch");
                        // Segment "One".
                        let seg = point(sb.left() + sb.size.width * (5. / 6.), sb.center().y);
                        cx.update(|w, cx| mouse(w, cx, down(seg))).ok();
                        cx.update(|w, cx| mouse(w, cx, up(seg))).ok();
                        say(cx, "click segment 'One'");
                        for key in ["down", "down", "down", "m", "space"] {
                            cx.update(|w, cx| {
                                force_draw(w, cx);
                                w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                            })
                            .ok();
                            say(cx, &format!("key {key}"));
                        }
                        for key in ["tab", "tab", "space", "enter"] {
                            cx.update(|w, cx| {
                                force_draw(w, cx);
                                let keystroke = Keystroke::parse(key).unwrap();
                                let handled = w.dispatch_keystroke(keystroke.clone(), cx);
                                // Clickable elements activate on key *up* of enter/space.
                                w.dispatch_event(PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }), cx);
                                force_draw(w, cx);
                                log(start, format!("key {key}: handled {handled}, focused {:?}", w.focused(cx).map(|f| format!("{f:?}"))));
                            })
                            .ok();
                            say(cx, &format!("key {key}"));
                        }
                        // Hover + press the play button for the shot.
                        let play = pb.center();
                        cx.update(|w, cx| mouse(w, cx, moved(play, false))).ok();
                        cx.update(|w, cx| mouse(w, cx, down(play))).ok();
                        say(cx, "press (and hold) play for the shot");
                        ex.timer(Duration::from_millis(300)).await;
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
                view
            },
        )
        .detach_and_log_err(cx);
    });
}
