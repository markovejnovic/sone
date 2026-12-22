//! The feel of every pointer control, as pure maths over plain values (design.md sections 5.6
//! and 9).
//!
//! Faders, the display ruler and the volume numeral are relative: a press changes nothing until
//! the pointer has travelled [`DRAG_THRESHOLD`] along the control's axis, then the value follows
//! the travel at the control's rate (a quarter of it while ⌥ is held). A press released without
//! travel is a click, which steps toward the pointer ([`click_step`]). Scrolling steps once per
//! wheel notch and once per [`SCROLL_POINTS_PER_STEP`] of trackpad travel ([`ScrollSteps`]); the
//! momentum macOS keeps sending after the fingers lift is not travel.
//! The `-` and `+` keys fire on press and repeat while held ([`repeat_at`], [`hold_step`]).
//!
//! The laws the tests hold these to:
//! - a drag reports nothing until it passes the threshold, and is continuous after it: no jump
//!   at the threshold, none when ⌥ is pressed or released mid-drag;
//! - travelling back to the press point returns the value to where it started (without ⌥ changes);
//! - fine travel moves the value [`FINE`] as far as plain travel;
//! - scroll steps never lose or invent travel: what is not yet a step is carried, and is always
//!   less than one step;
//! - trackpad travel after a gesture ends steps nothing until the next gesture starts or the
//!   momentum has been quiet for [`MOMENTUM_GAP`].

use std::time::{Duration, Instant};

use gpui::{ScrollDelta, TouchPhase};

/// Pointer travel, in points along the control's axis, before a press becomes a drag.
pub const DRAG_THRESHOLD: f32 = 3.;
/// The share of the travel that counts while ⌥ is held.
pub const FINE: f32 = 0.25;
/// Trackpad travel, in points, per scroll step.
pub const SCROLL_POINTS_PER_STEP: f32 = 8.;
/// How long trackpad travel after a gesture ends must pause before it counts again.
///
/// macOS sends momentum every display frame (8-17 ms), so this covers a stalled main thread; a
/// precise scroller without gesture phases is ignored for at most this long after a flick.
pub const MOMENTUM_GAP: Duration = Duration::from_millis(250);

/// A press on a relative control, turning into a drag once it passes [`DRAG_THRESHOLD`].
///
/// Positions are along the control's axis, growing toward larger values: x for faders and the
/// ruler, -y for the numeral (up is louder).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    /// Where the press landed.
    press: f32,
    /// Value units per point of plain travel.
    rate: f32,
    /// The effective travel and the value they were last re-anchored at (press, or a ⌥ change).
    anchor_travel: f32,
    anchor_value: f32,
    /// The effective travel at the previous move: where a ⌥ change took effect.
    last_travel: f32,
    fine: bool,
    began: bool,
}

/// What a pointer move does to a [`Drag`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// Still inside the threshold: nothing changes.
    Still,
    /// The press just became a drag; the value is where it now stands.
    Begin(f32),
    /// The drag moved the value here.
    Move(f32),
}

impl Drag {
    /// A press at `at` on a control showing `value`, moving `rate` units per point; `fine` is ⌥.
    #[must_use]
    pub const fn press(at: f32, value: f32, rate: f32, fine: bool) -> Self {
        Self {
            press: at,
            rate,
            anchor_travel: 0.,
            anchor_value: value,
            last_travel: 0.,
            fine,
            began: false,
        }
    }

    /// Whether the press has become a drag; a press released before that is a click.
    #[must_use]
    pub const fn began(&self) -> bool {
        self.began
    }

    /// Moves the pointer to `at`, with ⌥ held or not; the value is unrounded and unclamped.
    pub fn motion(&mut self, at: f32, fine: bool) -> Motion {
        let travel = dead_zone(at - self.press);
        if fine != self.fine {
            // ⌥ changed somewhere between the last move and this one; count it from the last.
            self.anchor_value = self.value_at(self.last_travel);
            self.anchor_travel = self.last_travel;
            self.fine = fine;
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
        let speed = if self.fine { FINE } else { 1. };
        (travel - self.anchor_travel).mul_add(self.rate * speed, self.anchor_value)
    }
}

/// Travel beyond the threshold, signed; zero inside it.
fn dead_zone(offset: f32) -> f32 {
    offset - offset.clamp(-DRAG_THRESHOLD, DRAG_THRESHOLD)
}

/// The step a click makes on a control whose value sits at `marker`: toward the click at `at`,
/// 5 with ⇧ (`big`), else 1; 0 for a click right on the marker.
#[must_use]
pub fn click_step(marker: f32, at: f32, big: bool) -> i16 {
    let size = if big { 5 } else { 1 };
    match at.partial_cmp(&marker) {
        Some(std::cmp::Ordering::Greater) => size,
        Some(std::cmp::Ordering::Less) => -size,
        Some(std::cmp::Ordering::Equal) | None => 0,
    }
}

/// The value nearest `raw` within `min..=max`.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    reason = "clamped to an i16 range before the cast"
)]
pub fn settle(raw: f32, min: i16, max: i16) -> i16 {
    if raw.is_nan() {
        return min;
    }
    raw.round().clamp(f32::from(min), f32::from(max)) as i16
}

/// One scroll event, in the control's direction: positive is louder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    /// A wheel, in notches (lines).
    Notches(f32),
    /// A trackpad or a precise mouse, in points.
    Points(f32),
}

impl Scroll {
    /// The scroll a GPUI event makes, along its dominant axis.
    ///
    /// macOS scrolls naturally by default: fingers or wheel moving up report a negative y, moving
    /// right a positive x. Up and right are louder.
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

/// Scroll travel turned into whole steps, carrying what is not yet a step.
///
/// GPUI reports the momentum after a trackpad gesture as plain moves (macOS phase `None` maps to
/// [`TouchPhase::Moved`]), so trackpad travel after a gesture ends is ignored as momentum.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollSteps {
    /// Trackpad travel not yet spent, always under one step.
    carried: f32,
    /// Set when a gesture ends, while its momentum may still be arriving.
    coast: Option<Coast>,
}

/// The momentum after a gesture ended.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Coast {
    /// The latest event of the tail, if the caller has a clock.
    last: Option<Instant>,
}

impl ScrollSteps {
    /// The steps one event makes; a gesture that starts (`phase`) drops the old carry.
    ///
    /// Equivalent to [`Self::feed_at`] without a clock: trackpad travel after a gesture ends
    /// counts again only when the next one starts.
    pub fn feed(&mut self, scroll: Scroll, phase: TouchPhase) -> i16 {
        self.step(scroll, phase, None)
    }

    /// The steps one event at `now` makes; travel after a gesture ends is momentum until the next
    /// gesture starts or the events pause for [`MOMENTUM_GAP`].
    pub fn feed_at(&mut self, scroll: Scroll, phase: TouchPhase, now: Instant) -> i16 {
        self.step(scroll, phase, Some(now))
    }

    fn step(&mut self, scroll: Scroll, phase: TouchPhase, now: Option<Instant>) -> i16 {
        if phase == TouchPhase::Started {
            self.carried = 0.;
            self.coast = None;
        }
        let steps = match scroll {
            Scroll::Notches(notches) => {
                self.carried = 0.;
                notch_steps(notches)
            }
            Scroll::Points(_) if phase == TouchPhase::Moved && self.coasting(now) => 0,
            Scroll::Points(_) if phase == TouchPhase::Cancelled => 0,
            Scroll::Points(points) => self.spend(points),
        };
        match phase {
            TouchPhase::Ended => {
                self.carried = 0.;
                self.coast = Some(Coast { last: now });
            }
            TouchPhase::Cancelled => self.carried = 0.,
            TouchPhase::Started | TouchPhase::Moved => {}
        }
        steps
    }

    /// Whether a move at `now` belongs to the momentum of a gesture that ended.
    fn coasting(&mut self, now: Option<Instant>) -> bool {
        let Some(coast) = &mut self.coast else {
            return false;
        };
        let quiet = coast
            .last
            .zip(now)
            .is_some_and(|(last, now)| now.saturating_duration_since(last) >= MOMENTUM_GAP);
        if quiet {
            self.coast = None;
            return false;
        }
        coast.last = now.or(coast.last);
        true
    }

    fn spend(&mut self, points: f32) -> i16 {
        let total = self.carried + points;
        let steps = (total / SCROLL_POINTS_PER_STEP).trunc();
        self.carried = steps.mul_add(-SCROLL_POINTS_PER_STEP, total);
        settle(steps, i16::MIN, i16::MAX)
    }

    /// Travel carried toward the next step, in points.
    #[must_use]
    pub const fn carried(&self) -> f32 {
        self.carried
    }
}

/// A wheel event steps at least once, and more when macOS accelerates it.
fn notch_steps(notches: f32) -> i16 {
    if notches == 0. || notches.is_nan() {
        return 0;
    }
    let steps = settle(notches.abs().max(1.), 1, i16::MAX);
    if notches < 0. { -steps } else { steps }
}

/// The first repeat of a held `-` or `+`, after the press.
pub const REPEAT_AFTER: Duration = Duration::from_millis(400);
/// The time between repeats.
pub const REPEAT_EVERY: Duration = Duration::from_millis(80);
/// Held this long, each repeat steps twice as far.
pub const REPEAT_FASTER_AFTER: Duration = Duration::from_millis(1500);

/// When repeat `n` (from 0) of a held key fires, measured from the press.
#[must_use]
pub const fn repeat_at(n: u32) -> Duration {
    REPEAT_AFTER.saturating_add(REPEAT_EVERY.saturating_mul(n))
}

/// The step of a press or repeat fired `held` after the press: 5 with ⇧ (`big`), else 1, and 2
/// once held [`REPEAT_FASTER_AFTER`].
#[must_use]
pub fn hold_step(held: Duration, big: bool) -> i16 {
    match (big, held >= REPEAT_FASTER_AFTER) {
        (true, _) => 5,
        (false, true) => 2,
        (false, false) => 1,
    }
}

#[cfg(test)]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "test arithmetic on small, positive step counts"
)]
mod tests {
    use super::*;
    use gpui::{point, px};
    use proptest::prelude::*;
    use rstest::rstest;

    /// Moves a fresh drag through `path`, returning what each move reported.
    fn drag_through(rate: f32, path: &[(f32, bool)]) -> Vec<Motion> {
        let mut drag = Drag::press(100., 40., rate, false);
        path.iter()
            .map(|&(at, fine)| drag.motion(at, fine))
            .collect()
    }

    #[rstest]
    #[case::inside_right(&[(102.9, false)], Motion::Still)]
    #[case::inside_left(&[(97.1, false)], Motion::Still)]
    #[case::on_the_threshold(&[(103., false)], Motion::Still)]
    #[case::past_right(&[(104., false)], Motion::Begin(41.))]
    #[case::past_left(&[(95., false)], Motion::Begin(38.))]
    #[case::then_moves(&[(104., false), (110., false)], Motion::Move(47.))]
    #[case::fine_from_the_start(&[(107., true)], Motion::Begin(41.))]
    fn drag_reports_the_last_motion(#[case] path: &[(f32, bool)], #[case] expected: Motion) {
        assert_eq!(drag_through(1., path).last().copied(), Some(expected));
    }

    #[test]
    fn released_inside_the_threshold_is_a_click() {
        let mut drag = Drag::press(10., 0., 1., false);
        drag.motion(12., false);
        assert!(!drag.began());
        drag.motion(14., false);
        assert!(drag.began());
    }

    #[rstest]
    #[case::marker_left(10., 20., false, 1)]
    #[case::marker_right(30., 20., false, -1)]
    #[case::big(10., 20., true, 5)]
    #[case::big_left(30., 20., true, -5)]
    #[case::on_the_marker(20., 20., false, 0)]
    #[case::nan(20., f32::NAN, false, 0)]
    fn click_steps_toward_the_pointer(
        #[case] marker: f32,
        #[case] at: f32,
        #[case] big: bool,
        #[case] expected: i16,
    ) {
        assert_eq!(click_step(marker, at, big), expected);
    }

    #[rstest]
    #[case::rounds(40.5, 41)]
    #[case::rounds_down(40.49, 40)]
    #[case::clamps_high(140., 100)]
    #[case::clamps_low(-3., 0)]
    #[case::nan(f32::NAN, 0)]
    fn settles_into_the_range(#[case] raw: f32, #[case] expected: i16) {
        assert_eq!(settle(raw, 0, 100), expected);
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
        let mut steps = ScrollSteps::default();
        let total: i16 = events
            .iter()
            .map(|&scroll| steps.feed(scroll, TouchPhase::Moved))
            .sum();
        assert_eq!(total, expected);
    }

    /// The momentum macOS sends once the fingers lift, as GPUI delivers it: plain moves.
    const MOMENTUM: [f32; 14] = [
        40., 34., 28., 23., 19., 15., 12., 9., 7., 5., 4., 3., 2., 1.,
    ];
    /// The time between two events of a gesture: a 60 Hz frame.
    const FRAME: Duration = Duration::from_millis(16);
    const MS: Duration = Duration::from_millis(1);

    /// Scroll events a frame apart, fed with a clock or without one.
    struct Trackpad {
        steps: ScrollSteps,
        clock: Option<Instant>,
    }

    impl Trackpad {
        fn new(clocked: bool) -> Self {
            Self {
                steps: ScrollSteps::default(),
                clock: clocked.then(Instant::now),
            }
        }

        /// Delays the next event to `gap` after the last one.
        fn wait(&mut self, gap: Duration) {
            self.clock = self.clock.map(|now| now + gap.saturating_sub(FRAME));
        }

        fn feed(&mut self, scroll: Scroll, phase: TouchPhase) -> i16 {
            let Some(now) = self.clock.as_mut() else {
                return self.steps.feed(scroll, phase);
            };
            *now += FRAME;
            self.steps.feed_at(scroll, phase, *now)
        }

        /// 34 pt of finger travel, then the momentum tail: the steps each made.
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
    fn momentum_after_the_fingers_lift_makes_no_steps(#[values(false, true)] clocked: bool) {
        assert_eq!(Trackpad::new(clocked).flick(), (4, 0));
    }

    /// After a flick, travel steps again once a new gesture starts or, with a clock, once the
    /// momentum has been quiet for `MOMENTUM_GAP`; a wheel always steps.
    #[rstest]
    #[case::next_gesture(true, FRAME, Scroll::Points(17.), TouchPhase::Started, 2)]
    #[case::next_gesture_unclocked(false, FRAME, Scroll::Points(17.), TouchPhase::Started, 2)]
    #[case::wheel(false, FRAME, Scroll::Notches(1.), TouchPhase::Moved, 1)]
    #[case::still_coasting(true, MOMENTUM_GAP.saturating_sub(MS), Scroll::Points(17.), TouchPhase::Moved, 0)]
    #[case::quiet_for_the_gap(true, MOMENTUM_GAP, Scroll::Points(17.), TouchPhase::Moved, 2)]
    #[case::unclocked_coasts_on(false, 10 * MOMENTUM_GAP, Scroll::Points(17.), TouchPhase::Moved, 0)]
    fn after_a_flick(
        #[case] clocked: bool,
        #[case] gap: Duration,
        #[case] scroll: Scroll,
        #[case] phase: TouchPhase,
        #[case] expected: i16,
    ) {
        let mut trackpad = Trackpad::new(clocked);
        trackpad.flick();
        trackpad.wait(gap);
        assert_eq!(trackpad.feed(scroll, phase), expected);
    }

    /// Fingers that lift mid-step leave nothing behind for the next gesture or a later scroller.
    #[test]
    fn an_ended_gesture_drops_the_carry() {
        let mut trackpad = Trackpad::new(true);
        trackpad.feed(Scroll::Points(7.), TouchPhase::Started);
        trackpad.feed(Scroll::Points(0.), TouchPhase::Ended);
        trackpad.wait(MOMENTUM_GAP);
        assert_eq!(trackpad.feed(Scroll::Points(2.), TouchPhase::Moved), 0);
        assert!((trackpad.steps.carried() - 2.).abs() < 1e-6);
    }

    #[test]
    fn a_new_gesture_drops_the_carry() {
        let mut steps = ScrollSteps::default();
        steps.feed(Scroll::Points(7.), TouchPhase::Moved);
        assert_eq!(steps.feed(Scroll::Points(2.), TouchPhase::Started), 0);
    }

    #[rstest]
    #[case::first(0, 400)]
    #[case::second(1, 480)]
    #[case::fourteenth(13, 1440)]
    fn repeats_fire_after_400_then_every_80(#[case] n: u32, #[case] ms: u64) {
        assert_eq!(repeat_at(n), Duration::from_millis(ms));
    }

    #[rstest]
    #[case::press(0, false, 1)]
    #[case::early_repeat(1499, false, 1)]
    #[case::faster(1500, false, 2)]
    #[case::shift(0, true, 5)]
    #[case::shift_held(2000, true, 5)]
    fn hold_steps_double_after_one_and_a_half_seconds(
        #[case] ms: u64,
        #[case] big: bool,
        #[case] expected: i16,
    ) {
        assert_eq!(hold_step(Duration::from_millis(ms), big), expected);
    }

    /// A pointer path: positions with ⌥ held or not.
    fn path() -> impl Strategy<Value = Vec<(f32, bool)>> {
        prop::collection::vec((-400f32..400., any::<bool>()), 1..40)
    }

    proptest! {
        /// Nothing happens until the pointer leaves the threshold band around the press.
        #[test]
        fn still_inside_the_threshold(at in -3f32..=3., fine: bool, rate in 0.01f32..10.) {
            let mut drag = Drag::press(0., 50., rate, fine);
            prop_assert_eq!(drag.motion(at, fine), Motion::Still);
        }

        /// No jump anywhere: a small pointer step moves the value at most the step times the rate,
        /// including steps across the threshold and ⌥ changes.
        #[test]
        fn drag_is_continuous(path in path(), rate in 0.01f32..4.) {
            let mut drag = Drag::press(0., 50., rate, false);
            let mut last = (0f32, 50f32);
            for (at, fine) in path {
                // Walk to `at` in 0.5 pt steps so continuity is checked at fine grain.
                let from = last.0;
                let steps = ((at - from).abs() / 0.5).ceil().max(1.);
                for i in 1..=steps as u32 {
                    let x = (at - from).mul_add(i as f32 / steps, from);
                    let value = match drag.motion(x, fine) {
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

        /// Coming back to the press point restores the starting value.
        #[test]
        fn returning_to_the_press_restores_the_value(to in -400f32..400., fine: bool, rate in 0.01f32..4.) {
            let mut drag = Drag::press(0., 50., rate, fine);
            drag.motion(to, fine);
            let back = match drag.motion(0., fine) {
                Motion::Still => 50.,
                Motion::Begin(v) | Motion::Move(v) => v,
            };
            prop_assert!((back - 50.).abs() < 1e-3, "came back to {}", back);
        }

        /// ⌥ travel moves a quarter as far as plain travel.
        #[test]
        fn fine_is_a_quarter(to in 3.5f32..400., rate in 0.01f32..4.) {
            let plain = Drag::press(0., 0., rate, false).motion(to, false);
            let fine = Drag::press(0., 0., rate, true).motion(to, true);
            let (Motion::Begin(plain), Motion::Begin(fine)) = (plain, fine) else {
                return Err(TestCaseError::fail("a press past the threshold must begin"));
            };
            prop_assert!(plain.mul_add(-FINE, fine).abs() < 1e-3);
        }

        /// Steps times the step size plus the carry is the whole travel, and the carry stays
        /// under a step.
        #[test]
        fn scroll_keeps_all_travel(deltas in prop::collection::vec(-40f32..40., 1..60)) {
            let mut steps = ScrollSteps::default();
            let made: i32 = deltas.iter()
                .map(|&d| i32::from(steps.feed(Scroll::Points(d), TouchPhase::Moved)))
                .sum();
            let travel: f32 = deltas.iter().sum();
            let accounted = (made as f32).mul_add(SCROLL_POINTS_PER_STEP, steps.carried());
            prop_assert!((accounted - travel).abs() < 1e-2, "{} != {}", accounted, travel);
            prop_assert!(steps.carried().abs() < SCROLL_POINTS_PER_STEP);
        }
    }
}
