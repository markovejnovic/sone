use std::time::{Duration, Instant};

use gpui::{App, ElementId, SharedString, Task, Window};

/// How long a fader or ruler takes to reach a value that changed elsewhere.
pub(crate) const VALUE_EASE: Duration = Duration::from_millis(100);
/// How long after input a value keeps jumping instead of easing, so it stays under the pointer.
pub(crate) const QUIET_AFTER_INPUT: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq)]
pub struct Watch<T> {
    pub from: T,
    pub to: T,
    pub since: Option<Instant>,
}

impl<T> Watch<T> {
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

struct Alarm {
    at: Instant,
    _wake: Task<()>,
}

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

#[must_use]
pub fn now(cx: &App) -> Instant {
    cx.background_executor().now()
}

#[must_use]
pub fn child_id(id: &ElementId, part: &'static str) -> ElementId {
    ElementId::NamedChild(id.clone().into(), SharedString::new_static(part))
}

#[must_use]
pub fn ease_out(t: f32) -> f32 {
    simple_easing::cubic_out(t.clamp(0., 1.))
}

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
