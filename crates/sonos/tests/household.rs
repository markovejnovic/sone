//! The household against fake players on 127.0.0.1: startup, coalesced writes, faults, the
//! polling fallback, shutdown and dry-run; `moves.rs` has the household changing under it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test harness: a failed unwrap is a failed test"
)]

mod fake_player;
mod moves;

use std::io::Write;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicU16, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use dial_sonos::{
    Change, Command, Config, ControlKey, Events, Fault, Household, HouseholdState,
    MembershipChange, Model, Phase, PlayerId, Reach, RoomId, Source, Target, TransportState,
    TvInput, Update, Volume, Writes,
};
use fake_player::{FakeHousehold, STUDIO_LOFT, Options};
use rstest::rstest;

const STUDIO_LOFT_ID: &str = "RINCON_02AABBCC311101400";
const LIBRARY_ID: &str = "RINCON_02AABBCC211301400";
const GALLERY_ID: &str = "RINCON_02AABBCC111501400";

/// Each household gets its own callback range, so tests can run in parallel.
fn callback_port() -> u16 {
    static NEXT: AtomicU16 = AtomicU16::new(34_600);
    NEXT.fetch_add(10, Ordering::Relaxed)
}

/// Send the household's and the fakes' debug log to the test's captured output, which libtest
/// prints only for a failing test.
fn capture_logs() {
    // The first test sets the logger for the process; the rest find it set.
    let _set = env_logger::builder()
        .is_test(true)
        .format_timestamp_millis()
        .parse_filters("dial_sonos=debug,household=debug")
        .try_init();
}

fn room(id: &str) -> RoomId {
    RoomId::new(PlayerId::new(id).unwrap())
}

/// Wait up to `within` for `done`, checking every 20 ms.
#[track_caller]
fn wait_until(within: Duration, what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + within;
    while !done() {
        assert!(Instant::now() < deadline, "no {what} within {within:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

/// A household started on the fakes, and every update it published.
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

    /// Start on the fakes with the config `configure` makes of the usual one.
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

    /// The first update after now for which `wanted` holds, within `within`.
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
            _ => None,
        })
    }

    #[track_caller]
    fn ready(&mut self) -> Arc<HouseholdState> {
        self.wait_for_state(Duration::from_secs(5), "Phase::Ready", |state| {
            state.phase == Phase::Ready
        })
    }

    /// The last state if `wanted` holds for it, else the first later one, within `within`.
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

    /// Every update that arrives within `within`.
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
            _ => None,
        })
    }

    /// Stop the household; returns how long the drop took.
    fn stop(&mut self) -> Duration {
        let started = Instant::now();
        self.household = None;
        started.elapsed()
    }
}

/// Each room as the UI offers it: name, makeup label, and whether it has a home theatre, a sub
/// and a balance, `None` until its rendering is in.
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

/// Startup reads the topology from one seed, describes the players each room draws and reads
/// what the main screen shows, so the first `Ready` state carries the right rooms, makeup and
/// states; the rest of the snapshot (home theatre, sub, balance) follows at once.
#[test]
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
    assert_eq!(studio_loft.makeup.surrounds, Some((Model::Play1, 2)));
    assert_eq!(studio_loft.reach, Reach::Ok);
    assert_eq!(
        studio_loft.rendering.as_ref().unwrap().volume,
        Volume::new(32).unwrap()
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

/// The rooms and what they are made of go out while discovering, once their speakers are
/// described and before their first reads, so the UI can prepare the right pictures; neither
/// the bare topology nor the first reads are published one by one.
#[test]
fn the_rooms_are_published_before_ready() {
    let mut run = Run::start(Writes::Live, Options::default());
    run.ready();
    let discovering: Vec<Capabilities> = run
        .seen
        .iter()
        .filter_map(|update| match update {
            Update::State(state) if state.phase == Phase::Discovering => Some(capabilities(state)),
            _ => None,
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

/// Ready waits for the players the rooms draw to be described, so the first `Ready` frame draws
/// the right speakers; a description slower than a second is drawn as the generic speaker until
/// it lands.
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

/// The coalescer's promise end to end: a drag of 100 values over about a second costs at most
/// one `SetVolume` per 50 ms floor plus the final value (21 for 1 s), and the final value is
/// what lands.
#[test]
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
        let volume = Volume::new(100 - step).unwrap();
        run.send(Command::Volume {
            target: target.clone(),
            change: Change::Set(volume),
        });
    }
    let span = started.elapsed();
    run.wait_for_state(Duration::from_secs(2), "the drag to finish", |state| {
        state.busy.is_empty()
    });
    let sent = || -> Vec<String> {
        run.fake
            .soap("SetVolume")
            .iter()
            .filter(|request| request.player == STUDIO_LOFT)
            .map(|request| request.arg("DesiredVolume").unwrap().to_owned())
            .collect()
    };
    // The household can be idle between the last move and its write; a slow runner shows it.
    wait_until(Duration::from_secs(5), "write of the final value", || {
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

/// A refused write reaches the UI as `Update::Fault` for its control, with the player's code,
/// and the control is no longer busy.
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
                _ => None,
            },
        );
    assert_eq!((faulted, fault), (control.clone(), Fault::Refused { code }));
    run.wait_for_state(Duration::from_secs(1), "the control to be idle", |state| {
        !state.busy.contains(&control)
    });
}

/// A join goes to the joining room's own player as `x-rincon:<coordinator>`, shows as pending,
/// and when the topology never shows it the household reports `NotApplied` after 3 s.
#[test]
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
            _ => None,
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

/// A firewall that holds every NOTIFY: 3 s after subscribing the household polls instead, and
/// a poll round reaches the players.
#[test]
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

/// Shutdown removes every subscription it made (10 for this household) within the 500 ms
/// budget, so the players stop calling a dead port.
#[test]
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

/// A NOTIFY sender that never finishes its request holds the GENA thread in a read, where it
/// cannot see the wake the drop sends; the drop must not wait for it. The same happens when
/// another socket on `127.0.0.1` takes the wake meant for a `0.0.0.0` listener, which the
/// listener's own test covers: binding `0.0.0.0` here would ask the macOS firewall.
#[test]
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
    // A byte at a time, inside the listener's 1 s read time-out, for 5 s.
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

/// Dry-run sends no write of any kind, whatever the UI asks, and leaves the confirmed state as
/// the players report it.
#[test]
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
            change: Change::Set(Volume::new(70).unwrap()),
        },
        Command::Volume {
            target: Target::Group(library.clone()),
            change: Change::Step(5),
        },
        Command::Mute {
            target: Target::Room(gallery.clone()),
            on: true,
        },
        Command::Bass {
            room: library.clone(),
            value: dial_sonos::Tone::new(3).unwrap(),
        },
        Command::Balance {
            room: gallery.clone(),
            value: dial_sonos::Tone::new(-4).unwrap(),
        },
        Command::Eq {
            room: studio_loft.clone(),
            eq: dial_sonos::Eq::Night(true),
        },
        Command::Sleep {
            room: library.clone(),
            set: dial_sonos::SleepSet::For(Duration::from_mins(30)),
        },
        Command::Transport {
            room: gallery,
            op: dial_sonos::TransportOp::PlayPause,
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
    assert_eq!(volume, Volume::new(32));
}
