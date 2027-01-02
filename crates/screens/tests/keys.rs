use std::{cell::RefCell, rc::Rc};

use gpui::{
    Context, Decorations, Entity, FocusHandle, IntoElement, KeyUpEvent, Keystroke, Modifiers,
    Render, TestAppContext, Tiling, VisualContext as _, VisualTestContext, Window, point, px,
};
use sone_kit::{
    fixtures::Fixture,
    layout::drawn_buttons,
    shell::MIN_SIZE,
    theme::Theme,
    vm::{Channel, Digit, Direction, Intent, Page, Vm},
};
use sone_screens::{Quit, Screen, bind_keys};
use sone_units::{Level, VolumeStep};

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
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "only these intents change the page"
    )]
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

fn open(cx: &mut TestAppContext, fixture: Fixture) -> (Log, &mut VisualTestContext) {
    let (log, _, window) = open_vm(cx, fixture.vm());
    (log, window)
}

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
    reason = "the lint only excuses test functions, not their helpers"
)]
fn tap(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse(key).expect("a keystroke"),
    });
    cx.run_until_parked();
}

#[gpui::test]
fn volume_transport_and_mute_keys(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Main);
    cx.simulate_keystrokes(
        "up shift-up down shift-down space alt-space m , . secondary-left secondary-right",
    );
    assert_eq!(
        log.take(),
        [
            Intent::VolumeStep(VolumeStep(1)),
            Intent::VolumeStep(VolumeStep(5)),
            Intent::VolumeStep(VolumeStep(-1)),
            Intent::VolumeStep(VolumeStep(-5)),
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
    let (log, cx) = open(cx, Fixture::Main);
    cx.simulate_keystrokes("s escape");
    assert_eq!(log.take(), [Intent::TogglePage(Page::Sound), Intent::Back]);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn settings_suspends_remote_keys_and_returns_to_the_sound_page(cx: &mut TestAppContext) {
    let (log, view, cx) = open_vm(cx, Fixture::Sound.vm());
    tap(cx, "cmd-,");
    cx.simulate_keystrokes("m up s");
    tap(cx, "escape");
    assert_eq!(log.take(), []);
    assert_eq!(
        view.read_with(cx, |harness, _| harness.vm.page),
        Page::Sound
    );
    tap(cx, "m");
    assert_eq!(log.take(), [Intent::ToggleMute]);
    tap(cx, "cmd-,");
    tap(cx, "cmd-r");
    tap(cx, "m");
    assert_eq!(log.take(), [Intent::SearchAgain, Intent::ToggleMute]);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn the_far_side_of_the_rescan_row_still_works(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Main);
    cx.simulate_resize(MIN_SIZE);
    tap(cx, "cmd-,");
    let actions = cx.debug_bounds("settings-actions").unwrap();
    let far_side = point(actions.right() - px(20.), actions.top() + px(23.));
    cx.simulate_click(far_side, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(log.take(), [Intent::SearchAgain]);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn settings_github_icon_opens_the_sone_repository(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Main);
    cx.simulate_resize(MIN_SIZE);
    tap(cx, "cmd-,");
    let version = cx.debug_bounds("settings-version").unwrap();
    let link = cx.debug_bounds("settings-github").unwrap();
    let actions = cx.debug_bounds("settings-actions").unwrap();
    assert_eq!(version.center().y, link.center().y);
    assert!(version.right() < link.left());
    assert!(link.bottom() < actions.top());
    assert_eq!(actions.bottom(), MIN_SIZE.height - sone_kit::layout::MARGIN);
    cx.simulate_click(link.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://github.com/markovejnovic/sone")
    );
    assert_eq!(log.take(), []);
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn the_menu_bar_switch_stays_aligned_in_a_single_row(cx: &mut TestAppContext) {
    use gpui::{px, size};
    let (_, cx) = open(cx, Fixture::Main);
    tap(cx, "cmd-,");
    for width in 300_u16..=380 {
        let width = px(f32::from(width));
        cx.simulate_resize(size(width, MIN_SIZE.height));
        cx.run_until_parked();
        let menu = cx.debug_bounds("menu-bar-switch").unwrap();
        let group = cx.debug_bounds("settings-preferences").unwrap();
        assert_eq!(menu.center().y, group.center().y);
        assert_eq!(menu.right(), width - px(24.));
        assert_eq!(menu.size, size(px(40.), px(22.)));
    }
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn near_misses_beside_the_mac_volume_slider_do_nothing(cx: &mut TestAppContext) {
    use sone_kit::{layout::tile_extra, shell::DEFAULT_SIZE, vm::Gesture};
    use sone_units::Volume;

    // Match the extra height the app gives the room tiles, keeping the controls in place.
    let vm = Fixture::Main.vm();
    let mut size = DEFAULT_SIZE;
    size.height += tile_extra(size.width, vm.tray.len());
    let (log, _, cx) = open_vm(cx, vm);
    cx.simulate_resize(size);
    cx.run_until_parked();
    let mut click = |x, y| {
        cx.simulate_click(point(px(x), px(y)), Modifiers::none());
        cx.run_until_parked();
    };
    click(61., 259.);
    click(259., 259.);
    assert_eq!(log.take(), []);
    click(285., 259.);
    click(35., 259.);
    assert_eq!(
        log.take(),
        [Intent::ToggleMute, Intent::TogglePage(Page::Sound)]
    );
    click(98., 19.);
    assert_eq!(log.take(), [Intent::Back]);
    click(298., 19.);
    click(160., 259.);
    click(298., 19.);
    assert_eq!(log.take(), []);
    click(160., 259.);
    assert_eq!(
        log.take(),
        [
            Intent::Volume(Gesture::Begin),
            Intent::Volume(Gesture::Set(Volume::clamped(50))),
            Intent::Volume(Gesture::End),
        ]
    );
}

#[gpui::test]
fn room_keys_step_and_jump(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Main);
    cx.simulate_keystrokes("left right secondary-2");
    assert_eq!(
        log.take(),
        [
            Intent::StepRoom(Direction::Previous),
            Intent::StepRoom(Direction::Next),
            Intent::RoomAt(1),
        ]
    );
}

#[gpui::test]
fn digits_then_return_set_the_volume(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Entry);
    cx.simulate_keystrokes("4 backspace 1 enter");
    assert_eq!(
        log.take(),
        [
            Intent::Digit(Digit::try_new(4).unwrap()),
            Intent::DeleteDigit,
            Intent::Digit(Digit::try_new(1).unwrap()),
            Intent::CommitEntry
        ]
    );
}

#[gpui::test]
fn return_without_typing_sends_nothing(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Main);
    cx.simulate_keystrokes("enter");
    assert_eq!(log.take(), []);
}

fn keys_work_after_focus_leaves_with(cx: &mut TestAppContext, tabs: usize, close: &str) {
    let (log, cx) = open(cx, Fixture::Main);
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
        [
            Intent::PlayPause,
            Intent::VolumeStep(VolumeStep(1)),
            Intent::ToggleMute
        ]
    );
}

#[gpui::test]
fn keys_work_after_esc_closes_the_page_a_focused_key_was_on(cx: &mut TestAppContext) {
    keys_work_after_focus_leaves_with(cx, 9, "escape");
}

#[gpui::test]
fn keys_work_after_s_closes_the_page_a_focused_fader_was_on(cx: &mut TestAppContext) {
    keys_work_after_focus_leaves_with(cx, 7, "s");
}

#[gpui::test]
fn keys_work_after_the_focused_key_is_disabled(cx: &mut TestAppContext) {
    // Solo rooms have one focus stop each. A link only exists between joined cards.
    const TO_NEXT: usize = 8;
    let (log, view, cx) = open_vm(cx, Fixture::Main.vm());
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
    assert_eq!(
        log.take(),
        [Intent::PlayPause, Intent::VolumeStep(VolumeStep(1))]
    );
}

#[gpui::test]
fn sub_switch_is_on_a_home_theatre_sound_page(cx: &mut TestAppContext) {
    const STOPS: usize = 24;
    let mut vm = Fixture::Sound.vm();
    if let Some(room) = vm.current.as_mut() {
        room.sound.sub = Some(Channel {
            on: true,
            level: Level::clamped(-3),
        });
    }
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

#[gpui::test]
fn screen_leaves_quit_to_the_app(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, Fixture::Main);
    let bound = cx.update(|window, _| window.bindings_for_action(&Quit).len());
    assert_eq!(bound, 0);
}

#[gpui::test]
fn close_button_closes_a_window_the_system_gives_none(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, Fixture::Main);
    cx.simulate_resize(MIN_SIZE);
    cx.run_until_parked();
    let close = drawn_buttons().close.center();
    cx.simulate_click(close, Modifiers::none());
    assert_eq!(cx.windows().len(), 1, "the system draws the buttons");
    let window = cx.window_handle();
    cx.simulate_window_decorations_change(
        window,
        Decorations::Client {
            tiling: Tiling::default(),
        },
    );
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_click(close, Modifiers::none());
    assert_eq!(cx.windows().len(), 0);
}

#[gpui::test]
fn only_grouped_cards_have_a_chain_and_they_share_an_edge(cx: &mut TestAppContext) {
    let (_, solo) = open(cx, Fixture::Main);
    assert!(solo.debug_bounds("link-Kitchen").is_none());
    let height = solo.debug_bounds("card-Kitchen").unwrap().size.height;
    let (_, joined) = open(cx, Fixture::Grouped);
    let kitchen = joined.debug_bounds("card-Kitchen").unwrap();
    let living = joined.debug_bounds("card-Living Room").unwrap();
    let link = joined.debug_bounds("link-Kitchen").unwrap();
    assert_eq!(kitchen.right(), living.left());
    assert_eq!(kitchen.top(), living.top());
    assert_eq!(kitchen.size.height, height);
    assert!((link.center().x - kitchen.right()).abs() <= px(1.));
    assert!(joined.debug_bounds("volume-Kitchen").is_some());
    assert!(joined.debug_bounds("volume-Living Room").is_some());
    assert!(joined.debug_bounds("volume-Bedroom").is_none());
}

#[gpui::test]
fn a_card_without_a_grip_is_clickable_to_the_top(cx: &mut TestAppContext) {
    let mut vm = Fixture::Main.vm();
    vm.tray.retain(|room| room.selected);
    let room = vm.tray[0].room.clone();
    let (log, _, cx) = open_vm(cx, vm);
    assert!(cx.debug_bounds("grip-Living Room").is_none());
    let card = cx.debug_bounds("card-Living Room").unwrap();
    cx.simulate_click(card.origin + point(px(20.), px(8.)), Modifiers::none());
    assert_eq!(log.take(), [Intent::SelectRoom(room)]);
}

#[gpui::test]
fn joined_cards_stay_together_across_a_row_break(cx: &mut TestAppContext) {
    let mut vm = Fixture::Grouped.vm();
    for (i, name) in [(1, "Study"), (4, "Hall")] {
        let mut extra = vm.tray[0].clone();
        extra.name = name.into();
        extra.room = sone_kit::vm::RoomKey::new(name.into());
        vm.tray.insert(i, extra);
    }
    let (_, _, cx) = open_vm(cx, vm);
    let kitchen = cx.debug_bounds("card-Kitchen").unwrap();
    let living = cx.debug_bounds("card-Living Room").unwrap();
    assert_eq!(kitchen.top(), living.top());
    assert_eq!(kitchen.right(), living.left());
}

#[gpui::test]
fn only_the_top_strip_is_a_handle(cx: &mut TestAppContext) {
    let vm = Fixture::Main.vm();
    let kitchen = vm.tray[1].room.clone();
    let bedroom = vm.tray[0].room.clone();
    let (log, _, cx) = open_vm(cx, vm);
    let handle = cx.debug_bounds("grip-Kitchen").unwrap();
    let body = cx.debug_bounds("card-Kitchen").unwrap();
    let target = cx.debug_bounds("card-Bedroom").unwrap();
    assert_eq!(handle.size.width, body.size.width);
    assert_eq!(handle.size.height, px(28.));
    cx.simulate_click(handle.center(), Modifiers::none());
    assert_eq!(log.take(), []);
    cx.simulate_click(body.center(), Modifiers::none());
    assert_eq!(log.take(), [Intent::SelectRoom(kitchen.clone())]);
    drag(cx, body.center(), target.center());
    assert_eq!(log.take(), []);
    drag(cx, handle.origin + point(px(4.), px(10.)), target.center());
    assert_eq!(
        log.take(),
        [Intent::JoinRoom {
            room: kitchen,
            to: bedroom
        }]
    );
}

#[gpui::test]
fn pulling_away_and_clicking_the_link_each_separate_once(cx: &mut TestAppContext) {
    let vm = Fixture::Grouped.vm();
    let leave = Intent::LeaveRoom(vm.tray[1].room.clone());
    let (log, _, cx) = open_vm(cx, vm);
    let link = cx.debug_bounds("link-Kitchen").unwrap();
    for at in [link.center(), link.bottom_left() + point(px(1.), px(-1.))] {
        cx.simulate_click(at, Modifiers::none());
        assert_eq!(log.take(), std::slice::from_ref(&leave));
    }
    let grip = cx.debug_bounds("grip-Kitchen").unwrap().center();
    drag(cx, grip, grip - point(px(0.), px(24.)));
    assert_eq!(log.take(), []);
    finish_return(cx);
    assert_eq!(cx.debug_bounds("grip-Kitchen").unwrap().center(), grip);
    drag(cx, grip, grip - point(px(0.), px(64.)));
    assert_eq!(log.take(), [leave]);
}

#[gpui::test]
fn a_room_slider_tracks_the_finger_without_dragging_the_card(cx: &mut TestAppContext) {
    use gpui::{TouchEvent, TouchPhase};
    use sone_kit::vm::Gesture;
    use sone_units::Volume;

    let vm = Fixture::Grouped.vm();
    let kitchen = vm.tray[1].room.clone();
    let (log, _, cx) = open_vm(cx, vm);
    let slider = cx.debug_bounds("volume-Kitchen").unwrap();
    // Kitchen starts at 25%. The compact knob needs six points at each end.
    let quarter = (slider.size.width - px(12.)) / 4.;
    let mut touch = |phase, offset| {
        cx.simulate_event(TouchEvent {
            phase,
            position: slider.center() + point(offset, px(0.)),
            ..TouchEvent::default()
        });
        cx.run_until_parked();
    };
    let volume = |gesture| Intent::RoomVolume(kitchen.clone(), gesture);
    touch(TouchPhase::Started, -quarter);
    touch(TouchPhase::Moved, px(0.));
    assert_eq!(
        log.take(),
        [
            volume(Gesture::Begin),
            volume(Gesture::Set(Volume::clamped(50)))
        ]
    );
    touch(TouchPhase::Ended, quarter);
    assert_eq!(
        log.take(),
        [
            volume(Gesture::Set(Volume::clamped(75))),
            volume(Gesture::End)
        ]
    );
}

#[gpui::test]
fn touch_drag_joins_on_lift_and_ignores_cancellation(cx: &mut TestAppContext) {
    use gpui::{TouchEvent, TouchPhase};
    let vm = Fixture::Main.vm();
    let join = Intent::JoinRoom {
        room: vm.tray[2].room.clone(),
        to: vm.tray[1].room.clone(),
    };
    let (log, _, cx) = open_vm(cx, vm);
    let grip = cx.debug_bounds("grip-Living Room").unwrap().center();
    let target = cx.debug_bounds("card-Kitchen").unwrap().center();
    for end in [TouchPhase::Cancelled, TouchPhase::Ended] {
        for (phase, position) in [
            (TouchPhase::Started, grip),
            (TouchPhase::Moved, target),
            (end, target),
        ] {
            cx.simulate_event(TouchEvent {
                phase,
                position,
                ..TouchEvent::default()
            });
        }
        let expected = if end == TouchPhase::Ended {
            vec![join.clone()]
        } else {
            vec![]
        };
        assert_eq!(log.take(), expected);
        finish_return(cx);
        assert_eq!(cx.debug_bounds("grip-Living Room").unwrap().center(), grip);
    }
}

#[gpui::test]
fn sliding_a_card_onto_its_partner_keeps_them_joined(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Grouped);
    let grip = cx.debug_bounds("grip-Kitchen").unwrap();
    let partner = cx.debug_bounds("card-Living Room").unwrap();
    drag(cx, grip.center(), partner.center());
    assert_eq!(log.take(), []);
}

#[gpui::test]
fn the_magnet_lifts_the_receiver_but_does_not_move_the_drop_zone(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Main);
    let grip = cx.debug_bounds("grip-Kitchen").unwrap().center();
    let target = cx.debug_bounds("card-Bedroom").unwrap();
    let at = point(target.center().x, target.top() + px(4.));
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(grip, left, Modifiers::none());
    cx.simulate_mouse_move(at, left, Modifiers::none());
    cx.run_until_parked();
    for _ in 0..6 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(20));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let pulled = cx.debug_bounds("card-Bedroom").unwrap();
    assert!(pulled.top() < target.top() - px(6.));
    cx.simulate_mouse_up(point(at.x, target.top() - px(2.)), left, Modifiers::none());
    assert_eq!(log.take(), []);
}

#[gpui::test]
fn a_missed_drop_settles_back_from_the_release_position(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Main);
    let grip = cx.debug_bounds("grip-Kitchen").unwrap().center();
    let home = cx.debug_bounds("card-Kitchen").unwrap();
    let release = grip - point(px(0.), px(55.));
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(grip, left, Modifiers::none());
    cx.simulate_mouse_move(release, left, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_up(release, left, Modifiers::none());
    cx.run_until_parked();
    let start = cx.debug_bounds("card-Kitchen").unwrap();
    assert!(start.top() < home.top() - px(45.));
    finish_return(cx);
    assert_eq!(cx.debug_bounds("card-Kitchen").unwrap(), home);
    assert_eq!(log.take(), []);
}

#[gpui::test]
fn escape_cancels_a_lift_without_pressing_the_receiver(cx: &mut TestAppContext) {
    let (log, cx) = open(cx, Fixture::Main);
    let grip = cx.debug_bounds("grip-Kitchen").unwrap().center();
    let card = cx.debug_bounds("card-Kitchen").unwrap();
    let target = cx.debug_bounds("grip-Living Room").unwrap().center();
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(grip, left, Modifiers::none());
    cx.simulate_mouse_move(target, left, Modifiers::none());
    cx.run_until_parked();
    let held = cx.debug_bounds("card-Kitchen").unwrap();
    assert_eq!(held.size, card.size);
    assert_eq!(held.origin, card.origin + (target - grip));
    tap(cx, "escape");
    cx.simulate_mouse_up(target, left, Modifiers::none());
    assert_eq!(log.take(), []);
}

#[gpui::test]
fn an_offline_card_is_neither_a_source_nor_a_target(cx: &mut TestAppContext) {
    let mut vm = Fixture::Main.vm();
    vm.tray[1].picture = sone_kit::vm::PictureState::Offline;
    let (log, _, cx) = open_vm(cx, vm);
    assert!(cx.debug_bounds("grip-Kitchen").is_none());
    let grip = cx.debug_bounds("grip-Bedroom").unwrap().center();
    let target = cx.debug_bounds("card-Kitchen").unwrap().center();
    drag(cx, grip, target);
    assert_eq!(log.take(), []);
}

#[gpui::test]
fn quick_regroup_accepts_either_drag_direction(cx: &mut TestAppContext) {
    let mut vm = Fixture::Main.vm();
    vm.tray[1].pending = true;
    let kitchen = vm.tray[1].room.clone();
    let bedroom = vm.tray[0].room.clone();
    let (log, _, cx) = open_vm(cx, vm);
    for (from, target, room, to) in [
        (
            "grip-Kitchen",
            "card-Bedroom",
            kitchen.clone(),
            bedroom.clone(),
        ),
        ("grip-Bedroom", "card-Kitchen", bedroom, kitchen),
    ] {
        let grip = cx.debug_bounds(from).unwrap().center();
        let card = cx.debug_bounds(target).unwrap().center();
        drag(cx, grip, card);
        assert_eq!(log.take(), [Intent::JoinRoom { room, to }]);
        finish_return(cx);
    }
}

#[gpui::test]
fn quick_regroup_survives_confirmation_mid_drag(cx: &mut TestAppContext) {
    let mut vm = Fixture::Main.vm();
    vm.tray[1].pending = true;
    let room = vm.tray[1].room.clone();
    let to = vm.tray[0].room.clone();
    let (log, view, cx) = open_vm(cx, vm);
    let grip = cx.debug_bounds("grip-Kitchen").unwrap().center();
    let target = cx.debug_bounds("card-Bedroom").unwrap().center();
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(grip, left, Modifiers::none());
    cx.simulate_mouse_move(target, left, Modifiers::none());
    view.update(cx, |harness, cx| {
        harness.vm.tray[1].pending = false;
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_mouse_up(target, left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(log.take(), [Intent::JoinRoom { room, to }]);
}

#[gpui::test]
fn quick_regroup_can_undo_a_join_with_the_link(cx: &mut TestAppContext) {
    let mut vm = Fixture::Grouped.vm();
    vm.tray[1].pending = true;
    let kitchen = vm.tray[1].room.clone();
    let (log, _, cx) = open_vm(cx, vm);
    let link = cx.debug_bounds("link-Kitchen").unwrap();
    cx.simulate_click(link.center(), Modifiers::none());
    assert_eq!(log.take(), [Intent::LeaveRoom(kitchen)]);
}

#[gpui::test]
fn the_room_slider_does_not_drag_the_card_or_select_a_room(cx: &mut TestAppContext) {
    let vm = Fixture::Grouped.vm();
    let kitchen = vm.tray[1].room.clone();
    let (log, _, cx) = open_vm(cx, vm);
    let slider = cx.debug_bounds("volume-Kitchen").unwrap();
    let end = cx.debug_bounds("card-Bedroom").unwrap().center();
    drag(cx, slider.center(), end);
    let intents = log.take();
    assert!(matches!(
        intents.as_slice(),
        [
            Intent::RoomVolume(_, sone_kit::vm::Gesture::Begin),
            ..,
            Intent::RoomVolume(_, sone_kit::vm::Gesture::End)
        ]
    ));
    assert!(
        intents
            .iter()
            .all(|intent| matches!(intent,Intent::RoomVolume(key,_) if key==&kitchen))
    );
}

fn finish_return(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn drag(
    cx: &mut VisualTestContext,
    from: gpui::Point<gpui::Pixels>,
    to: gpui::Point<gpui::Pixels>,
) {
    let left = gpui::MouseButton::Left;
    cx.simulate_mouse_down(from, left, Modifiers::none());
    cx.simulate_mouse_move(to, left, Modifiers::none());
    cx.simulate_mouse_up(to, left, Modifiers::none());
    cx.run_until_parked();
}
