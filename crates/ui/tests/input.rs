//! The controls under real GPUI input: presses, drags, clicks, scrolls, keys and the hold
//! repeat's timer, dispatched through a test window on GPUI's test clock.
//!
//! The pure maths behind them is tested in `gesture`; these tests prove the wiring: that a
//! control turns window events into the right gestures, and nothing else.

use std::{cell::RefCell, rc::Rc, time::Duration};

use dial_kit::{theme::Theme, vm::Gesture};
use dial_ui::{
    fader::{self, Fader},
    gesture::MOMENTUM_GAP,
    key::{Key, Kind},
    ruler::VolumeInput,
};
use gpui::{
    AnyElement, Bounds, Context, FocusHandle, InteractiveElement as _, IntoElement, KeyUpEvent,
    Keystroke, Modifiers, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render,
    ScrollDelta, ScrollEvent, Styled as _, TestAppContext, TouchPhase, VisualTestContext, Window,
    actions, div, point, px, size,
};

actions!(harness, [FocusNext]);

/// What a control reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Report {
    Pressed,
    Held(i16),
    Tone(Gesture<i8>),
    Volume(Gesture<u8>),
    Step(i16),
    Entry,
}

#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<Report>>>);

impl Log {
    fn push(&self, report: Report) {
        self.0.borrow_mut().push(report);
    }

    fn take(&self) -> Vec<Report> {
        std::mem::take(&mut self.0.borrow_mut())
    }
}

type Build = Box<dyn Fn(&Log) -> AnyElement>;

/// One control in a window that holds focus and moves it with Tab.
struct Harness {
    build: Build,
    log: Log,
    focus: FocusHandle,
}

impl Render for Harness {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .child((self.build)(&self.log))
    }
}

/// Opens a window drawing `build`'s control, focused on its root.
fn open(
    cx: &mut TestAppContext,
    build: impl Fn(&Log) -> AnyElement + 'static,
) -> (Log, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.set_global(Theme::dark());
        fader::bind_keys(cx);
        cx.bind_keys([gpui::KeyBinding::new("tab", FocusNext, None)]);
    });
    let log = Log::default();
    let harness_log = log.clone();
    let (_, window) = cx.add_window_view(move |window, cx| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Harness {
            build: Box::new(build),
            log: harness_log,
            focus,
        }
    });
    (log, window)
}

const fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::default()
    }
}

const LEFT: MouseButton = MouseButton::Left;

/// A tone fader at (20, 20), 200 wide: its cap travels 182 pt, so 9.1 pt per step, and at 0
/// its centre is at (120, 44).
fn tone_fader(value: i8, disabled: bool) -> impl Fn(&Log) -> AnyElement {
    move |log| {
        let log = log.clone();
        Fader::tone("tone", px(200.), value)
            .label("BASS")
            .disabled(disabled)
            .on_change(move |gesture, _, _| log.push(Report::Tone(gesture)))
            .absolute()
            .left(px(20.))
            .top(px(20.))
            .into_any_element()
    }
}

#[gpui::test]
fn fader_drags_only_after_three_points(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(0, false));
    cx.simulate_mouse_down(at(120., 44.), LEFT, Modifiers::default());
    cx.simulate_mouse_move(at(122.9, 44.), LEFT, Modifiers::default());
    assert_eq!(log.take(), []);
    // 30 pt of travel, less the 3 pt threshold: 27 / 9.1 = 2.97 steps.
    cx.simulate_mouse_move(at(150., 44.), LEFT, Modifiers::default());
    cx.simulate_mouse_up(at(150., 44.), LEFT, Modifiers::default());
    assert_eq!(
        log.take(),
        [
            Report::Tone(Gesture::Begin),
            Report::Tone(Gesture::Set(3)),
            Report::Tone(Gesture::End)
        ]
    );
}

/// The drag follows the pointer outside the fader and the window, and is clamped to the range.
#[gpui::test]
fn fader_drag_continues_outside_and_clamps(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(0, false));
    cx.simulate_mouse_down(at(120., 44.), LEFT, Modifiers::default());
    cx.simulate_mouse_move(at(900., 400.), LEFT, Modifiers::default());
    cx.simulate_mouse_up(at(900., 400.), LEFT, Modifiers::default());
    assert_eq!(
        log.take(),
        [
            Report::Tone(Gesture::Begin),
            Report::Tone(Gesture::Set(10)),
            Report::Tone(Gesture::End)
        ]
    );
}

#[gpui::test]
fn fader_click_steps_toward_the_click(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(0, false));
    cx.simulate_click(at(60., 44.), Modifiers::default());
    assert_eq!(log.take(), [Report::Tone(Gesture::Set(-1))]);
}

#[gpui::test]
fn fader_shift_click_steps_five(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(0, false));
    cx.simulate_click(at(190., 44.), shift());
    assert_eq!(log.take(), [Report::Tone(Gesture::Set(5))]);
}

#[gpui::test]
fn fader_double_click_resets_to_zero(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(4, false));
    cx.simulate_event(MouseDownEvent {
        position: at(60., 44.),
        modifiers: Modifiers::default(),
        button: LEFT,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(at(60., 44.), LEFT, Modifiers::default());
    assert_eq!(log.take(), [Report::Tone(Gesture::Set(0))]);
}

#[gpui::test]
fn fader_scrolls_a_step_per_notch(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(0, false));
    cx.simulate_mouse_move(at(120., 44.), None, Modifiers::default());
    cx.simulate_event(ScrollEvent {
        position: at(120., 44.),
        delta: ScrollDelta::Lines(point(0., -1.)),
        ..ScrollEvent::default()
    });
    assert_eq!(log.take(), [Report::Tone(Gesture::Set(1))]);
}

/// A trackpad scroll up by `points` at `position`, in `phase`.
fn trackpad(cx: &mut VisualTestContext, position: Point<Pixels>, points: f32, phase: TouchPhase) {
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-points))),
        touch_phase: phase,
        ..ScrollEvent::default()
    });
}

/// A flick at `position`: 34 pt under the fingers, then the momentum macOS sends after they
/// lift, which GPUI reports as plain moves, one frame apart.
fn flick(cx: &mut VisualTestContext, position: Point<Pixels>) {
    const FRAME: Duration = Duration::from_millis(16);
    cx.simulate_mouse_move(position, None, Modifiers::default());
    trackpad(cx, position, 10., TouchPhase::Started);
    for _ in 0..3 {
        trackpad(cx, position, 8., TouchPhase::Moved);
    }
    trackpad(cx, position, 0., TouchPhase::Ended);
    for points in [
        40., 34., 28., 23., 19., 15., 12., 9., 7., 5., 4., 3., 2., 1.,
    ] {
        cx.executor().advance_clock(FRAME);
        trackpad(cx, position, points, TouchPhase::Moved);
    }
}

#[gpui::test]
fn fader_ignores_momentum(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(0, false));
    flick(cx, at(120., 44.));
    assert_eq!(
        log.take(),
        [1, 2, 3, 4].map(|tone| Report::Tone(Gesture::Set(tone)))
    );
}

#[gpui::test]
fn disabled_fader_ignores_input(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(0, true));
    cx.simulate_click(at(60., 44.), Modifiers::default());
    cx.simulate_mouse_down(at(120., 44.), LEFT, Modifiers::default());
    cx.simulate_mouse_move(at(180., 44.), LEFT, Modifiers::default());
    cx.simulate_mouse_up(at(180., 44.), LEFT, Modifiers::default());
    cx.simulate_keystrokes("tab right");
    assert_eq!(log.take(), []);
}

/// Several steps within one frame build on each other, not on the stale value drawn.
#[gpui::test]
fn tabbed_fader_steps_with_the_arrows(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(0, false));
    cx.simulate_keystrokes("right");
    assert_eq!(
        log.take(),
        [],
        "arrows reach a fader only once it has focus"
    );
    cx.simulate_keystrokes("tab right shift-up down");
    assert_eq!(
        log.take(),
        [
            Report::Tone(Gesture::Set(1)),
            Report::Tone(Gesture::Set(6)),
            Report::Tone(Gesture::Set(5))
        ]
    );
}

/// A click never takes keyboard focus, so the arrows stay with the screen after a drag.
#[gpui::test]
fn clicking_a_fader_leaves_the_arrows_alone(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, tone_fader(0, false));
    cx.simulate_click(at(60., 44.), Modifiers::default());
    cx.simulate_keystrokes("right");
    assert_eq!(log.take(), [Report::Tone(Gesture::Set(-1))]);
}

/// A raised key at (20, 20), 68 x 57, logging presses; or a hold key logging steps.
fn key(hold: bool, disabled: bool) -> impl Fn(&Log) -> AnyElement {
    move |log| {
        let log = log.clone();
        let key = Key::new("key", Kind::Raised)
            .legend("KEY")
            .disabled(disabled)
            .absolute()
            .left(px(20.))
            .top(px(20.))
            .w(px(68.))
            .h(px(57.));
        let key = if hold {
            key.on_hold(move |step, _, _| log.push(Report::Held(step)))
        } else {
            key.on_press(move |_, _| log.push(Report::Pressed))
        };
        key.into_any_element()
    }
}

#[gpui::test]
fn key_fires_on_release_inside(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, key(false, false));
    cx.simulate_mouse_down(at(50., 50.), LEFT, Modifiers::default());
    assert_eq!(log.take(), [], "nothing fires on the press");
    cx.simulate_mouse_up(at(50., 50.), LEFT, Modifiers::default());
    assert_eq!(log.take(), [Report::Pressed]);
}

#[gpui::test]
fn dragging_off_a_key_cancels_it(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, key(false, false));
    cx.simulate_mouse_down(at(50., 50.), LEFT, Modifiers::default());
    cx.simulate_mouse_move(at(300., 300.), LEFT, Modifiers::default());
    cx.simulate_mouse_up(at(300., 300.), LEFT, Modifiers::default());
    assert_eq!(log.take(), []);
}

/// A click never takes keyboard focus: Return after it goes to the screen, not the key.
#[gpui::test]
fn clicking_a_key_leaves_focus_alone(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, key(false, false));
    cx.simulate_click(at(50., 50.), Modifiers::default());
    cx.simulate_keystrokes("enter");
    let enter = Keystroke::parse("enter").expect("a valid keystroke");
    cx.simulate_event(KeyUpEvent { keystroke: enter });
    assert_eq!(log.take(), [Report::Pressed]);
}

#[gpui::test]
fn disabled_key_ignores_presses(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, key(false, true));
    cx.simulate_click(at(50., 50.), Modifiers::default());
    cx.simulate_keystrokes("tab enter");
    assert_eq!(log.take(), []);
}

/// Return activates a key only once Tab has given it focus; GPUI clicks on the key-up.
#[gpui::test]
fn return_activates_the_tabbed_key(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, key(false, false));
    cx.simulate_keystrokes("tab enter");
    let enter = Keystroke::parse("enter").expect("a valid keystroke");
    cx.simulate_event(KeyUpEvent { keystroke: enter });
    assert_eq!(log.take(), [Report::Pressed]);
}

/// `-` and `+`: a step on the press, the first repeat after 400 ms, then one every 80 ms, two
/// per step from 1.5 s, and nothing after the release.
#[gpui::test]
fn held_key_repeats_and_speeds_up(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, key(true, false));
    let clock = cx.executor();
    cx.simulate_mouse_down(at(50., 50.), LEFT, Modifiers::default());
    assert_eq!(log.take(), [Report::Held(1)]);
    clock.advance_clock(Duration::from_millis(399));
    assert_eq!(log.take(), []);
    clock.advance_clock(Duration::from_millis(1));
    assert_eq!(log.take(), [Report::Held(1)]);
    clock.advance_clock(Duration::from_millis(80));
    assert_eq!(log.take(), [Report::Held(1)]);
    // Repeats 3 to 14 fire at 560..1440 ms, then 1520 ms is past 1.5 s.
    clock.advance_clock(Duration::from_millis(1040));
    let reports = log.take();
    assert_eq!(reports.len(), 13, "{reports:?}");
    assert_eq!(reports.last(), Some(&Report::Held(2)));
    cx.simulate_mouse_up(at(50., 50.), LEFT, Modifiers::default());
    clock.advance_clock(Duration::from_secs(2));
    assert_eq!(log.take(), []);
}

#[gpui::test]
fn held_shift_steps_five(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, key(true, false));
    cx.simulate_mouse_down(at(50., 50.), LEFT, shift());
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.simulate_mouse_up(at(50., 50.), LEFT, shift());
    assert_eq!(log.take(), [Report::Held(5), Report::Held(5)]);
}

/// A display face 300 x 110 at (0, 0) showing volume 40: the numeral box at (200, 10) 80 x 60,
/// the track at (14, 84) 272 wide (fill end at x 122.8), the ruler zone y 80..110.
fn display() -> impl Fn(&Log) -> AnyElement {
    move |log| {
        let (volume, step, entry) = (log.clone(), log.clone(), log.clone());
        div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(300.))
            .h(px(110.))
            .child(
                VolumeInput::new("display", Some(40))
                    .track(Bounds::new(at(14., 84.), size(px(272.), px(4.))))
                    .numeral(Bounds::new(at(200., 10.), size(px(80.), px(60.))))
                    .on_volume(move |gesture, _, _| volume.push(Report::Volume(gesture)))
                    .on_step(move |by, _, _| step.push(Report::Step(by)))
                    .on_start_entry(move |_, _| entry.push(Report::Entry)),
            )
            .into_any_element()
    }
}

#[gpui::test]
fn numeral_drags_one_step_per_four_points_up(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, display());
    cx.simulate_mouse_down(at(240., 40.), LEFT, Modifiers::default());
    // 23 pt up, less the 3 pt threshold: 20 / 4 = 5 steps.
    cx.simulate_mouse_move(at(240., 17.), LEFT, Modifiers::default());
    cx.simulate_mouse_up(at(240., 17.), LEFT, Modifiers::default());
    assert_eq!(
        log.take(),
        [
            Report::Volume(Gesture::Begin),
            Report::Volume(Gesture::Set(45)),
            Report::Volume(Gesture::End)
        ]
    );
}

#[gpui::test]
fn numeral_double_click_starts_typing(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, display());
    cx.simulate_event(MouseDownEvent {
        position: at(240., 40.),
        modifiers: Modifiers::default(),
        button: LEFT,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(at(240., 40.), LEFT, Modifiers::default());
    assert_eq!(log.take(), [Report::Entry]);
}

#[gpui::test]
fn ruler_drag_follows_the_ruler_scale(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, display());
    cx.simulate_mouse_down(at(122., 95.), LEFT, Modifiers::default());
    // 57.4 pt right, less 3: 54.4 pt at 100 / 272 per pt = 20 steps.
    cx.simulate_mouse_move(at(179.4, 95.), LEFT, Modifiers::default());
    cx.simulate_mouse_up(at(179.4, 95.), LEFT, Modifiers::default());
    assert_eq!(
        log.take(),
        [
            Report::Volume(Gesture::Begin),
            Report::Volume(Gesture::Set(60)),
            Report::Volume(Gesture::End)
        ]
    );
}

#[gpui::test]
fn ruler_click_steps_toward_the_pointer(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, display());
    cx.simulate_click(at(40., 100.), Modifiers::default());
    cx.simulate_click(at(250., 100.), shift());
    assert_eq!(log.take(), [Report::Step(-1), Report::Step(5)]);
}

/// Only the fingers' travel steps the volume; the momentum after they lift does not, until it
/// has been quiet for `MOMENTUM_GAP`.
#[gpui::test]
fn display_ignores_momentum(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, display());
    flick(cx, at(60., 40.));
    assert_eq!(log.take(), [Report::Step(1); 4]);
    cx.executor().advance_clock(MOMENTUM_GAP);
    trackpad(cx, at(60., 40.), 17., TouchPhase::Moved);
    assert_eq!(log.take(), [Report::Step(2)]);
}

/// Above the ruler zone and off the numeral, a press does nothing; a scroll anywhere steps.
#[gpui::test]
fn display_scrolls_anywhere(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, display());
    cx.simulate_click(at(60., 40.), Modifiers::default());
    cx.simulate_mouse_move(at(60., 40.), None, Modifiers::default());
    cx.simulate_event(ScrollEvent {
        position: at(60., 40.),
        delta: ScrollDelta::Pixels(point(px(0.), px(-17.))),
        ..ScrollEvent::default()
    });
    assert_eq!(log.take(), [Report::Step(2)]);
}
