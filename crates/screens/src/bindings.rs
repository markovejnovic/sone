use gpui::{App, KeyBinding, actions};
use sone_kit::{
    secondary,
    vm::{Digit, Direction, Intent, Page},
};
use sone_ui::fader;
use sone_units::VolumeStep;

#[cfg(target_os = "macos")]
actions!(sone, [Settings]);

pub const KEY_CONTEXT: &str = "Sone";
pub const fn context(in_menu_bar: bool) -> &'static str {
    if in_menu_bar {
        "Sone MenuBar"
    } else {
        KEY_CONTEXT
    }
}

actions!(
    sone,
    [
        PlayPause,
        PauseAll,
        VolumeUp,
        VolumeDown,
        VolumeUpMore,
        VolumeDownMore,
        ToggleMute,
        PreviousTrack,
        NextTrack,
        PreviousRoom,
        NextRoom,
        ToggleSoundPage,
        ToggleAllRooms,
        Back,
        DeleteDigit,
        CommitEntry,
        FocusNext,
        FocusPrevious,
        CloseWindow,
        SearchAgain,
        Quit,
    ]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq, gpui::Action)]
#[action(namespace = sone, no_json)]
pub struct TypeDigit(pub Digit);

#[derive(Clone, Copy, Debug, PartialEq, Eq, gpui::Action)]
#[action(namespace = sone, no_json)]
pub struct RoomAt(pub usize);

const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const ROOMS: [&str; 9] = [
    secondary!("1"),
    secondary!("2"),
    secondary!("3"),
    secondary!("4"),
    secondary!("5"),
    secondary!("6"),
    secondary!("7"),
    secondary!("8"),
    secondary!("9"),
];

pub fn bind_keys(cx: &mut App) {
    fader::bind_keys(cx);
    let context = Some(KEY_CONTEXT);
    #[cfg(target_os = "macos")]
    cx.bind_keys([KeyBinding::new("cmd-,", Settings, context)]);
    cx.bind_keys([
        KeyBinding::new("space", PlayPause, context),
        KeyBinding::new("alt-space", PauseAll, context),
        KeyBinding::new("up", VolumeUp, context),
        KeyBinding::new("down", VolumeDown, context),
        KeyBinding::new("shift-up", VolumeUpMore, context),
        KeyBinding::new("shift-down", VolumeDownMore, context),
        KeyBinding::new("m", ToggleMute, context),
        KeyBinding::new(",", PreviousTrack, context),
        KeyBinding::new(".", NextTrack, context),
        KeyBinding::new(secondary!("left"), PreviousTrack, context),
        KeyBinding::new(secondary!("right"), NextTrack, context),
        KeyBinding::new("left", PreviousRoom, context),
        KeyBinding::new("right", NextRoom, context),
        KeyBinding::new("s", ToggleSoundPage, context),
        KeyBinding::new("g", ToggleAllRooms, context),
        KeyBinding::new("escape", Back, Some("Sone && !MenuBar")),
        KeyBinding::new("escape", CloseWindow, Some("Sone && MenuBar")),
        KeyBinding::new("backspace", DeleteDigit, context),
        KeyBinding::new("delete", DeleteDigit, context),
        KeyBinding::new("enter", CommitEntry, context),
        KeyBinding::new("=", CommitEntry, context),
        KeyBinding::new("tab", FocusNext, context),
        KeyBinding::new("shift-tab", FocusPrevious, context),
        KeyBinding::new(secondary!("w"), CloseWindow, context),
        KeyBinding::new(secondary!("r"), SearchAgain, context),
    ]);
    cx.bind_keys(
        DIGITS
            .into_iter()
            .zip(Digit::all())
            .map(|(key, digit)| KeyBinding::new(key, TypeDigit(digit), context)),
    );
    cx.bind_keys(
        ROOMS
            .into_iter()
            .zip(0usize..)
            .map(|(keys, room)| KeyBinding::new(keys, RoomAt(room), context)),
    );
}

pub trait Intends {
    fn intent(&self) -> Intent;
}

macro_rules! intends {
    ($($action:ty => $intent:expr),* $(,)?) => {
        $(impl Intends for $action {
            fn intent(&self) -> Intent {
                $intent
            }
        })*
    };
}

intends! {
    PlayPause => Intent::PlayPause,
    PauseAll => Intent::PauseAll,
    VolumeUp => Intent::VolumeStep(VolumeStep(1)),
    VolumeDown => Intent::VolumeStep(VolumeStep(-1)),
    VolumeUpMore => Intent::VolumeStep(VolumeStep(5)),
    VolumeDownMore => Intent::VolumeStep(VolumeStep(-5)),
    ToggleMute => Intent::ToggleMute,
    PreviousTrack => Intent::Previous,
    NextTrack => Intent::Next,
    PreviousRoom => Intent::StepRoom(Direction::Previous),
    NextRoom => Intent::StepRoom(Direction::Next),
    ToggleSoundPage => Intent::TogglePage(Page::Sound),
    ToggleAllRooms => Intent::ToggleAll,
    Back => Intent::Back,
    DeleteDigit => Intent::DeleteDigit,
    SearchAgain => Intent::SearchAgain,
}

impl Intends for TypeDigit {
    fn intent(&self) -> Intent {
        Intent::Digit(self.0)
    }
}

impl Intends for RoomAt {
    fn intent(&self) -> Intent {
        Intent::RoomAt(self.0)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::{Back, CloseWindow, bind_keys, context};
    use gpui::{KeyContext, Keystroke, TestAppContext};

    #[gpui::test]
    fn escape_dismisses_the_menu_bar_window_but_navigates_in_the_dock(cx: &TestAppContext) {
        cx.update(|cx| {
            bind_keys(cx);
            let keys = cx.key_bindings();
            let keys = keys.borrow();
            let escape = [Keystroke::parse("escape").unwrap()];
            let binding = |context| {
                let context = KeyContext::parse(context).unwrap();
                keys.bindings_for_input(&escape, &[context]).0
            };
            let menu = binding(context(true));
            assert_eq!(menu.len(), 1);
            assert!(menu[0].action().partial_eq(&CloseWindow));
            let dock = binding(context(false));
            assert_eq!(dock.len(), 1);
            assert!(dock[0].action().partial_eq(&Back));
        });
    }
}
