//! The household as the screen shows it: [`present`] turns the published state, the optimistic
//! overlay and the window's own state into one [`Vm`] (design.md sections 5-7 and 6.3).
//!
//! Pure: everything it needs arrives as arguments, the clock included ([`Now`]), so every rule
//! below is a unit test over hand-made states.
//!
//! - Every value a user can change is drawn through [`Overlay::shown`], so a fader never jumps
//!   back while its write is pending or within the quiet window after it.
//! - A grouped room shows and steers its group: the numeral is the group volume, `MUTE` the
//!   group mute. Group-scoped controls (`GroupVolume`, `GroupMute`) are keyed by the
//!   coordinator. Groups are made in another app; dial only shows them.
//! - Transport keys follow the coordinator's `CurrentTransportActions`, never the source: a
//!   playing source that offers neither pause nor stop gets the inert plate.

use std::{
    ops::Range,
    time::{Instant, SystemTime},
};

use dial_kit::vm::{
    Art, Caption, Center, Channel, Current, HomeTheatre, Level, Line, Page, Phase, PictureState,
    RoomKey, SoundPage, SourceTag, TransportKeys, TrayKey, Vm, With,
};
use dial_sonos::{
    ControlKey, Events, HouseholdState, Model, Overlay, PlayPause, Reach, Room, RoomId, Shown,
    Source, Transport, TvInput,
};
use gpui::SharedString;
use jiff::{Timestamp, tz::TimeZone};

use crate::{
    here::{Here, is_offline, plays},
    ui_state::UiState,
};

/// The clock `present` reads: the monotonic instant for overlays and messages, and the local time
/// zone for `since 18:02`.
#[derive(Clone, Debug)]
pub struct Now {
    pub instant: Instant,
    pub zone: TimeZone,
}

/// The view model for one frame.
#[must_use]
pub fn present(state: &HouseholdState, overlay: &Overlay, ui: &UiState, now: &Now) -> Vm {
    let view = View {
        state,
        overlay,
        now: now.instant,
    };
    let phase = match state.phase {
        dial_sonos::Phase::Discovering if ui.blank(now.instant) => Phase::Blank,
        dial_sonos::Phase::Discovering => Phase::Discovering,
        dial_sonos::Phase::Ready if lost(state) && state.searching => Phase::Discovering,
        dial_sonos::Phase::Ready if !lost(state) => Phase::Ready,
        dial_sonos::Phase::Ready | dial_sonos::Phase::NoneFound => Phase::NoneFound,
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
    // The Sound page's controls do nothing for a room that does not answer, and SOUND is
    // disabled with the rest, so the page gives way to the keypad until the room is back.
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
        flashes: ui.flashes.clone(),
    }
}

/// Whether the household is gone: no rooms, or none of them answers (the Mac on another network,
/// the power out). The rooms stay in the state for when they answer again; the screen shows the
/// search, or that nothing was found.
fn lost(state: &HouseholdState) -> bool {
    state.rooms.iter().all(is_offline)
}

/// The view model's key for a room.
#[must_use]
pub fn room_key(id: &RoomId) -> RoomKey {
    RoomKey(SharedString::from(id.as_str().to_owned()))
}

/// The drawing for what a room is made of (design.md section 13): a stereo pair is its model's
/// pair drawing, two speakers side by side. A Playbar or a Sub never pairs.
#[must_use]
pub const fn art(main: &Model, pair: bool) -> Art {
    match (main, pair) {
        (Model::Five, false) => Art::Five,
        (Model::Five, true) => Art::FivePair,
        (Model::OneSl, false) => Art::OneSl,
        (Model::OneSl, true) => Art::OneSlPair,
        (Model::Play1, false) => Art::Play1,
        (Model::Play1, true) => Art::Play1Pair,
        (Model::Playbar, _) => Art::Playbar,
        (Model::Sub, _) => Art::Sub,
        (Model::Other { .. }, false) => Art::Generic,
        (Model::Other { .. }, true) => Art::GenericPair,
    }
}

/// What the overlay and the published state say together.
struct View<'a> {
    state: &'a HouseholdState,
    overlay: &'a Overlay,
    now: Instant,
}

impl View<'_> {
    /// `key`'s value as drawn: the user's while it is held, else `confirmed`, the device's.
    fn shown<T: Into<Shown> + TryFrom<Shown>>(&self, key: &ControlKey, confirmed: T) -> T {
        self.overlay
            .shown(key, confirmed, &self.state.busy, self.now)
    }
}

fn tray_key(view: &View, room: &Room, selected: Option<&Room>) -> TrayKey {
    let offline = is_offline(room);
    let rendering = room.rendering.as_ref();
    let picture = if offline {
        PictureState::Offline
    } else if !plays(view.state, &room.id) {
        PictureState::Paused
    } else if rendering.is_some_and(|r| r.mute) {
        PictureState::Muted
    } else {
        PictureState::Playing {
            volume: rendering.map_or(0, |r| r.volume.get()),
        }
    };
    TrayKey {
        room: room_key(&room.id),
        name: room.name.clone().into(),
        art: art(&room.makeup.main, room.makeup.pair),
        picture,
        selected: selected.is_some_and(|selected| selected.id == room.id),
        offline,
    }
}

/// Tray indices of `room`'s group, when it has two or more rooms.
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
        art: art(&room.makeup.main, room.makeup.pair),
        behind: here
            .others
            .first()
            .map(|first| art(&first.makeup.main, first.makeup.pair)),
        picture: picture(here, muted, volume),
        flags: flags(home_theatre),
        level: Level {
            value: volume.filter(|_| !offline),
            caption: caption(here),
            entry: ui.entry.as_ref().map(|entry| entry.digits.clone().into()),
        },
        line,
        transport: transport_keys(here),
        volume_controls: !offline && volume.is_some(),
        muted,
        equalizer: !offline,
        sound,
    }
}

/// The volume the numeral shows: the group's when grouped, else the room's.
fn shown_volume(view: &View, here: &Here) -> Option<u8> {
    let confirmed = here.confirmed_volume()?;
    Some(view.shown(&here.volume_key(), confirmed).get())
}

fn shown_mute(view: &View, here: &Here) -> bool {
    here.confirmed_mute()
        .is_some_and(|confirmed| view.shown(&here.mute_key(), confirmed))
}

fn picture(here: &Here, muted: bool, volume: Option<u8>) -> PictureState {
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
        volume: volume.unwrap_or(0),
    }
}

fn caption(here: &Here) -> Option<Caption> {
    if here.offline() {
        return Some(Caption::Offline);
    }
    here.grouped().then_some(Caption::GroupVolume)
}

/// The annunciator flags, highest priority first.
fn flags(home_theatre: Option<HomeTheatre>) -> Vec<SharedString> {
    [
        home_theatre.filter(|ht| ht.night).map(|_| "NIGHT"),
        home_theatre.filter(|ht| ht.speech).map(|_| "SPEECH"),
    ]
    .into_iter()
    .flatten()
    .map(SharedString::new_static)
    .collect()
}

/// The now-playing line for a transport (design.md 6.3).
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

/// A source streamed to the room (Spotify, AirPlay): its track, else whether it plays.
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

/// The source in running text: `TV`, `Line-In`, `Spotify`.
fn source_name(source: &Source) -> Option<String> {
    Some(
        match source {
            Source::Tv(_) => "TV",
            Source::LineIn => "Line-In",
            Source::Spotify => "Spotify",
            Source::AirPlay => "AirPlay",
            Source::Queue => "the queue",
            Source::Radio => "radio",
            Source::Other(scheme) => scheme,
            Source::Nothing => return None,
        }
        .to_owned(),
    )
}

/// The plate a playing source without pause or stop shows: `TV AUDIO`, `LINE-IN`.
fn plate(source: &Source) -> SharedString {
    match source {
        Source::Tv(_) => SharedString::new_static("TV AUDIO"),
        Source::LineIn => SharedString::new_static("LINE-IN"),
        Source::Spotify
        | Source::AirPlay
        | Source::Queue
        | Source::Radio
        | Source::Other(_)
        | Source::Nothing => source_name(source).map_or_else(
            || SharedString::new_static("PLAYING"),
            |name| name.to_uppercase().into(),
        ),
    }
}

/// The centre key and its neighbours (design.md 6.1).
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
        previous: transport.actions.previous,
        center,
        next: transport.actions.next,
    }
}

/// What `space` says when the playing source can be neither paused nor stopped, if so.
#[must_use]
pub fn unpausable(transport: &Transport) -> Option<String> {
    if !transport.is_playing() || transport.play_pause().is_some() {
        return None;
    }
    let name = source_name(&transport.source).unwrap_or_else(|| "This source".to_owned());
    Some(format!("{name} can’t be paused, use Mute (M)"))
}

/// `1 room`, `3 rooms`.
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
        bass: rendering.map_or(0, |r| {
            view.shown(&ControlKey::Bass(room.clone()), r.bass).get()
        }),
        treble: rendering.map_or(0, |r| {
            view.shown(&ControlKey::Treble(room.clone()), r.treble)
                .get()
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
                    level: view
                        .shown(
                            &ControlKey::SurroundLevel(room.clone()),
                            match target {
                                dial_sonos::SurroundTarget::Tv => ht.surround_tv,
                                dial_sonos::SurroundTarget::Music => ht.surround_music,
                            },
                        )
                        .get(),
                },
            }),
        balance: rendering.and_then(|r| r.balance).map(|balance| {
            view.shown(&ControlKey::Balance(room.clone()), balance)
                .get()
        }),
        sub: rendering.and_then(|r| r.sub).map(|sub| Channel {
            on: view.shown(&ControlKey::Sub(room.clone()), sub.on),
            level: view
                .shown(&ControlKey::SubGain(room.clone()), sub.gain)
                .get(),
        }),
    }
}

/// The wall-clock time `at` in `zone`, `23:40`.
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
#[allow(clippy::unwrap_used, reason = "hand-made states and their assertions")]
pub mod tests {
    use std::time::Duration;

    use dial_sonos::Track;
    use rstest::rstest;

    use super::*;
    pub use crate::scenes::{
        BEDROOM, KITCHEN, LIVING_ROOM, LIVING_ROOM_B, grouped, household, household_b, id, ui,
    };

    /// A fixed instant in UTC, so clock texts are stable.
    pub fn now() -> Now {
        Now {
            instant: Instant::now(),
            zone: TimeZone::UTC,
        }
    }

    /// Noon UTC on 2026-12-20.
    pub fn noon() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_hours(499_380)
    }

    fn texts(flags: &[SharedString]) -> Vec<&str> {
        flags.iter().map(AsRef::as_ref).collect()
    }

    fn vm(state: &HouseholdState, selected: &str) -> Vm {
        let at = now();
        present(state, &Overlay::default(), &ui(selected, &at), &at)
    }

    fn current_of(state: &HouseholdState, selected: &str) -> Current {
        vm(state, selected).current.unwrap()
    }

    #[test]
    fn living_room_on_tv_shows_the_plate_and_night_sound() {
        let current = current_of(&household(), LIVING_ROOM);
        assert_eq!(
            current.transport,
            TransportKeys {
                previous: false,
                center: Center::Plate(SharedString::new_static("TV AUDIO")),
                next: false,
            }
        );
        assert_eq!(texts(&current.flags), ["NIGHT"]);
        let home_theatre = current.sound.home_theatre.unwrap();
        assert_eq!(home_theatre.surround, Channel { on: true, level: 3 });
        assert_eq!(
            current.line,
            Line::Playing {
                tag: None,
                title: "TV".into(),
                rest: Some("optical".into())
            }
        );
        assert_eq!(current.picture, PictureState::Playing { volume: 40 });
    }

    #[test]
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
        assert_eq!(current.sound.balance, Some(0));
        assert_eq!(
            current.sound.sub,
            Some(Channel {
                on: true,
                level: -3
            })
        );
        assert_eq!(current.sound.home_theatre, None);
        assert_eq!(current.art, Art::FivePair);
        assert_eq!(current.picture, PictureState::Paused);
    }

    #[test]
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

    #[test]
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

    /// A group made in another app: the name, the member drawn behind, the tray bracket and the
    /// group volume on the numeral.
    #[test]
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
        assert_eq!(current.level.caption, Some(Caption::GroupVolume));
        assert_eq!(current.level.value, Some(32));
    }

    #[test]
    fn group_member_names_its_leader() {
        let current = current_of(&grouped(), KITCHEN);
        assert_eq!(current.with.unwrap().first.as_ref(), "Living Room");
        assert_eq!(current.level.value, Some(32));
    }

    #[test]
    fn muted_room_greys_its_numeral() {
        let mut state = household();
        state.rooms[2].rendering.as_mut().unwrap().mute = true;
        let current = current_of(&state, LIVING_ROOM);
        assert!(current.muted);
        assert_eq!(current.picture, PictureState::Muted);
        assert_eq!(texts(&current.flags), ["NIGHT"]);
    }

    #[test]
    fn flags_run_in_priority_order() {
        let mut state = household();
        let living_room = state.rooms[2].rendering.as_mut().unwrap();
        living_room.mute = true;
        if let Some(ht) = living_room.home_theatre.as_mut() {
            ht.speech = true;
        }
        let current = current_of(&state, LIVING_ROOM);
        assert_eq!(texts(&current.flags), ["NIGHT", "SPEECH"]);
    }

    #[test]
    fn unreachable_room_is_offline_but_selectable() {
        let at = now();
        let mut state = household();
        state.rooms[1].reach = Reach::Unreachable {
            since: noon() - Duration::from_secs(600),
        };
        let vm = present(&state, &Overlay::default(), &ui(KITCHEN, &at), &at);
        assert!(vm.tray[1].offline && vm.tray[1].selected);
        let current = vm.current.unwrap();
        assert_eq!(current.picture, PictureState::Offline);
        assert_eq!(current.level.value, None);
        assert_eq!(current.level.caption, Some(Caption::Offline));
        assert_eq!(
            current.line,
            Line::Offline("Not responding since 11:50, trying again".into())
        );
        assert_eq!(current.transport.center, Center::Disabled);
        assert!(!current.volume_controls && !current.equalizer);
    }

    #[test]
    fn blocked_events_show_polling() {
        let mut state = household();
        state.events = Events::Polling;
        assert!(vm(&state, LIVING_ROOM).polling);
        assert!(!vm(&household(), LIVING_ROOM).polling);
    }

    #[test]
    fn overlay_wins_while_the_write_is_quiet() {
        let at = now();
        let state = household();
        let mut overlay = Overlay::default();
        overlay.set(
            ControlKey::Volume(id(LIVING_ROOM)),
            dial_sonos::Volume::new(55).unwrap(),
            at.instant,
        );
        let shown = |instant| {
            let at = Now { instant, ..now() };
            present(&state, &overlay, &ui(LIVING_ROOM, &at), &at)
                .current
                .unwrap()
                .level
                .value
        };
        assert_eq!(shown(at.instant), Some(55));
        assert_eq!(shown(at.instant + Overlay::QUIET), Some(40));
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

    #[test]
    fn without_a_choice_the_playing_room_is_current() {
        let at = now();
        let ui = UiState::new(
            None,
            at.instant.checked_sub(Duration::from_secs(5)).unwrap(),
        );
        let vm = present(&household(), &Overlay::default(), &ui, &at);
        assert_eq!(vm.current.unwrap().name.as_ref(), "Living Room");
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
    fn art_follows_the_model(#[case] model: Model, #[case] expected: Art) {
        assert_eq!(art(&model, false), expected);
    }

    /// A stereo pair is two speakers and is drawn as two, whatever the model.
    #[rstest]
    #[case::five(Model::Five, Art::FivePair)]
    #[case::one_sl(Model::OneSl, Art::OneSlPair)]
    #[case::play1(Model::Play1, Art::Play1Pair)]
    #[case::other(era_100(), Art::GenericPair)]
    fn stereo_pair_draws_two_speakers(#[case] model: Model, #[case] expected: Art) {
        assert_eq!(art(&model, true), expected);
    }

    /// Household B: its one room is a stereo pair of One SL, on the display and the tray alike.
    #[test]
    fn lone_pair_is_drawn_as_its_pair_everywhere() {
        let vm = vm(&household_b(), LIVING_ROOM_B);
        let pair = Art::OneSlPair;
        let current = vm.current.unwrap();
        assert_eq!(current.art, pair);
        assert_eq!(vm.tray[0].art, pair);
        assert_eq!((current.with, vm.bracket), (None, None));
    }

    /// The Sound page's controls would do nothing and SOUND is disabled, so an unreachable room
    /// shows the keypad, and the page again once it answers.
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

    /// Every room stopped answering (the Mac on another network, the power out): the screen
    /// shows the search for the household, then that nothing was found, and the rooms again as
    /// soon as one answers.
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
}
