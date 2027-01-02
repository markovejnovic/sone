//! Attract the receiving card and let its speaker lean a little farther.
use std::time::{Duration, Instant};

use gpui::{App, Pixels, Point, Window, point, px};
use sone_ui::motion;

use super::{Item, drag::Drag, part};

#[derive(Default, Clone, Copy)]
pub(super) struct Pull {
    pub card: Point<Pixels>,
    pub speaker: Point<Pixels>,
}

fn attraction(item: &Item, i: usize, drag: &Drag) -> Pull {
    if !drag.accepts(i) || drag.target.is_some_and(|other| other != i) || drag.separate {
        return Pull::default();
    }
    let pointer = drag.pointer();
    let bounds = item.at;
    let dx = f32::from(pointer.x - pointer.x.clamp(bounds.left(), bounds.right()));
    let dy = f32::from(pointer.y - pointer.y.clamp(bounds.top(), bounds.bottom()));
    let weight = if drag.target == Some(i) {
        1.
    } else {
        0.43 * (1. - dx.hypot(dy) / 28.).max(0.).powi(2)
    };
    let x = f32::from(pointer.x - bounds.center().x);
    let y = f32::from(pointer.y - bounds.center().y);
    Pull {
        card: point(
            px(12. * (x / 36.).tanh() * weight),
            px(14. * (0.66_f32.mul_add((y / 40.).tanh(), -0.34)) * weight),
        ),
        speaker: point(
            px(11. * (x / 34.).tanh() * weight),
            px(17. * (0.62_f32.mul_add((y / 36.).tanh(), -0.38)) * weight),
        ),
    }
}

#[derive(Default)]
struct Spring {
    last: Option<Instant>,
    offset: Pull,
    speed: Pull,
}

impl Spring {
    fn step(&mut self, now: Instant, target: Pull) -> bool {
        let mut dt = self.last.map_or(Duration::ZERO, |last| {
            now.saturating_duration_since(last)
                .min(Duration::from_millis(50))
        });
        self.last = Some(now);
        // Substep on slow frames to keep both springs stable.
        while !dt.is_zero() {
            let slice = dt.min(Duration::from_micros(6944));
            let h = slice.as_secs_f32();
            let step = |x: &mut Point<Pixels>,
                        v: &mut Point<Pixels>,
                        to: Point<Pixels>,
                        k: f32,
                        damping: f32| {
                *v += ((to - *x) * k - *v * damping) * h;
                *x += *v * h;
            };
            step(
                &mut self.offset.card,
                &mut self.speed.card,
                target.card,
                784.,
                35.,
            );
            step(
                &mut self.offset.speaker,
                &mut self.speed.speaker,
                target.speaker,
                1089.,
                42.,
            );
            dt -= slice;
        }
        let small = |v: Point<Pixels>| v.x.abs() + v.y.abs() < px(0.03);
        if small(self.offset.card - target.card)
            && small(self.offset.speaker - target.speaker)
            && small(self.speed.card * 0.025)
            && small(self.speed.speaker * 0.025)
        {
            self.offset = target;
            self.speed = Pull::default();
            self.last = None;
            return false;
        }
        true
    }
}

pub(super) fn pull(
    item: &Item,
    i: usize,
    drag: Option<&Drag>,
    window: &mut Window,
    cx: &mut App,
) -> Pull {
    let state = window.use_keyed_state(part("spring", &item.room.room), cx, |_, _| {
        Spring::default()
    });
    if cx.reduce_motion() || drag.is_some_and(|drag| drag.source() == &item.room.room) {
        state.update(cx, |spring, _| *spring = Spring::default());
        return Pull::default();
    }
    let target = drag.map_or_else(Pull::default, |drag| attraction(item, i, drag));
    let now = motion::now(cx);
    state.update(cx, |spring, _| {
        if spring.step(now, target) {
            window.request_animation_frame();
        }
        spring.offset
    })
}
