//! The keyboard of design.md section 8 under real GPUI key dispatch: every binding reaches the
//! screen's root in key context `Dial` and becomes its intent, through a test window that opens
//! and closes the Sound page as dial does.

use std::{cell::RefCell, rc::Rc};

use dial_kit::{
    fixtures,
    theme::Theme,
    vm::{Channel, Direction, Intent, Page, Vm},
};
use dial_screens::{Quit, Screen, bind_keys};
use gpui::{
    Context, Entity, FocusHandle, IntoElement, KeyUpEvent, Keystroke, Render, TestAppContext,
    VisualTestContext, Window,
};

#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<Intent>>>);

impl Log {
    fn take(&self) -> Vec<Intent> {
        std::mem::take(&mut self.0.borrow_mut())
    }
}

struct Harness {
    vm: Vm,
    focus: FocusHandle,
    log: Log,
}

impl Harness {
    /// Opens and closes the page as dial's dispatch does; every other intent only goes to the
    /// log.
    fn follow(&mut self, intent: &Intent) {
        match intent {
            Intent::TogglePage(page) if self.vm.page == *page => self.vm.page = Page::Keypad,
            Intent::TogglePage(page) => self.vm.page = *page,
            Intent::Back => self.vm.page = Page::Keypad,
            _ => {}
        }
    }
}

impl Render for Harness {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let log = self.log.clone();
        let this = cx.entity();
        Screen::new(self.vm.clone(), self.focus.clone(), move |intent, _, cx| {
            this.update(cx, |harness, cx| {
                harness.follow(&intent);
                cx.notify();
            });
            log.0.borrow_mut().push(intent);
        })
    }
}

/// A window showing the fixture `name`, its screen focused.
fn open<'a>(cx: &'a mut TestAppContext, name: &str) -> (Log, &'a mut VisualTestContext) {
    let (log, _, window) = open_vm(cx, fixture(name));
    (log, window)
}

/// A window showing `vm`, its screen focused.
fn open_vm(cx: &mut TestAppContext, vm: Vm) -> (Log, Entity<Harness>, &mut VisualTestContext) {
    cx.update(|cx| {
        cx.set_global(Theme::dark());
        bind_keys(cx);
    });
    let log = Log::default();
    let harness_log = log.clone();
    let (view, window) = cx.add_window_view(move |window, cx| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Harness {
            vm,
            focus,
            log: harness_log,
        }
    });
    window.run_until_parked();
    (log, view, window)
}

#[expect(
    clippy::expect_used,
    reason = "test setup: every name passed is a fixture"
)]
fn fixture(name: &str) -> Vm {
    fixtures::fixture(name).expect("a fixture by that name")
}

/// Presses and releases `key`, as a key that acts on release needs.
#[expect(clippy::expect_used, reason = "every key passed is a valid keystroke")]
fn tap(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).expect("a keystroke"),
    });
    cx.run_until_parked();
}

#[gpui::test]
fn volume_transport_and_mute_keys(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, "main");
    cx.simulate_keystrokes("up shift-up down shift-down space alt-space m , . cmd-left cmd-right");
    assert_eq!(
        log.take(),
        [
            Intent::VolumeStep(1),
            Intent::VolumeStep(5),
            Intent::VolumeStep(-1),
            Intent::VolumeStep(-5),
            Intent::PlayPause,
            Intent::PauseAll,
            Intent::ToggleMute,
            Intent::Previous,
            Intent::Next,
            Intent::Previous,
            Intent::Next,
        ]
    );
}

#[gpui::test]
fn page_key_and_escape(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, "main");
    cx.simulate_keystrokes("s escape");
    assert_eq!(log.take(), [Intent::TogglePage(Page::Sound), Intent::Back]);
}

#[gpui::test]
fn room_keys_step_and_jump(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, "main");
    cx.simulate_keystrokes("left right cmd-2");
    assert_eq!(
        log.take(),
        [
            Intent::StepRoom(Direction::Previous),
            Intent::StepRoom(Direction::Next),
            Intent::RoomAt(1),
        ]
    );
}

/// Digits type a volume and Return sets it; with nothing typed Return is left to the focused
/// key, so it sends nothing here.
#[gpui::test]
fn digits_then_return_set_the_volume(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, "entry");
    cx.simulate_keystrokes("4 backspace 1 enter");
    assert_eq!(
        log.take(),
        [
            Intent::Digit(4),
            Intent::DeleteDigit,
            Intent::Digit(1),
            Intent::CommitEntry
        ]
    );
}

#[gpui::test]
fn return_without_typing_sends_nothing(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, "main");
    cx.simulate_keystrokes("enter");
    assert_eq!(log.take(), []);
}

/// Opens the Sound page, Tabs `tabs` times onto one of its controls, closes it with `close`, then
/// checks that the screen's own keys still work. Once the focused control leaves the tree, GPUI
/// would dispatch from outside the `Dial` context, where nothing is bound.
fn keys_work_after_focus_leaves_with(cx: &mut TestAppContext, tabs: usize, close: &str) {
    let (log, cx) = open(cx, "main");
    cx.simulate_keystrokes("s");
    for _ in 0..tabs {
        cx.simulate_keystrokes("tab");
    }
    cx.simulate_keystrokes(close);
    cx.run_until_parked();
    log.take();
    cx.simulate_keystrokes("space up m");
    assert_eq!(
        log.take(),
        [Intent::PlayPause, Intent::VolumeStep(1), Intent::ToggleMute]
    );
}

/// Tab stops: the equalizer, three room keys, then the page's bass and treble faders and
/// `LOUDNESS`.
#[gpui::test]
fn keys_work_after_esc_closes_the_page_a_focused_key_was_on(cx: &mut TestAppContext) {
    keys_work_after_focus_leaves_with(cx, 7, "escape");
}

#[gpui::test]
fn keys_work_after_s_closes_the_page_a_focused_fader_was_on(cx: &mut TestAppContext) {
    keys_work_after_focus_leaves_with(cx, 5, "s");
}

/// The keys keep working once the key that had Tab focus turns disabled under it.
#[gpui::test]
fn keys_work_after_the_focused_key_is_disabled(cx: &mut TestAppContext) {
    /// Tab order from the root reaches the next-track key at its eighth stop: the mute button
    /// in the display's body, the equalizer, three room keys, previous, play and next.
    const TO_NEXT: usize = 8;
    let (log, view, cx) = open_vm(cx, fixture("main"));
    for _ in 0..TO_NEXT {
        cx.simulate_keystrokes("tab");
    }
    tap(cx, "enter");
    assert_eq!(log.take(), [Intent::Next]);
    view.update(cx, |harness, cx| {
        if let Some(room) = harness.vm.current.as_mut() {
            room.transport.next = false;
        }
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("space up");
    assert_eq!(log.take(), [Intent::PlayPause, Intent::VolumeStep(1)]);
}

/// A home-theatre room with a sub has its sub's switch on the Sound page, reachable with Tab and
/// Return like every other control there (design.md 6.2 and 11).
#[gpui::test]
fn sub_switch_is_on_a_home_theatre_sound_page(cx: &mut TestAppContext) {
    /// More stops than the screen has: the tray, the function row, tone, three latches and two
    /// channel rows.
    const STOPS: usize = 24;
    let mut vm = fixture("sound");
    if let Some(room) = vm.current.as_mut() {
        room.sound.sub = Some(Channel {
            on: true,
            level: -3,
        });
    }
    // A fresh window per stop: Return on a function key would close the page.
    let switches_sub = |stops| {
        let (log, _, window) = open_vm(cx, vm.clone());
        for _ in 0..stops {
            window.simulate_keystrokes("tab");
        }
        tap(window, "enter");
        log.take().contains(&Intent::Sub(false))
    };
    assert!(
        (1..=STOPS).any(switches_sub),
        "no Tab stop on the Sound page switches the sub"
    );
}

/// ⌘Q is the app's to bind and handle, outside any context; the screen leaves it alone.
#[gpui::test]
fn screen_leaves_quit_to_the_app(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, "main");
    let bound = cx.update(|window, _| window.bindings_for_action(&Quit).len());
    assert_eq!(bound, 0);
}
