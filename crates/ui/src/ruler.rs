use std::{rc::Rc, time::Instant};

use gpui::{
    App, Bounds, CursorStyle, Div, ElementId, Entity, Global, Hitbox, HitboxBehavior, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    RenderOnce, ScrollEvent, StyleRefinement, Styled, Window, canvas, div, px,
};
pub use sone_kit::layout::RULER_HEIGHT;
use sone_kit::{
    layout::{KNOB_WIDTH as CAP_W, MOBILE, TRACK_HEIGHT as TRACK_H},
    theme::Theme,
    vm::Gesture,
};
use sone_units::{Ranged as _, Volume, VolumeStep};

use crate::{
    fader::Knob,
    gesture::{Drag, Motion, Precision, Scroll, ScrollSteps, settle},
    motion::{self, child_id},
};

pub const RULER_ZONE: Pixels = px(if MOBILE { 54. } else { 38. });
const NUMERAL_POINTS_PER_STEP: f32 = 4.;

#[derive(Clone, Copy, Debug, Default)]
struct Activity {
    quiet_until: Option<Instant>,
}

impl Global for Activity {}

impl Activity {
    fn note(cx: &mut App) {
        let until = motion::now(cx) + motion::QUIET_AFTER_INPUT;
        cx.default_global::<Self>().quiet_until = Some(until);
    }

    fn busy(cx: &App) -> bool {
        cx.try_global::<Self>()
            .and_then(|activity| activity.quiet_until)
            .is_some_and(|until| motion::now(cx) < until)
    }
}

const TRACK_RADIUS: f32 = TRACK_H / 2.;
const MIN_FILL: f32 = TRACK_H;

#[derive(derive_more::Debug, IntoElement)]
pub struct Ruler {
    id: ElementId,
    width: Pixels,
    value: Option<Volume>,
    muted: bool,
    compact: bool,
    hide_fill: bool,
    #[debug(skip)]
    base: Div,
}

impl Ruler {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, width: Pixels, value: Option<Volume>) -> Self {
        Self {
            id: id.into(),
            width,
            value,
            muted: false,
            compact: false,
            hide_fill: false,
            base: div(),
        }
    }

    #[must_use]
    pub const fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// A smaller knob, for a ruler inside a room's tile.
    #[must_use]
    pub const fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    #[must_use]
    pub const fn hide_fill(mut self, hide: bool) -> Self {
        self.hide_fill = hide;
        self
    }
}

impl Styled for Ruler {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Ruler {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let width = f32::from(self.width);
        let shown = self.value.filter(|_| !self.hide_fill);
        let level = |value: Option<Volume>| value.map_or(0., Volume::fraction);
        let watch = motion::watch(child_id(&self.id, "fill"), shown, window, cx);
        let fraction = if Activity::busy(cx) || watch.from.is_none() || watch.to.is_none() {
            level(shown)
        } else {
            let t = motion::ease_out(watch.progress(motion::VALUE_EASE, window, cx));
            motion::mix(level(watch.from), level(watch.to), t)
        };
        let colour = if self.muted { theme.ink_3 } else { theme.fill };
        let fill = shown.map(|_| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(px((width * fraction).max(MIN_FILL)))
                .h(px(TRACK_H))
                .rounded(px(TRACK_RADIUS))
                .bg(colour)
        });
        let cap = shown.map(|_| {
            let knob = Knob {
                compact: self.compact,
                ..Knob::default()
            };
            let (cap_w, cap_h) = knob.size();
            knob.draw(&theme)
                .left(px(width.mul_add(fraction, -cap_w / 2.)))
                .top(px((TRACK_H - cap_h) / 2.))
        });
        self.base
            .flex_none()
            .w(self.width)
            .h(RULER_HEIGHT)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(self.width)
                    .h(px(TRACK_H))
                    .rounded(px(TRACK_RADIUS))
                    .bg(theme.track),
            )
            .children(fill)
            .children(ticks(width, self.compact, &theme))
            .children(cap)
    }
}

/// Marks under the track: eleven, or five on a ruler too short to hold them apart.
fn ticks(width: f32, compact: bool, theme: &Theme) -> Vec<Div> {
    let (spans, every): (u8, u8) = if compact { (4, 2) } else { (10, 5) };
    (0..=spans)
        .map(|i| {
            let major = i % every == 0;
            div()
                .absolute()
                .left(px((f32::from(i) * (width - 1.) / f32::from(spans)).round()))
                .top(px(TRACK_H + if major { 3. } else { 4. }))
                .w(px(1.))
                .h(px(if major { 5. } else { 3. }))
                .bg(theme.ink_3)
                .opacity(0.7)
        })
        .collect()
}

type OnVolume = Rc<dyn Fn(Gesture<Volume>, &mut Window, &mut App)>;
type OnStep = Rc<dyn Fn(VolumeStep, &mut Window, &mut App)>;
type OnStartEntry = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(derive_more::Debug, IntoElement)]
pub struct VolumeInput {
    id: ElementId,
    value: Option<Volume>,
    track: Option<Bounds<Pixels>>,
    numeral: Option<Bounds<Pixels>>,
    fill: bool,
    #[debug(skip)]
    on_volume: Option<OnVolume>,
    #[debug(skip)]
    on_step: Option<OnStep>,
    #[debug(skip)]
    on_start_entry: Option<OnStartEntry>,
}

impl VolumeInput {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, value: Option<Volume>) -> Self {
        Self {
            id: id.into(),
            value,
            track: None,
            numeral: None,
            fill: false,
            on_volume: None,
            on_step: None,
            on_start_entry: None,
        }
    }

    #[must_use]
    pub const fn track(mut self, track: Bounds<Pixels>) -> Self {
        self.track = Some(track);
        self
    }

    #[must_use]
    pub const fn numeral(mut self, numeral: Bounds<Pixels>) -> Self {
        self.numeral = Some(numeral);
        self
    }

    /// Takes presses over the whole of the input, for one with nothing above its ruler.
    #[must_use]
    pub const fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    #[must_use]
    pub fn on_volume(
        mut self,
        on_volume: impl Fn(Gesture<Volume>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_volume = Some(Rc::new(on_volume));
        self
    }

    #[must_use]
    pub fn on_step(
        mut self,
        on_step: impl Fn(VolumeStep, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_step = Some(Rc::new(on_step));
        self
    }

    #[must_use]
    pub fn on_start_entry(
        mut self,
        on_start_entry: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_start_entry = Some(Rc::new(on_start_entry));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Zone {
    Ruler,
    Numeral,
}

#[derive(Default)]
struct Input {
    drag: Option<(Zone, Drag)>,
    scroll: ScrollSteps,
    sent: Option<Volume>,
}

#[derive(Clone)]
struct Wiring {
    value: Option<Volume>,
    on_volume: Option<OnVolume>,
    on_step: Option<OnStep>,
    on_start_entry: Option<OnStartEntry>,
    input: Entity<Input>,
}

impl RenderOnce for VolumeInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let input =
            window.use_keyed_state(child_id(&self.id, "input"), cx, |_, _| Input::default());
        let wiring = Wiring {
            value: self.value,
            on_volume: self.on_volume,
            on_step: self.on_step,
            on_start_entry: self.on_start_entry,
            input,
        };
        let (track, numeral, fill) = (self.track, self.numeral, self.fill);
        canvas(
            move |bounds, window, _| Zones::insert(bounds, track, numeral, fill, window),
            move |_, zones, window, _| {
                if wiring.value.is_some() {
                    zones.listen(&wiring, window);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}

struct Zones {
    whole: Hitbox,
    ruler: Hitbox,
    numeral: Option<Hitbox>,
    track: Bounds<Pixels>,
}

impl Zones {
    fn insert(
        bounds: Bounds<Pixels>,
        track: Option<Bounds<Pixels>>,
        numeral: Option<Bounds<Pixels>>,
        fill: bool,
        window: &mut Window,
    ) -> Self {
        let at = |zone: Bounds<Pixels>| Bounds::new(bounds.origin + zone.origin, zone.size);
        // On Mac the sound and mute keys flank the track. Keep the gaps inert
        // so a near miss cannot move the volume to either extreme.
        let (left, width) = match track {
            Some(track) if cfg!(target_os = "macos") => (
                at(track).left() - px(CAP_W / 2.),
                track.size.width + px(CAP_W),
            ),
            _ => (bounds.left(), bounds.size.width),
        };
        let ruler = if fill {
            bounds
        } else {
            Bounds::new(
                Point::new(left, bounds.bottom() - RULER_ZONE),
                gpui::size(width, RULER_ZONE),
            )
        };
        Self {
            whole: window.insert_hitbox(bounds, HitboxBehavior::Normal),
            ruler: window.insert_hitbox(ruler, HitboxBehavior::Normal),
            numeral: numeral
                .map(|numeral| window.insert_hitbox(at(numeral), HitboxBehavior::Normal)),
            track: track.map_or(bounds, at),
        }
    }

    fn listen(self, wiring: &Wiring, window: &mut Window) {
        window.set_cursor_style(CursorStyle::ResizeLeftRight, &self.ruler);
        if let Some(numeral) = &self.numeral {
            window.set_cursor_style(CursorStyle::ResizeUpDown, numeral);
        }
        let zones = Rc::new(self);
        window.on_mouse_event({
            let (wiring, zones) = (wiring.clone(), zones.clone());
            move |event: &gpui::TouchDragEvent, phase, window, cx| {
                if phase.bubble() && zones.ruler.is_hovered(window) {
                    wiring.touch(event, zones.track, window, cx);
                }
            }
        });
        window.on_mouse_event({
            let (wiring, zones) = (wiring.clone(), zones.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase.bubble() && event.button == MouseButton::Left {
                    wiring.press(event, &zones, window, cx);
                }
            }
        });
        window.on_mouse_event({
            let wiring = wiring.clone();
            move |event: &MouseMoveEvent, phase, window, cx| {
                if phase.bubble() && event.dragging() {
                    wiring.drag(event, window, cx);
                }
            }
        });
        window.on_mouse_event({
            let (wiring, zones) = (wiring.clone(), zones.clone());
            move |event: &MouseUpEvent, phase, window, cx| {
                if phase.bubble() && event.button == MouseButton::Left {
                    wiring.release(event, zones.track, window, cx);
                }
            }
        });
        let wiring = wiring.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase.bubble() && zones.whole.is_hovered(window) {
                wiring.scroll(event, window, cx);
            }
        });
    }
}

/// How far the volume turns for each point dragged along the track.
fn per_point(track: Bounds<Pixels>) -> f32 {
    points(Volume::MAX) / f32::from(track.size.width).max(1.)
}

fn points(volume: Volume) -> f32 {
    f32::from(volume.into_inner())
}

impl Wiring {
    fn touch(
        &self,
        event: &gpui::TouchDragEvent,
        track: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        use gpui::TouchPhase;

        let Some(value) = self.value else { return };
        let x = f32::from(event.position.x);
        if event.phase == TouchPhase::Started {
            window.prevent_default();
            let rate = per_point(track);
            self.input.update(cx, |input, _| {
                input.drag = Some((
                    Zone::Ruler,
                    Drag::press(x, points(value), rate, Precision::Coarse),
                ));
                input.sent = None;
            });
            return;
        }
        if event.phase != TouchPhase::Cancelled {
            let motion = self
                .input
                .update(cx, |input, _| Some(input.drag.as_mut()?.1.touch_motion(x)));
            self.apply_motion(motion, window, cx);
        }
        if matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            let drag = self.input.update(cx, |input, _| input.drag.take());
            if let Some((_, drag)) = drag {
                if drag.began() {
                    self.emit(Gesture::End, window, cx);
                } else if event.phase == TouchPhase::Ended {
                    self.tap(track, x, window, cx);
                }
            }
        }
    }

    fn press(&self, event: &MouseDownEvent, zones: &Zones, window: &mut Window, cx: &mut App) {
        let Some(value) = self.value else { return };
        let (start, precision) = (points(value), Precision::from(event.modifiers));
        let on_numeral = zones
            .numeral
            .as_ref()
            .is_some_and(|numeral| numeral.is_hovered(window));
        let pressed = if on_numeral {
            if event.click_count >= 2 {
                if let Some(start_entry) = &self.on_start_entry {
                    start_entry(window, cx);
                }
                None
            } else {
                let at = -f32::from(event.position.y);
                Some((
                    Zone::Numeral,
                    Drag::press(at, start, 1. / NUMERAL_POINTS_PER_STEP, precision),
                ))
            }
        } else if zones.ruler.is_hovered(window) {
            let rate = per_point(zones.track);
            Some((
                Zone::Ruler,
                Drag::press(f32::from(event.position.x), start, rate, precision),
            ))
        } else {
            return;
        };
        cx.stop_propagation();
        self.input.update(cx, |input, _| {
            input.drag = pressed;
            input.sent = None;
        });
    }

    fn drag(&self, event: &MouseMoveEvent, window: &mut Window, cx: &mut App) {
        let moved = self.input.update(cx, |input, _| {
            let (zone, drag) = input.drag.as_mut()?;
            let along = match zone {
                Zone::Ruler => f32::from(event.position.x),
                Zone::Numeral => -f32::from(event.position.y),
            };
            Some(drag.motion(along, event.modifiers.into()))
        });
        self.apply_motion(moved, window, cx);
    }

    fn apply_motion(&self, moved: Option<Motion>, window: &mut Window, cx: &mut App) {
        let raw = match moved {
            None | Some(Motion::Still) => return,
            Some(Motion::Begin(raw)) => {
                self.emit(Gesture::Begin, window, cx);
                raw
            }
            Some(Motion::Move(raw)) => raw,
        };
        Activity::note(cx);
        let value: Volume = settle(raw);
        let fresh = self.input.update(cx, |input, _| {
            let fresh = input.sent.or(self.value) != Some(value);
            if fresh {
                input.sent = Some(value);
            }
            fresh
        });
        if fresh {
            self.emit(Gesture::Set(value), window, cx);
        }
    }

    fn release(
        &self,
        event: &MouseUpEvent,
        track: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((zone, drag)) = self.input.update(cx, |input, _| input.drag.take()) else {
            return;
        };
        if drag.began() {
            Activity::note(cx);
            self.emit(Gesture::End, window, cx);
            return;
        }
        if zone == Zone::Ruler {
            self.tap(track, f32::from(event.position.x), window, cx);
        }
    }

    /// A click or a tap puts the volume where the pointer is.
    fn tap(&self, track: Bounds<Pixels>, x: f32, window: &mut Window, cx: &mut App) {
        let along = (x - f32::from(track.left())) / f32::from(track.size.width).max(1.);
        let volume = settle(along * points(Volume::MAX));
        // Begun and ended like a drag, so that a group's volume is snapshotted first.
        self.emit(Gesture::Begin, window, cx);
        self.emit(Gesture::Set(volume), window, cx);
        self.emit(Gesture::End, window, cx);
    }

    fn scroll(&self, event: &ScrollEvent, window: &mut Window, cx: &mut App) {
        let now = motion::now(cx);
        let steps = self.input.update(cx, |input, _| {
            input
                .scroll
                .feed(Scroll::from_delta(event.delta), event.touch_phase, now)
        });
        Activity::note(cx);
        if steps == 0 {
            return;
        }
        cx.stop_propagation();
        if let Some(on_step) = &self.on_step {
            on_step(VolumeStep(steps), window, cx);
        }
    }

    fn emit(&self, gesture: Gesture<Volume>, window: &mut Window, cx: &mut App) {
        if let Some(on_volume) = &self.on_volume {
            on_volume(gesture, window, cx);
        }
    }
}
