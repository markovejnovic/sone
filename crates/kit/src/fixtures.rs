use gpui::SharedString;
use sone_units::{Level, Tone, Volume};
use strum::{Display, EnumString, VariantArray, VariantNames};

use crate::vm::{
    Art, Caption, Center, Channel, Current, Flag, HomeTheatre, Line, Link, Page, Phase,
    PictureState, Plate, RoomKey, SoundPage, SourceTag, TransportKeys, TrayKey, Vm, VolumeReadout,
    With,
};

/// A state of the screen the design draws, by the name `SONE_STATE` takes.
#[derive(
    Clone, Copy, Debug, Display, EnumString, PartialEq, Eq, Hash, VariantArray, VariantNames,
)]
#[strum(serialize_all = "camelCase")]
pub enum Fixture {
    Main,
    Paused,
    Tv,
    Muted,
    Entry,
    Grouped,
    Sound,
    SoundBedroom,
    SoundKitchen,
    Polling,
    PauseAll,
    Fault,
    Offline,
    Blank,
    Discovering,
    #[strum(serialize = "none")]
    NoneFound,
}

impl Fixture {
    #[must_use]
    pub fn vm(self) -> Vm {
        match self {
            Self::Main => ready(Selected::LivingRoom, living_room(), Page::Keypad),
            Self::Paused => ready(Selected::Bedroom, bedroom(), Page::Keypad),
            Self::Tv => ready(Selected::LivingRoom, living_room_tv(), Page::Keypad),
            Self::Muted => Vm {
                tray: tray_with(Selected::LivingRoom, 2, PictureState::Muted),
                ..ready(Selected::LivingRoom, muted(), Page::Keypad)
            },
            Self::Entry => ready(Selected::LivingRoom, entry(), Page::Keypad),
            Self::Grouped => grouped(),
            Self::Sound => ready(Selected::LivingRoom, living_room_tv(), Page::Sound),
            Self::SoundBedroom => ready(Selected::Bedroom, bedroom(), Page::Sound),
            Self::SoundKitchen => ready(Selected::Kitchen, kitchen(), Page::Sound),
            Self::Polling => Vm {
                polling: true,
                ..ready(Selected::LivingRoom, living_room(), Page::Keypad)
            },
            Self::PauseAll => ready(Selected::LivingRoom, paused_all(), Page::Keypad),
            Self::Fault => ready(Selected::Kitchen, kitchen_fault(), Page::Keypad),
            Self::Offline => offline(),
            Self::Blank => searching(Phase::Blank),
            Self::Discovering => searching(Phase::Discovering),
            Self::NoneFound => searching(Phase::NoneFound),
        }
    }
}

const BEDROOM: &str = "RINCON_BEDROOM";
const KITCHEN: &str = "RINCON_KITCHEN";
const LIVING_ROOM: &str = "RINCON_LIVING_ROOM";

const TRACK: &str = "Harbour Lights";
const ARTIST: &str = "The Quiet Hours";

const fn key(id: &'static str) -> RoomKey {
    RoomKey::new(SharedString::new_static(id))
}

const fn text(s: &'static str) -> SharedString {
    SharedString::new_static(s)
}

const fn volume(value: u8) -> Volume {
    match Volume::try_new(value) {
        Ok(volume) => volume,
        Err(_) => unreachable!(),
    }
}

const fn tone(value: i8) -> Tone {
    match Tone::try_new(value) {
        Ok(tone) => tone,
        Err(_) => unreachable!(),
    }
}

const fn level(value: i8) -> Level {
    match Level::try_new(value) {
        Ok(level) => level,
        Err(_) => unreachable!(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selected {
    Bedroom,
    Kitchen,
    LivingRoom,
}

fn tray(selected: Selected) -> Vec<TrayKey> {
    let room = |id, name, art, picture, level, which| TrayKey {
        room: key(id),
        name: text(name),
        art,
        picture,
        selected: selected == which,
        volume: Some(volume(level)),
        muted: false,
        group: None,
        // A room alone has nothing to leave, so the selected one has no link button.
        link: (selected != which).then_some(Link {
            on: false,
            pending: false,
        }),
    };
    vec![
        room(
            BEDROOM,
            "Bedroom",
            Art::FivePair,
            PictureState::Paused,
            41,
            Selected::Bedroom,
        ),
        room(
            KITCHEN,
            "Kitchen",
            Art::OneSl,
            PictureState::Paused,
            25,
            Selected::Kitchen,
        ),
        room(
            LIVING_ROOM,
            "Living Room",
            Art::Playbar,
            PictureState::Playing { volume: volume(40) },
            40,
            Selected::LivingRoom,
        ),
    ]
}

fn tray_with(selected: Selected, i: usize, picture: PictureState) -> Vec<TrayKey> {
    let mut tray = tray(selected);
    tray[i].picture = picture;
    tray[i].muted = picture == PictureState::Muted;
    tray
}

fn ready(selected: Selected, current: Current, page: Page) -> Vm {
    Vm {
        phase: Phase::Ready,
        polling: false,
        tray: tray(selected),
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
        current: None,
        page: Page::Keypad,
        flashes: Vec::new(),
    }
}

const fn living_room_sound(night: bool) -> SoundPage {
    SoundPage {
        bass: tone(2),
        treble: Tone::ZERO,
        loudness: true,
        home_theatre: Some(HomeTheatre {
            night,
            speech: false,
            surround: Channel {
                on: true,
                level: level(3),
            },
        }),
        balance: None,
        sub: None,
    }
}

const fn living_room() -> Current {
    Current {
        room: key(LIVING_ROOM),
        name: text("Living Room"),
        with: None,
        art: Art::Playbar,
        behind: None,
        picture: PictureState::Playing { volume: volume(40) },
        flags: Vec::new(),
        volume: VolumeReadout {
            value: Some(volume(40)),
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
        muted: false,
        sound: living_room_sound(false),
    }
}

fn living_room_tv() -> Current {
    Current {
        flags: vec![Flag::Night],
        line: Line::Playing {
            tag: None,
            title: text("TV"),
            rest: Some(text("optical")),
        },
        transport: TransportKeys {
            previous: false,
            center: Center::Plate(Plate::Tv),
            next: false,
        },
        sound: living_room_sound(true),
        ..living_room()
    }
}

fn muted() -> Current {
    Current {
        picture: PictureState::Muted,
        flags: Vec::new(),
        volume: VolumeReadout {
            value: Some(volume(40)),
            caption: None,
            entry: None,
        },
        muted: true,
        ..living_room()
    }
}

fn entry() -> Current {
    Current {
        volume: VolumeReadout {
            value: Some(volume(40)),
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

const fn bedroom() -> Current {
    Current {
        room: key(BEDROOM),
        name: text("Bedroom"),
        with: None,
        art: Art::FivePair,
        behind: None,
        picture: PictureState::Paused,
        flags: Vec::new(),
        volume: VolumeReadout {
            value: Some(volume(41)),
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
        muted: false,
        sound: SoundPage {
            bass: Tone::ZERO,
            treble: tone(-2),
            loudness: false,
            home_theatre: None,
            balance: Some(Tone::ZERO),
            sub: Some(Channel {
                on: true,
                level: level(-3),
            }),
        },
    }
}

const fn kitchen() -> Current {
    Current {
        room: key(KITCHEN),
        name: text("Kitchen"),
        with: None,
        art: Art::OneSl,
        behind: None,
        picture: PictureState::Paused,
        flags: Vec::new(),
        volume: VolumeReadout {
            value: Some(volume(25)),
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
        muted: false,
        sound: SoundPage {
            bass: Tone::ZERO,
            treble: Tone::ZERO,
            loudness: true,
            home_theatre: None,
            balance: None,
            sub: None,
        },
    }
}

fn kitchen_fault() -> Current {
    Current {
        line: Line::Message(text("Kitchen didn’t respond")),
        ..kitchen()
    }
}

fn offline() -> Vm {
    let mut tray = tray(Selected::Kitchen);
    tray[1].picture = PictureState::Offline;
    tray[1].volume = None;
    // Nothing can be grouped with a room that does not answer.
    for room in &mut tray {
        room.link = None;
    }
    let base = kitchen();
    let current = Current {
        picture: PictureState::Offline,
        volume: VolumeReadout {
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
        ..base
    };
    Vm {
        tray,
        ..ready(Selected::Kitchen, current, Page::Keypad)
    }
}

fn grouped() -> Vm {
    let current = Current {
        with: Some(With {
            first: text("Kitchen"),
            count: 1,
        }),
        behind: Some(Art::OneSl),
        picture: PictureState::Playing { volume: volume(32) },
        volume: VolumeReadout {
            value: Some(volume(32)),
            caption: Some(Caption::GroupVolume),
            entry: None,
        },
        ..living_room()
    };
    let mut tray = tray(Selected::LivingRoom);
    tray[1].picture = PictureState::Playing { volume: volume(25) };
    for room in [1, 2] {
        tray[room].group = Some(key(LIVING_ROOM));
        tray[room].link = Some(Link {
            on: true,
            pending: false,
        });
    }
    Vm {
        tray,
        ..ready(Selected::LivingRoom, current, Page::Keypad)
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    type Rule = (&'static str, bool);

    #[rstest]
    #[case::one_word("main", Some(Fixture::Main))]
    #[case::two_words("soundBedroom", Some(Fixture::SoundBedroom))]
    #[case::renamed("none", Some(Fixture::NoneFound))]
    #[case::other_case("Main", None)]
    fn fixtures_go_by_their_camel_case_names(
        #[case] name: &str,
        #[case] expected: Option<Fixture>,
    ) {
        assert_eq!(name.parse().ok(), expected);
    }

    #[rstest]
    fn every_fixture_keeps_the_state_rules() {
        let broken: Vec<(Fixture, &str)> = <Fixture as VariantArray>::VARIANTS
            .iter()
            .flat_map(|&fixture| {
                broken_rules(&fixture.vm())
                    .into_iter()
                    .map(move |rule| (fixture, rule))
            })
            .collect();
        assert!(broken.is_empty(), "{broken:#?}");
    }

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

    fn members(current: &Current) -> usize {
        current.with.as_ref().map_or(0, |with| with.count)
    }

    fn room_rules(vm: &Vm, current: &Current) -> Vec<Rule> {
        let offline = current.offline();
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
                selected.iter().all(|key| key.offline() == offline),
            ),
            (
                "an offline room has no numeral and no working keys or pages",
                !offline
                    || (current.volume.value.is_none()
                        && current.transport.center == Center::Disabled
                        && vm.page == Page::Keypad),
            ),
        ]
    }

    fn display_rules(vm: &Vm, current: &Current) -> Vec<Rule> {
        let grouped = members(current) > 0;
        vec![
            (
                "the caption follows offline and grouping",
                current.volume.caption == expected_caption(current),
            ),
            (
                "a group draws one member behind and marks its tiles",
                current.behind.is_some() == grouped
                    && vm.tray.iter().any(|key| key.group.is_some()) == grouped,
            ),
        ]
    }

    fn expected_caption(current: &Current) -> Option<Caption> {
        if current.offline() {
            Some(Caption::Offline)
        } else if members(current) > 0 {
            Some(Caption::GroupVolume)
        } else {
            None
        }
    }
}
