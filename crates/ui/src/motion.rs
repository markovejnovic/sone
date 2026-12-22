//! Change over time without idle frames (design.md section 10).
//!
//! dial draws nothing while idle, so every moving thing asks for exactly the frames it needs. A
//! [`Watch`] notices when a drawn value changes and reports how far its transition has run,
//! requesting animation frames only until it ends. [`wake_at`] re-renders once at a given
//! instant, for flashes that change a few times a second rather than every frame.
//!
//! Time is GPUI's clock ([`now`]): the system clock in the app, the test clock in tests, so
//! transitions and flashes can be tested without waiting.
//!
//! Both keep their memory in `window.use_keyed_state` under the caller's element id, so the
//! caller must draw them in every frame it wants them to live (GPUI drops keyed state an element
//! skips for a frame). A watch starts only when its value changes after the first frame it was
//! drawn in: nothing animates in on launch. Under `cx.reduce_motion()` transitions are over at
//! once and flashes hold still.

use std::time::{Duration, Instant};

use gpui::{App, ElementId, SharedString, Task, Window};

/// A drawn value and its latest change.
#[derive(Clone, Debug, PartialEq)]
pub struct Watch<T> {
    /// The value before the latest change (the current one if it never changed).
    pub from: T,
    pub to: T,
    /// When the latest change was seen, if it changed after its first frame.
    pub since: Option<Instant>,
}

impl<T> Watch<T> {
    /// How far a `duration` transition from `from` to `to` has run, `0..=1`; asks for the next
    /// frame while it runs.
    pub fn progress(&self, duration: Duration, window: &Window, cx: &App) -> f32 {
        let Some(since) = self.since else { return 1. };
        if cx.reduce_motion() || duration.is_zero() {
            return 1.;
        }
        let t = now(cx).saturating_duration_since(since).as_secs_f32() / duration.as_secs_f32();
        if t >= 1. {
            return 1.;
        }
        window.request_animation_frame();
        t
    }
}

/// Watches `value` drawn by the element `id`, noting each change.
pub fn watch<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    value: T,
    window: &mut Window,
    cx: &mut App,
) -> Watch<T> {
    let state = window.use_keyed_state(id, cx, |_, _| Watch {
        from: value.clone(),
        to: value.clone(),
        since: None,
    });
    if state.read(cx).to != value {
        let changed = now(cx);
        state.update(cx, |watch, _| {
            watch.from = std::mem::replace(&mut watch.to, value);
            watch.since = Some(changed);
        });
    }
    state.read(cx).clone()
}

/// A scheduled re-render.
struct Alarm {
    at: Instant,
    _wake: Task<()>,
}

/// Re-renders the current view at `at`, unless a re-render is already due by then.
///
/// The alarm lives in keyed state under `id`: call this in every frame that still needs one.
pub fn wake_at(id: impl Into<ElementId>, at: Instant, window: &mut Window, cx: &mut App) {
    let slot = window.use_keyed_state(id, cx, |_, _| None::<Alarm>);
    let clock = cx.background_executor().clone();
    let soon = clock.now();
    let due_sooner = slot
        .read(cx)
        .as_ref()
        .is_some_and(|alarm| alarm.at > soon && alarm.at <= at);
    if due_sooner {
        return;
    }
    let view = window.current_view();
    let wake = window.spawn(cx, async move |cx| {
        // A timer can fire early; a render before `at` would draw the same frame again.
        loop {
            let wait = at.saturating_duration_since(clock.now());
            if wait.is_zero() {
                break;
            }
            clock.timer(wait).await;
        }
        cx.update(|_, cx| cx.notify(view)).ok();
    });
    slot.update(cx, |slot, _| *slot = Some(Alarm { at, _wake: wake }));
}

/// The time now on GPUI's clock: the system clock in the app, the test clock in tests.
#[must_use]
pub fn now(cx: &App) -> Instant {
    cx.background_executor().now()
}

/// The id of `part` inside the element `id`, for keyed state that must not collide with the
/// element's own.
#[must_use]
pub fn child_id(id: &ElementId, part: &'static str) -> ElementId {
    ElementId::NamedChild(id.clone().into(), SharedString::new_static(part))
}

/// Fast start, gentle stop: `1 - (1 - t)³`.
#[must_use]
pub fn ease_out(t: f32) -> f32 {
    let rest = 1. - t.clamp(0., 1.);
    rest.mul_add(-rest * rest, 1.)
}

/// `a` moved `t` of the way to `b`.
#[must_use]
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    (b - a).mul_add(t, a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::start(0., 0.)]
    #[case::end(1., 1.)]
    #[case::half(0.5, 0.875)]
    #[case::before(-1., 0.)]
    #[case::after(2., 1.)]
    fn ease_out_starts_fast_and_lands(#[case] t: f32, #[case] expected: f32) {
        assert!((ease_out(t) - expected).abs() < 1e-6, "{}", ease_out(t));
    }
}
