use std::{cell::RefCell, rc::Rc};

use gpui::{
    Bounds, Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    TouchEvent, TouchPhase, VisualTestContext, Window, div, point, px, size,
};
use sone_kit::{
    theme::Theme,
    vm::{Gesture, Intent},
};
use sone_ui::{fader::Fader, ruler::VolumeInput};
use sone_units::{Tone, Volume};

#[derive(Clone, Default)]
struct Sliders(Rc<RefCell<Vec<Intent>>>);

impl Render for Sliders {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let volume = self.0.clone();
        let step = self.0.clone();
        let bass = self.0.clone();
        div()
            .w(px(340.))
            .h(px(200.))
            .child(
                VolumeInput::new("level", Volume::try_new(40).ok())
                    .track(Bounds::new(
                        point(px(10.), px(180.)),
                        size(px(320.), px(4.)),
                    ))
                    .on_volume(move |gesture, _, _| {
                        volume.borrow_mut().push(Intent::Volume(gesture));
                    })
                    .on_step(move |by, _, _| step.borrow_mut().push(Intent::VolumeStep(by))),
            )
            .child(
                Fader::tone("bass", px(218.), Tone::ZERO)
                    .on_change(move |gesture, _, _| bass.borrow_mut().push(Intent::Bass(gesture))),
            )
    }
}

fn swipe(cx: &mut VisualTestContext, y: f32, from: f32, through: f32, to: f32, end: TouchPhase) {
    for (phase, x) in [
        (TouchPhase::Started, from),
        (TouchPhase::Moved, through),
        (end, to),
    ] {
        cx.simulate_event(TouchEvent {
            phase,
            position: point(px(x), px(y)),
            ..TouchEvent::default()
        });
    }
}

#[gpui::test]
fn volume_follows_the_track_through_lift(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::dark()));
    let log = Sliders::default();
    let (_, cx) = cx.add_window_view(|_, _| log.clone());
    swipe(cx, 182., 138., 218., 298., TouchPhase::Ended);
    assert_eq!(
        *log.0.borrow(),
        [
            Intent::Volume(Gesture::Begin),
            Intent::Volume(Gesture::Set(Volume::clamped(65))),
            Intent::Volume(Gesture::Set(Volume::clamped(90))),
            Intent::Volume(Gesture::End),
        ]
    );
}

#[gpui::test]
fn tone_drag_uses_the_groove_and_ignores_cancel_position(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::dark()));
    let log = Sliders::default();
    let (_, cx) = cx.add_window_view(|_, _| log.clone());
    swipe(cx, 26., 109., 59., 0., TouchPhase::Cancelled);
    assert_eq!(
        *log.0.borrow(),
        [
            Intent::Bass(Gesture::Begin),
            Intent::Bass(Gesture::Set(Tone::clamped(-5))),
            Intent::Bass(Gesture::End),
        ]
    );
}
