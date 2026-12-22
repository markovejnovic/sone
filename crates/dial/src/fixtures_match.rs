//! dial-kit's fixtures against the presenter.
//!
//! The fixtures are view models written by hand, and every fixture shot draws one; nothing else
//! would notice them drifting from what [`present`] makes of the same household. Each is drawn
//! again here from the household it stands for, through [`present`] and, for the feedback
//! fixtures, through [`on_notice`] and [`on_fault`].
//!
//! The fixtures' household is the mockup's: Bedroom a Five pair with a Sub, paused on line-in at
//! 41; Kitchen a One SL, paused on Spotify at 25; Living Room a Playbar with two Play:1
//! surrounds at 40, playing a queue track, or the TV.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant, SystemTime},
};

use dial_kit::{
    fixtures,
    vm::{Current, Page, Vm},
};
use dial_sonos::{
    ControlKey, Events, HomeTheatre, HouseholdState, Level, Makeup, Model, Notice, Overlay, Phase,
    Reach, Rendering, Source, SubSettings, Tone, Track, TransportState, TvInput, Volume,
};
use jiff::tz::TimeZone;

use crate::{
    dispatch::{on_fault, on_notice},
    present::{Now, present},
    scenes::{actions, group, id, rendering, room, transport, ui},
    ui_state::{Entry, UiState},
};

const BEDROOM: &str = "RINCON_BEDROOM";
const KITCHEN: &str = "RINCON_KITCHEN";
const LIVING_ROOM: &str = "RINCON_LIVING_ROOM";

/// Now, in UTC, so `since 18:02` prints as the fixture has it.
fn now() -> Now {
    Now {
        instant: Instant::now(),
        zone: TimeZone::UTC,
    }
}

/// 2026-12-20 18:02 UTC, as `Not responding since 18:02` prints it.
fn since_18_02() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_hours(499_386) + Duration::from_mins(2)
}

/// What Living Room plays: a queue track, or the TV with night sound on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LivingRoom {
    Queue,
    Tv,
}

fn household(living_room: LivingRoom) -> HouseholdState {
    let (source, offered, track) = match living_room {
        LivingRoom::Queue => (
            Source::Queue,
            actions(&["pause", "skip"]),
            Some(Track {
                title: "Harbour Lights".into(),
                artist: Some("The Quiet Hours".into()),
                album: None,
            }),
        ),
        LivingRoom::Tv => (Source::Tv(TvInput::Optical), actions(&[]), None),
    };
    let night = living_room == LivingRoom::Tv;
    let living_room = Rendering {
        bass: Tone::clamped(2),
        home_theatre: Some(HomeTheatre {
            night,
            speech: false,
            surround: true,
            surround_tv: Level::clamped(3),
            surround_music: Level::clamped(3),
        }),
        ..rendering(40)
    };
    let bedroom = Rendering {
        treble: Tone::clamped(-2),
        loudness: false,
        balance: Some(Tone::clamped(0)),
        sub: Some(SubSettings {
            on: true,
            gain: Level::clamped(-3),
        }),
        ..rendering(41)
    };
    let makeup = |main, pair, surrounds, sub| Makeup {
        main,
        pair,
        surrounds,
        sub,
    };
    let mut playing = transport(TransportState::Playing, source, offered);
    playing.track = track;
    HouseholdState {
        phase: Phase::Ready,
        searching: false,
        events: Events::Live,
        rooms: vec![
            room(
                BEDROOM,
                "Bedroom",
                makeup(Model::Five, true, None, true),
                bedroom,
            ),
            room(
                KITCHEN,
                "Kitchen",
                makeup(Model::OneSl, false, None, false),
                rendering(25),
            ),
            room(
                LIVING_ROOM,
                "Living Room",
                makeup(Model::Playbar, false, Some((Model::Play1, 2)), false),
                living_room,
            ),
        ],
        groups: vec![
            group(
                &[BEDROOM],
                41,
                transport(TransportState::Paused, Source::LineIn, actions(&["play"])),
            ),
            group(
                &[KITCHEN],
                25,
                transport(
                    TransportState::Paused,
                    Source::Spotify,
                    actions(&["play", "skip"]),
                ),
            ),
            group(&[LIVING_ROOM], 40, playing),
        ],
        busy: BTreeSet::new(),
        membership: BTreeMap::new(),
    }
}

/// [`household`] with Kitchen joined to Living Room's queue at group volume 32, in the order the
/// household publishes: groups by their coordinator's name, members after it.
fn grouped() -> HouseholdState {
    let mut state = household(LivingRoom::Queue);
    state
        .groups
        .retain(|group| group.coordinator != id(KITCHEN));
    for group in &mut state.groups {
        if group.coordinator == id(LIVING_ROOM) {
            group.members.push(id(KITCHEN));
            group.volume = Volume::new(32);
        }
    }
    state.rooms.swap(1, 2);
    state
}

/// The household, window and moment fixture `name` shows, if it is one of dial-kit's.
fn scene(name: &str, at: &Now) -> Option<(HouseholdState, UiState)> {
    match name {
        "main" | "entry" | "polling" => Some(main(name, at)),
        "pauseAll" | "fault" => Some(feedback(name, at)),
        "blank" | "discovering" | "none" => Some(searching(name, at)),
        _ => {
            let (state, selected, page) = page_scene(name)?;
            let ui = UiState {
                page,
                ..ui(selected, at)
            };
            Some((state, ui))
        }
    }
}

/// `main` and the fixtures that change only the window or the events: Living Room playing.
fn main(name: &str, at: &Now) -> (HouseholdState, UiState) {
    let mut state = household(LivingRoom::Queue);
    if name == "polling" {
        state.events = Events::Polling;
    }
    let mut ui = ui(LIVING_ROOM, at);
    ui.entry = (name == "entry").then(|| Entry {
        digits: "3".into(),
        last_key: at.instant,
    });
    (state, ui)
}

/// The fixtures with a message on the line, through the handlers that put it there.
fn feedback(name: &str, at: &Now) -> (HouseholdState, UiState) {
    let state = household(LivingRoom::Tv);
    if name == "pauseAll" {
        let mut ui = ui(LIVING_ROOM, at);
        let notice = Notice::PausedAll {
            paused: vec!["Bedroom".into(), "Kitchen".into()],
            skipped: vec!["Living Room".into()],
        };
        on_notice(&notice, &state, &mut ui, at);
        return (state, ui);
    }
    let mut ui = ui(KITCHEN, at);
    let control = ControlKey::Mute(id(KITCHEN));
    on_fault(
        &control,
        &id(KITCHEN),
        &state,
        &mut Overlay::default(),
        &mut ui,
        at,
    );
    (state, ui)
}

/// `blank`, `discovering` and `none`: before any room is known.
fn searching(name: &str, at: &Now) -> (HouseholdState, UiState) {
    match name {
        "blank" => (
            HouseholdState::discovering(),
            UiState::new(None, at.instant),
        ),
        "discovering" => (
            HouseholdState::discovering(),
            UiState::new(None, ui(KITCHEN, at).launched),
        ),
        _ => (
            HouseholdState {
                phase: Phase::NoneFound,
                searching: false,
                ..HouseholdState::discovering()
            },
            ui(KITCHEN, at),
        ),
    }
}

/// The household, the selected room and the page of the fixtures that differ by those alone.
fn page_scene(name: &str) -> Option<(HouseholdState, &'static str, Page)> {
    Some(match name {
        "paused" => (household(LivingRoom::Tv), BEDROOM, Page::Keypad),
        "tv" => (household(LivingRoom::Tv), LIVING_ROOM, Page::Keypad),
        "muted" => (muted(), LIVING_ROOM, Page::Keypad),
        "grouped" => (grouped(), LIVING_ROOM, Page::Keypad),
        "sound" => (household(LivingRoom::Tv), LIVING_ROOM, Page::Sound),
        "soundBedroom" => (household(LivingRoom::Tv), BEDROOM, Page::Sound),
        "soundKitchen" => (household(LivingRoom::Tv), KITCHEN, Page::Sound),
        "offline" => {
            let mut state = household(LivingRoom::Tv);
            for room in &mut state.rooms {
                if room.id == id(KITCHEN) {
                    room.reach = Reach::Unreachable {
                        since: since_18_02(),
                    };
                }
            }
            (state, KITCHEN, Page::Keypad)
        }
        _ => return None,
    })
}

/// Living Room playing, muted.
fn muted() -> HouseholdState {
    let mut state = household(LivingRoom::Queue);
    for room in &mut state.rooms {
        if room.id == id(LIVING_ROOM)
            && let Some(rendering) = &mut room.rendering
        {
            rendering.mute = true;
        }
    }
    state
}

/// Where `presented` and `fixture` differ, field by field, with both values.
fn differences(presented: &Vm, fixture: &Vm) -> Vec<String> {
    let mut found = Vec::new();
    let mut compare = |field: &str, a: String, b: String| {
        if a != b {
            found.push(format!("{field}: presenter {a}, fixture {b}"));
        }
    };
    compare(
        "phase",
        format!("{:?}", presented.phase),
        format!("{:?}", fixture.phase),
    );
    compare(
        "polling",
        presented.polling.to_string(),
        fixture.polling.to_string(),
    );
    compare(
        "tray",
        format!("{:?}", presented.tray),
        format!("{:?}", fixture.tray),
    );
    compare(
        "bracket",
        format!("{:?}", presented.bracket),
        format!("{:?}", fixture.bracket),
    );
    compare(
        "page",
        format!("{:?}", presented.page),
        format!("{:?}", fixture.page),
    );
    let flashed = |vm: &Vm| {
        format!(
            "{:?}",
            vm.flashes.iter().map(|f| &f.control).collect::<Vec<_>>()
        )
    };
    compare("flashes", flashed(presented), flashed(fixture));
    match (&presented.current, &fixture.current) {
        (Some(a), Some(b)) => current_differences(a, b, &mut compare),
        (a, b) => compare(
            "current",
            format!("{:?}", a.as_ref().map(|c| &c.name)),
            format!("{:?}", b.as_ref().map(|c| &c.name)),
        ),
    }
    found
}

fn current_differences(a: &Current, b: &Current, compare: &mut impl FnMut(&str, String, String)) {
    macro_rules! fields {
        ($($field:ident),*) => {$(
            compare(
                concat!("current.", stringify!($field)),
                format!("{:?}", a.$field),
                format!("{:?}", b.$field),
            );
        )*};
    }
    fields!(
        room,
        name,
        with,
        art,
        behind,
        picture,
        flags,
        level,
        line,
        transport,
        volume_controls,
        muted,
        equalizer,
        sound
    );
}

/// A fixture shot shows what the app draws for the same household, or it is a picture of a
/// screen nobody sees.
#[test]
fn every_fixture_is_what_the_presenter_draws() {
    let at = now();
    let drifted: Vec<(&str, Vec<String>)> = fixtures::NAMES
        .iter()
        .map(|&name| {
            let fixture = fixtures::fixture(name).expect("every name is a fixture");
            let Some((state, ui)) = scene(name, &at) else {
                return (name, vec!["no household stands for it here".to_owned()]);
            };
            let presented = present(&state, &Overlay::default(), &ui, &at);
            (name, differences(&presented, &fixture))
        })
        .filter(|(_, found)| !found.is_empty())
        .collect();
    assert!(drifted.is_empty(), "{drifted:#?}");
}
