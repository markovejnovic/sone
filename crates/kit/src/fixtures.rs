//! Named view models for every mockup state, so any screen renders without a network.
//!
//! One [`Vm`] per `SCREENS` entry of `docs/design/final/src/dial.js`, carrying the data the
//! mock shows: the same three rooms (Bedroom, a Five pair with a Sub on line-in; Kitchen, a One
//! SL on Spotify; Living Room, a Playbar with two Play:1 surrounds), names, volumes, flags,
//! lines and LEDs. Where the mock does not show the Sound page, the page carries what that room
//! would show.
//!
//! Before rooms are known (`blank`, `discovering`, `none`) the tray is empty and there is no
//! current room; the screen draws the ghost tray and the phase's message itself.
//!
//! They are written by hand, since dial-kit sits below the binary's presenter, so their texts
//! copy what it prints. The tests here hold every fixture to design.md section 7's state rules;
//! the binary's `fixtures_match` test draws each again from the household it stands for and
//! fails when the two differ.

use gpui::SharedString;

use crate::vm::{
    Art, Caption, Center, Channel, Current, HomeTheatre, Level, Line, Page, Phase, PictureState,
    RoomKey, SoundPage, SourceTag, TransportKeys, TrayKey, Vm, With,
};

/// Every fixture, in the order of dial.js `SCREENS`, less the Group, Mode and Sleep pages.
pub const NAMES: &[&str] = &[
    "main",
    "paused",
    "tv",
    "muted",
    "entry",
    "grouped",
    "sound",
    "soundBedroom",
    "soundKitchen",
    "polling",
    "pauseAll",
    "fault",
    "offline",
    "blank",
    "discovering",
    "none",
];

/// The fixture called `name` (one of [`NAMES`]), if there is one.
#[must_use]
pub fn fixture(name: &str) -> Option<Vm> {
    Some(match name {
        "main" => ready(Selected::LivingRoom, living_room(), Page::Keypad),
        "paused" => ready(Selected::Bedroom, bedroom(), Page::Keypad),
        "tv" => ready(Selected::LivingRoom, living_room_tv(), Page::Keypad),
        "muted" => Vm {
            tray: tray_with(Selected::LivingRoom, 2, PictureState::Muted),
            ..ready(Selected::LivingRoom, muted(), Page::Keypad)
        },
        "entry" => ready(Selected::LivingRoom, entry(), Page::Keypad),
        "grouped" => grouped(),
        "sound" => ready(Selected::LivingRoom, living_room_tv(), Page::Sound),
        "soundBedroom" => ready(Selected::Bedroom, bedroom(), Page::Sound),
        "soundKitchen" => ready(Selected::Kitchen, kitchen(), Page::Sound),
        "polling" => Vm {
            polling: true,
            ..ready(Selected::LivingRoom, living_room(), Page::Keypad)
        },
        "pauseAll" => Vm {
            tray: tray_with(Selected::LivingRoom, 2, PictureState::Paused),
            ..ready(Selected::LivingRoom, paused_all(), Page::Keypad)
        },
        "fault" => ready(Selected::Kitchen, kitchen_fault(), Page::Keypad),
        "offline" => offline(),
        "blank" => searching(Phase::Blank),
        "discovering" => searching(Phase::Discovering),
        "none" => searching(Phase::NoneFound),
        _ => return None,
    })
}

const BEDROOM: &str = "RINCON_BEDROOM";
const KITCHEN: &str = "RINCON_KITCHEN";
const LIVING_ROOM: &str = "RINCON_LIVING_ROOM";

const TRACK: &str = "Harbour Lights";
const ARTIST: &str = "The Quiet Hours";

const fn key(id: &'static str) -> RoomKey {
    RoomKey(SharedString::new_static(id))
}

const fn text(s: &'static str) -> SharedString {
    SharedString::new_static(s)
}

/// Which tray key is selected; the tray is always Bedroom, Kitchen, Living Room.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Selected {
    Bedroom,
    Kitchen,
    LivingRoom,
}

/// The tray with Living Room's group playing, in name order (rooms play alone).
fn tray(selected: Selected) -> Vec<TrayKey> {
    let room = |id, name, art, picture, which| TrayKey {
        room: key(id),
        name: text(name),
        art,
        picture,
        selected: selected == which,
        offline: false,
    };
    vec![
        room(
            BEDROOM,
            "Bedroom",
            Art::FivePair,
            PictureState::Paused,
            Selected::Bedroom,
        ),
        room(
            KITCHEN,
            "Kitchen",
            Art::OneSl,
            PictureState::Paused,
            Selected::Kitchen,
        ),
        room(
            LIVING_ROOM,
            "Living Room",
            Art::Playbar,
            PictureState::Playing { volume: 40 },
            Selected::LivingRoom,
        ),
    ]
}

/// The tray with the room at `i` drawn in `picture`.
fn tray_with(selected: Selected, i: usize, picture: PictureState) -> Vec<TrayKey> {
    let mut tray = tray(selected);
    tray[i].picture = picture;
    tray
}

fn ready(selected: Selected, current: Current, page: Page) -> Vm {
    Vm {
        phase: Phase::Ready,
        polling: false,
        tray: tray(selected),
        bracket: None,
        current: Some(current),
        page,
        flashes: Vec::new(),
    }
}

const fn searching(phase: Phase) -> Vm {
    Vm {
        phase,
        polling: false,
        tray: Vec::new(),
        bracket: None,
        current: None,
        page: Page::Keypad,
        flashes: Vec::new(),
    }
}

const fn living_room_sound(night: bool) -> SoundPage {
    SoundPage {
        bass: 2,
        treble: 0,
        loudness: true,
        home_theatre: Some(HomeTheatre {
            night,
            speech: false,
            surround: Channel { on: true, level: 3 },
        }),
        balance: None,
        sub: None,
    }
}

/// `main`: Living Room playing a track at 40.
const fn living_room() -> Current {
    Current {
        room: key(LIVING_ROOM),
        name: text("Living Room"),
        with: None,
        art: Art::Playbar,
        behind: None,
        picture: PictureState::Playing { volume: 40 },
        flags: Vec::new(),
        level: Level {
            value: Some(40),
            caption: None,
            entry: None,
        },
        line: Line::Playing {
            tag: None,
            title: text(TRACK),
            rest: Some(text(ARTIST)),
        },
        transport: TransportKeys {
            previous: true,
            center: Center::Pause,
            next: true,
        },
        volume_controls: true,
        muted: false,
        equalizer: true,
        sound: living_room_sound(false),
    }
}

/// `tv`, `sound`: Living Room on TV, Night on.
fn living_room_tv() -> Current {
    Current {
        flags: vec![text("NIGHT")],
        line: Line::Playing {
            tag: None,
            title: text("TV"),
            rest: Some(text("optical")),
        },
        transport: TransportKeys {
            previous: false,
            center: Center::Plate(text("TV AUDIO")),
            next: false,
        },
        equalizer: true,
        sound: living_room_sound(true),
        ..living_room()
    }
}

fn muted() -> Current {
    Current {
        picture: PictureState::Muted,
        flags: Vec::new(),
        level: Level {
            value: Some(40),
            caption: None,
            entry: None,
        },
        muted: true,
        ..living_room()
    }
}

/// `entry`: `3` typed, waiting for Return.
fn entry() -> Current {
    Current {
        level: Level {
            value: Some(40),
            caption: None,
            entry: Some(text("3")),
        },
        ..living_room()
    }
}

fn paused_all() -> Current {
    Current {
        line: Line::Message(text("Paused 2 rooms, TV can’t be paused")),
        ..living_room_tv()
    }
}

/// `paused`, `soundBedroom`: Bedroom paused on line-in at 41.
const fn bedroom() -> Current {
    Current {
        room: key(BEDROOM),
        name: text("Bedroom"),
        with: None,
        art: Art::FivePair,
        behind: None,
        picture: PictureState::Paused,
        flags: Vec::new(),
        level: Level {
            value: Some(41),
            caption: None,
            entry: None,
        },
        line: Line::Playing {
            tag: None,
            title: text("Line-In"),
            rest: None,
        },
        transport: TransportKeys {
            previous: false,
            center: Center::Play,
            next: false,
        },
        volume_controls: true,
        muted: false,
        equalizer: true,
        sound: SoundPage {
            bass: 0,
            treble: -2,
            loudness: false,
            home_theatre: None,
            balance: Some(0),
            sub: Some(Channel {
                on: true,
                level: -3,
            }),
        },
    }
}

/// `soundKitchen`: Kitchen paused on Spotify at 25.
const fn kitchen() -> Current {
    Current {
        room: key(KITCHEN),
        name: text("Kitchen"),
        with: None,
        art: Art::OneSl,
        behind: None,
        picture: PictureState::Paused,
        flags: Vec::new(),
        level: Level {
            value: Some(25),
            caption: None,
            entry: None,
        },
        line: Line::Playing {
            tag: Some(SourceTag::Spotify),
            title: text("Paused"),
            rest: None,
        },
        transport: TransportKeys {
            previous: true,
            center: Center::Play,
            next: true,
        },
        volume_controls: true,
        muted: false,
        equalizer: true,
        sound: SoundPage {
            bass: 0,
            treble: 0,
            loudness: true,
            home_theatre: None,
            balance: None,
            sub: None,
        },
    }
}

/// `fault`: a write to Kitchen timed out; its MUTE LED flashes.
fn kitchen_fault() -> Current {
    Current {
        line: Line::Message(text("Kitchen didn’t respond")),
        ..kitchen()
    }
}

/// `offline`: Kitchen stopped answering while selected.
fn offline() -> Vm {
    let mut tray = tray(Selected::Kitchen);
    tray[1].offline = true;
    tray[1].picture = PictureState::Offline;
    let base = kitchen();
    let current = Current {
        picture: PictureState::Offline,
        level: Level {
            value: None,
            caption: Some(Caption::Offline),
            entry: None,
        },
        line: Line::Offline(text("Not responding since 18:02, trying again")),
        transport: TransportKeys {
            previous: false,
            center: Center::Disabled,
            next: false,
        },
        volume_controls: false,
        equalizer: false,
        ..base
    };
    Vm {
        tray,
        ..ready(Selected::Kitchen, current, Page::Keypad)
    }
}

/// `grouped`: Living Room leads Kitchen; group volume 32.
fn grouped() -> Vm {
    let current = Current {
        with: Some(With {
            first: text("Kitchen"),
            count: 1,
        }),
        behind: Some(Art::OneSl),
        picture: PictureState::Playing { volume: 32 },
        level: Level {
            value: Some(32),
            caption: Some(Caption::GroupVolume),
            entry: None,
        },
        ..living_room()
    };
    // Groups sort by their coordinator's name and members follow it: Living Room, then Kitchen.
    let mut tray = tray(Selected::LivingRoom);
    tray.swap(1, 2);
    tray[2].picture = PictureState::Playing { volume: 25 };
    Vm {
        tray,
        bracket: Some(1..3),
        ..ready(Selected::LivingRoom, current, Page::Keypad)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A named rule and whether a fixture keeps it.
    type Rule = (&'static str, bool);

    #[test]
    fn every_name_is_a_fixture_and_nothing_else_is() {
        assert_eq!(NAMES.len(), 17);
        for name in NAMES {
            assert!(fixture(name).is_some(), "{name} has no fixture");
        }
        assert!(fixture("Main").is_none());
    }

    /// design.md section 7's states, as the presenter builds them: a fixture that breaks one
    /// shoots a screen the live app never draws.
    #[test]
    fn every_fixture_keeps_the_state_rules() {
        let broken: Vec<(&str, &str)> = NAMES
            .iter()
            .flat_map(|&name| {
                let vm = fixture(name).expect("every name is a fixture");
                broken_rules(&vm).into_iter().map(move |rule| (name, rule))
            })
            .collect();
        assert!(broken.is_empty(), "{broken:#?}");
    }

    /// The rules `vm` breaks, by name.
    fn broken_rules(vm: &Vm) -> Vec<&'static str> {
        let Some(current) = &vm.current else {
            return broken(vec![
                (
                    "only a ready household has a current room",
                    vm.phase != Phase::Ready,
                ),
                (
                    "before rooms are known the tray is a ghost",
                    vm.tray.is_empty(),
                ),
            ]);
        };
        broken([room_rules(vm, current), display_rules(vm, current)].concat())
    }

    fn broken(rules: Vec<Rule>) -> Vec<&'static str> {
        rules
            .into_iter()
            .filter(|&(_, kept)| !kept)
            .map(|(rule, _)| rule)
            .collect()
    }

    fn is_offline(current: &Current) -> bool {
        current.picture == PictureState::Offline
    }

    fn members(current: &Current) -> usize {
        current.with.as_ref().map_or(0, |with| with.count)
    }

    /// Selection and the offline state (design.md section 7, `Room offline`).
    fn room_rules(vm: &Vm, current: &Current) -> Vec<Rule> {
        let offline = is_offline(current);
        let selected: Vec<&TrayKey> = vm.tray.iter().filter(|key| key.selected).collect();
        vec![
            (
                "a current room means a ready household",
                vm.phase == Phase::Ready,
            ),
            (
                "the current room is the one selected tray key",
                matches!(selected.as_slice(), [key] if key.room == current.room),
            ),
            (
                "an offline room's tray key is greyed",
                selected.iter().all(|key| key.offline == offline),
            ),
            (
                "an offline room has no numeral and no working keys or pages",
                !offline
                    || (current.level.value.is_none()
                        && !current.volume_controls
                        && current.transport.center == Center::Disabled
                        && vm.page == Page::Keypad),
            ),
            (
                "the equalizer is disabled exactly while offline",
                current.equalizer != offline,
            ),
        ]
    }

    /// The numeral, picture and flags (`Muted`, `Paused / stopped`, `Grouped`).
    fn display_rules(vm: &Vm, current: &Current) -> Vec<Rule> {
        let grouped = members(current) > 0;
        vec![
            (
                "the caption follows offline and grouping",
                current.level.caption == expected_caption(current),
            ),
            ("at most three flags", current.flags.len() <= 3),
            (
                "a group draws one member behind and brackets the tray",
                current.behind.is_some() == grouped && vm.bracket.is_some() == grouped,
            ),
        ]
    }

    fn expected_caption(current: &Current) -> Option<Caption> {
        if is_offline(current) {
            Some(Caption::Offline)
        } else if members(current) > 0 {
            Some(Caption::GroupVolume)
        } else {
            None
        }
    }
}
