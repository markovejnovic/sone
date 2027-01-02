//! Only the grip starts a drag. Drop tests use the stationary slots, even as the
//! painted cards move toward one another or the pointer leaves the tray.
use std::rc::Rc;

use gpui::{
    App, Bounds, CursorStyle, Entity, HitboxBehavior, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Styled as _, TouchDragEvent, TouchPhase, Window,
    canvas,
};
use sone_kit::vm::{Intent, RoomKey};

use super::Item;
use crate::frame::Emit;

#[derive(Clone, PartialEq)]
pub(super) struct Slot {
    pub room: RoomKey,
    group: Option<RoomKey>,
    pub at: Bounds<Pixels>,
    enabled: bool,
    left: bool,
    right: bool,
}

impl From<&Item<'_>> for Slot {
    fn from(item: &Item<'_>) -> Self {
        Self {
            room: item.room.room.clone(),
            group: item.room.group.clone(),
            at: item.at,
            enabled: !item.room.offline(),
            left: !item.first,
            right: !item.last,
        }
    }
}

impl Slot {
    fn accepts(&self, from: &Self) -> bool {
        self.enabled && self.room != from.room && (self.group.is_none() || self.group != from.group)
    }
}

#[derive(Clone)]
pub struct Drag {
    slots: Rc<[Slot]>,
    from: usize,
    start: Point<Pixels>,
    pub offset: Point<Pixels>,
    pub lifted: bool,
    pub separate: bool,
    pub target: Option<usize>,
}

impl Drag {
    pub fn source(&self) -> &RoomKey {
        &self.slots[self.from].room
    }

    pub fn accepts(&self, i: usize) -> bool {
        self.slots[i].accepts(&self.slots[self.from])
    }

    pub fn pointer(&self) -> Point<Pixels> {
        self.start + self.offset
    }

    fn update(&mut self, at: Point<Pixels>) {
        self.offset = at - self.start;
        let dx = f32::from(self.offset.x);
        let dy = f32::from(self.offset.y);
        self.lifted |= dx.hypot(dy) >= 7.;
        let source = &self.slots[self.from];
        let over = self.slots.iter().position(|slot| slot.at.contains(&at));
        self.target = over.filter(|&i| self.accepts(i));
        // Pull up/down, or out through a free side. Allow a little hand jitter
        // after the link breaks without switching back and forth.
        let outward = (dx < 0. && !source.left) || (dx > 0. && !source.right);
        let distance = if outward { dx.hypot(dy) } else { dy.abs() };
        self.separate = source.group.is_some()
            && over.is_none_or(|i| i == self.from)
            && distance >= if self.separate { 33. } else { 46. };
    }

    fn intent(&self) -> Option<Intent> {
        if !self.lifted {
            return None;
        }
        let room = self.source().clone();
        if self.separate {
            Some(Intent::LeaveRoom(room))
        } else {
            self.target.map(|i| Intent::JoinRoom {
                room,
                to: self.slots[i].room.clone(),
            })
        }
    }
}

pub type State = Entity<Option<Drag>>;

pub fn state(window: &mut Window, cx: &mut App) -> State {
    window.use_keyed_state("room-drag", cx, |window, cx| {
        cx.observe_window_activation(window, |drag: &mut Option<Drag>, window, cx| {
            if !window.is_window_active() && drag.take().is_some() {
                cx.notify();
            }
        })
        .detach();
        None
    })
}

pub fn cancel(state: &State, cx: &mut App) -> bool {
    state.update(cx, |drag, cx| {
        let cancelled = drag.take().is_some();
        if cancelled {
            cx.notify();
        }
        cancelled
    })
}

#[derive(Clone)]
pub(super) struct Input {
    state: State,
    slots: Rc<[Slot]>,
    emit: Emit,
}

impl Input {
    pub fn new(state: &State, items: &[Item], emit: &Emit, cx: &mut App) -> Self {
        let slots: Rc<[Slot]> = items.iter().map(Slot::from).collect();
        // An updated topology or a resize invalidates the original hit map.
        if state
            .read(cx)
            .as_ref()
            .is_some_and(|drag| drag.slots != slots)
        {
            cancel(state, cx);
        }
        Self {
            state: state.clone(),
            slots,
            emit: emit.clone(),
        }
    }

    pub fn enabled(&self, i: usize) -> bool {
        let slot = &self.slots[i];
        slot.enabled && (slot.group.is_some() || self.slots.iter().any(|other| other.accepts(slot)))
    }

    fn begin(&self, from: usize, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
        window.prevent_default();
        cx.stop_propagation();
        self.state.update(cx, |drag, cx| {
            *drag = Some(Drag {
                slots: self.slots.clone(),
                from,
                start: at,
                offset: Point::default(),
                lifted: false,
                separate: false,
                target: None,
            });
            cx.notify();
        });
    }

    fn track(&self, at: Point<Pixels>, end: bool, window: &mut Window, cx: &mut App) {
        let intent = self.state.update(cx, |state, cx| {
            let drag = state.as_mut()?;
            if !end || drag.lifted {
                drag.update(at);
            }
            cx.notify();
            if end { state.take()?.intent() } else { None }
        });
        if let Some(intent) = intent {
            self.emit.send(intent, window, cx);
        }
        cx.stop_propagation();
    }

    pub fn handle(&self, index: usize) -> impl IntoElement + use<> {
        let input = self.clone();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hit, window, cx| {
                let held = input.state.read(cx).is_some();
                window.set_cursor_style(
                    if held {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    },
                    &hit,
                );
                let press = input.clone();
                let origin = input.slots[index].at.origin;
                let mouse = hit.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.button == MouseButton::Left
                        && mouse.is_hovered(window)
                    {
                        press.begin(index, origin + (event.position - bounds.origin), window, cx);
                    }
                });
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.phase == TouchPhase::Started
                        && hit.is_hovered(window)
                    {
                        input.begin(index, origin + (event.position - bounds.origin), window, cx);
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    /// Capture follow-up events anywhere in the window, before sliders or
    /// transport keys can react to a drag passing over them.
    pub fn listener(self) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let origin = bounds.origin;
                let motion = self.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase.capture() && motion.state.read(cx).is_some() {
                        if event.dragging() {
                            motion.track(event.position - origin, false, window, cx);
                        } else {
                            cancel(&motion.state, cx);
                        }
                    }
                });
                let up = self.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase.capture()
                        && event.button == MouseButton::Left
                        && up.state.read(cx).is_some()
                    {
                        up.track(event.position - origin, true, window, cx);
                    }
                });
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase.capture() && self.state.read(cx).is_some() {
                        match event.phase {
                            TouchPhase::Started => {}
                            TouchPhase::Cancelled => {
                                cancel(&self.state, cx);
                            }
                            TouchPhase::Moved | TouchPhase::Ended => self.track(
                                event.position - origin,
                                event.phase == TouchPhase::Ended,
                                window,
                                cx,
                            ),
                        }
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}
