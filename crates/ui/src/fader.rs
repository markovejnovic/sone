use std::{
    fmt,
    rc::Rc,
    time::{Duration, Instant},
};

use dial_kit::{
    layout::{KNOB_WIDTH as CAP_W, MOBILE},
    theme::Theme,
    vm::Gesture,
};
use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Entity, FontWeight, HitboxBehavior,
    InteractiveElement as _, IntoElement, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, RenderOnce, ScrollEvent, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled, Window, actions, canvas, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    flash,
    gesture::{Drag, Motion, Scroll, ScrollSteps, click_step, settle},
    key::gradient,
    legend::{Caps, Tracked, caps, numeral},
    motion::{self, child_id},
    shadow,
    tooltip::Tooltip,
};

actions!(fader, [Decrease, Increase, DecreaseMore, IncreaseMore,]);

pub const KEY_CONTEXT: &str = "Fader";

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", Decrease, context),
        KeyBinding::new("down", Decrease, context),
        KeyBinding::new("right", Increase, context),
        KeyBinding::new("up", Increase, context),
        KeyBinding::new("shift-left", DecreaseMore, context),
        KeyBinding::new("shift-down", DecreaseMore, context),
        KeyBinding::new("shift-right", IncreaseMore, context),
        KeyBinding::new("shift-up", IncreaseMore, context),
    ]);
}

pub const HEIGHT: Pixels = dial_kit::layout::FADER;
pub(crate) const CAP_H: f32 = if MOBILE { 30. } else { 22. };
const GROOVE_Y: f32 = if MOBILE { 27. } else { 21. };
const GROOVE_H: f32 = if MOBILE { 8. } else { 6. };
const TICK_Y: f32 = GROOVE_Y + GROOVE_H + 5.;
const END_OUTSET: f32 = 11.;
const EASE: Duration = Duration::from_millis(100);
const QUIET_AFTER_INPUT: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scale {
    Tone,
    Level,
    Balance,
}

impl Scale {
    #[must_use]
    pub const fn range(self) -> (i16, i16) {
        match self {
            Self::Tone | Self::Balance => (-10, 10),
            Self::Level => (-15, 15),
        }
    }

    const fn ticks(self) -> u16 {
        match self {
            Self::Tone | Self::Balance => 11,
            Self::Level => 7,
        }
    }

    #[must_use]
    pub fn text(self, value: i16) -> SharedString {
        match self {
            Self::Tone | Self::Level => match value.signum() {
                1 => format!("+{value}").into(),
                -1 => format!("\u{2212}{}", value.unsigned_abs()).into(),
                _ => "0".into(),
            },
            Self::Balance => match value.signum() {
                1 => format!("R {value}").into(),
                -1 => format!("L {}", value.unsigned_abs()).into(),
                _ => "Centre".into(),
            },
        }
    }

    fn fraction(self, value: i16) -> f32 {
        let (min, max) = self.range();
        f32::from(value.clamp(min, max) - min) / f32::from(max - min)
    }
}

type OnChange = Rc<dyn Fn(Gesture<i16>, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Fader {
    id: ElementId,
    scale: Scale,
    width: Pixels,
    value: i16,
    label: Option<SharedString>,
    disabled: bool,
    flash: Option<Instant>,
    tooltip: Option<SharedString>,
    on_change: Option<OnChange>,
    base: Div,
}

impl Fader {
    #[must_use]
    pub fn new(id: impl Into<ElementId>, scale: Scale, width: Pixels, value: i16) -> Self {
        let (min, max) = scale.range();
        Self {
            id: id.into(),
            scale,
            width,
            value: value.clamp(min, max),
            label: None,
            disabled: false,
            flash: None,
            tooltip: None,
            on_change: None,
            base: div(),
        }
    }

    #[must_use]
    pub fn tone(id: impl Into<ElementId>, width: Pixels, value: i8) -> Self {
        Self::new(id, Scale::Tone, width, i16::from(value))
    }

    #[must_use]
    pub fn level(id: impl Into<ElementId>, width: Pixels, value: i8) -> Self {
        Self::new(id, Scale::Level, width, i16::from(value))
    }

    #[must_use]
    pub fn balance(id: impl Into<ElementId>, width: Pixels, value: i8) -> Self {
        Self::new(id, Scale::Balance, width, i16::from(value))
    }

    #[must_use]
    pub fn label(mut self, text: impl Into<SharedString>) -> Self {
        self.label = Some(text.into());
        self
    }

    #[must_use]
    pub const fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    #[must_use]
    pub const fn flash(mut self, since: Option<Instant>) -> Self {
        self.flash = since;
        self
    }

    #[must_use]
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    #[must_use]
    pub fn on_change<T: TryFrom<i16> + 'static>(
        mut self,
        on_change: impl Fn(Gesture<T>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(move |gesture, window, cx| {
            let gesture = match gesture {
                Gesture::Begin => Gesture::Begin,
                Gesture::End => Gesture::End,
                Gesture::Set(value) => match T::try_from(value) {
                    Ok(value) => Gesture::Set(value),
                    Err(_) => return,
                },
            };
            on_change(gesture, window, cx);
        }));
        self
    }
}

impl fmt::Debug for Fader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fader")
            .field("id", &self.id)
            .field("scale", &self.scale)
            .field("width", &self.width)
            .field("value", &self.value)
            .field("label", &self.label)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

impl Styled for Fader {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

#[derive(Default)]
struct Input {
    drag: Option<Drag>,
    swallow_release: bool,
    scroll: ScrollSteps,
    echo: Option<(i16, i16)>,
    quiet_until: Option<Instant>,
}

impl Input {
    const fn base(&self, shown: i16) -> i16 {
        match self.echo {
            Some((sent, over)) if over == shown => sent,
            Some(_) | None => shown,
        }
    }

    fn quiet(&mut self, now: Instant) {
        self.quiet_until = Some(now + QUIET_AFTER_INPUT);
    }
}

#[derive(Clone)]
struct Feel {
    scale: Scale,
    shown: i16,
    on_change: OnChange,
    input: Entity<Input>,
}

impl Feel {
    fn send(&self, value: i16, window: &mut Window, cx: &mut App) {
        let (min, max) = self.scale.range();
        let value = value.clamp(min, max);
        let shown = self.shown;
        let unchanged = self.input.read(cx).base(shown) == value;
        if unchanged {
            return;
        }
        self.input
            .update(cx, |input, _| input.echo = Some((value, shown)));
        (self.on_change)(Gesture::Set(value), window, cx);
    }

    fn step(&self, by: i16, window: &mut Window, cx: &mut App) {
        let base = self.input.read(cx).base(self.shown);
        self.send(base.saturating_add(by), window, cx);
    }
}

impl RenderOnce for Fader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let input =
            window.use_keyed_state(child_id(&self.id, "input"), cx, |_, _| Input::default());
        let focus = window.use_keyed_state(child_id(&self.id, "focus"), cx, |_, cx| {
            cx.focus_handle().tab_index(0).tab_stop(true)
        });
        let focus = focus.read(cx).clone();
        let quiet = input
            .read(cx)
            .quiet_until
            .is_some_and(|until| motion::now(cx) < until);
        let watch = motion::watch(child_id(&self.id, "value"), self.value, window, cx);
        let shown_fraction = if quiet {
            self.scale.fraction(self.value)
        } else {
            let t = motion::ease_out(watch.progress(EASE, window, cx));
            motion::mix(
                self.scale.fraction(watch.from),
                self.scale.fraction(watch.to),
                t,
            )
        };
        let flashing = self
            .flash
            .is_some_and(|since| flash::flash_lit(since, &self.id, window, cx));
        let ring = !self.disabled && focus.is_focused(window) && window.last_input_was_keyboard();
        let face = Face {
            scale: self.scale,
            width: f32::from(self.width),
            fraction: shown_fraction,
            ring,
            flashing,
            scale_factor: window.scale_factor(),
        };
        let element = self
            .base
            .id(self.id.clone())
            .flex_none()
            .w(self.width)
            .h(HEIGHT)
            .when(self.disabled, |fader| fader.opacity(0.4))
            .when_some(self.label.clone(), |fader, label| {
                fader.child(
                    caps(Caps::Fader, label, theme.ink_2)
                        .absolute()
                        .left_0()
                        .top_0(),
                )
            })
            .child(
                numeral(
                    self.scale.text(self.value),
                    px(13.),
                    FontWeight::SEMIBOLD,
                    theme.ink,
                )
                .line_height(px(14.))
                .absolute()
                .right_0()
                .top(px(-1.)),
            )
            .children(face.parts(&theme))
            .when_some(self.tooltip, |fader, text| {
                fader.tooltip(Tooltip::text(text))
            });
        let Some(on_change) = self.on_change.filter(|_| !self.disabled) else {
            return element;
        };
        let feel = Feel {
            scale: self.scale,
            shown: self.value,
            on_change,
            input,
        };
        element
            .track_focus(&focus)
            .key_context(KEY_CONTEXT)
            .on_action({
                let feel = feel.clone();
                move |_: &Decrease, window, cx| feel.step(-1, window, cx)
            })
            .on_action({
                let feel = feel.clone();
                move |_: &Increase, window, cx| feel.step(1, window, cx)
            })
            .on_action({
                let feel = feel.clone();
                move |_: &DecreaseMore, window, cx| feel.step(-5, window, cx)
            })
            .on_action({
                let feel = feel.clone();
                move |_: &IncreaseMore, window, cx| feel.step(5, window, cx)
            })
            .child(pointer(feel, self.scale.fraction(self.value)))
    }
}

struct Face {
    scale: Scale,
    width: f32,
    fraction: f32,
    ring: bool,
    flashing: bool,
    scale_factor: f32,
}

impl Face {
    fn travel(&self) -> f32 {
        (self.width - CAP_W).max(0.)
    }

    fn centre(&self, fraction: f32) -> f32 {
        fraction.mul_add(self.travel(), CAP_W / 2.)
    }

    fn snap(&self, x: f32) -> f32 {
        (x * self.scale_factor).round() / self.scale_factor
    }

    fn parts(&self, theme: &Theme) -> Vec<AnyElement> {
        let mut parts = vec![self.groove(theme).into_any_element()];
        parts.extend(self.fill(theme).map(IntoElement::into_any_element));
        parts.extend(
            self.ticks(theme)
                .into_iter()
                .map(IntoElement::into_any_element),
        );
        if self.scale == Scale::Balance {
            parts.extend(Self::ends(theme).map(IntoElement::into_any_element));
        }
        parts.push(self.cap(theme).into_any_element());
        parts
    }

    fn groove(&self, theme: &Theme) -> Div {
        let inset = (CAP_W - GROOVE_H) / 2.;
        div()
            .absolute()
            .left(px(inset))
            .top(px(GROOVE_Y))
            .w(px(2f32.mul_add(-inset, self.width).max(0.)))
            .h(px(GROOVE_H))
            .rounded(px(GROOVE_H / 2.))
            .bg(theme.track)
            .shadow(vec![
                shadow::inner(0., 1., 2., theme.groove_1),
                shadow::outer(0., 1., 0., theme.groove_2),
            ])
    }

    fn fill(&self, theme: &Theme) -> Option<Div> {
        let zero = self.centre(self.scale.fraction(0));
        let value = self.centre(self.fraction);
        let (left, right) = (zero.min(value), zero.max(value));
        (right - left > 0.).then(|| {
            div()
                .absolute()
                .left(px(left))
                .top(px(GROOVE_Y))
                .w(px(right - left))
                .h(px(GROOVE_H))
                .rounded(px(3.))
                .bg(theme.ink_2)
                .opacity(0.55)
        })
    }

    fn ticks(&self, theme: &Theme) -> Vec<Div> {
        let count = self.scale.ticks();
        let middle = (count - 1) / 2;
        (0..count)
            .map(|i| {
                let centre = i == middle;
                let x = self.snap(self.centre(f32::from(i) / f32::from(count - 1)));
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(TICK_Y))
                    .w(px(1.))
                    .h(px(if centre { 5. } else { 3. }))
                    .bg(theme.ink_3)
                    .opacity(if centre { 1. } else { 0.6 })
            })
            .collect()
    }

    fn ends(theme: &Theme) -> [Tracked; 2] {
        let top = px(GROOVE_Y - 3.);
        [
            caps(Caps::End, "L", theme.ink_2)
                .absolute()
                .left(px(-END_OUTSET))
                .top(top),
            caps(Caps::End, "R", theme.ink_2)
                .absolute()
                .right(px(-END_OUTSET))
                .top(top),
        ]
    }

    fn cap(&self, theme: &Theme) -> Div {
        let left = self.snap(self.fraction * self.travel());
        knob(theme, self.flashing, self.ring)
            .left(px(left))
            .top(px(GROOVE_Y + (GROOVE_H - CAP_H) / 2.))
    }
}

pub(crate) fn knob(theme: &Theme, flashing: bool, ring: bool) -> Div {
    let (top, bot) = if flashing {
        (theme.led_on, theme.led_on)
    } else {
        (theme.key_top, theme.key_bot)
    };
    let mut shadows = vec![
        shadow::ring(0.5, theme.key_edge),
        shadow::inner(0., 1., 0., theme.key_hi),
        shadow::outer(0., 1., 1., theme.key_shadow_1),
        shadow::outer(0., 2., 4., theme.key_shadow_2),
    ];
    if ring {
        shadows.push(shadow::glow(0., 2., theme.focus));
    }
    div()
        .absolute()
        .w(px(CAP_W))
        .h(px(CAP_H))
        .rounded(px(if MOBILE { 8. } else { 6. }))
        .bg(gradient(top, bot))
        .shadow(shadows)
        .child(
            div()
                .absolute()
                .left(px((CAP_W - 1.) / 2.))
                .top(px(if MOBILE { 8. } else { 6. }))
                .w(px(1.))
                .h(px(if MOBILE { 14. } else { 10. }))
                .bg(theme.ink_3),
        )
}

fn pointer(feel: Feel, fraction: f32) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds: Bounds<Pixels>, hitbox, window, _| {
            let groove = Groove::of(bounds, feel.scale, fraction);
            #[cfg(any(target_os = "android", test))]
            window.on_mouse_event({
                let (feel, hitbox) = (feel.clone(), hitbox.clone());
                move |event: &gpui::TouchDragEvent, phase, window, cx| {
                    if phase.bubble() && hitbox.is_hovered(window) {
                        feel.touch(event, groove, window, cx);
                    }
                }
            });
            window.on_mouse_event({
                let (feel, hitbox) = (feel.clone(), hitbox.clone());
                move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.button == MouseButton::Left
                        && hitbox.is_hovered(window)
                    {
                        cx.stop_propagation();
                        feel.press(event, groove, window, cx);
                    }
                }
            });
            window.on_mouse_event({
                let feel = feel.clone();
                move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase.bubble() && event.dragging() {
                        feel.drag(event, window, cx);
                    }
                }
            });
            window.on_mouse_event({
                let feel = feel.clone();
                move |event: &MouseUpEvent, phase, window, cx| {
                    if phase.bubble() && event.button == MouseButton::Left {
                        feel.release(event, groove, window, cx);
                    }
                }
            });
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                if phase.bubble() && hitbox.is_hovered(window) {
                    feel.scroll(event, window, cx);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

#[derive(Clone, Copy, Debug)]
struct Groove {
    rate: f32,
    marker: f32,
}

impl Groove {
    fn of(bounds: Bounds<Pixels>, scale: Scale, fraction: f32) -> Self {
        let travel = (f32::from(bounds.size.width) - CAP_W).max(1.);
        let (min, max) = scale.range();
        Self {
            rate: f32::from(max - min) / travel,
            marker: f32::from(bounds.left()) + fraction.mul_add(travel, CAP_W / 2.),
        }
    }
}

impl Feel {
    #[cfg(any(target_os = "android", test))]
    fn touch(
        &self,
        event: &gpui::TouchDragEvent,
        groove: Groove,
        window: &mut Window,
        cx: &mut App,
    ) {
        use gpui::TouchPhase;

        let x = f32::from(event.position.x);
        if event.phase == TouchPhase::Started {
            window.prevent_default();
            self.input.update(cx, |input, _| {
                let start = f32::from(input.base(self.shown));
                input.drag = Some(Drag::press(x, start, groove.rate, false));
            });
            return;
        }
        if event.phase != TouchPhase::Cancelled {
            let motion = self
                .input
                .update(cx, |input, _| Some(input.drag.as_mut()?.touch_motion(x)));
            self.apply_motion(motion, window, cx);
        }
        if matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled)
            && let Some(drag) = self.input.update(cx, |input, _| input.drag.take())
        {
            if drag.began() {
                (self.on_change)(Gesture::End, window, cx);
            } else if event.phase == TouchPhase::Ended {
                self.step(click_step(groove.marker, x, false), window, cx);
            }
        }
    }

    fn press(&self, event: &MouseDownEvent, groove: Groove, window: &mut Window, cx: &mut App) {
        if event.click_count >= 2 {
            self.input.update(cx, |input, _| {
                input.drag = None;
                input.swallow_release = true;
            });
            self.send(0, window, cx);
            return;
        }
        let start = f32::from(self.input.read(cx).base(self.shown));
        let at = f32::from(event.position.x);
        let drag = Drag::press(at, start, groove.rate, event.modifiers.alt);
        self.input.update(cx, |input, _| {
            input.drag = Some(drag);
            input.swallow_release = false;
        });
    }

    fn drag(&self, event: &MouseMoveEvent, window: &mut Window, cx: &mut App) {
        let motion = self.input.update(cx, |input, _| {
            let drag = input.drag.as_mut()?;
            Some(drag.motion(f32::from(event.position.x), event.modifiers.alt))
        });
        self.apply_motion(motion, window, cx);
    }

    fn apply_motion(&self, motion: Option<Motion>, window: &mut Window, cx: &mut App) {
        let value = match motion {
            None | Some(Motion::Still) => return,
            Some(Motion::Begin(value)) => {
                (self.on_change)(Gesture::Begin, window, cx);
                value
            }
            Some(Motion::Move(value)) => value,
        };
        let now = motion::now(cx);
        self.input.update(cx, |input, _| input.quiet(now));
        let (min, max) = self.scale.range();
        self.send(settle(value, min, max), window, cx);
    }

    fn release(&self, event: &MouseUpEvent, groove: Groove, window: &mut Window, cx: &mut App) {
        let (drag, swallowed) = self.input.update(cx, |input, _| {
            (
                input.drag.take(),
                std::mem::take(&mut input.swallow_release),
            )
        });
        let Some(drag) = drag.filter(|_| !swallowed) else {
            return;
        };
        if drag.began() {
            let now = motion::now(cx);
            self.input.update(cx, |input, _| input.quiet(now));
            (self.on_change)(Gesture::End, window, cx);
            return;
        }
        let at = f32::from(event.position.x);
        self.step(
            click_step(groove.marker, at, event.modifiers.shift),
            window,
            cx,
        );
    }

    fn scroll(&self, event: &ScrollEvent, window: &mut Window, cx: &mut App) {
        let now = motion::now(cx);
        let steps = self.input.update(cx, |input, _| {
            input.quiet(now);
            input
                .scroll
                .feed_at(Scroll::from_delta(event.delta), event.touch_phase, now)
        });
        if steps != 0 {
            cx.stop_propagation();
            self.step(steps, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::tone_up(Scale::Tone, 2, "+2")]
    #[case::tone_zero(Scale::Tone, 0, "0")]
    #[case::level_down(Scale::Level, -3, "\u{2212}3")]
    #[case::centre(Scale::Balance, 0, "Centre")]
    #[case::left(Scale::Balance, -4, "L 4")]
    #[case::right(Scale::Balance, 4, "R 4")]
    fn value_reads_as_the_design_prints_it(
        #[case] scale: Scale,
        #[case] value: i16,
        #[case] expected: &str,
    ) {
        assert_eq!(scale.text(value), expected);
    }

    #[rstest]
    #[case::tone_centre(Scale::Tone, 0, 0.5)]
    #[case::level_low(Scale::Level, -15, 0.)]
    #[case::clamped(Scale::Level, 40, 1.)]
    fn value_sits_along_the_travel(
        #[case] scale: Scale,
        #[case] value: i16,
        #[case] expected: f32,
    ) {
        assert!((scale.fraction(value) - expected).abs() < 1e-6);
    }

    #[rstest]
    #[case::nothing_sent(None, 40, 40)]
    #[case::sent_not_shown_yet(Some((41, 40)), 40, 41)]
    #[case::shown_since(Some((41, 40)), 41, 41)]
    #[case::changed_elsewhere(Some((41, 40)), 12, 12)]
    fn input_builds_on_the_latest_value(
        #[case] echo: Option<(i16, i16)>,
        #[case] shown: i16,
        #[case] expected: i16,
    ) {
        let input = Input {
            echo,
            ..Input::default()
        };
        assert_eq!(input.base(shown), expected);
    }
}
