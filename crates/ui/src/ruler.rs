//! The display's volume readout and its pointer input (design.md sections 5.1 and 9).
//!
//! [`Ruler`] draws the display's printed 0-100 ruler: a 4 pt track, the fill to the volume, the
//! fader's knob at the fill's end, and eleven ticks. The fill and the knob ease over 100 ms for
//! discrete changes and follow at once while the display is being dragged or scrolled.
//!
//! [`VolumeInput`] is an invisible layer over the whole display that turns the pointer into
//! volume:
//! - scrolling anywhere steps the volume, 1 per wheel notch or 8 pt of trackpad travel;
//! - in the bottom [`RULER_ZONE`] a press becomes a relative horizontal drag after 3 pt, at the
//!   ruler's scale (⌥: a quarter); a click without travel steps 1 toward the pointer (⇧: 5);
//! - on the numeral a press becomes a vertical drag, 1 per 4 pt, up louder (⌥: 1 per 16 pt), and
//!   a double-click starts typing a volume.
//!
//! Steps go to [`VolumeInput::on_step`], so the household sums them; drags go to
//! [`VolumeInput::on_volume`] as `Begin`, `Set`, `End`, the cue to snapshot a group's volume.

use std::{
    fmt,
    rc::Rc,
    time::{Duration, Instant},
};

use dial_kit::{theme::Theme, vm::Gesture};
use gpui::{
    App, Bounds, CursorStyle, Div, ElementId, Entity, Global, Hitbox, HitboxBehavior, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    RenderOnce, ScrollEvent, StyleRefinement, Styled, Window, canvas, div, px,
};

use crate::{
    fader::{CAP_H, CAP_W, knob},
    gesture::{Drag, Motion, Scroll, ScrollSteps, click_step, settle},
    motion::{self, child_id},
};

/// The bottom of the display that drags and clicks the volume: the ruler and its knob, which
/// reaches 35 up from the display's bottom.
pub const RULER_ZONE: Pixels = px(38.);
/// The full ruler's height: track, gap, ticks.
pub const RULER_HEIGHT: Pixels = px(14.);
/// Points of vertical travel per volume step on the numeral.
const NUMERAL_POINTS_PER_STEP: f32 = 4.;
const EASE: Duration = Duration::from_millis(100);
const QUIET_AFTER_INPUT: Duration = Duration::from_millis(250);

/// When the display's volume last moved under the pointer; the ruler eases only after that.
#[derive(Clone, Copy, Debug, Default)]
struct Activity {
    quiet_until: Option<Instant>,
}

impl Global for Activity {}

impl Activity {
    fn note(cx: &mut App) {
        let until = motion::now(cx) + QUIET_AFTER_INPUT;
        cx.default_global::<Self>().quiet_until = Some(until);
    }

    fn busy(cx: &App) -> bool {
        cx.try_global::<Self>()
            .and_then(|activity| activity.quiet_until)
            .is_some_and(|until| motion::now(cx) < until)
    }
}

/// The track's height and corner radius, and the narrowest fill.
const TRACK_H: f32 = 4.;
const TRACK_RADIUS: f32 = 2.;
const MIN_FILL: f32 = 4.;

/// The display's ruler; see the module docs.
#[derive(IntoElement)]
pub struct Ruler {
    id: ElementId,
    width: Pixels,
    value: Option<u8>,
    muted: bool,
    hide_fill: bool,
    base: Div,
}

impl Ruler {
    /// A ruler `width` wide showing `value`; no fill when the room has no volume.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, width: Pixels, value: Option<u8>) -> Self {
        Self {
            id: id.into(),
            width,
            value,
            muted: false,
            hide_fill: false,
            base: div(),
        }
    }

    /// Fills in `ink-3`, as while muted.
    #[must_use]
    pub const fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// Hides the fill and the knob, as while a volume is being typed.
    #[must_use]
    pub const fn hide_fill(mut self, hide: bool) -> Self {
        self.hide_fill = hide;
        self
    }
}

impl fmt::Debug for Ruler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ruler")
            .field("id", &self.id)
            .field("width", &self.width)
            .field("value", &self.value)
            .field("muted", &self.muted)
            .field("hide_fill", &self.hide_fill)
            .finish_non_exhaustive()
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
        let level = |value: Option<u8>| value.map_or(0., |v| f32::from(v.min(100)) / 100.);
        let watch = motion::watch(child_id(&self.id, "fill"), shown, window, cx);
        let fraction = if Activity::busy(cx) || watch.from.is_none() || watch.to.is_none() {
            level(shown)
        } else {
            let t = motion::ease_out(watch.progress(EASE, window, cx));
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
        // Centred on the fill's end and on the track, over the ticks.
        let cap = shown.map(|_| {
            knob(&theme, false, false)
                .left(px(width.mul_add(fraction, -CAP_W / 2.)))
                .top(px((TRACK_H - CAP_H) / 2.))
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
            .children(ticks(width, &theme))
            .children(cap)
    }
}

/// Eleven 1 x 3 ticks every 10 % at y 8; those at 0, 50 and 100 are 5 high from y 7.
fn ticks(width: f32, theme: &Theme) -> Vec<Div> {
    (0..=10u8)
        .map(|i| {
            let major = i % 5 == 0;
            div()
                .absolute()
                .left(px((f32::from(i) * (width - 1.) / 10.).round()))
                .top(px(if major { 7. } else { 8. }))
                .w(px(1.))
                .h(px(if major { 5. } else { 3. }))
                .bg(theme.ink_3)
                .opacity(0.7)
        })
        .collect()
}

type OnVolume = Rc<dyn Fn(Gesture<u8>, &mut Window, &mut App)>;
type OnStep = Rc<dyn Fn(i16, &mut Window, &mut App)>;
type OnStartEntry = Rc<dyn Fn(&mut Window, &mut App)>;

/// The display's pointer layer; see the module docs. Make it the display's last child, covering
/// it (`absolute`, full size); the bounds it takes are in the display's coordinates.
#[derive(IntoElement)]
pub struct VolumeInput {
    id: ElementId,
    value: Option<u8>,
    track: Option<Bounds<Pixels>>,
    numeral: Option<Bounds<Pixels>>,
    on_volume: Option<OnVolume>,
    on_step: Option<OnStep>,
    on_start_entry: Option<OnStartEntry>,
}

impl VolumeInput {
    /// Input for a display showing `value`; without a value (offline) it takes nothing.
    #[must_use]
    pub fn new(id: impl Into<ElementId>, value: Option<u8>) -> Self {
        Self {
            id: id.into(),
            value,
            track: None,
            numeral: None,
            on_volume: None,
            on_step: None,
            on_start_entry: None,
        }
    }

    /// The ruler's or level line's track: its width is 0-100 of drag, its fill end the click's
    /// reference.
    #[must_use]
    pub const fn track(mut self, track: Bounds<Pixels>) -> Self {
        self.track = Some(track);
        self
    }

    /// The numeral's box, which drags vertically and starts typing on a double-click.
    #[must_use]
    pub const fn numeral(mut self, numeral: Bounds<Pixels>) -> Self {
        self.numeral = Some(numeral);
        self
    }

    /// Receives drags of the ruler and the numeral.
    #[must_use]
    pub fn on_volume(
        mut self,
        on_volume: impl Fn(Gesture<u8>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_volume = Some(Rc::new(on_volume));
        self
    }

    /// Receives scroll steps and ruler clicks, signed.
    #[must_use]
    pub fn on_step(mut self, on_step: impl Fn(i16, &mut Window, &mut App) + 'static) -> Self {
        self.on_step = Some(Rc::new(on_step));
        self
    }

    /// Runs on a double-click on the numeral.
    #[must_use]
    pub fn on_start_entry(
        mut self,
        on_start_entry: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_start_entry = Some(Rc::new(on_start_entry));
        self
    }
}

impl fmt::Debug for VolumeInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VolumeInput")
            .field("id", &self.id)
            .field("value", &self.value)
            .field("track", &self.track)
            .field("numeral", &self.numeral)
            .finish_non_exhaustive()
    }
}

/// Which part of the display a press landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Zone {
    Ruler,
    Numeral,
}

/// The display's input between frames.
#[derive(Default)]
struct Input {
    drag: Option<(Zone, Drag)>,
    scroll: ScrollSteps,
    /// The last value a drag sent.
    sent: Option<u8>,
}

/// The handlers and what they need, shared by the listeners.
#[derive(Clone)]
struct Wiring {
    value: Option<u8>,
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
        let (track, numeral) = (self.track, self.numeral);
        canvas(
            move |bounds, window, _| Zones::insert(bounds, track, numeral, window),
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

/// The display's input zones in window coordinates, for one frame.
struct Zones {
    whole: Hitbox,
    ruler: Hitbox,
    numeral: Option<Hitbox>,
    /// The ruler track: its width is 0-100, its fill end the click's reference.
    track: Bounds<Pixels>,
}

impl Zones {
    fn insert(
        bounds: Bounds<Pixels>,
        track: Option<Bounds<Pixels>>,
        numeral: Option<Bounds<Pixels>>,
        window: &mut Window,
    ) -> Self {
        let at = |zone: Bounds<Pixels>| Bounds::new(bounds.origin + zone.origin, zone.size);
        let ruler = Bounds::new(
            Point::new(bounds.left(), bounds.bottom() - RULER_ZONE),
            gpui::size(bounds.size.width, RULER_ZONE),
        );
        Self {
            whole: window.insert_hitbox(bounds, HitboxBehavior::Normal),
            ruler: window.insert_hitbox(ruler, HitboxBehavior::Normal),
            numeral: numeral
                .map(|numeral| window.insert_hitbox(at(numeral), HitboxBehavior::Normal)),
            track: track.map_or(bounds, at),
        }
    }

    /// Sets the zones' cursors and registers the window-level listeners for one frame.
    fn listen(self, wiring: &Wiring, window: &mut Window) {
        window.set_cursor_style(CursorStyle::ResizeLeftRight, &self.ruler);
        if let Some(numeral) = &self.numeral {
            window.set_cursor_style(CursorStyle::ResizeUpDown, numeral);
        }
        let zones = Rc::new(self);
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

impl Wiring {
    /// A press on the numeral or the ruler zone starts a drag; a double-click on the numeral
    /// starts typing.
    fn press(&self, event: &MouseDownEvent, zones: &Zones, window: &mut Window, cx: &mut App) {
        let Some(value) = self.value else { return };
        let (start, fine) = (f32::from(value), event.modifiers.alt);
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
                    Drag::press(at, start, 1. / NUMERAL_POINTS_PER_STEP, fine),
                ))
            }
        } else if zones.ruler.is_hovered(window) {
            let rate = 100. / f32::from(zones.track.size.width).max(1.);
            Some((
                Zone::Ruler,
                Drag::press(f32::from(event.position.x), start, rate, fine),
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
            Some(drag.motion(along, event.modifiers.alt))
        });
        let raw = match moved {
            None | Some(Motion::Still) => return,
            Some(Motion::Begin(raw)) => {
                self.emit(Gesture::Begin, window, cx);
                raw
            }
            Some(Motion::Move(raw)) => raw,
        };
        Activity::note(cx);
        let Ok(value) = u8::try_from(settle(raw, 0, 100)) else {
            return;
        };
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

    /// Ends a drag, or turns a ruler press without travel into a step toward the pointer.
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
        let (Zone::Ruler, Some(value)) = (zone, self.value) else {
            return;
        };
        let marker =
            f32::from(track.size.width).mul_add(f32::from(value) / 100., f32::from(track.left()));
        let step = click_step(marker, f32::from(event.position.x), event.modifiers.shift);
        if step != 0
            && let Some(on_step) = &self.on_step
        {
            on_step(step, window, cx);
        }
    }

    fn scroll(&self, event: &ScrollEvent, window: &mut Window, cx: &mut App) {
        let now = motion::now(cx);
        let steps = self.input.update(cx, |input, _| {
            input
                .scroll
                .feed_at(Scroll::from_delta(event.delta), event.touch_phase, now)
        });
        Activity::note(cx);
        if steps == 0 {
            return;
        }
        cx.stop_propagation();
        if let Some(on_step) = &self.on_step {
            on_step(steps, window, cx);
        }
    }

    fn emit(&self, gesture: Gesture<u8>, window: &mut Window, cx: &mut App) {
        if let Some(on_volume) = &self.on_volume {
            on_volume(gesture, window, cx);
        }
    }
}
