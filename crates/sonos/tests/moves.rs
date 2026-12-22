//! The household changing under a running app: the Mac on another network or waking from sleep,
//! players at new addresses, a topology host that dies, players that refuse subscriptions or stop
//! answering, slow reads at startup, and GROUP ALL against a topology that never changes.

use std::mem;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use dial_sonos::{
    Activity, Change, ClockShift, Command, Config, Events, Fault, HouseholdState, Notice, Reach,
    Target, Update, WallClock, Writes,
};
use rstest::rstest;

use crate::fake_player::{
    B_STUDIO_LOFT_ID, FakeHousehold, GALLERY, GALLERY_PLAYERS, LIBRARY, Options, STUDIO_LOFT, Which,
};
use crate::{
    Capabilities, GALLERY_ID, LIBRARY_ID, Run, STUDIO_LOFT_ID, capabilities, room, wait_until,
};

const ZGT_EVENTS: &str = "/ZoneGroupTopology/Event";

/// Each room's name and Master volume, as published.
fn volumes(state: &HouseholdState) -> Vec<(String, Option<u8>)> {
    state
        .rooms
        .iter()
        .map(|room| {
            let volume = room
                .rendering
                .as_ref()
                .map(|rendering| rendering.volume.get());
            (room.name.clone(), volume)
        })
        .collect()
}

/// How the household learns that household A is gone.
#[derive(Clone, Copy, Debug)]
enum Noticed {
    /// The app reports a wake or a network change.
    Resync,
    /// The Mac slept: wall time jumps ahead of `Instant`. Any message makes the actor look at the
    /// clocks; without one its 30 s route check would.
    Slept,
    /// The user turns a knob in a room that is no longer there.
    Write,
}

/// The Mac moves from household A's network to B's while dial runs: A's three rooms go, B's one
/// room comes, read and subscribed at B's players, and live, or polling when B's NOTIFYs never
/// arrive. A live household sends nothing that would fail when it vanishes, and the one found
/// next must not inherit A's claim to live events.
#[rstest]
fn moving_to_another_household_replaces_the_rooms(
    #[values(Noticed::Resync, Noticed::Slept, Noticed::Write)] noticed: Noticed,
    #[values(true, false)] b_notifies: bool,
) {
    let b = FakeHousehold::start(Options {
        household: Which::B,
        notify: b_notifies,
        ..Options::default()
    });
    let clock = Arc::new(ClockShift::default());
    let mut run = Run::start_with(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
        |config| Config {
            seeds: vec![config.seeds[0], b.seed()],
            wall_clock: WallClock::shifted(Arc::clone(&clock)),
            ..config
        },
    );
    run.ready();
    run.live();
    drop(mem::replace(&mut run.fake, b));
    match noticed {
        Noticed::Resync => run.send(Command::Resync),
        Noticed::Slept => {
            clock.advance(Duration::from_hours(8));
            run.send(Command::Activity(Activity::Key));
        }
        Noticed::Write => run.send(Command::Volume {
            target: Target::Room(room(LIBRARY_ID)),
            change: Change::Step(1),
        }),
    }
    let b_room = room(B_STUDIO_LOFT_ID);
    let events = if b_notifies {
        Events::Live
    } else {
        Events::Polling
    };
    let state = run.wait_for_state(Duration::from_secs(10), "household B", |state| {
        state.events == events
            && state.rooms.iter().map(|room| &room.id).eq([&b_room])
            && state.rooms[0].rendering.is_some()
            && state.rooms[0].makeup.label() == "2 One SL"
    });
    assert_eq!(volumes(&state), vec![("Studio Loft".to_owned(), Some(18))]);
    wait_until(Duration::from_secs(2), "B's four subscriptions", || {
        run.fake.active_subscriptions() == 4
    });
}

/// Asleep for a night, the players dropped every subscription and the Studio Loft's volume
/// changed. On waking dial subscribes afresh and reads every room again: `Instant` stops while
/// the Mac sleeps, so the renewals alone would come 25 minutes of uptime later.
#[test]
fn waking_from_sleep_resubscribes_and_rereads() {
    let clock = Arc::new(ClockShift::default());
    let mut run = Run::start_with(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
        |config| Config {
            wall_clock: WallClock::shifted(Arc::clone(&clock)),
            ..config
        },
    );
    run.ready();
    run.live();
    let ports = run.fake.ports();
    run.fake.power_off_all();
    run.fake = FakeHousehold::start(Options {
        notify: true,
        ports,
        studio_loft_volume: Some(12),
        ..Options::default()
    });
    clock.advance(Duration::from_hours(8));
    run.send(Command::Activity(Activity::Key));
    run.wait_for_state(Duration::from_secs(5), "the new volume", |state| {
        volumes(state).contains(&("Studio Loft".to_owned(), Some(12)))
    });
    run.live();
    wait_until(Duration::from_secs(2), "ten subscriptions", || {
        run.fake.active_subscriptions() == 10
    });
}

/// The Mac sleeps while the actor works through a burst of messages: the key after the wake is
/// drained in a turn that began before the clocks jumped, and still starts the search rather
/// than leaving it to the 30 s route check.
#[test]
fn a_wake_drained_mid_turn_looks_for_the_household() {
    /// Enough commands to keep the actor in one turn while the clock jumps.
    const BURST: usize = 50_000;
    let clock = Arc::new(ClockShift::default());
    let mut run = Run::start_with(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
        |config| Config {
            wall_clock: WallClock::shifted(Arc::clone(&clock)),
            ..config
        },
    );
    run.ready();
    run.live();
    for _ in 0..BURST {
        run.send(Command::Activity(Activity::Key));
    }
    clock.advance(Duration::from_hours(8));
    run.send(Command::Activity(Activity::Key));
    run.wait_for_state(Duration::from_secs(5), "a search", |state| state.searching);
}

/// Every player goes (the Mac on a network without speakers): once every room is unreachable
/// the household is searched for, and says so, then says the search ended with nothing found,
/// keeping the rooms for when they answer again.
#[test]
fn a_lost_household_is_searched_for_and_reported_missing() {
    let mut run = Run::start(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
    );
    run.ready();
    run.live();
    run.fake.power_off_all();
    run.send(Command::Volume {
        target: Target::Room(room(LIBRARY_ID)),
        change: Change::Step(1),
    });
    let all_down = |state: &HouseholdState| {
        state
            .rooms
            .iter()
            .all(|room| matches!(room.reach, Reach::Unreachable { .. }))
    };
    run.eventually(
        Duration::from_secs(5),
        "a search for the lost rooms",
        |state| state.searching && all_down(state),
    );
    let missing = run.wait_for_state(Duration::from_secs(8), "the search ending", |state| {
        !state.searching
    });
    assert!(all_down(&missing), "{missing:#?}");
    assert_eq!(
        missing.rooms.len(),
        3,
        "the rooms stay until a household answers"
    );
}

/// Where household A's players come back.
#[derive(Clone, Copy, Debug)]
enum Layout {
    /// Every player but the Library (the seed) at a new port.
    Moved,
    /// The Playbar where the Gallery was and the Gallery where the Playbar was: reading the old
    /// addresses would show the Playbar's values as the Gallery's.
    Reshuffled,
}

/// A rediscovery that finds the players at new addresses reads and subscribes each room at its
/// new address, and nothing at the old ones.
#[rstest]
#[case::moved(Layout::Moved)]
#[case::reshuffled(Layout::Reshuffled)]
fn players_found_at_new_addresses_are_read_and_subscribed_there(#[case] layout: Layout) {
    let mut run = Run::start(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
    );
    run.ready();
    run.live();
    let (library, gallery, studio_loft) = (
        run.fake.port(LIBRARY),
        run.fake.port(GALLERY),
        run.fake.port(STUDIO_LOFT),
    );
    let ports = match layout {
        Layout::Moved => vec![(LIBRARY, library)],
        Layout::Reshuffled => vec![
            (LIBRARY, library),
            (STUDIO_LOFT, gallery),
            (GALLERY, studio_loft),
        ],
    };
    run.fake.power_off_all();
    run.fake = FakeHousehold::start(Options {
        notify: true,
        ports,
        studio_loft_volume: Some(12),
        ..Options::default()
    });
    run.send(Command::Rediscover);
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
    let expected = vec![
        ("Gallery".to_owned(), Some(24)),
        ("Library".to_owned(), Some(18)),
        ("Studio Loft".to_owned(), Some(12)),
    ];
    run.wait_for_state(Duration::from_secs(5), "every room read again", |state| {
        state.events == Events::Live && volumes(state) == expected && capabilities(state) == full
    });
    wait_until(Duration::from_secs(2), "ten subscriptions", || {
        run.fake.active_subscriptions() == 10
    });
}

/// The Gallery, which holds the ZoneGroupTopology subscription and answers the topology polls,
/// loses power: the subscription and the polls move to the Library, so grouping changes made
/// from a phone still show. Polling finds the Gallery dead by itself; with events live, the next
/// knob turned there does.
#[rstest]
#[case::polling(false)]
#[case::live(true)]
fn a_dead_topology_host_hands_over_to_a_room_that_answers(#[case] notify: bool) {
    let mut run = Run::start(
        Writes::Live,
        Options {
            notify,
            ..Options::default()
        },
    );
    run.ready();
    let topology_subscribes = |fake: &FakeHousehold, octet: u8| {
        fake.fresh_subscribes()
            .iter()
            .filter(|request| request.player == octet && request.path == ZGT_EVENTS)
            .count()
    };
    wait_until(
        Duration::from_secs(2),
        "the Gallery's topology subscription",
        || topology_subscribes(&run.fake, GALLERY) == 1,
    );
    let events = if notify {
        Events::Live
    } else {
        Events::Polling
    };
    run.eventually(Duration::from_secs(5), "events settled", |state| {
        state.events == events
    });
    for octet in GALLERY_PLAYERS {
        run.fake.power_off(octet);
    }
    let gallery = room(GALLERY_ID);
    if notify {
        run.send(Command::Volume {
            target: Target::Room(gallery.clone()),
            change: Change::Step(1),
        });
    }
    run.wait_for_state(
        Duration::from_secs(10),
        "the Gallery unreachable",
        |state| {
            state
                .room(&gallery)
                .is_some_and(|room| room.reach != Reach::Ok)
        },
    );
    wait_until(
        Duration::from_secs(2),
        "a topology subscription at the Library",
        || topology_subscribes(&run.fake, LIBRARY) == 1,
    );
    if notify {
        return;
    }
    let polls = |fake: &FakeHousehold| {
        fake.soap("GetZoneGroupState")
            .iter()
            .filter(|request| request.player == LIBRARY)
            .count()
    };
    let before = polls(&run.fake);
    wait_until(
        Duration::from_secs(5),
        "a topology poll at the Library",
        || polls(&run.fake) > before,
    );
}

/// A player that refuses every fresh SUBSCRIBE with 412 is asked again only after a minute's
/// back-off while the household polls; answering each 412 with a new SUBSCRIBE at once would loop
/// at tens of thousands a second.
#[test]
fn subscriptions_refused_with_412_back_off() {
    let mut run = Run::start(
        Writes::Live,
        Options {
            subscribe_status: Some("412 Precondition Failed"),
            ..Options::default()
        },
    );
    run.ready();
    run.eventually(Duration::from_secs(5), "Events::Polling", |state| {
        state.events == Events::Polling
    });
    thread::sleep(Duration::from_secs(2));
    assert_eq!(
        run.fake.fresh_subscribes().len(),
        10,
        "one SUBSCRIBE per subscription, then the back-off"
    );
}

/// A room that stopped answering gets nothing but its probes, even when the household reads and
/// subscribes everything afresh: each request to it holds a worker for the whole time-out.
#[test]
fn an_unreachable_room_gets_only_probes() {
    let mut run = Run::start(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
    );
    run.ready();
    run.live();
    let library = room(LIBRARY_ID);
    run.fake.hang(LIBRARY);
    run.send(Command::Volume {
        target: Target::Room(library.clone()),
        change: Change::Step(1),
    });
    run.wait_for_state(
        Duration::from_secs(15),
        "the Library unreachable",
        |state| {
            state
                .room(&library)
                .is_some_and(|room| room.reach != Reach::Ok)
        },
    );
    let mark = run.fake.requests().len();
    run.send(Command::Resync);
    wait_until(Duration::from_secs(3), "the resync's SUBSCRIBEs", || {
        run.fake.requests()[mark..]
            .iter()
            .any(|request| request.player == GALLERY && request.method == "SUBSCRIBE")
    });
    thread::sleep(Duration::from_secs(2));
    let to_library: Vec<String> = run.fake.requests()[mark..]
        .iter()
        .filter(|request| request.player == LIBRARY)
        .map(|request| {
            request
                .action
                .clone()
                .unwrap_or_else(|| request.method.clone())
        })
        .collect();
    assert!(
        to_library.iter().all(|request| request == "GetVolume"),
        "{to_library:?}"
    );
}

/// While the window is hidden an unreachable room is not probed, and probes resume as soon as it
/// comes forward: a Mac away from the household would otherwise probe every room every 30 s with
/// nobody looking.
#[test]
fn a_hidden_window_pauses_the_probes() {
    let mut run = Run::start(
        Writes::Live,
        Options {
            notify: true,
            ..Options::default()
        },
    );
    run.ready();
    run.live();
    let library = room(LIBRARY_ID);
    run.fake.hang(LIBRARY);
    run.send(Command::Volume {
        target: Target::Room(library.clone()),
        change: Change::Step(1),
    });
    run.wait_for_state(
        Duration::from_secs(15),
        "the Library unreachable",
        |state| {
            state
                .room(&library)
                .is_some_and(|room| room.reach != Reach::Ok)
        },
    );
    run.send(Command::Activity(Activity::Hidden));
    let mark = run.fake.requests().len();
    let to_library = |fake: &FakeHousehold| {
        fake.requests()[mark..]
            .iter()
            .filter(|request| request.player == LIBRARY)
            .count()
    };
    // Past the 5 s between probes of a room that just went down.
    thread::sleep(Duration::from_secs(6));
    assert_eq!(to_library(&run.fake), 0, "probed while hidden");
    run.send(Command::Activity(Activity::Key));
    wait_until(
        Duration::from_secs(2),
        "a probe once the window is back",
        || to_library(&run.fake) > 0,
    );
}

fn studio_loft_has_home_theatre(state: &HouseholdState) -> bool {
    state
        .room(&room(STUDIO_LOFT_ID))
        .and_then(|room| room.rendering.as_ref())
        .is_some_and(|rendering| rendering.home_theatre.is_some())
}

fn every_group_has_a_volume(state: &HouseholdState) -> bool {
    !state.groups.is_empty() && state.groups.iter().all(|group| group.volume.is_some())
}

/// A player having a slow moment does not hold back the first screen: `Ready` goes out once what
/// the main screen draws is in, or 300 ms after the topology, and the slow answer fills in when it
/// lands. Waiting for every first read would set launch time by the slowest.
#[rstest]
#[case::extra("GetEQ", studio_loft_has_home_theatre)]
#[case::drawn("GetGroupVolume", every_group_has_a_volume)]
fn ready_does_not_wait_for_a_slow_read(
    #[case] action: &'static str,
    #[case] answered: fn(&HouseholdState) -> bool,
) {
    const SLOW: Duration = Duration::from_millis(1500);
    let started = Instant::now();
    let mut run = Run::start(
        Writes::Live,
        Options {
            slow: vec![(action, SLOW)],
            ..Options::default()
        },
    );
    let ready = run.ready();
    let took = started.elapsed();
    assert!(took < Duration::from_secs(1), "Ready after {took:?}");
    assert!(!answered(&ready), "Ready waited for the slow {action}");
    run.eventually(Duration::from_secs(3), "the slow answer", answered);
}

/// GROUP ALL and UNGROUP ALL say only what the topology shows (these fakes' never changes): no
/// "Grouped" for joins that never happened, no "Ungrouped" when nothing was grouped, and
/// "Grouped" at once when every room already is.
#[rstest]
#[case::group_all_never_shown(Which::A, false, vec![], 2)]
#[case::ungroup_all_with_nothing_grouped(Which::A, true, vec![], 0)]
#[case::group_all_already_one_group(Which::B, false, vec![Notice::Grouped { rooms: 1 }], 0)]
fn bulk_grouping_reports_what_the_topology_shows(
    #[case] household: Which,
    #[case] ungroup: bool,
    #[case] notices: Vec<Notice>,
    #[case] joins: usize,
) {
    let mut run = Run::start(
        Writes::Live,
        Options {
            household,
            ..Options::default()
        },
    );
    run.ready();
    let to = match household {
        Which::A => room(STUDIO_LOFT_ID),
        Which::B => room(B_STUDIO_LOFT_ID),
    };
    run.send(if ungroup {
        Command::UngroupAll
    } else {
        Command::GroupAll { to }
    });
    let updates = run.collect(Duration::from_secs(4));
    let seen: Vec<&Notice> = updates
        .iter()
        .filter_map(|update| match update {
            Update::Notice(notice) => Some(notice),
            Update::State(_) | Update::Fault { .. } => None,
        })
        .collect();
    assert_eq!(seen, notices.iter().collect::<Vec<_>>());
    let not_applied = updates
        .iter()
        .filter(|update| {
            matches!(
                update,
                Update::Fault {
                    fault: Fault::NotApplied,
                    ..
                }
            )
        })
        .count();
    assert_eq!((run.fake.writes().len(), not_applied), (joins, joins));
}

/// While polling, each round reads the position of whatever plays, so a new song shows within a
/// round, not at the next full snapshot (30 s while key, 60 s while visible).
#[test]
fn polling_follows_the_track_of_what_plays() {
    let mut run = Run::start(Writes::Live, Options::default());
    run.ready();
    run.eventually(Duration::from_secs(5), "Events::Polling", |state| {
        state.events == Events::Polling
    });
    let mark = run.fake.requests().len();
    thread::sleep(Duration::from_millis(4500));
    let positions: Vec<u8> = run.fake.requests()[mark..]
        .iter()
        .filter(|request| request.action.as_deref() == Some("GetPositionInfo"))
        .map(|request| request.player)
        .collect();
    assert!(
        positions.len() >= 2 && positions.iter().all(|player| *player == STUDIO_LOFT),
        "position reads in 4.5 s of polling, by player: {positions:?}"
    );
}
