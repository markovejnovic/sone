use std::time::{Duration, Instant};

use gpui::{Modifiers, ScrollDelta, TouchPhase};
use sone_units::Ranged;

pub const DRAG_THRESHOLD: f32 = 3.;
pub const FINE: f32 = 0.25;
pub const SCROLL_POINTS_PER_STEP: f32 = 8.;
pub const MOMENTUM_GAP: Duration = Duration::from_millis(250);

/// How far a drag turns the value for the distance it covers, fine while Option is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Precision {
    Coarse,
    Fine,
}

impl Precision {
    const fn speed(self) -> f32 {
        match self {
            Self::Coarse => 1.,
            Self::Fine => FINE,
        }
    }
}

impl From<Modifiers> for Precision {
    fn from(held: Modifiers) -> Self {
        if held.alt { Self::Fine } else { Self::Coarse }
    }
}

/// How far one click or arrow key goes, five steps while Shift is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stride {
    One,
    Five,
}

impl Stride {
    #[must_use]
    pub const fn steps(self) -> i16 {
        match self {
            Self::One => 1,
            Self::Five => 5,
        }
    }
}

impl From<Modifiers> for Stride {
    fn from(held: Modifiers) -> Self {
        if held.shift { Self::Five } else { Self::One }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    press: f32,
    rate: f32,
    anchor_travel: f32,
    anchor_value: f32,
    last_travel: f32,
    precision: Precision,
    began: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    Still,
    Begin(f32),
    Move(f32),
}

impl Drag {
    #[must_use]
    pub const fn press(at: f32, value: f32, rate: f32, precision: Precision) -> Self {
        Self {
            press: at,
            rate,
            anchor_travel: 0.,
            anchor_value: value,
            last_travel: 0.,
            precision,
            began: false,
        }
    }

    #[must_use]
    pub const fn began(&self) -> bool {
        self.began
    }

    /// Once a touch starts dragging, include the threshold distance so the
    /// knob follows the finger through the final sample.
    pub(crate) fn touch_motion(&mut self, at: f32) -> Motion {
        let offset = at - self.press;
        let value = offset.mul_add(self.rate, self.anchor_value);
        if self.began {
            Motion::Move(value)
        } else if offset.abs() > DRAG_THRESHOLD {
            self.began = true;
            Motion::Begin(value)
        } else {
            Motion::Still
        }
    }

    pub fn motion(&mut self, at: f32, precision: Precision) -> Motion {
        let travel = dead_zone(at - self.press);
        if precision != self.precision {
            self.anchor_value = self.value_at(self.last_travel);
            self.anchor_travel = self.last_travel;
            self.precision = precision;
        }
        self.last_travel = travel;
        let value = self.value_at(travel);
        if self.began {
            return Motion::Move(value);
        }
        if travel == 0. {
            return Motion::Still;
        }
        self.began = true;
        Motion::Begin(value)
    }

    fn value_at(&self, travel: f32) -> f32 {
        (travel - self.anchor_travel).mul_add(self.rate * self.precision.speed(), self.anchor_value)
    }
}

fn dead_zone(offset: f32) -> f32 {
    offset - offset.clamp(-DRAG_THRESHOLD, DRAG_THRESHOLD)
}

/// The steps a click takes toward the pointer, none on the marker itself.
#[must_use]
pub fn click_step(marker: f32, at: f32, stride: Stride) -> i16 {
    match at.partial_cmp(&marker) {
        Some(std::cmp::Ordering::Greater) => stride.steps(),
        Some(std::cmp::Ordering::Less) => -stride.steps(),
        Some(std::cmp::Ordering::Equal) | None => 0,
    }
}

/// The value on the scale nearest `raw`, the lowest for `NaN`.
#[must_use]
pub fn settle<T: Ranged>(raw: f32) -> T {
    T::clamped(whole(raw, T::MIN.into(), T::MAX.into()).into())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped to two i16 ends first"
)]
fn whole(raw: f32, min: i16, max: i16) -> i16 {
    if raw.is_nan() {
        return min;
    }
    raw.round().clamp(f32::from(min), f32::from(max)) as i16
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    Notches(f32),
    Points(f32),
}

impl Scroll {
    #[must_use]
    pub fn from_delta(delta: ScrollDelta) -> Self {
        let dominant = |x: f32, y: f32| if x.abs() > y.abs() { x } else { -y };
        match delta {
            ScrollDelta::Lines(lines) => Self::Notches(dominant(lines.x, lines.y)),
            ScrollDelta::Pixels(points) => {
                Self::Points(dominant(f32::from(points.x), f32::from(points.y)))
            }
        }
    }
}

/// Turns scrolling into whole steps and ignores the momentum after the fingers lift.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollSteps {
    carried: f32,
    /// When the last event of a trackpad's momentum came, `None` while fingers are down.
    coasting: Option<Instant>,
}

impl ScrollSteps {
    pub fn feed(&mut self, scroll: Scroll, phase: TouchPhase, now: Instant) -> i16 {
        if phase == TouchPhase::Started {
            *self = Self::default();
        }
        let steps = match scroll {
            Scroll::Notches(notches) => {
                self.carried = 0.;
                notch_steps(notches)
            }
            Scroll::Points(_) if phase == TouchPhase::Moved && self.coasts(now) => 0,
            Scroll::Points(_) if phase == TouchPhase::Cancelled => 0,
            Scroll::Points(points) => self.spend(points),
        };
        match phase {
            TouchPhase::Ended => {
                self.carried = 0.;
                self.coasting = Some(now);
            }
            TouchPhase::Cancelled => self.carried = 0.,
            TouchPhase::Started | TouchPhase::Moved => {}
        }
        steps
    }

    fn coasts(&mut self, now: Instant) -> bool {
        self.coasting = self
            .coasting
            .filter(|last| now.saturating_duration_since(*last) < MOMENTUM_GAP)
            .map(|_| now);
        self.coasting.is_some()
    }

    fn spend(&mut self, points: f32) -> i16 {
        let total = self.carried + points;
        let steps = (total / SCROLL_POINTS_PER_STEP).trunc();
        self.carried = steps.mul_add(-SCROLL_POINTS_PER_STEP, total);
        whole(steps, i16::MIN, i16::MAX)
    }
}

fn notch_steps(notches: f32) -> i16 {
    if notches == 0. || notches.is_nan() {
        return 0;
    }
    let steps = whole(notches.abs().max(1.), 1, i16::MAX);
    if notches < 0. { -steps } else { steps }
}

#[cfg(test)]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the properties draw small numbers"
)]
mod tests {
    use super::{
        Precision::{Coarse, Fine},
        *,
    };
    use gpui::{point, px};
    use proptest::prelude::*;
    use rstest::rstest;
    use sone_units::Volume;

    fn drag_through(rate: f32, path: &[(f32, Precision)]) -> Vec<Motion> {
        let mut drag = Drag::press(100., 40., rate, Coarse);
        path.iter()
            .map(|&(at, precision)| drag.motion(at, precision))
            .collect()
    }

    #[rstest]
    #[case::inside_right(&[(102.9, Coarse)], Motion::Still)]
    #[case::inside_left(&[(97.1, Coarse)], Motion::Still)]
    #[case::on_the_threshold(&[(103., Coarse)], Motion::Still)]
    #[case::past_right(&[(104., Coarse)], Motion::Begin(41.))]
    #[case::past_left(&[(95., Coarse)], Motion::Begin(38.))]
    #[case::then_moves(&[(104., Coarse), (110., Coarse)], Motion::Move(47.))]
    #[case::fine_from_the_start(&[(107., Fine)], Motion::Begin(41.))]
    fn drag_reports_the_last_motion(#[case] path: &[(f32, Precision)], #[case] expected: Motion) {
        assert_eq!(drag_through(1., path).last().copied(), Some(expected));
    }

    #[rstest]
    fn released_inside_the_threshold_is_a_click() {
        let mut drag = Drag::press(10., 0., 1., Coarse);
        drag.motion(12., Coarse);
        assert!(!drag.began());
        drag.motion(14., Coarse);
        assert!(drag.began());
    }

    #[rstest]
    #[case::marker_left(10., 20., Stride::One, 1)]
    #[case::marker_right(30., 20., Stride::One, -1)]
    #[case::big(10., 20., Stride::Five, 5)]
    #[case::big_left(30., 20., Stride::Five, -5)]
    #[case::on_the_marker(20., 20., Stride::One, 0)]
    #[case::nan(20., f32::NAN, Stride::One, 0)]
    fn click_steps_toward_the_pointer(
        #[case] marker: f32,
        #[case] at: f32,
        #[case] stride: Stride,
        #[case] expected: i16,
    ) {
        assert_eq!(click_step(marker, at, stride), expected);
    }

    #[rstest]
    #[case::rounds(40.5, 41)]
    #[case::rounds_down(40.49, 40)]
    #[case::clamps_high(140., 100)]
    #[case::clamps_low(-3., 0)]
    #[case::nan(f32::NAN, 0)]
    fn settles_into_the_range(#[case] raw: f32, #[case] expected: u8) {
        assert_eq!(settle::<Volume>(raw).into_inner(), expected);
    }

    #[rstest]
    #[case::wheel_up(ScrollDelta::Lines(point(0., -1.)), Scroll::Notches(1.))]
    #[case::wheel_down(ScrollDelta::Lines(point(0., 2.)), Scroll::Notches(-2.))]
    #[case::trackpad_up(ScrollDelta::Pixels(point(px(1.), px(-6.))), Scroll::Points(6.))]
    #[case::trackpad_right(ScrollDelta::Pixels(point(px(9.), px(2.))), Scroll::Points(9.))]
    #[case::trackpad_left(ScrollDelta::Pixels(point(px(-9.), px(2.))), Scroll::Points(-9.))]
    fn scroll_follows_the_dominant_axis(#[case] delta: ScrollDelta, #[case] expected: Scroll) {
        assert_eq!(Scroll::from_delta(delta), expected);
    }

    #[rstest]
    #[case::one_notch(&[Scroll::Notches(1.)], 1)]
    #[case::small_notch_still_steps(&[Scroll::Notches(-0.1)], -1)]
    #[case::accelerated_notch(&[Scroll::Notches(3.)], 3)]
    #[case::trackpad_under_a_step(&[Scroll::Points(7.)], 0)]
    #[case::trackpad_carries(&[Scroll::Points(5.), Scroll::Points(5.)], 1)]
    #[case::trackpad_back(&[Scroll::Points(-17.)], -2)]
    fn scroll_steps_sum(#[case] events: &[Scroll], #[case] expected: i16) {
        let mut trackpad = Trackpad::new();
        let total: i16 = events
            .iter()
            .map(|&scroll| trackpad.feed(scroll, TouchPhase::Moved))
            .sum();
        assert_eq!(total, expected);
    }

    const MOMENTUM: [f32; 14] = [
        40., 34., 28., 23., 19., 15., 12., 9., 7., 5., 4., 3., 2., 1.,
    ];
    const FRAME: Duration = Duration::from_millis(16);
    const MS: Duration = Duration::from_millis(1);

    struct Trackpad {
        steps: ScrollSteps,
        clock: Instant,
    }

    impl Trackpad {
        fn new() -> Self {
            Self {
                steps: ScrollSteps::default(),
                clock: Instant::now(),
            }
        }

        fn wait(&mut self, gap: Duration) {
            self.clock += gap.saturating_sub(FRAME);
        }

        fn feed(&mut self, scroll: Scroll, phase: TouchPhase) -> i16 {
            self.clock += FRAME;
            self.steps.feed(scroll, phase, self.clock)
        }

        fn flick(&mut self) -> (i16, i16) {
            let fingers = self.feed(Scroll::Points(10.), TouchPhase::Started)
                + (0..3)
                    .map(|_| self.feed(Scroll::Points(8.), TouchPhase::Moved))
                    .sum::<i16>()
                + self.feed(Scroll::Points(0.), TouchPhase::Ended);
            let tail = MOMENTUM
                .iter()
                .map(|&d| self.feed(Scroll::Points(d), TouchPhase::Moved))
                .sum();
            (fingers, tail)
        }
    }

    #[rstest]
    fn momentum_after_the_fingers_lift_makes_no_steps() {
        assert_eq!(Trackpad::new().flick(), (4, 0));
    }

    #[rstest]
    #[case::next_gesture(FRAME, Scroll::Points(17.), TouchPhase::Started, 2)]
    #[case::wheel(FRAME, Scroll::Notches(1.), TouchPhase::Moved, 1)]
    #[case::still_coasting(MOMENTUM_GAP.saturating_sub(MS), Scroll::Points(17.), TouchPhase::Moved, 0)]
    #[case::quiet_for_the_gap(MOMENTUM_GAP, Scroll::Points(17.), TouchPhase::Moved, 2)]
    fn after_a_flick(
        #[case] gap: Duration,
        #[case] scroll: Scroll,
        #[case] phase: TouchPhase,
        #[case] expected: i16,
    ) {
        let mut trackpad = Trackpad::new();
        trackpad.flick();
        trackpad.wait(gap);
        assert_eq!(trackpad.feed(scroll, phase), expected);
    }

    #[rstest]
    fn an_ended_gesture_drops_the_carry() {
        let mut trackpad = Trackpad::new();
        trackpad.feed(Scroll::Points(7.), TouchPhase::Started);
        trackpad.feed(Scroll::Points(0.), TouchPhase::Ended);
        trackpad.wait(MOMENTUM_GAP);
        assert_eq!(trackpad.feed(Scroll::Points(2.), TouchPhase::Moved), 0);
        assert!((trackpad.steps.carried - 2.).abs() < 1e-6);
    }

    #[rstest]
    fn a_new_gesture_drops_the_carry() {
        let mut trackpad = Trackpad::new();
        trackpad.feed(Scroll::Points(7.), TouchPhase::Moved);
        assert_eq!(trackpad.feed(Scroll::Points(2.), TouchPhase::Started), 0);
    }

    fn precision() -> impl Strategy<Value = Precision> {
        prop_oneof![Just(Coarse), Just(Fine)]
    }

    fn path() -> impl Strategy<Value = Vec<(f32, Precision)>> {
        prop::collection::vec((-400f32..400., precision()), 1..40)
    }

    proptest! {
        #[test]
        fn still_inside_the_threshold(at in -3f32..=3., precision in precision(), rate in 0.01f32..10.) {
            let mut drag = Drag::press(0., 50., rate, precision);
            prop_assert_eq!(drag.motion(at, precision), Motion::Still);
        }

        #[test]
        fn drag_is_continuous(path in path(), rate in 0.01f32..4.) {
            let mut drag = Drag::press(0., 50., rate, Coarse);
            let mut last = (0f32, 50f32);
            for (at, precision) in path {
                let from = last.0;
                let steps = ((at - from).abs() / 0.5).ceil().max(1.);
                for i in 1..=steps as u32 {
                    let x = (at - from).mul_add(i as f32 / steps, from);
                    let value = match drag.motion(x, precision) {
                        Motion::Still => 50.,
                        Motion::Begin(v) | Motion::Move(v) => v,
                    };
                    let bound = 0.5_f32.mul_add(rate, 1e-3);
                    prop_assert!((value - last.1).abs() <= bound,
                        "value jumped from {} to {} at x {}", last.1, value, x);
                    last = (x, value);
                }
            }
        }

        #[test]
        fn returning_to_the_press_restores_the_value(to in -400f32..400., precision in precision(), rate in 0.01f32..4.) {
            let mut drag = Drag::press(0., 50., rate, precision);
            drag.motion(to, precision);
            let back = match drag.motion(0., precision) {
                Motion::Still => 50.,
                Motion::Begin(v) | Motion::Move(v) => v,
            };
            prop_assert!((back - 50.).abs() < 1e-3, "came back to {}", back);
        }

        #[test]
        fn fine_is_a_quarter(to in 3.5f32..400., rate in 0.01f32..4.) {
            let plain = Drag::press(0., 0., rate, Coarse).motion(to, Coarse);
            let fine = Drag::press(0., 0., rate, Fine).motion(to, Fine);
            let (Motion::Begin(plain), Motion::Begin(fine)) = (plain, fine) else {
                return Err(TestCaseError::fail("a press past the threshold must begin"));
            };
            prop_assert!(plain.mul_add(-FINE, fine).abs() < 1e-3);
        }

        #[test]
        fn scroll_keeps_all_travel(deltas in prop::collection::vec(-40f32..40., 1..60)) {
            let mut trackpad = Trackpad::new();
            let made: i32 = deltas.iter()
                .map(|&d| i32::from(trackpad.feed(Scroll::Points(d), TouchPhase::Moved)))
                .sum();
            let travel: f32 = deltas.iter().sum();
            let accounted = (made as f32).mul_add(SCROLL_POINTS_PER_STEP, trackpad.steps.carried);
            prop_assert!((accounted - travel).abs() < 1e-2, "{} != {}", accounted, travel);
            prop_assert!(trackpad.steps.carried.abs() < SCROLL_POINTS_PER_STEP);
        }
    }
}
