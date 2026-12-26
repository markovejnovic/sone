#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "the lints only excuse test functions, not their helpers"
)]

mod fake_player;
mod moves;

use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use fake_player::{FakeHousehold, Options, STUDIO_LOFT};
use rstest::rstest;
use sone_sonos::{
    Command, Config, ControlKey, Events, Fault, Household, HouseholdState, MembershipChange, Model,
    Phase, PlayerId, Reach, Refusal, RoomId, Source, Surrounds, Target, TransportState, TvInput,
    Update, UpnpCode, Volume, VolumeChange, VolumeStep, Writes,
};

const STUDIO_LOFT_ID: &str = "RINCON_02AABBCC311101400";
const LIBRARY_ID: &str = "RINCON_02AABBCC211301400";
const GALLERY_ID: &str = "RINCON_02AABBCC111501400";

fn callback_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(34_600);
    NEXT.fetch_add(10, Ordering::Relaxed)
}

fn capture_logs() {
    let _set = env_logger::builder()
        .is_test(true)
        .format_timestamp_millis()
        .parse_filters("sone_sonos=debug,household=debug")
        .try_init();
}

fn room(id: &str) -> RoomId {
    RoomId::new(PlayerId::try_new(id).unwrap())
}

#[track_caller]
fn wait_until(within: Duration, what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + within;
    while !done() {
        assert!(Instant::now() < deadline, "no {what} within {within:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

struct Run {
    fake: FakeHousehold,
    household: Option<Household>,
    updates: flume::Receiver<Update>,
    seen: Vec<Update>,
}

impl Run {
    fn start(writes: Writes, options: Options) -> Self {
        Self::start_with(writes, options, |config| config)
    }

    fn start_with(
        writes: Writes,
        options: Options,
        configure: impl FnOnce(Config) -> Config,
    ) -> Self {
        let fake = FakeHousehold::start(options);
        let config = configure(Config {
            seeds: vec![fake.seed()],
            callback_port: callback_port(),
            discovery_timeout: Duration::from_secs(5),
            ..Config::new(writes)
        });
        let (household, updates) = Household::start(config).unwrap();
        Self {
            fake,
            household: Some(household),
            updates,
            seen: Vec::new(),
        }
    }

    fn send(&self, command: Command) {
        self.household.as_ref().unwrap().send(command);
    }

    #[track_caller]
    fn wait_for<T>(
        &mut self,
        within: Duration,
        what: &str,
        wanted: impl Fn(&Update) -> Option<T>,
    ) -> T {
        let deadline = Instant::now() + within;
        loop {
            let Ok(update) = self.updates.recv_deadline(deadline) else {
                panic!(
                    "no {what} within {within:?}; last state: {:#?}",
                    self.last_state()
                );
            };
            let found = wanted(&update);
            self.seen.push(update);
            if let Some(found) = found {
                return found;
            }
        }
    }

    #[track_caller]
    fn wait_for_state(
        &mut self,
        within: Duration,
        what: &str,
        wanted: impl Fn(&HouseholdState) -> bool,
    ) -> Arc<HouseholdState> {
        self.wait_for(within, what, |update| match update {
            Update::State(state) if wanted(state) => Some(Arc::clone(state)),
            Update::State(_) | Update::Fault { .. } | Update::Notice(_) => None,
        })
    }

    #[track_caller]
    fn ready(&mut self) -> Arc<HouseholdState> {
        self.wait_for_state(Duration::from_secs(5), "Phase::Ready", |state| {
            state.phase == Phase::Ready
        })
    }

    #[track_caller]
    fn eventually(
        &mut self,
        within: Duration,
        what: &str,
        wanted: impl Fn(&HouseholdState) -> bool,
    ) -> Arc<HouseholdState> {
        match self.last_state() {
            Some(state) if wanted(&state) => state,
            Some(_) | None => self.wait_for_state(within, what, wanted),
        }
    }

    #[track_caller]
    fn live(&mut self) -> Arc<HouseholdState> {
        self.eventually(Duration::from_secs(5), "Events::Live", |state| {
            state.events == Events::Live
        })
    }

    fn collect(&mut self, within: Duration) -> Vec<Update> {
        let deadline = Instant::now() + within;
        let mut updates = Vec::new();
        while let Ok(update) = self.updates.recv_deadline(deadline) {
            self.seen.push(update.clone());
            updates.push(update);
        }
        updates
    }

    fn last_state(&self) -> Option<Arc<HouseholdState>> {
        self.seen.iter().rev().find_map(|update| match update {
            Update::State(state) => Some(Arc::clone(state)),
            Update::Fault { .. } | Update::Notice(_) => None,
        })
    }

    fn stop(&mut self) -> Duration {
        let started = Instant::now();
        self.household = None;
        started.elapsed()
    }
}

type Capabilities = Vec<(String, String, Option<(bool, bool, bool)>)>;

fn capabilities(state: &HouseholdState) -> Capabilities {
    state
        .rooms
        .iter()
        .map(|room| {
            let rendering = room.rendering.as_ref().map(|rendering| {
                (
                    rendering.home_theatre.is_some(),
                    rendering.sub.is_some(),
                    rendering.balance.is_some(),
                )
            });
            (room.name.clone(), room.makeup.label(), rendering)
        })
        .collect()
}

#[rstest]
fn reaches_ready_with_three_rooms_and_their_makeup() {
    let mut run = Run::start(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
    );
    let state = run.ready();
    let labels: Vec<(String, String, bool)> = capabilities(&state)
        .into_iter()
        .map(|(name, label, rendering)| (name, label, rendering.is_some()))
        .collect();
    assert_eq!(
        labels,
        vec![
            ("Gallery".to_owned(), "2 Five + Sub".to_owned(), true),
            ("Library".to_owned(), "One SL".to_owned(), true),
            (
                "Studio Loft".to_owned(),
                "Playbar + 2 Play:1".to_owned(),
                true
            ),
        ]
    );
    let full: Capabilities = vec![
        (
            "Gallery".to_owned(),
            "2 Five + Sub".to_owned(),
            Some((false, true, true)),
        ),
        (
            "Library".to_owned(),
            "One SL".to_owned(),
            Some((false, false, false)),
        ),
        (
            "Studio Loft".to_owned(),
            "Playbar + 2 Play:1".to_owned(),
            Some((true, false, false)),
        ),
    ];
    let state = run.eventually(Duration::from_secs(2), "the full snapshot", |state| {
        capabilities(state) == full
    });
    let studio_loft = state.room(&room(STUDIO_LOFT_ID)).unwrap();
    assert_eq!(
        studio_loft.makeup.surrounds,
        Some(Surrounds {
            model: Model::Play1,
            count: 2
        })
    );
    assert_eq!(studio_loft.reach, Reach::Ok);
    assert_eq!(
        studio_loft.rendering.as_ref().unwrap().volume,
        Volume::try_new(32).unwrap()
    );
    let transports: Vec<(String, TransportState, Source)> = state
        .groups
        .iter()
        .map(|group| {
            let transport = group.transport.as_ref().unwrap();
            (
                state.room(&group.coordinator).unwrap().name.clone(),
                transport.state,
                transport.source.clone(),
            )
        })
        .collect();
    assert_eq!(
        transports,
        vec![
            ("Gallery".to_owned(), TransportState::Paused, Source::LineIn),
            (
                "Library".to_owned(),
                TransportState::Paused,
                Source::Spotify
            ),
            (
                "Studio Loft".to_owned(),
                TransportState::Playing,
                Source::Tv(TvInput::Optical)
            ),
        ]
    );
    run.live();
}

/// Passes every connection on `listener` through to `player`.
fn forward(listener: TcpListener, player: SocketAddrV4) {
    thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let server = TcpStream::connect(player).unwrap();
            let (mut from_client, mut to_server) =
                (client.try_clone().unwrap(), server.try_clone().unwrap());
            thread::spawn(move || io::copy(&mut from_client, &mut to_server));
            let (mut from_server, mut to_client) = (server, client);
            thread::spawn(move || io::copy(&mut from_server, &mut to_client));
        }
    });
}

#[rstest]
fn a_player_that_refuses_at_first_is_asked_again_within_the_search() {
    // A port with nothing listening on it refuses, as macOS does to a new app.
    let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let Ok(SocketAddr::V4(addr)) = free.local_addr() else {
        panic!("no IPv4 loopback address");
    };
    drop(free);
    let mut run = Run::start_with(Writes::DryRun, Options::default(), |config| Config {
        seeds: vec![addr],
        ..config
    });

    thread::sleep(Duration::from_millis(1200));
    forward(TcpListener::bind(addr).unwrap(), run.fake.seed());

    run.wait_for_state(Duration::from_secs(3), "Phase::Ready", |state| {
        assert!(state.phase != Phase::NoneFound, "the search gave up");
        state.phase == Phase::Ready
    });
}

#[rstest]
fn the_rooms_are_published_before_ready() {
    let mut run = Run::start(Writes::Live, Options::default());
    run.ready();
    let discovering: Vec<Capabilities> = run
        .seen
        .iter()
        .filter_map(|update| match update {
            Update::State(state) if state.phase == Phase::Discovering => Some(capabilities(state)),
            Update::State(_) | Update::Fault { .. } | Update::Notice(_) => None,
        })
        .collect();
    let made_of = |capabilities: &Capabilities| -> Vec<(String, String)> {
        capabilities
            .iter()
            .map(|(name, label, _)| (name.clone(), label.clone()))
            .collect()
    };
    let last = discovering.last().expect("a discovering state");
    assert_eq!(
        made_of(last),
        [
            ("Gallery".to_owned(), "2 Five + Sub".to_owned()),
            ("Library".to_owned(), "One SL".to_owned()),
            ("Studio Loft".to_owned(), "Playbar + 2 Play:1".to_owned()),
        ],
        "{discovering:#?}"
    );
    let with_rooms = discovering.iter().filter(|rooms| !rooms.is_empty()).count();
    assert_eq!(with_rooms, 1, "one state, described: {discovering:#?}");
}

#[rstest]
#[case::slow(Duration::from_millis(600), "Playbar + 2 Play:1")]
#[case::slower_than_the_cap(Duration::from_millis(1800), "Speaker + 2 Play:1")]
fn ready_waits_for_the_drawn_descriptions(#[case] delay: Duration, #[case] first: &str) {
    let label = |state: &HouseholdState| {
        state
            .room(&room(STUDIO_LOFT_ID))
            .map(|room| room.makeup.label())
    };
    let started = Instant::now();
    let mut run = Run::start(
        Writes::Live,
        Options {
            slow_describe: vec![(STUDIO_LOFT, delay)],
            ..Options::default()
        },
    );
    let ready = run.ready();
    let waited = started.elapsed();
    assert_eq!(label(&ready).as_deref(), Some(first));
    assert!(
        waited < Duration::from_millis(1500),
        "Ready after {waited:?}"
    );
    run.eventually(Duration::from_secs(3), "the Playbar described", |state| {
        label(state).as_deref() == Some("Playbar + 2 Play:1")
    });
}

#[rstest]
fn a_volume_drag_costs_at_most_21_requests_and_ends_on_the_final_value() {
    const MOVE_EVERY: Duration = Duration::from_millis(10);
    const FLOOR_MS: u128 = 50;
    let options = Options {
        notify: true,
        write_latency: Duration::from_millis(20),
        ..Options::default()
    };
    let mut run = Run::start(Writes::Live, options);
    run.ready();
    let target = Target::Room(room(STUDIO_LOFT_ID));
    let started = Instant::now();
    for (step, at) in (0..100_u8).zip((0..).map(|n| started + MOVE_EVERY * n)) {
        thread::sleep(at.saturating_duration_since(Instant::now()));
        let volume = Volume::try_new(100 - step).unwrap();
        run.send(Command::Volume {
            target: target.clone(),
            change: VolumeChange::Set(volume),
        });
    }
    let span = started.elapsed();
    let sent = || -> Vec<String> {
        run.fake
            .soap("SetVolume")
            .iter()
            .filter(|request| request.player == STUDIO_LOFT)
            .map(|request| request.arg("DesiredVolume").unwrap().to_owned())
            .collect()
    };
    wait_until(Duration::from_secs(2), "write of the final value", || {
        sent().last().map(String::as_str) == Some("1")
    });
    let sent = sent();
    let bound = 1 + span.as_millis().div_ceil(FLOOR_MS);
    assert!(
        sent.len() as u128 <= bound,
        "100 moves over {span:?} cost {} SetVolume requests (bound {bound}): {sent:?}",
        sent.len()
    );
    assert_eq!(sent.last().map(String::as_str), Some("1"));
}

#[rstest]
#[case::mute_not_coordinator("SetMute", 701, Command::Mute { target: Target::Room(room(LIBRARY_ID)), on: true }, ControlKey::Mute(room(LIBRARY_ID)))]
#[case::crossfade_on_spotify("SetCrossfadeMode", 712, Command::Crossfade { room: room(LIBRARY_ID), on: true }, ControlKey::Crossfade(room(LIBRARY_ID)))]
fn a_soap_fault_reaches_the_ui(
    #[case] action: &'static str,
    #[case] code: u16,
    #[case] command: Command,
    #[case] control: ControlKey,
) {
    let mut run = Run::start(
        Writes::Live,
        Options {
            faults: vec![(action, code)],
            ..Options::default()
        },
    );
    run.ready();
    run.send(command);
    let (faulted, fault) =
        run.wait_for(
            Duration::from_secs(2),
            "Update::Fault",
            |update| match update {
                Update::Fault { control, fault, .. } => Some((control.clone(), *fault)),
                Update::State(_) | Update::Notice(_) => None,
            },
        );
    assert_eq!(
        (faulted, fault),
        (
            control.clone(),
            Fault::Refused(Refusal::Upnp(UpnpCode(code)))
        )
    );
    run.wait_for_state(Duration::from_secs(1), "the control to be idle", |state| {
        !state.busy.contains(&control)
    });
}

#[rstest]
fn a_join_the_topology_never_shows_times_out() {
    let mut run = Run::start(Writes::Live, Options::default());
    run.ready();
    let (library, studio_loft) = (room(LIBRARY_ID), room(STUDIO_LOFT_ID));
    let sent = Instant::now();
    run.send(Command::Join {
        room: library.clone(),
        to: studio_loft.clone(),
    });
    run.wait_for_state(
        Duration::from_secs(1),
        "the join to show as pending",
        |state| {
            state.membership.get(&library)
                == Some(&MembershipChange::Joining {
                    to: studio_loft.clone(),
                })
        },
    );
    let fault = run.wait_for(
        Duration::from_secs(5),
        "Update::Fault",
        |update| match update {
            Update::Fault { control, fault, .. } => Some((control.clone(), *fault)),
            Update::State(_) | Update::Notice(_) => None,
        },
    );
    let waited = sent.elapsed();
    assert_eq!(fault, (ControlKey::Membership(library), Fault::NotApplied));
    assert!(
        waited >= Duration::from_millis(2900),
        "gave up on the join after {waited:?}"
    );
    let joins: Vec<(u8, String)> = run
        .fake
        .soap("SetAVTransportURI")
        .iter()
        .map(|request| {
            (
                request.player,
                request.arg("CurrentURI").unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        joins,
        vec![(fake_player::LIBRARY, format!("x-rincon:{STUDIO_LOFT_ID}"))]
    );
}

#[rstest]
fn without_notifies_events_fall_back_to_polling() {
    let mut run = Run::start(Writes::Live, Options::default());
    run.ready();
    let subscribed = Instant::now();
    run.wait_for_state(Duration::from_secs(5), "Events::Polling", |state| {
        state.events == Events::Polling
    });
    let waited = subscribed.elapsed();
    assert!(
        waited >= Duration::from_millis(2500),
        "fell back to polling after only {waited:?}"
    );
    let before = run.fake.soap("GetZoneGroupState").len();
    thread::sleep(Duration::from_millis(2500));
    let after = run.fake.soap("GetZoneGroupState").len();
    assert!(
        after > before,
        "no poll round in 2.5 s of polling ({before} -> {after} topology reads)"
    );
    assert!(
        run.seen
            .iter()
            .all(|update| !matches!(update, Update::State(state) if state.events == Events::Live))
    );
}

#[rstest]
fn dropping_the_household_unsubscribes_every_sid() {
    let mut run = Run::start(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
    );
    run.ready();
    run.wait_for_state(Duration::from_secs(3), "Events::Live", |state| {
        state.events == Events::Live
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    while run.fake.active_subscriptions() < 10 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(run.fake.active_subscriptions(), 10);
    let took = run.stop();
    assert_eq!(
        run.fake.active_subscriptions(),
        0,
        "subscriptions left after drop"
    );
    let unsubscribes = run
        .fake
        .requests()
        .iter()
        .filter(|request| request.method == "UNSUBSCRIBE")
        .count();
    assert_eq!(unsubscribes, 10);
    assert!(
        took < Duration::from_secs(1),
        "dropping the household took {took:?}"
    );
}

#[rstest]
fn quitting_before_a_subscribe_is_answered_leaves_no_subscription() {
    let mut run = Run::start(
        Writes::Live,
        Options {
            slow_subscribe: Duration::from_millis(150),
            ..Options::default()
        },
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while run.fake.active_subscriptions() == 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(run.fake.active_subscriptions() > 0);
    let took = run.stop();
    assert_eq!(run.fake.active_subscriptions(), 0);
    assert!(
        took < Duration::from_secs(1),
        "dropping the household took {took:?}"
    );
}

#[rstest]
fn a_gena_request_that_never_ends_does_not_hold_up_shutdown() {
    const DRIP_EVERY: Duration = Duration::from_millis(250);
    let mut run = Run::start(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
    );
    run.ready();
    run.live();
    let callback = run.fake.callbacks().into_iter().next().unwrap();
    let authority = callback
        .strip_prefix("http://")
        .and_then(|rest| rest.split('/').next())
        .unwrap()
        .to_owned();
    let mut stuck = TcpStream::connect(authority).unwrap();
    stuck.write_all(b"NOTIFY /").unwrap();
    thread::spawn(move || {
        for _ in 0..20 {
            thread::sleep(DRIP_EVERY);
            if stuck.write_all(b"x").is_err() {
                return;
            }
        }
    });
    thread::sleep(DRIP_EVERY);
    let took = run.stop();
    assert!(
        took < Duration::from_secs(1),
        "dropping the household took {took:?}"
    );
}

#[rstest]
fn dry_run_sends_no_write_request() {
    let mut run = Run::start(
        Writes::DryRun,
        Options {
            notify: true,
            ..Options::default()
        },
    );
    run.ready();
    let (studio_loft, library, gallery) =
        (room(STUDIO_LOFT_ID), room(LIBRARY_ID), room(GALLERY_ID));
    let commands = [
        Command::Volume {
            target: Target::Room(studio_loft.clone()),
            change: VolumeChange::Set(Volume::try_new(70).unwrap()),
        },
        Command::Volume {
            target: Target::Group(library.clone()),
            change: VolumeChange::Step(VolumeStep(5)),
        },
        Command::Mute {
            target: Target::Room(gallery.clone()),
            on: true,
        },
        Command::Bass {
            room: library.clone(),
            value: sone_sonos::Tone::try_new(3).unwrap(),
        },
        Command::Balance {
            room: gallery.clone(),
            value: sone_sonos::Tone::try_new(-4).unwrap(),
        },
        Command::Eq {
            room: studio_loft.clone(),
            eq: sone_sonos::Eq::Night(true),
        },
        Command::Sleep {
            room: library.clone(),
            set: sone_sonos::SleepSet::For(Duration::from_mins(30)),
        },
        Command::Transport {
            room: gallery,
            op: sone_sonos::TransportOp::PlayPause,
        },
        Command::Join {
            room: library,
            to: studio_loft.clone(),
        },
        Command::PauseAll,
        Command::UngroupAll,
    ];
    for command in commands {
        run.send(command);
    }
    let state = run.wait_for_state(Duration::from_secs(2), "the writes to finish", |state| {
        state.busy.is_empty()
    });
    thread::sleep(Duration::from_millis(200));
    assert_eq!(run.fake.writes(), Vec::new());
    let volume = state
        .room(&studio_loft)
        .and_then(|room| room.rendering.as_ref())
        .map(|rendering| rendering.volume);
    assert_eq!(volume, Volume::try_new(32).ok());
}
