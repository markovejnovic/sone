use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant, SystemTime},
};

use jiff::tz::TimeZone;
use rstest::rstest;
use sone_kit::{
    fixtures::Fixture,
    vm::{Current, Digit, Page, Vm},
};
use sone_sonos::{
    Actions, ControlKey, Events, HomeTheatre, HouseholdState, Level, Makeup, Model, Notice,
    Overlay, Phase, Reach, Rendering, Source, SubSettings, Surrounds, Tone, Track, TransportState,
    TvInput, Volume,
};
use strum::VariantArray as _;

use crate::{
    dispatch::{Desk, on_fault, on_notice},
    present::{Now, present},
    scenes::{SKIP, group, id, rendering, room, transport, ui},
    ui_state::{Entry, UiState},
};

const BEDROOM: &str = "RINCON_BEDROOM";
const KITCHEN: &str = "RINCON_KITCHEN";
const LIVING_ROOM: &str = "RINCON_LIVING_ROOM";

fn now() -> Now {
    Now {
        instant: Instant::now(),
        zone: TimeZone::UTC,
    }
}

fn since_18_02() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_hours(499_386) + Duration::from_mins(2)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LivingRoom {
    Queue,
    Tv,
}

fn household(living_room: LivingRoom) -> HouseholdState {
    let (source, offered, track) = match living_room {
        LivingRoom::Queue => (
            Source::Queue,
            Actions::PAUSE | SKIP,
            Some(Track {
                title: "Harbour Lights".into(),
                artist: Some("The Quiet Hours".into()),
                album: None,
            }),
        ),
        LivingRoom::Tv => (Source::Tv(TvInput::Optical), Actions::empty(), None),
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
                makeup(
                    Model::Playbar,
                    false,
                    Some(Surrounds {
                        model: Model::Play1,
                        count: 2,
                    }),
                    false,
                ),
                living_room,
            ),
        ],
        groups: vec![
            group(
                &[BEDROOM],
                41,
                transport(TransportState::Paused, Source::LineIn, Actions::PLAY),
            ),
            group(
                &[KITCHEN],
                25,
                transport(
                    TransportState::Paused,
                    Source::Spotify,
                    Actions::PLAY | SKIP,
                ),
            ),
            group(&[LIVING_ROOM], 40, playing),
        ],
        busy: BTreeSet::new(),
        membership: BTreeMap::new(),
    }
}

fn grouped() -> HouseholdState {
    let mut state = household(LivingRoom::Queue);
    state
        .groups
        .retain(|group| group.coordinator != id(KITCHEN));
    for group in &mut state.groups {
        if group.coordinator == id(LIVING_ROOM) {
            group.members.push(id(KITCHEN));
            group.volume = Volume::try_new(32).ok();
        }
    }
    state.rooms.swap(1, 2);
    state
}

fn scene(fixture: Fixture, at: &Now) -> (HouseholdState, UiState) {
    let queue = || household(LivingRoom::Queue);
    let tv = || household(LivingRoom::Tv);
    let on = |selected, page| UiState {
        page,
        ..ui(selected, at)
    };
    match fixture {
        Fixture::Main => (queue(), ui(LIVING_ROOM, at)),
        Fixture::Entry => (queue(), typing(at)),
        Fixture::Polling => {
            let state = HouseholdState {
                events: Events::Polling,
                ..queue()
            };
            (state, ui(LIVING_ROOM, at))
        }
        Fixture::Paused => (tv(), ui(BEDROOM, at)),
        Fixture::Tv => (tv(), ui(LIVING_ROOM, at)),
        Fixture::Muted => (muted(), ui(LIVING_ROOM, at)),
        Fixture::Grouped => (grouped(), ui(LIVING_ROOM, at)),
        Fixture::Sound => (tv(), on(LIVING_ROOM, Page::Sound)),
        Fixture::SoundBedroom => (tv(), on(BEDROOM, Page::Sound)),
        Fixture::SoundKitchen => (tv(), on(KITCHEN, Page::Sound)),
        Fixture::Offline => (kitchen_offline(), ui(KITCHEN, at)),
        Fixture::PauseAll => paused_all(at),
        Fixture::Fault => faulted(at),
        Fixture::Blank => (
            HouseholdState::discovering(),
            UiState::new(None, at.instant),
        ),
        Fixture::Discovering => (
            HouseholdState::discovering(),
            UiState::new(None, ui(KITCHEN, at).launched),
        ),
        Fixture::NoneFound => {
            let state = HouseholdState {
                phase: Phase::NoneFound,
                searching: false,
                ..HouseholdState::discovering()
            };
            (state, ui(KITCHEN, at))
        }
    }
}

fn typing(at: &Now) -> UiState {
    let mut entry = Entry::new(at.instant);
    entry.push(Digit::try_new(3).unwrap(), at.instant);
    UiState {
        entry: Some(entry),
        ..ui(LIVING_ROOM, at)
    }
}

fn paused_all(at: &Now) -> (HouseholdState, UiState) {
    let state = household(LivingRoom::Tv);
    let mut ui = ui(LIVING_ROOM, at);
    let notice = Notice::PausedAll {
        paused: vec![id(BEDROOM), id(KITCHEN)],
        skipped: vec![id(LIVING_ROOM)],
    };
    on_notice(&notice, &state, &mut ui, at);
    (state, ui)
}

fn faulted(at: &Now) -> (HouseholdState, UiState) {
    let state = household(LivingRoom::Tv);
    let mut ui = ui(KITCHEN, at);
    on_fault(
        &ControlKey::Mute(id(KITCHEN)),
        &id(KITCHEN),
        Desk {
            state: &state,
            overlay: &mut Overlay::default(),
            ui: &mut ui,
            now: at,
        },
    );
    (state, ui)
}

fn kitchen_offline() -> HouseholdState {
    let mut state = household(LivingRoom::Tv);
    for room in &mut state.rooms {
        if room.id == id(KITCHEN) {
            room.reach = Reach::Unreachable {
                since: since_18_02(),
            };
        }
    }
    state
}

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
            vm.flashes.iter().map(|f| f.control).collect::<Vec<_>>()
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
        room, name, with, art, behind, picture, flags, volume, line, transport, muted, sound
    );
}

#[rstest]
fn every_fixture_is_what_the_presenter_draws() {
    let at = now();
    let drifted: Vec<(Fixture, Vec<String>)> = Fixture::VARIANTS
        .iter()
        .map(|&fixture| {
            let (state, ui) = scene(fixture, &at);
            let presented = present(&state, &Overlay::default(), &ui, &at);
            (fixture, differences(&presented, &fixture.vm()))
        })
        .filter(|(_, found)| !found.is_empty())
        .collect();
    assert!(drifted.is_empty(), "{drifted:#?}");
}
