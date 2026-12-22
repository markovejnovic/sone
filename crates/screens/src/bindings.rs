//! The keyboard (design.md section 8): every binding, in key context [`KEY_CONTEXT`].
//!
//! [`bind_keys`] binds the actions below; [`crate::Screen`] handles them on its root and turns
//! each into an [`Intent`], except Tab and ⇧Tab, which move focus, and ⌘W, which closes the
//! window. ⌘Q ([`Quit`]) is the app's: it binds and handles it outside any context, so it works
//! with nothing focused. A focused fader binds the arrows in its own context, which wins while it
//! has focus, so the volume and room arrows pause until focus leaves it. `return`, `enter` and
//! `=` commit a typed volume; with nothing typed they fall through to the focused key, which
//! `return` activates.

use dial_kit::vm::{Direction, Intent, Page};
use dial_ui::fader;
use gpui::{App, KeyBinding, actions};

/// The key context the screen's root sets; every binding here lives in it.
pub const KEY_CONTEXT: &str = "Dial";

actions!(
    dial,
    [
        /// Plays or pauses the current room's group (stops it when that is all the source offers).
        PlayPause,
        /// Pauses every room.
        PauseAll,
        /// Volume up 1, the group's when grouped.
        VolumeUp,
        /// Volume down 1.
        VolumeDown,
        /// Volume up 5.
        VolumeUpMore,
        /// Volume down 5.
        VolumeDownMore,
        ToggleMute,
        PreviousTrack,
        NextTrack,
        /// The previous room in tray order, wrapping.
        PreviousRoom,
        /// The next room in tray order, wrapping.
        NextRoom,
        ToggleSoundPage,
        /// Cancels typing, else closes the page.
        Back,
        /// Removes the last typed digit.
        DeleteDigit,
        /// Sets the typed volume.
        CommitEntry,
        /// Moves keyboard focus to the next key or fader.
        FocusNext,
        FocusPrevious,
        CloseWindow,
        /// Looks for the speakers again: after none were found, or to refresh the rooms.
        SearchAgain,
        /// Quits; bound and handled by the app, not the screen.
        Quit,
    ]
);

/// Types one digit of a volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq, gpui::Action)]
#[action(namespace = dial, no_json)]
pub struct TypeDigit(pub u8);

/// Selects the room at this tray position (`⌘1` is 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, gpui::Action)]
#[action(namespace = dial, no_json)]
pub struct RoomNumber(pub usize);

const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const ROOMS: [&str; 9] = [
    "cmd-1", "cmd-2", "cmd-3", "cmd-4", "cmd-5", "cmd-6", "cmd-7", "cmd-8", "cmd-9",
];

/// Binds design.md section 8 in [`KEY_CONTEXT`], and the focused fader's arrows.
pub fn bind_keys(cx: &mut App) {
    fader::bind_keys(cx);
    let context = Some(KEY_CONTEXT);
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
        KeyBinding::new("cmd-left", PreviousTrack, context),
        KeyBinding::new("cmd-right", NextTrack, context),
        KeyBinding::new("left", PreviousRoom, context),
        KeyBinding::new("right", NextRoom, context),
        KeyBinding::new("s", ToggleSoundPage, context),
        KeyBinding::new("escape", Back, context),
        // The Mac's delete key is `backspace`; `delete` is the forward delete.
        KeyBinding::new("backspace", DeleteDigit, context),
        KeyBinding::new("delete", DeleteDigit, context),
        KeyBinding::new("enter", CommitEntry, context),
        KeyBinding::new("=", CommitEntry, context),
        KeyBinding::new("tab", FocusNext, context),
        KeyBinding::new("shift-tab", FocusPrevious, context),
        KeyBinding::new("cmd-w", CloseWindow, context),
        KeyBinding::new("cmd-r", SearchAgain, context),
    ]);
    cx.bind_keys(
        DIGITS
            .into_iter()
            .zip(0u8..)
            .map(|(key, digit)| KeyBinding::new(key, TypeDigit(digit), context)),
    );
    cx.bind_keys(
        ROOMS
            .into_iter()
            .zip(0usize..)
            .map(|(keys, room)| KeyBinding::new(keys, RoomNumber(room), context)),
    );
}

/// What a key that maps straight to an intent asks for; [`CommitEntry`], focus and close are
/// handled where they need the window.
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
    VolumeUp => Intent::VolumeStep(1),
    VolumeDown => Intent::VolumeStep(-1),
    VolumeUpMore => Intent::VolumeStep(5),
    VolumeDownMore => Intent::VolumeStep(-5),
    ToggleMute => Intent::ToggleMute,
    PreviousTrack => Intent::Previous,
    NextTrack => Intent::Next,
    PreviousRoom => Intent::StepRoom(Direction::Previous),
    NextRoom => Intent::StepRoom(Direction::Next),
    ToggleSoundPage => Intent::TogglePage(Page::Sound),
    Back => Intent::Back,
    DeleteDigit => Intent::DeleteDigit,
    SearchAgain => Intent::SearchAgain,
}

impl Intends for TypeDigit {
    fn intent(&self) -> Intent {
        Intent::Digit(self.0)
    }
}

impl Intends for RoomNumber {
    fn intent(&self) -> Intent {
        Intent::RoomAt(self.0)
    }
}
