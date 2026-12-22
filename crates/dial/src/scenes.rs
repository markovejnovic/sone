//! Hand-made households drawn through [`present`], for the presenter's tests and for shots of
//! what the live app would show (`DIAL_STATE=bSound`, with the `shot` feature).
//!
//! dial-kit's fixtures are view models written by hand; these are household states, so a shot
//! of one checks the presenter people actually run. Household A is the docs household: Bedroom
//! a stereo pair of Five + Sub, Kitchen a One SL, Living Room a Playbar + 2 Play:1. Household B
//! is one room, Living Room, a stereo pair of One SL.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant, SystemTime},
};

use dial_kit::vm::{Page, Vm};
use dial_sonos::{
    Actions, Events, Group, GroupId, HomeTheatre, HouseholdState, Level, Makeup, Model, Overlay,
    Phase, PlayMode, PlayerId, Reach, Rendering, Room, RoomId, Source, SubSettings, Tone, Track,
    Transport, TransportState, TvInput, ValidModes, Volume,
};
use jiff::tz::TimeZone;

use crate::{
    present::{Now, present},
    ui_state::{BLANK_FOR, UiState},
};

pub const LIVING_ROOM: &str = "RINCON_LIVINGROOM01400";
pub const KITCHEN: &str = "RINCON_KITCHEN01400";
pub const BEDROOM: &str = "RINCON_BEDROOM01400";
pub const LIVING_ROOM_B: &str = "RINCON_B0LIVINGROOM01400";

/// The scenes `DIAL_STATE` names, beside dial-kit's fixtures.
pub const NAMES: &[&str] = &["b", "bSound", "offlineSound", "kitchenTrack"];

/// The view model of the scene called `name` (one of [`NAMES`]), as of now.
#[must_use]
pub fn scene(name: &str) -> Option<Vm> {
    let at = Now {
        instant: Instant::now(),
        zone: TimeZone::system(),
    };
    let (state, room, page) = match name {
        "b" => (household_b(), LIVING_ROOM_B, Page::Keypad),
        "bSound" => (household_b(), LIVING_ROOM_B, Page::Sound),
        "offlineSound" => {
            let mut state = household();
            if let Some(kitchen) = state.rooms.iter_mut().find(|room| room.id == id(KITCHEN)) {
                kitchen.reach = Reach::Unreachable {
                    since: SystemTime::now() - Duration::from_mins(10),
                };
            }
            (state, KITCHEN, Page::Sound)
        }
        "kitchenTrack" => (kitchen_track(), KITCHEN, Page::Keypad),
        _ => return None,
    };
    let ui = UiState {
        page,
        ..ui(room, &at)
    };
    Some(present(&state, &Overlay::default(), &ui, &at))
}

/// The room id `raw`, one of the constants above.
#[must_use]
#[expect(clippy::expect_used, reason = "only this module's constants come in")]
pub fn id(raw: &str) -> RoomId {
    RoomId::new(PlayerId::new(raw).expect("the scenes' ids are RINCON_ ids"))
}

/// A window that picked `selected` and launched long enough ago that the blank phase is over.
#[must_use]
pub fn ui(selected: &str, at: &Now) -> UiState {
    let launched = at.instant.checked_sub(BLANK_FOR * 2).unwrap_or(at.instant);
    UiState::new(Some(id(selected)), launched)
}

/// Household A: Living Room on TV at 40 with night sound on, Bedroom paused on line-in at 41,
/// Kitchen paused on Spotify at 25.
#[must_use]
pub fn household() -> HouseholdState {
    let living_room = Rendering {
        home_theatre: Some(HomeTheatre {
            night: true,
            speech: false,
            surround: true,
            surround_tv: Level::clamped(3),
            surround_music: Level::clamped(-2),
        }),
        bass: Tone::clamped(2),
        ..rendering(40)
    };
    let bedroom = Rendering {
        balance: Some(Tone::clamped(0)),
        sub: Some(SubSettings {
            on: true,
            gain: Level::clamped(-3),
        }),
        loudness: false,
        ..rendering(41)
    };
    let five_pair_sub = Makeup {
        main: Model::Five,
        pair: true,
        surrounds: None,
        sub: true,
    };
    let playbar = Makeup {
        main: Model::Playbar,
        pair: false,
        surrounds: Some((Model::Play1, 2)),
        sub: false,
    };
    let one_sl = Makeup {
        main: Model::OneSl,
        pair: false,
        surrounds: None,
        sub: false,
    };
    HouseholdState {
        phase: Phase::Ready,
        searching: false,
        events: Events::Live,
        rooms: vec![
            room(BEDROOM, "Bedroom", five_pair_sub, bedroom),
            room(KITCHEN, "Kitchen", one_sl, rendering(25)),
            room(LIVING_ROOM, "Living Room", playbar, living_room),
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
            group(
                &[LIVING_ROOM],
                40,
                transport(
                    TransportState::Playing,
                    Source::Tv(TvInput::Optical),
                    actions(&[]),
                ),
            ),
        ],
        busy: BTreeSet::new(),
        membership: BTreeMap::new(),
    }
}

/// [`household`] with Kitchen joined to Living Room's group, group volume 32.
#[cfg(test)]
#[must_use]
pub fn grouped() -> HouseholdState {
    let mut state = household();
    state
        .groups
        .retain(|group| group.coordinator != id(KITCHEN));
    if let Some(living_room) = state
        .groups
        .iter_mut()
        .find(|group| group.coordinator == id(LIVING_ROOM))
    {
        living_room.members.push(id(KITCHEN));
        living_room.volume = Volume::new(32);
    }
    // Tray order: groups by coordinator name, members after their coordinator.
    state.rooms.swap(1, 2);
    state
}

/// [`household`] with Kitchen on a Spotify track whose title just fits a 320 pt window's line.
fn kitchen_track() -> HouseholdState {
    let mut state = household();
    let transport = state
        .groups
        .iter_mut()
        .find(|group| group.coordinator == id(KITCHEN))
        .and_then(|group| group.transport.as_mut());
    if let Some(transport) = transport {
        transport.track = Some(Track {
            title: "Wide Wonderful Wanderings Ever".to_owned(),
            artist: Some("M83 and the Band".to_owned()),
            album: None,
        });
    }
    state
}

/// Household B: one room, Living Room, a stereo pair of One SL (S38) paused on Spotify at 22.
#[must_use]
pub fn household_b() -> HouseholdState {
    let pair = Makeup {
        main: Model::from_description("S38", "One SL"),
        pair: true,
        surrounds: None,
        sub: false,
    };
    let rendering = Rendering {
        balance: Some(Tone::clamped(0)),
        ..rendering(22)
    };
    HouseholdState {
        phase: Phase::Ready,
        searching: false,
        events: Events::Live,
        rooms: vec![room(LIVING_ROOM_B, "Living Room", pair, rendering)],
        groups: vec![group(
            &[LIVING_ROOM_B],
            22,
            transport(
                TransportState::Paused,
                Source::Spotify,
                actions(&["play", "skip"]),
            ),
        )],
        busy: BTreeSet::new(),
        membership: BTreeMap::new(),
    }
}

/// A room at `volume`, unmuted, flat, loudness on.
#[must_use]
pub fn rendering(volume: u8) -> Rendering {
    Rendering {
        volume: Volume::clamped(i32::from(volume)),
        mute: false,
        bass: Tone::clamped(0),
        treble: Tone::clamped(0),
        loudness: true,
        balance: None,
        home_theatre: None,
        sub: None,
    }
}

/// A room that answers, called `name`.
#[must_use]
pub fn room(raw: &str, name: &str, makeup: Makeup, rendering: Rendering) -> Room {
    Room {
        id: id(raw),
        name: name.to_owned(),
        makeup,
        reach: Reach::Ok,
        rendering: Some(rendering),
    }
}

/// A transport with no track, play modes off and unavailable, no crossfade or sleep timer.
#[must_use]
pub fn transport(state: TransportState, source: Source, actions: Actions) -> Transport {
    Transport {
        state,
        actions,
        source,
        track: None,
        play_mode: PlayMode::default(),
        valid: ValidModes::NONE,
        crossfade: false,
        sleep: None,
    }
}

/// A group of `members`, the first leading, at `volume`.
#[must_use]
pub fn group(members: &[&str], volume: u8, transport: Transport) -> Group {
    let coordinator = members.first().copied().unwrap_or(LIVING_ROOM);
    Group {
        id: GroupId::new(format!("{coordinator}:1")),
        coordinator: id(coordinator),
        members: members.iter().map(|raw| id(raw)).collect(),
        volume: Volume::new(volume),
        mute: Some(false),
        transport: Some(transport),
    }
}

/// The transport actions named in `offered` (`play`, `pause`, `stop`, `skip`).
#[must_use]
pub fn actions(offered: &[&str]) -> Actions {
    let has = |action| offered.contains(&action);
    Actions {
        play: has("play"),
        pause: has("pause"),
        stop: has("stop"),
        next: has("skip"),
        previous: has("skip"),
    }
}

#[cfg(test)]
mod tests {
    use dial_kit::vm::Phase;

    use super::*;

    /// A shot of a scene that presents nothing would pass for the presenter's output.
    #[test]
    fn every_scene_shows_its_room() {
        for name in NAMES {
            let vm = scene(name);
            assert!(
                vm.as_ref().and_then(|vm| vm.current.as_ref()).is_some(),
                "{name} shows no room"
            );
            assert_eq!(vm.map(|vm| vm.phase), Some(Phase::Ready), "{name}");
        }
    }
}
