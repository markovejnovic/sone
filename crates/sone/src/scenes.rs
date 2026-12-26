use std::collections::{BTreeMap, BTreeSet};
#[cfg(any(test, feature = "shot"))]
use {
    crate::present::present,
    jiff::tz::TimeZone,
    sone_kit::vm::{Page, Vm},
    sone_sonos::{Overlay, Track},
    std::time::{Duration, Instant, SystemTime},
    strum::{EnumString, VariantNames},
};

use sone_sonos::{
    Actions, Events, Group, GroupId, HomeTheatre, HouseholdState, Level, Makeup, Model, Phase,
    PlayMode, PlayerId, Reach, Rendering, Room, RoomId, Source, SubSettings, Surrounds, Tone,
    Transport, TransportState, TvInput, ValidModes, Volume,
};

use crate::{
    present::Now,
    ui_state::{BLANK_FOR, UiState},
};

pub const LIVING_ROOM: &str = "RINCON_LIVINGROOM01400";
pub const KITCHEN: &str = "RINCON_KITCHEN01400";
pub const BEDROOM: &str = "RINCON_BEDROOM01400";
#[cfg(any(test, feature = "shot"))]
pub const LIVING_ROOM_B: &str = "RINCON_B0LIVINGROOM01400";

#[cfg(any(test, feature = "shot"))]
/// A household a screenshot can start from, by the name `SONE_STATE` takes.
#[derive(Clone, Copy, Debug, EnumString, PartialEq, Eq, VariantNames)]
#[strum(serialize_all = "camelCase")]
pub enum Scene {
    B,
    BSound,
    OfflineSound,
    KitchenTrack,
    /// The sheet of rooms, over two rooms playing together.
    Rooms,
}

#[cfg(any(test, feature = "shot"))]
impl Scene {
    #[must_use]
    pub fn vm(self) -> Vm {
        let at = Now {
            instant: Instant::now(),
            zone: TimeZone::system(),
        };
        let (state, room, page) = match self {
            Self::B => (household_b(), LIVING_ROOM_B, Page::Keypad),
            Self::BSound => (household_b(), LIVING_ROOM_B, Page::Sound),
            Self::OfflineSound => (kitchen_offline(), KITCHEN, Page::Sound),
            Self::KitchenTrack => (kitchen_track(), KITCHEN, Page::Keypad),
            Self::Rooms => (grouped(), LIVING_ROOM, Page::Keypad),
        };
        let ui = UiState {
            page,
            rooms: self == Self::Rooms,
            ..ui(room, &at)
        };
        present(&state, &Overlay::default(), &ui, &at)
    }
}

#[cfg(any(test, feature = "shot"))]
fn kitchen_offline() -> HouseholdState {
    let mut state = household();
    if let Some(kitchen) = state.rooms.iter_mut().find(|room| room.id == id(KITCHEN)) {
        kitchen.reach = Reach::Unreachable {
            since: SystemTime::now() - Duration::from_mins(10),
        };
    }
    state
}

/// What a source offers when it can move between tracks.
pub const SKIP: Actions = Actions::NEXT.union(Actions::PREVIOUS);

#[must_use]
#[expect(
    clippy::expect_used,
    reason = "the ids are written below, not read from anywhere"
)]
pub fn id(raw: &str) -> RoomId {
    RoomId::new(PlayerId::try_new(raw).expect("the scenes' ids are RINCON_ ids"))
}

#[must_use]
pub fn ui(selected: &str, at: &Now) -> UiState {
    let launched = at.instant.checked_sub(BLANK_FOR * 2).unwrap_or(at.instant);
    UiState::new(Some(id(selected)), launched)
}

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
        surrounds: Some(Surrounds {
            model: Model::Play1,
            count: 2,
        }),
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
            group(
                &[LIVING_ROOM],
                40,
                transport(
                    TransportState::Playing,
                    Source::Tv(TvInput::Optical),
                    Actions::empty(),
                ),
            ),
        ],
        busy: BTreeSet::new(),
        membership: BTreeMap::new(),
    }
}

#[cfg(any(test, feature = "shot"))]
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
        living_room.volume = Volume::try_new(32).ok();
    }
    state.rooms.swap(1, 2);
    state
}

#[cfg(any(test, feature = "shot"))]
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

#[cfg(any(test, feature = "shot"))]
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
                Actions::PLAY | SKIP,
            ),
        )],
        busy: BTreeSet::new(),
        membership: BTreeMap::new(),
    }
}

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

#[must_use]
pub fn transport(state: TransportState, source: Source, actions: Actions) -> Transport {
    Transport {
        state,
        actions,
        source,
        track: None,
        play_mode: PlayMode::default(),
        valid: ValidModes::empty(),
        crossfade: false,
        sleep: None,
    }
}

#[must_use]
pub fn group(members: &[&str], volume: u8, transport: Transport) -> Group {
    let coordinator = members.first().copied().unwrap_or(LIVING_ROOM);
    Group {
        id: GroupId::new(format!("{coordinator}:1")),
        coordinator: id(coordinator),
        members: members.iter().map(|raw| id(raw)).collect(),
        volume: Volume::try_new(volume).ok(),
        mute: Some(false),
        transport: Some(transport),
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;
    use sone_kit::vm::Phase;

    use super::*;

    #[rstest]
    fn scene_shows_its_room(
        #[values(Scene::B, Scene::BSound, Scene::OfflineSound, Scene::KitchenTrack)] scene: Scene,
    ) {
        let vm = scene.vm();
        assert!(vm.current.is_some());
        assert_eq!(vm.phase, Phase::Ready);
    }

    #[rstest]
    #[case::one_letter("b", Scene::B)]
    #[case::words("offlineSound", Scene::OfflineSound)]
    fn scenes_go_by_their_camel_case_names(#[case] name: &str, #[case] expected: Scene) {
        assert_eq!(name.parse(), Ok(expected));
    }
}
