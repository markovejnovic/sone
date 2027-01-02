use std::{rc::Rc, time::Instant};

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, Entity, FontWeight, HitboxBehavior,
    InteractiveElement as _, IntoElement, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, RenderOnce, ScrollEvent, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled, Window, actions, canvas, div,
    prelude::FluentBuilder as _, px,
};
use sone_kit::{
    layout::{KNOB_RADIUS, KNOB_WIDTH as CAP_W, MOBILE},
    theme::Theme,
    vm::Gesture,
};
use sone_units::{Level, Ranged, Tone};

use crate::{
    flash,
    gesture::{Drag, Motion, Scroll, ScrollSteps, Stride, click_step, settle},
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

pub const HEIGHT: Pixels = sone_kit::layout::FADER;
pub(crate) const CAP_H: f32 = if MOBILE { 30. } else { 22. };
const GROOVE_Y: f32 = if MOBILE { 27. } else { 21. };
const GROOVE_H: f32 = if MOBILE { 8. } else { 6. };
const TICK_Y: f32 = GROOVE_Y + GROOVE_H + 5.;
const END_OUTSET: f32 = 11.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Scale {
    Tone,
    Level,
    Balance,
}

impl Scale {
    const fn ticks(self) -> u16 {
        match self {
            Self::Tone | Self::Balance => 11,
            Self::Level => 7,
        }
    }

    fn text(self, value: i16) -> SharedString {
        let size = value.unsigned_abs();
        match (self, value) {
            (Self::Tone | Self::Level, 1..) => format!("+{size}").into(),
            (Self::Tone | Self::Level, ..=-1) => format!("\u{2212}{size}").into(),
            (Self::Tone | Self::Level, 0) => "0".into(),
            (Self::Balance, 1..) => format!("R {size}").into(),
            (Self::Balance, ..=-1) => format!("L {size}").into(),
            (Self::Balance, 0) => "Centre".into(),
        }
    }
}

type OnChange<T> = Rc<dyn Fn(Gesture<T>, &mut Window, &mut App)>;

/// A slider over the whole of `T`.
#[derive(derive_more::Debug, IntoElement)]
pub struct Fader<T: Ranged> {
    id: ElementId,
    scale: Scale,
    width: Pixels,
    value: T,
    label: Option<SharedString>,
    disabled: bool,
    flash: Option<Instant>,
    tooltip: Option<SharedString>,
    #[debug(skip)]
    on_change: Option<OnChange<T>>,
    #[debug(skip)]
    base: Div,
}

impl Fader<Tone> {
    #[must_use]
    pub fn tone(id: impl Into<ElementId>, width: Pixels, value: Tone) -> Self {
        Self::new(id, Scale::Tone, width, value)
    }

    /// A tone from left to right instead of down to up.
    #[must_use]
    pub fn balance(id: impl Into<ElementId>, width: Pixels, value: Tone) -> Self {
        Self::new(id, Scale::Balance, width, value)
    }
}

impl Fader<Level> {
    #[must_use]
    pub fn level(id: impl Into<ElementId>, width: Pixels, value: Level) -> Self {
        Self::new(id, Scale::Level, width, value)
    }
}

impl<T: Ranged> Fader<T> {
    fn new(id: impl Into<ElementId>, scale: Scale, width: Pixels, value: T) -> Self {
        Self {
            id: id.into(),
            scale,
            width,
            value,
            label: None,
            disabled: false,
            flash: None,
            tooltip: None,
            on_change: None,
            base: div(),
        }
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
    pub fn on_change(
        mut self,
        on_change: impl Fn(Gesture<T>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(on_change));
        self
    }
}

impl<T: Ranged> Styled for Fader<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

/// A value sent while another was still shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Echo<T> {
    sent: T,
    over: T,
}

struct Input<T> {
    drag: Option<Drag>,
    swallow_release: bool,
    scroll: ScrollSteps,
    echo: Option<Echo<T>>,
    quiet_until: Option<Instant>,
}

impl<T> Default for Input<T> {
    fn default() -> Self {
        Self {
            drag: None,
            swallow_release: false,
            scroll: ScrollSteps::default(),
            echo: None,
            quiet_until: None,
        }
    }
}

impl<T: Ranged> Input<T> {
    fn base(&self, shown: T) -> T {
        self.echo
            .filter(|echo| echo.over == shown)
            .map_or(shown, |echo| echo.sent)
    }

    fn quiet(&mut self, now: Instant) {
        self.quiet_until = Some(now + motion::QUIET_AFTER_INPUT);
    }
}

struct Feel<T> {
    shown: T,
    on_change: OnChange<T>,
    input: Entity<Input<T>>,
}

impl<T: Copy> Clone for Feel<T> {
    fn clone(&self) -> Self {
        Self {
            shown: self.shown,
            on_change: self.on_change.clone(),
            input: self.input.clone(),
        }
    }
}

impl<T: Ranged> Feel<T> {
    fn send(&self, value: T, window: &mut Window, cx: &mut App) {
        let shown = self.shown;
        if self.input.read(cx).base(shown) == value {
            return;
        }
        self.input.update(cx, |input, _| {
            input.echo = Some(Echo {
                sent: value,
                over: shown,
            });
        });
        (self.on_change)(Gesture::Set(value), window, cx);
    }

    fn step(&self, by: i16, window: &mut Window, cx: &mut App) {
        let base: i16 = self.input.read(cx).base(self.shown).into();
        self.send(T::clamped(i32::from(base) + i32::from(by)), window, cx);
    }

    fn start(&self, cx: &App) -> f32 {
        f32::from(self.input.read(cx).base(self.shown).into())
    }
}

impl<T: Ranged> RenderOnce for Fader<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let input = window.use_keyed_state(child_id(&self.id, "input"), cx, |_, _| {
            Input::<T>::default()
        });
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
            self.value.fraction()
        } else {
            let t = motion::ease_out(watch.progress(motion::VALUE_EASE, window, cx));
            motion::mix(watch.from.fraction(), watch.to.fraction(), t)
        };
        let flashing = self
            .flash
            .is_some_and(|since| flash::flash_lit(since, &self.id, window, cx));
        let ring = !self.disabled && focus.is_focused(window) && window.last_input_was_keyboard();
        let face = Face {
            scale: self.scale,
            width: f32::from(self.width),
            fraction: shown_fraction,
            zero: T::clamped(0).fraction(),
            knob: Knob {
                lit: flashing,
                focused: ring,
                compact: false,
            },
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
                    self.scale.text(self.value.into()),
                    px(13.),
                    FontWeight::SEMIBOLD,
                    theme.ink,
                )
                .line_height(px(14.))
                .absolute()
                .right_0()
                .top(px(-1.)),
            )
            .children(face.parts(&theme, window))
            .when_some(self.tooltip, |fader, text| {
                fader.tooltip(Tooltip::text(text))
            });
        let Some(on_change) = self.on_change.filter(|_| !self.disabled) else {
            return element;
        };
        let feel = Feel {
            shown: self.value,
            on_change,
            input,
        };
        element
            .track_focus(&focus)
            .key_context(KEY_CONTEXT)
            .on_action({
                let feel = feel.clone();
                move |_: &Decrease, window, cx| feel.step(-Stride::One.steps(), window, cx)
            })
            .on_action({
                let feel = feel.clone();
                move |_: &Increase, window, cx| feel.step(Stride::One.steps(), window, cx)
            })
            .on_action({
                let feel = feel.clone();
                move |_: &DecreaseMore, window, cx| feel.step(-Stride::Five.steps(), window, cx)
            })
            .on_action({
                let feel = feel.clone();
                move |_: &IncreaseMore, window, cx| feel.step(Stride::Five.steps(), window, cx)
            })
            .child(pointer(feel, self.value.fraction()))
    }
}

struct Face {
    scale: Scale,
    width: f32,
    fraction: f32,
    zero: f32,
    knob: Knob,
}

impl Face {
    fn travel(&self) -> f32 {
        (self.width - CAP_W).max(0.)
    }

    fn centre(&self, fraction: f32) -> f32 {
        fraction.mul_add(self.travel(), CAP_W / 2.)
    }

    fn parts(&self, theme: &Theme, window: &Window) -> Vec<AnyElement> {
        let mut parts = vec![self.groove(theme).into_any_element()];
        parts.extend(self.fill(theme).map(IntoElement::into_any_element));
        parts.extend(
            self.ticks(theme, window)
                .into_iter()
                .map(IntoElement::into_any_element),
        );
        if self.scale == Scale::Balance {
            parts.extend(Self::ends(theme).map(IntoElement::into_any_element));
        }
        parts.push(self.cap(theme, window).into_any_element());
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
        let zero = self.centre(self.zero);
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

    fn ticks(&self, theme: &Theme, window: &Window) -> Vec<Div> {
        let count = self.scale.ticks();
        let middle = (count - 1) / 2;
        (0..count)
            .map(|i| {
                let centre = i == middle;
                let x = window.pixel_snap(px(self.centre(f32::from(i) / f32::from(count - 1))));
                div()
                    .absolute()
                    .left(x)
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

    fn cap(&self, theme: &Theme, window: &Window) -> Div {
        let left = window.pixel_snap(px(self.fraction * self.travel()));
        self.knob
            .draw(theme)
            .left(left)
            .top(px(GROOVE_Y + (GROOVE_H - CAP_H) / 2.))
    }
}

/// The cap that slides along a fader or a ruler.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Knob {
    pub lit: bool,
    pub focused: bool,
    /// Drawn smaller, for a slider inside a room's tile.
    pub compact: bool,
}

impl Knob {
    /// Its width and height.
    pub(crate) const fn size(self) -> (f32, f32) {
        match (self.compact, MOBILE) {
            (false, _) => (CAP_W, CAP_H),
            (true, false) => (12., 16.),
            (true, true) => (18., 22.),
        }
    }

    pub(crate) fn draw(self, theme: &Theme) -> Div {
        let (width, height) = self.size();
        let grip = (height * 0.45).round();
        let (top, bot) = if self.lit {
            (theme.led_on, theme.led_on)
        } else if self.compact {
            // Lighter than the tile it sits on.
            (theme.key_hover_top, theme.key_hover_bot)
        } else {
            (theme.key_top, theme.key_bot)
        };
        let mut shadows = vec![
            shadow::ring(0.5, theme.key_edge),
            shadow::inner(0., 1., 0., theme.key_hi),
            shadow::outer(0., 1., 1., theme.key_shadow_1),
            shadow::outer(0., 2., 4., theme.key_shadow_2),
        ];
        if self.compact {
            shadows.push(shadow::ring(1., theme.ink_4));
        }
        if self.focused {
            shadows.push(shadow::glow(0., 2., theme.focus));
        }
        div()
            .absolute()
            .w(px(width))
            .h(px(height))
            .rounded(px(if self.compact {
                (width / 3.).round()
            } else {
                KNOB_RADIUS
            }))
            .bg(gradient(top, bot))
            .shadow(shadows)
            .child(
                div()
                    .absolute()
                    .left(px((width - 1.) / 2.))
                    .top(px((height - grip) / 2.))
                    .w(px(1.))
                    .h(px(grip))
                    .bg(theme.ink_3),
            )
    }
}

fn pointer<T: Ranged>(feel: Feel<T>, fraction: f32) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds: Bounds<Pixels>, hitbox, window, _| {
            let groove = Groove::of::<T>(bounds, fraction);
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
    fn of<T: Ranged>(bounds: Bounds<Pixels>, fraction: f32) -> Self {
        let travel = (f32::from(bounds.size.width) - CAP_W).max(1.);
        let (min, max): (i16, i16) = (T::MIN.into(), T::MAX.into());
        Self {
            rate: f32::from(max - min) / travel,
            marker: f32::from(bounds.left()) + fraction.mul_add(travel, CAP_W / 2.),
        }
    }
}

impl<T: Ranged> Feel<T> {
    fn touch(
        &self,
        event: &gpui::TouchDragEvent,
        groove: Groove,
        window: &mut Window,
        cx: &mut App,
    ) {
        use gpui::TouchPhase;

        use crate::gesture::Precision;

        let x = f32::from(event.position.x);
        if event.phase == TouchPhase::Started {
            window.prevent_default();
            let drag = Drag::press(x, self.start(cx), groove.rate, Precision::Coarse);
            self.input.update(cx, |input, _| input.drag = Some(drag));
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
                self.step(click_step(groove.marker, x, Stride::One), window, cx);
            }
        }
    }

    fn press(&self, event: &MouseDownEvent, groove: Groove, window: &mut Window, cx: &mut App) {
        if event.click_count >= 2 {
            self.input.update(cx, |input, _| {
                input.drag = None;
                input.swallow_release = true;
            });
            self.send(T::clamped(0), window, cx);
            return;
        }
        let at = f32::from(event.position.x);
        let drag = Drag::press(at, self.start(cx), groove.rate, event.modifiers.into());
        self.input.update(cx, |input, _| {
            input.drag = Some(drag);
            input.swallow_release = false;
        });
    }

    fn drag(&self, event: &MouseMoveEvent, window: &mut Window, cx: &mut App) {
        let motion = self.input.update(cx, |input, _| {
            let drag = input.drag.as_mut()?;
            Some(drag.motion(f32::from(event.position.x), event.modifiers.into()))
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
        self.send(settle(value), window, cx);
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
            click_step(groove.marker, at, event.modifiers.into()),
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
                .feed(Scroll::from_delta(event.delta), event.touch_phase, now)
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

    fn tone(value: i32) -> Tone {
        Tone::clamped(value)
    }

    #[rstest]
    #[case::nothing_sent(None, 4, 4)]
    #[case::sent_not_shown_yet(Some((5, 4)), 4, 5)]
    #[case::shown_since(Some((5, 4)), 5, 5)]
    #[case::changed_elsewhere(Some((5, 4)), -2, -2)]
    fn input_builds_on_the_latest_value(
        #[case] echo: Option<(i32, i32)>,
        #[case] shown: i32,
        #[case] expected: i32,
    ) {
        let input = Input {
            echo: echo.map(|(sent, over)| Echo {
                sent: tone(sent),
                over: tone(over),
            }),
            ..Input::default()
        };
        assert_eq!(input.base(tone(shown)), tone(expected));
    }
}
