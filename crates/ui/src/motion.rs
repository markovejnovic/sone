use std::time::{Duration, Instant};

use gpui::{App, Bounds, ElementId, Pixels, SharedString, Task, Window, point, px, size};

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

/// What can be part of the way from one value to another.
pub trait Mix: Copy + PartialEq + 'static {
    #[must_use]
    fn mix(self, to: Self, t: f32) -> Self;
}

impl Mix for Bounds<Pixels> {
    fn mix(self, to: Self, t: f32) -> Self {
        let at = |from: Pixels, to: Pixels| px(mix(f32::from(from), f32::from(to), t));
        Self::new(
            point(
                at(self.origin.x, to.origin.x),
                at(self.origin.y, to.origin.y),
            ),
            size(
                at(self.size.width, to.size.width),
                at(self.size.height, to.size.height),
            ),
        )
    }
}

#[derive(Clone, Copy)]
struct Glide<K, T> {
    stamp: K,
    from: T,
    to: T,
    since: Option<Instant>,
}

impl<K, T: Mix> Glide<K, T> {
    /// How far along the way it is, from `0` to `1`.
    fn progress(&self, duration: Duration, cx: &App) -> f32 {
        match self.since {
            Some(since) if !cx.reduce_motion() => {
                (now(cx).saturating_duration_since(since).as_secs_f32() / duration.as_secs_f32())
                    .min(1.)
            }
            _ => 1.,
        }
    }
}

/// Where something heading for `to` has got to.
///
/// A new `stamp` sends it on from wherever it is, so a change of mind turns it round midway. While
/// the stamp stays the same it is where `to` says, so a window being resized drags nothing.
pub fn glide<K: Clone + PartialEq + 'static, T: Mix>(
    id: impl Into<ElementId>,
    stamp: &K,
    to: T,
    duration: Duration,
    window: &mut Window,
    cx: &mut App,
) -> T {
    let state = window.use_keyed_state(id, cx, |_, _| Glide {
        stamp: stamp.clone(),
        from: to,
        to,
        since: None,
    });
    let mut glide = state.read(cx).clone();
    if glide.stamp != *stamp {
        let t = ease_out(glide.progress(duration, cx));
        glide = Glide {
            stamp: stamp.clone(),
            from: glide.from.mix(glide.to, t),
            to,
            // An immediate placement (e.g. following the pointer) is already
            // finished when a later animation reads the last visible position.
            since: (!duration.is_zero()).then(|| now(cx)),
        };
    } else if glide.to != to {
        glide.to = to;
        glide.since = None;
    }
    let t = glide.progress(duration, cx);
    let at = if t < 1. {
        window.request_animation_frame();
        glide.from.mix(glide.to, ease_out(t))
    } else {
        glide.to
    };
    state.update(cx, |state, _| *state = glide);
    at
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
    use gpui::{Context, IntoElement, Render, TestAppContext, div};
    use rstest::rstest;

    struct Mover {
        stamp: u8,
        x: f32,
        seen: f32,
    }

    impl Render for Mover {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let to = Bounds::new(point(px(self.x), px(0.)), size(px(10.), px(10.)));
            let at = glide(
                "mover",
                &self.stamp,
                to,
                Duration::from_millis(200),
                window,
                cx,
            );
            self.seen = f32::from(at.origin.x);
            div()
        }
    }

    #[gpui::test]
    fn a_glide_turns_round_from_where_it_is(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| Mover {
            stamp: 0,
            x: 0.,
            seen: 0.,
        });
        let go = |cx: &mut gpui::VisualTestContext, stamp: u8, x: f32, ms: u64| {
            view.update(cx, |mover, cx| {
                mover.stamp = stamp;
                mover.x = x;
                cx.notify();
            });
            cx.run_until_parked();
            cx.executor().advance_clock(Duration::from_millis(ms));
            view.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            view.read_with(cx, |mover, _| mover.seen)
        };
        assert_eq!(go(cx, 0, 50., 0), 50., "the same stamp snaps");
        let midway = go(cx, 1, 150., 100);
        assert!(midway > 100. && midway < 150., "{midway}");
        let turned = go(cx, 2, 50., 0);
        assert!((turned - midway).abs() < 0.01, "{turned} from {midway}");
        assert_eq!(go(cx, 2, 50., 300), 50.);
    }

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
