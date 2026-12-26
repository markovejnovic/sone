use std::{
    ops::Range,
    time::{Instant, SystemTime},
};

use gpui::SharedString;
use jiff::{Timestamp, tz::TimeZone};
use sone_kit::vm::{
    Art, Caption, Center, Channel, Current, Flag, HomeTheatre, Line, Member, Page, Phase,
    PictureState, Plate, RoomKey, RoomsSheet, SheetGroup, SheetRoom, SoundPage, SourceTag,
    TransportKeys, TrayKey, Vm, VolumeReadout, With,
};
use sone_sonos::{
    Actions, ControlKey, Events, HouseholdState, Makeup, MembershipChange, Model, Overlay,
    PlayPause, Reach, Room, RoomId, Shown, Source, Transport, TvInput,
};
use sone_units::{Tone, Volume};

use crate::{
    here::{Here, is_offline, plays},
    ui_state::{Entry, UiState},
};

#[derive(Clone, Debug)]
pub struct Now {
    pub instant: Instant,
    pub zone: TimeZone,
}

#[must_use]
pub fn present(state: &HouseholdState, overlay: &Overlay, ui: &UiState, now: &Now) -> Vm {
    let view = View {
        state,
        overlay,
        now: now.instant,
    };
    let phase = match state.phase {
        sone_sonos::Phase::Discovering if ui.blank(now.instant) => Phase::Blank,
        sone_sonos::Phase::Discovering => Phase::Discovering,
        sone_sonos::Phase::Ready if lost(state) && state.searching => Phase::Discovering,
        sone_sonos::Phase::Ready if !lost(state) => Phase::Ready,
        sone_sonos::Phase::Ready | sone_sonos::Phase::NoneFound => Phase::NoneFound,
    };
    let here = match phase {
        Phase::Ready => Here::current(state, ui),
        Phase::Blank | Phase::Discovering | Phase::NoneFound => None,
    };
    let tray = match phase {
        Phase::Ready => state
            .rooms
            .iter()
            .map(|room| tray_key(&view, room, here.as_ref().map(|here| here.room)))
            .collect(),
        Phase::Blank | Phase::Discovering | Phase::NoneFound => Vec::new(),
    };
    let page = match &here {
        Some(here) if !here.offline() => ui.page,
        Some(_) | None => Page::Keypad,
    };
    Vm {
        phase,
        polling: state.events == Events::Polling,
        tray,
        bracket: here.as_ref().and_then(|here| bracket(state, here.room)),
        current: here.as_ref().map(|here| current(&view, here, ui, now)),
        page,
        rooms: here
            .as_ref()
            .filter(|_| ui.rooms)
            .map(|here| rooms_sheet(&view, here, ui)),
        flashes: ui.flashes.clone(),
    }
}

fn lost(state: &HouseholdState) -> bool {
    state.rooms.iter().all(is_offline)
}

#[must_use]
pub fn room_key(id: &RoomId) -> RoomKey {
    RoomKey::new(id.as_str().to_owned().into())
}

#[must_use]
pub const fn art(makeup: &Makeup) -> Art {
    match (&makeup.main, makeup.pair) {
        (Model::Five, false) => Art::Five,
        (Model::Five, true) => Art::FivePair,
        (Model::OneSl, false) => Art::OneSl,
        (Model::OneSl, true) => Art::OneSlPair,
        (Model::Play1, false) => Art::Play1,
        (Model::Play1, true) => Art::Play1Pair,
        (Model::Playbar, _) => Art::Playbar,
        (Model::Sub, _) => Art::Sub,
        (Model::Other { .. } | Model::Unknown, false) => Art::Generic,
        (Model::Other { .. } | Model::Unknown, true) => Art::GenericPair,
    }
}

struct View<'a> {
    state: &'a HouseholdState,
    overlay: &'a Overlay,
    now: Instant,
}

impl View<'_> {
    fn shown<T: Into<Shown> + TryFrom<Shown>>(&self, key: &ControlKey, confirmed: T) -> T {
        self.overlay
            .shown(key, confirmed, &self.state.busy, self.now)
    }
}

fn tray_key(view: &View, room: &Room, selected: Option<&Room>) -> TrayKey {
    let rendering = room.rendering.as_ref();
    let picture = if is_offline(room) {
        PictureState::Offline
    } else if !plays(view.state, &room.id) {
        PictureState::Paused
    } else if rendering.is_some_and(|r| r.mute) {
        PictureState::Muted
    } else {
        PictureState::Playing {
            volume: rendering.map_or(Volume::ZERO, |r| r.volume),
        }
    };
    TrayKey {
        room: room_key(&room.id),
        name: room.name.clone().into(),
        art: art(&room.makeup),
        picture,
        selected: selected.is_some_and(|selected| selected.id == room.id),
    }
}

fn rooms_sheet(view: &View, here: &Here, ui: &UiState) -> RoomsSheet {
    let mut rooms: Vec<&Room> = view.state.rooms.iter().collect();
    rooms.sort_by_cached_key(|room| (room.name.to_lowercase(), room.id.clone()));
    RoomsSheet {
        rooms: rooms
            .into_iter()
            .map(|room| sheet_room(view, here, room))
            .collect(),
        group: here.grouped().then(|| SheetGroup {
            volume: shown_volume(view, here),
            muted: shown_mute(view, here),
        }),
        message: ui.message(view.now).cloned(),
        can_group_all: !here.offline() && view.state.rooms.iter().any(|room| !here.holds(&room.id)),
        can_ungroup_all: view
            .state
            .groups
            .iter()
            .any(|group| group.members.len() > 1),
    }
}

fn sheet_room(view: &View, here: &Here, room: &Room) -> SheetRoom {
    let change = view.state.membership.get(&room.id);
    // A change on its way shows as done.
    let member = match change {
        Some(MembershipChange::Joining { to }) => here.holds(to),
        Some(MembershipChange::Leaving) => room.id == here.room.id,
        None => here.holds(&room.id),
    };
    let rendering = room.rendering.as_ref();
    let volume = rendering.map(|r| view.shown(&ControlKey::Volume(room.id.clone()), r.volume));
    let muted = rendering.is_some_and(|r| view.shown(&ControlKey::Mute(room.id.clone()), r.mute));
    SheetRoom {
        room: room_key(&room.id),
        name: room.name.clone().into(),
        art: art(&room.makeup),
        picture: if is_offline(room) {
            PictureState::Offline
        } else if !plays(view.state, &room.id) {
            PictureState::Paused
        } else if muted {
            PictureState::Muted
        } else {
            PictureState::Playing {
                volume: volume.unwrap_or(Volume::ZERO),
            }
        },
        member: if member {
            Member::In {
                volume: volume.filter(|_| !is_offline(room)),
                muted,
            }
        } else {
            Member::Out {
                note: note(view.state, room),
            }
        },
        locked: is_offline(room) || here.offline() || (!here.grouped() && room.id == here.room.id),
        pending: change.is_some(),
    }
}

/// What a room outside the group is doing.
fn note(state: &HouseholdState, room: &Room) -> SharedString {
    if is_offline(room) {
        return SharedString::new_static("Not responding");
    }
    let Some(transport) = state
        .group_of(&room.id)
        .and_then(|group| group.transport.as_ref())
        .filter(|transport| transport.is_playing())
    else {
        return SharedString::new_static("Paused");
    };
    transport.track.as_ref().map_or_else(
        || SharedString::new_static("Playing"),
        |track| track.title.clone().into(),
    )
}

fn bracket(state: &HouseholdState, room: &Room) -> Option<Range<usize>> {
    let group = state.group_of(&room.id)?;
    if group.members.len() < 2 {
        return None;
    }
    let indices: Vec<usize> = state
        .rooms
        .iter()
        .enumerate()
        .filter(|(_, other)| group.members.contains(&other.id))
        .map(|(i, _)| i)
        .collect();
    Some(*indices.first()?..*indices.last()? + 1)
}

fn current(view: &View, here: &Here, ui: &UiState, now: &Now) -> Current {
    let room = here.room;
    let offline = here.offline();
    let muted = shown_mute(view, here);
    let volume = shown_volume(view, here);
    let sound = sound_page(view, here);
    let home_theatre = sound.home_theatre;
    let line = match (ui.message(now.instant), &room.reach) {
        (Some(message), _) => Line::Message(message.clone()),
        (None, Reach::Unreachable { since }) => Line::Offline(
            format!(
                "Not responding since {}, trying again",
                clock(*since, &now.zone)
            )
            .into(),
        ),
        (None, Reach::Ok) => now_playing(here.transport()),
    };

    Current {
        room: room_key(&room.id),
        name: room.name.clone().into(),
        with: here.others.first().map(|first| With {
            first: first.name.clone().into(),
            count: here.others.len(),
        }),
        art: art(&room.makeup),
        behind: here.others.first().map(|first| art(&first.makeup)),
        picture: picture(here, muted, volume),
        flags: flags(home_theatre),
        volume: VolumeReadout {
            value: volume.filter(|_| !offline),
            caption: caption(here),
            entry: ui.entry.as_ref().map(Entry::text),
        },
        line,
        transport: transport_keys(here),
        muted,
        sound,
    }
}

fn shown_volume(view: &View, here: &Here) -> Option<Volume> {
    let confirmed = here.confirmed_volume()?;
    Some(view.shown(&here.volume_key(), confirmed))
}

fn shown_mute(view: &View, here: &Here) -> bool {
    here.confirmed_mute()
        .is_some_and(|confirmed| view.shown(&here.mute_key(), confirmed))
}

fn picture(here: &Here, muted: bool, volume: Option<Volume>) -> PictureState {
    if here.offline() {
        return PictureState::Offline;
    }
    if !here.playing() {
        return PictureState::Paused;
    }
    if muted {
        return PictureState::Muted;
    }
    PictureState::Playing {
        volume: volume.unwrap_or(Volume::ZERO),
    }
}

fn caption(here: &Here) -> Option<Caption> {
    if here.offline() {
        return Some(Caption::Offline);
    }
    here.grouped().then_some(Caption::GroupVolume)
}

fn flags(home_theatre: Option<HomeTheatre>) -> Vec<Flag> {
    let Some(HomeTheatre { night, speech, .. }) = home_theatre else {
        return Vec::new();
    };
    [night.then_some(Flag::Night), speech.then_some(Flag::Speech)]
        .into_iter()
        .flatten()
        .collect()
}

fn now_playing(transport: Option<&Transport>) -> Line {
    let Some(transport) = transport else {
        return Line::Nothing;
    };
    let track = transport.track.as_ref();
    let titled = |tag: Option<SourceTag>| {
        track.map_or(Line::Nothing, |track| Line::Playing {
            tag,
            title: track.title.clone().into(),
            rest: track.artist.clone().map(SharedString::from),
        })
    };
    match &transport.source {
        Source::Tv(input) => Line::Playing {
            tag: None,
            title: SharedString::new_static("TV"),
            rest: Some(SharedString::new_static(match input {
                TvInput::Optical => "optical",
                TvInput::Hdmi => "HDMI ARC",
            })),
        },
        Source::LineIn => Line::Playing {
            tag: None,
            title: SharedString::new_static("Line-In"),
            rest: None,
        },
        Source::Spotify => streamed(transport, SourceTag::Spotify),
        Source::AirPlay => streamed(transport, SourceTag::AirPlay),
        Source::Queue | Source::Radio | Source::Other(_) => titled(None),
        Source::Nothing => Line::Nothing,
    }
}

fn streamed(transport: &Transport, tag: SourceTag) -> Line {
    let tag = Some(tag);
    let Some(track) = &transport.track else {
        return Line::Playing {
            tag,
            title: SharedString::new_static(if transport.is_playing() {
                "Playing"
            } else {
                "Paused"
            }),
            rest: None,
        };
    };
    Line::Playing {
        tag,
        title: track.title.clone().into(),
        rest: track.artist.clone().map(SharedString::from),
    }
}

fn source_name(source: &Source) -> Option<&str> {
    Some(match source {
        Source::Tv(_) => "TV",
        Source::LineIn => "Line-In",
        Source::Spotify => "Spotify",
        Source::AirPlay => "AirPlay",
        Source::Queue => "the queue",
        Source::Radio => "radio",
        Source::Other(scheme) => scheme,
        Source::Nothing => return None,
    })
}

fn plate(source: &Source) -> Plate {
    match source {
        Source::Tv(_) => Plate::Tv,
        Source::LineIn => Plate::LineIn,
        Source::Spotify
        | Source::AirPlay
        | Source::Queue
        | Source::Radio
        | Source::Other(_)
        | Source::Nothing => {
            source_name(source).map_or(Plate::Unnamed, |name| Plate::Source(name.to_owned().into()))
        }
    }
}

fn transport_keys(here: &Here) -> TransportKeys {
    let Some(transport) = here.transport().filter(|_| !here.offline()) else {
        return TransportKeys {
            previous: false,
            center: Center::Disabled,
            next: false,
        };
    };
    let center = match transport.play_pause() {
        Some(PlayPause::Pause) => Center::Pause,
        Some(PlayPause::Stop) => Center::Stop,
        Some(PlayPause::Play) => Center::Play,
        None if transport.is_playing() => Center::Plate(plate(&transport.source)),
        None => Center::Disabled,
    };
    TransportKeys {
        previous: transport.actions.contains(Actions::PREVIOUS),
        center,
        next: transport.actions.contains(Actions::NEXT),
    }
}

#[must_use]
pub fn unpausable(transport: &Transport) -> Option<String> {
    if !transport.is_playing() || transport.play_pause().is_some() {
        return None;
    }
    let name = source_name(&transport.source).unwrap_or("This source");
    Some(format!("{name} can’t be paused, use Mute (M)"))
}

#[must_use]
pub fn rooms(count: usize) -> String {
    match count {
        1 => "1 room".to_owned(),
        count => format!("{count} rooms"),
    }
}

fn sound_page(view: &View, here: &Here) -> SoundPage {
    let room = &here.room.id;
    let rendering = here.rendering();
    let target = here.surround_target();
    SoundPage {
        bass: rendering.map_or(Tone::ZERO, |r| {
            view.shown(&ControlKey::Bass(room.clone()), r.bass)
        }),
        treble: rendering.map_or(Tone::ZERO, |r| {
            view.shown(&ControlKey::Treble(room.clone()), r.treble)
        }),
        loudness: rendering
            .is_some_and(|r| view.shown(&ControlKey::Loudness(room.clone()), r.loudness)),
        home_theatre: rendering
            .and_then(|r| r.home_theatre)
            .map(|ht| HomeTheatre {
                night: view.shown(&ControlKey::Night(room.clone()), ht.night),
                speech: view.shown(&ControlKey::Speech(room.clone()), ht.speech),
                surround: Channel {
                    on: view.shown(&ControlKey::Surround(room.clone()), ht.surround),
                    level: view.shown(
                        &ControlKey::SurroundLevel(room.clone()),
                        match target {
                            sone_sonos::SurroundTarget::Tv => ht.surround_tv,
                            sone_sonos::SurroundTarget::Music => ht.surround_music,
                        },
                    ),
                },
            }),
        balance: rendering
            .and_then(|r| r.balance)
            .map(|balance| view.shown(&ControlKey::Balance(room.clone()), balance)),
        sub: rendering.and_then(|r| r.sub).map(|sub| Channel {
            on: view.shown(&ControlKey::Sub(room.clone()), sub.on),
            level: view.shown(&ControlKey::SubGain(room.clone()), sub.gain),
        }),
    }
}

fn clock(at: SystemTime, zone: &TimeZone) -> String {
    Timestamp::try_from(at).map_or_else(
        |_| "--:--".to_owned(),
        |at| {
            at.to_zoned_datetime(zone.clone())
                .strftime("%H:%M")
                .to_string()
        },
    )
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    reason = "the lint only excuses private test modules"
)]
pub mod tests {
    use std::time::Duration;

    use rstest::rstest;
    use sone_sonos::Track;
    use sone_units::Level;

    use super::*;
    pub use crate::scenes::{
        BEDROOM, KITCHEN, LIVING_ROOM, LIVING_ROOM_B, grouped, household, household_b, id, ui,
    };

    pub fn now() -> Now {
        Now {
            instant: Instant::now(),
            zone: TimeZone::UTC,
        }
    }

    pub fn noon() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_hours(499_380)
    }

    fn vm(state: &HouseholdState, selected: &str) -> Vm {
        let at = now();
        present(state, &Overlay::default(), &ui(selected, &at), &at)
    }

    fn current_of(state: &HouseholdState, selected: &str) -> Current {
        vm(state, selected).current.unwrap()
    }

    #[rstest]
    fn living_room_on_tv_shows_the_plate_and_night_sound() {
        let current = current_of(&household(), LIVING_ROOM);
        assert_eq!(
            current.transport,
            TransportKeys {
                previous: false,
                center: Center::Plate(Plate::Tv),
                next: false,
            }
        );
        assert_eq!(current.flags, [Flag::Night]);
        let home_theatre = current.sound.home_theatre.unwrap();
        assert_eq!(
            home_theatre.surround,
            Channel {
                on: true,
                level: Level::clamped(3)
            }
        );
        assert_eq!(
            current.line,
            Line::Playing {
                tag: None,
                title: "TV".into(),
                rest: Some("optical".into())
            }
        );
        assert_eq!(
            current.picture,
            PictureState::Playing {
                volume: Volume::clamped(40)
            }
        );
    }

    #[rstest]
    fn bedroom_on_line_in_offers_play_balance_and_sub() {
        let current = current_of(&household(), BEDROOM);
        assert_eq!(
            current.transport,
            TransportKeys {
                previous: false,
                center: Center::Play,
                next: false,
            }
        );
        assert_eq!(current.sound.balance, Some(Tone::ZERO));
        assert_eq!(
            current.sound.sub,
            Some(Channel {
                on: true,
                level: Level::clamped(-3)
            })
        );
        assert_eq!(current.sound.home_theatre, None);
        assert_eq!(current.art, Art::FivePair);
        assert_eq!(current.picture, PictureState::Paused);
    }

    #[rstest]
    fn kitchen_on_spotify_offers_play_and_skips() {
        let current = current_of(&household(), KITCHEN);
        assert_eq!(current.transport.center, Center::Play);
        assert!(current.transport.previous && current.transport.next);
        assert_eq!(
            current.line,
            Line::Playing {
                tag: Some(SourceTag::Spotify),
                title: "Paused".into(),
                rest: None
            }
        );
        assert_eq!(current.art, Art::OneSl);
    }

    #[rstest]
    fn spotify_track_shows_title_and_artist() {
        let mut state = household();
        let kitchen = state
            .groups
            .iter_mut()
            .find(|group| group.coordinator == id(KITCHEN))
            .and_then(|group| group.transport.as_mut())
            .unwrap();
        kitchen.track = Some(Track {
            title: "Good Lies".into(),
            artist: Some("Overmono".into()),
            album: None,
        });
        assert_eq!(
            current_of(&state, KITCHEN).line,
            Line::Playing {
                tag: Some(SourceTag::Spotify),
                title: "Good Lies".into(),
                rest: Some("Overmono".into())
            }
        );
    }

    #[rstest]
    fn grouped_rooms_show_the_group() {
        let state = grouped();
        let vm = vm(&state, LIVING_ROOM);
        let names: Vec<&str> = vm.tray.iter().map(|key| key.name.as_ref()).collect();
        assert_eq!(names, ["Bedroom", "Living Room", "Kitchen"]);
        assert_eq!(vm.bracket, Some(1..3));
        let current = vm.current.unwrap();
        assert_eq!(
            current.with,
            Some(With {
                first: "Kitchen".into(),
                count: 1
            })
        );
        assert_eq!(current.behind, Some(Art::OneSl));
        assert_eq!(current.volume.caption, Some(Caption::GroupVolume));
        assert_eq!(current.volume.value, Some(Volume::clamped(32)));
    }

    #[rstest]
    fn group_member_names_its_leader() {
        let current = current_of(&grouped(), KITCHEN);
        assert_eq!(current.with.unwrap().first.as_ref(), "Living Room");
        assert_eq!(current.volume.value, Some(Volume::clamped(32)));
    }

    #[rstest]
    fn muted_room_greys_its_numeral() {
        let mut state = household();
        state.rooms[2].rendering.as_mut().unwrap().mute = true;
        let current = current_of(&state, LIVING_ROOM);
        assert!(current.muted);
        assert_eq!(current.picture, PictureState::Muted);
        assert_eq!(current.flags, [Flag::Night]);
    }

    #[rstest]
    fn flags_run_in_priority_order() {
        let mut state = household();
        let living_room = state.rooms[2].rendering.as_mut().unwrap();
        living_room.mute = true;
        if let Some(ht) = living_room.home_theatre.as_mut() {
            ht.speech = true;
        }
        let current = current_of(&state, LIVING_ROOM);
        assert_eq!(current.flags, [Flag::Night, Flag::Speech]);
    }

    #[rstest]
    fn unreachable_room_is_offline_but_selectable() {
        let at = now();
        let mut state = household();
        state.rooms[1].reach = Reach::Unreachable {
            since: noon() - Duration::from_secs(600),
        };
        let vm = present(&state, &Overlay::default(), &ui(KITCHEN, &at), &at);
        assert!(vm.tray[1].offline() && vm.tray[1].selected);
        let current = vm.current.unwrap();
        assert_eq!(current.picture, PictureState::Offline);
        assert_eq!(current.volume.value, None);
        assert_eq!(current.volume.caption, Some(Caption::Offline));
        assert_eq!(
            current.line,
            Line::Offline("Not responding since 11:50, trying again".into())
        );
        assert_eq!(current.transport.center, Center::Disabled);
        assert!(current.offline());
    }

    #[rstest]
    fn blocked_events_show_polling() {
        let mut state = household();
        state.events = Events::Polling;
        assert!(vm(&state, LIVING_ROOM).polling);
        assert!(!vm(&household(), LIVING_ROOM).polling);
    }

    #[rstest]
    fn overlay_wins_while_the_write_is_quiet() {
        let at = now();
        let state = household();
        let mut overlay = Overlay::default();
        overlay.set(
            ControlKey::Volume(id(LIVING_ROOM)),
            Volume::clamped(55),
            at.instant,
        );
        let shown = |instant| {
            let at = Now { instant, ..now() };
            present(&state, &overlay, &ui(LIVING_ROOM, &at), &at)
                .current
                .unwrap()
                .volume
                .value
        };
        assert_eq!(shown(at.instant), Some(Volume::clamped(55)));
        assert_eq!(
            shown(at.instant + Overlay::QUIET),
            Some(Volume::clamped(40))
        );
    }

    #[rstest]
    #[case::blank(Duration::from_millis(100), Phase::Blank)]
    #[case::discovering(Duration::from_millis(500), Phase::Discovering)]
    fn discovery_starts_blank(#[case] since_launch: Duration, #[case] phase: Phase) {
        let at = now();
        let ui = UiState::new(None, at.instant.checked_sub(since_launch).unwrap());
        let vm = present(
            &HouseholdState::discovering(),
            &Overlay::default(),
            &ui,
            &at,
        );
        assert_eq!(vm.phase, phase);
        assert!(vm.tray.is_empty() && vm.current.is_none());
    }

    #[rstest]
    fn without_a_choice_the_playing_room_is_current() {
        let at = now();
        let ui = UiState::new(
            None,
            at.instant.checked_sub(Duration::from_secs(5)).unwrap(),
        );
        let vm = present(&household(), &Overlay::default(), &ui, &at);
        assert_eq!(vm.current.unwrap().name.as_ref(), "Living Room");
    }

    fn speakers(main: Model, pair: bool) -> Makeup {
        Makeup {
            main,
            pair,
            surrounds: None,
            sub: false,
        }
    }

    fn era_100() -> Model {
        Model::Other {
            number: "S39".into(),
            name: "Era 100".into(),
        }
    }

    #[rstest]
    #[case::five(Model::Five, Art::Five)]
    #[case::one_sl(Model::OneSl, Art::OneSl)]
    #[case::playbar(Model::Playbar, Art::Playbar)]
    #[case::play1(Model::Play1, Art::Play1)]
    #[case::sub(Model::Sub, Art::Sub)]
    #[case::other(era_100(), Art::Generic)]
    #[case::unknown(Model::Unknown, Art::Generic)]
    fn art_follows_the_model(#[case] model: Model, #[case] expected: Art) {
        assert_eq!(art(&speakers(model, false)), expected);
    }

    #[rstest]
    #[case::five(Model::Five, Art::FivePair)]
    #[case::one_sl(Model::OneSl, Art::OneSlPair)]
    #[case::play1(Model::Play1, Art::Play1Pair)]
    #[case::other(era_100(), Art::GenericPair)]
    fn stereo_pair_draws_two_speakers(#[case] model: Model, #[case] expected: Art) {
        assert_eq!(art(&speakers(model, true)), expected);
    }

    #[rstest]
    fn lone_pair_is_drawn_as_its_pair_everywhere() {
        let vm = vm(&household_b(), LIVING_ROOM_B);
        let pair = Art::OneSlPair;
        let current = vm.current.unwrap();
        assert_eq!(current.art, pair);
        assert_eq!(vm.tray[0].art, pair);
        assert_eq!((current.with, vm.bracket), (None, None));
    }

    #[rstest]
    #[case::offline(true, Page::Keypad)]
    #[case::back(false, Page::Sound)]
    fn unreachable_room_closes_its_page(#[case] offline: bool, #[case] shown: Page) {
        let at = now();
        let mut state = household();
        if offline {
            state.rooms[1].reach = Reach::Unreachable { since: noon() };
        }
        let mut ui = ui(KITCHEN, &at);
        ui.page = Page::Sound;
        assert_eq!(present(&state, &Overlay::default(), &ui, &at).page, shown);
    }

    #[rstest]
    #[case::searching(3, true, Phase::Discovering)]
    #[case::not_found(3, false, Phase::NoneFound)]
    #[case::one_answers(2, true, Phase::Ready)]
    fn a_lost_household_shows_the_search(
        #[case] down: usize,
        #[case] searching: bool,
        #[case] phase: Phase,
    ) {
        let at = now();
        let mut state = household();
        state.searching = searching;
        for room in state.rooms.iter_mut().take(down) {
            room.reach = Reach::Unreachable { since: noon() };
        }
        let mut ui = ui(KITCHEN, &at);
        ui.page = Page::Sound;
        let vm = present(&state, &Overlay::default(), &ui, &at);
        assert_eq!(vm.phase, phase);
        let ready = phase == Phase::Ready;
        assert_eq!(
            !vm.tray.is_empty(),
            ready,
            "the tray is a ghost while it is lost"
        );
        assert_eq!(vm.current.is_some(), ready);
        if !ready {
            assert_eq!(vm.page, Page::Keypad);
        }
    }

    fn sheet(state: &HouseholdState, selected: &str) -> RoomsSheet {
        let at = now();
        let mut ui = ui(selected, &at);
        ui.rooms = true;
        present(state, &Overlay::default(), &ui, &at).rooms.unwrap()
    }

    /// Each row's name, whether it is ticked, and whether the tick is locked.
    fn ticks(sheet: &RoomsSheet) -> Vec<(&str, bool, bool)> {
        sheet
            .rooms
            .iter()
            .map(|row| {
                let ticked = matches!(row.member, Member::In { .. });
                (row.name.as_ref(), ticked, row.locked)
            })
            .collect()
    }

    #[test]
    fn sheet_lists_every_room_by_name_and_ticks_the_group() {
        let sheet = sheet(&grouped(), LIVING_ROOM);
        assert_eq!(
            ticks(&sheet),
            [
                ("Bedroom", false, false),
                ("Kitchen", true, false),
                ("Living Room", true, false),
            ]
        );
        assert!(sheet.group.is_some());
        assert!(sheet.can_group_all && sheet.can_ungroup_all);
    }

    #[test]
    fn a_room_alone_cannot_untick_itself_and_has_no_group_volume() {
        let sheet = sheet(&household(), KITCHEN);
        assert_eq!(
            ticks(&sheet),
            [
                ("Bedroom", false, false),
                ("Kitchen", true, true),
                ("Living Room", false, false),
            ]
        );
        assert_eq!(sheet.group, None);
        assert!(!sheet.can_ungroup_all);
    }

    #[rstest]
    #[case::joining(MembershipChange::Joining { to: id(LIVING_ROOM) }, BEDROOM, true)]
    #[case::leaving(MembershipChange::Leaving, KITCHEN, false)]
    fn a_change_on_its_way_shows_as_done(
        #[case] change: MembershipChange,
        #[case] room: &str,
        #[case] ticked: bool,
    ) {
        let mut state = grouped();
        state.membership.insert(id(room), change);
        let sheet = sheet(&state, LIVING_ROOM);
        let row = sheet
            .rooms
            .iter()
            .find(|row| row.room == room_key(&id(room)))
            .unwrap();
        assert_eq!(matches!(row.member, Member::In { .. }), ticked);
        assert!(row.pending);
    }
}
