//! The actor: one thread that owns the household state and every timer.
//!
//! Startup: find a player (seeds, else mDNS), read its `GetZoneGroupState`, describe the players
//! each room draws and read every room and group (what the main screen shows first, ahead of the
//! rest), all at once. The described rooms go out while still discovering, so the UI can prepare
//! their pictures; [`Phase::Ready`] follows once the reads are in or [`READY_GRACE`] after the
//! descriptions, at most [`DESCRIBE_WAIT`] after the topology. Then subscribe. The 3 s NOTIFY
//! deadline starts when the first SUBSCRIBE answers; without a NOTIFY by then the household polls
//! (see `poll.rs`) until one arrives.
//!
//! The household is looked for again whenever it may have moved: the Mac slept or its route to
//! the players changed (`watch.rs`), the app sent [`Command::Resync`] or
//! [`Command::Rediscover`], or every room went unreachable. Nothing is torn down while the search
//! runs. When a household answers, its topology is applied first (rooms of another household
//! leave, rooms at a new address are re-read there), the callback address is derived again, every
//! subscription is made afresh and every reachable room is re-read. A failed search is retried
//! after 30 s, 2 min, then every 10 min.
//!
//! With events live and nothing happening, the only cost is the route check: one wakeup every
//! 30 s and no traffic. The window coming forward probes each room not heard from for a minute.
//!
//! [`Command::Resync`]: crate::Command::Resync
//! [`Command::Rediscover`]: crate::Command::Rediscover
//!
//! Each loop turn waits for the next message or deadline, drains the channel, compares the clocks,
//! runs the timers, hands ready write slots to the pool, and publishes one state if anything
//! changed. Deadlines must be consumed when they fire (rescheduled or cleared), or the loop would
//! spin.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use log::{debug, info, warn};

use super::discover::Discovery;
use super::gena::{Gena, Notification};
use super::io::{Job, JobError, JobId, Lane, Outcome, Pool, Work};
use super::membership::Membership;
use super::poll::Poll;
use super::reach::Reachability;
use super::state::{GroupEntry, GroupRead, HOME_THEATRE_READS, RoomEntry, RoomRead, room_extras};
use super::subscriptions::{Answer, SubKey, SubRequest, SubTarget, Subscriptions, Token};
use super::watch::{Route, Watch};
use super::writes::{Bulk, Write};
use super::{Config, Msg};
use crate::command::{Activity, ControlKey, Fault, Update};
use crate::model::{
    Events, Group, HouseholdState, Makeup, Model, Phase, PlayerId, Reach, Room, RoomId, SleepTimer,
    TransportState,
};
use crate::plan::{Placed, by_name, parse_sleep, tray_order};
use crate::slot::Slot;
use crate::wire::actions::{self, Channel, EqType};
use crate::wire::http::{HttpError, Timeouts};
use crate::wire::lastchange::{self, RenderingChange, TransportChange};
use crate::wire::services::Service;
use crate::wire::soap::{Args, SoapError};
use crate::wire::topology::{self, Topology};
use crate::wire::values;

/// No NOTIFY this long after the first SUBSCRIBE answers: events are blocked, poll instead.
const NOTIFY_WAIT: Duration = Duration::from_secs(3);
/// After the descriptions, [`Phase::Ready`] goes out even with first reads still unanswered, so
/// one slow read (up to a second here) does not hold every room back; it fills in when it lands.
const READY_GRACE: Duration = Duration::from_millis(300);
/// [`Phase::Ready`] waits this long after the topology at most, even for a description: a room
/// still undescribed shows the generic speaker until it lands. The Playbar here takes 400-460 ms.
const DESCRIBE_WAIT: Duration = Duration::from_secs(1);
/// The waits after a search found nobody, the last repeated.
const SEARCH_RETRY: [Duration; 3] = [
    Duration::from_secs(30),
    Duration::from_mins(2),
    Duration::from_mins(10),
];
/// Nothing heard from a room this long while events are live: the window coming forward probes
/// it once, the only check that costs traffic, and only when someone looks. Per room, so a dead
/// ZoneGroupTopology host is noticed while another room's music keeps the events coming.
const QUIET_CHECK: Duration = Duration::from_mins(1);
/// A running sleep timer is re-read this often to correct the local countdown.
const SLEEP_REREAD: Duration = Duration::from_secs(60);
/// Dropping the household unsubscribes everything within this budget.
const SHUTDOWN_BUDGET: Duration = Duration::from_millis(500);
/// Timeouts for the UNSUBSCRIBEs sent on shutdown, so they fit the budget.
const SHUTDOWN_TIMEOUTS: Timeouts = Timeouts {
    connect: Duration::from_millis(200),
    io: Duration::from_millis(250),
};
/// Timeouts for UNSUBSCRIBEs nobody waits for: a LAN player answers in 10-30 ms, and the old
/// address of a household left behind answers nothing, so a worker is not held for long.
const BEST_EFFORT: Timeouts = Timeouts {
    connect: Duration::from_millis(300),
    io: Duration::from_secs(1),
};
/// The route looked up when no player is known: the mDNS group, which follows the default route.
const MDNS_GROUP: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(224, 0, 0, 251), 5353);

/// What a job in flight is for. Reads and writes carry the address they went to: an answer from
/// an address the room no longer has is about another player, or nobody.
#[derive(Debug)]
pub enum Purpose {
    /// `GetZoneGroupState`; `finding` while looking for the household.
    Topology {
        from: SocketAddrV4,
        finding: bool,
    },
    Describe {
        player: PlayerId,
        software: String,
    },
    Room {
        room: RoomId,
        read: RoomRead,
        addr: SocketAddrV4,
    },
    Group {
        coordinator: RoomId,
        read: GroupRead,
        addr: SocketAddrV4,
    },
    Write {
        key: ControlKey,
        write: Write,
        addr: SocketAddrV4,
    },
    Subscribe {
        key: SubKey,
        token: Token,
        addr: SocketAddrV4,
    },
    Renew {
        key: SubKey,
        token: Token,
        addr: SocketAddrV4,
    },
    Unsubscribe {
        key: SubKey,
    },
}

/// Why the household is looked for again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Search {
    /// [`Command::Rediscover`](crate::Command::Rediscover).
    Asked,
    /// [`Command::Resync`](crate::Command::Resync).
    Resync,
    Slept(Duration),
    /// The local address towards the household changed.
    Moved {
        from: Option<Ipv4Addr>,
        to: Option<Ipv4Addr>,
    },
    /// Every room is unreachable.
    AllDown,
    /// The last search found nobody.
    Retry,
}

impl Search {
    /// The players we know are worth asking first: they answer in milliseconds if the household
    /// is where it was, while mDNS takes up to a few hundred.
    const fn asks_known_players(self) -> bool {
        match self {
            Self::Asked | Self::Resync | Self::Slept(_) => true,
            Self::Moved { .. } | Self::AllDown | Self::Retry => false,
        }
    }
}

impl fmt::Display for Search {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ip = |ip: &Option<Ipv4Addr>| ip.map_or_else(|| "none".to_owned(), |ip| ip.to_string());
        match self {
            Self::Asked => f.write_str("asked to search"),
            Self::Resync => f.write_str("asked to resync"),
            Self::Slept(slept) => write!(f, "the Mac slept for about {} s", slept.as_secs()),
            Self::Moved { from, to } => write!(
                f,
                "the local address towards the household went from {} to {}",
                ip(from),
                ip(to)
            ),
            Self::AllDown => f.write_str("every room is unreachable"),
            Self::Retry => f.write_str("the last search found nobody"),
        }
    }
}

/// A SUBSCRIBE, or a renewal of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SubKind {
    Fresh,
    Renewal,
}

#[derive(Debug)]
pub struct Actor {
    pub config: Config,
    msgs: flume::Sender<Msg>,
    updates: flume::Sender<Update>,
    pool: Pool,
    gena: Gena,
    discovery: Option<Discovery>,

    started: Instant,
    first_player: Option<Instant>,
    phase: Phase,
    pub events: Events,
    activity: Activity,
    /// The address players call back; derived again whenever a household answers a search.
    local_ip: Option<Ipv4Addr>,
    watch: Watch,

    search_deadline: Option<Instant>,
    candidates: VecDeque<SocketAddrV4>,
    asking: Option<SocketAddrV4>,
    /// When to search again after a search found nobody.
    search_retry: Option<Instant>,
    /// Searches in a row that found nobody, for [`SEARCH_RETRY`].
    failed_searches: usize,
    topology: Option<Topology>,

    models: HashMap<(PlayerId, String), Model>,
    describing: BTreeSet<PlayerId>,
    pub rooms: BTreeMap<RoomId, RoomEntry>,
    /// By coordinator.
    pub groups: BTreeMap<RoomId, GroupEntry>,
    /// Visible rooms in tray order.
    pub order: Vec<RoomId>,

    jobs: HashMap<JobId, Purpose>,
    next_job: JobId,
    /// The first reads and descriptions that gate [`Phase::Ready`]: those submitted on
    /// [`Lane::Read`] while discovering.
    essential: BTreeSet<JobId>,
    /// While discovering: when [`Phase::Ready`] goes out whatever is still unanswered;
    /// [`READY_GRACE`] after the descriptions, at most [`DESCRIBE_WAIT`] after the topology.
    ready_by: Option<Instant>,

    pub slots: BTreeMap<ControlKey, Slot<Write>>,
    pub slot_wake: Option<Instant>,
    /// Coordinators whose next group-volume set takes a `SnapshotGroupVolume` first.
    pub drag_snapshot: BTreeSet<RoomId>,
    pub membership: Membership,
    /// A GROUP ALL or UNGROUP ALL whose notice waits for the topology.
    pub bulk: Option<Bulk>,
    subs: Subscriptions,
    zgt_host: Option<RoomId>,
    notify_deadline: Option<Instant>,
    pub poll: Poll,
    reach: Reachability,
    /// Each room's last answer or accepted NOTIFY.
    heard: BTreeMap<RoomId, Instant>,
    sleep_reread: Option<Instant>,

    pub dirty: bool,
    published: Option<Arc<HouseholdState>>,
}

impl Actor {
    pub fn new(
        config: Config,
        msgs: flume::Sender<Msg>,
        updates: flume::Sender<Update>,
        pool: Pool,
        gena: Gena,
    ) -> Self {
        let now = Instant::now();
        Self {
            config,
            msgs,
            updates,
            pool,
            gena,
            discovery: None,
            started: now,
            first_player: None,
            phase: Phase::Discovering,
            events: Events::Starting,
            activity: Activity::Key,
            local_ip: None,
            watch: Watch::default(),
            search_deadline: None,
            candidates: VecDeque::new(),
            asking: None,
            search_retry: None,
            failed_searches: 0,
            topology: None,
            models: HashMap::new(),
            describing: BTreeSet::new(),
            rooms: BTreeMap::new(),
            groups: BTreeMap::new(),
            order: Vec::new(),
            jobs: HashMap::new(),
            next_job: 0,
            essential: BTreeSet::new(),
            ready_by: None,
            slots: BTreeMap::new(),
            slot_wake: None,
            drag_snapshot: BTreeSet::new(),
            membership: Membership::default(),
            bulk: None,
            subs: Subscriptions::default(),
            zgt_host: None,
            notify_deadline: None,
            poll: Poll::default(),
            reach: Reachability::default(),
            heard: BTreeMap::new(),
            sleep_reread: None,
            dirty: true,
            published: None,
        }
    }

    pub fn run(mut self, inbox: &flume::Receiver<Msg>) {
        let now = Instant::now();
        self.watch.slept(now, self.config.wall_clock.now());
        self.begin_search(Vec::new(), now);
        loop {
            self.publish();
            let first = match self.next_deadline() {
                Some(deadline) => match inbox.recv_deadline(deadline) {
                    Ok(msg) => Some(msg),
                    Err(flume::RecvTimeoutError::Timeout) => None,
                    Err(flume::RecvTimeoutError::Disconnected) => break,
                },
                None => match inbox.recv() {
                    Ok(msg) => Some(msg),
                    Err(flume::RecvError::Disconnected) => break,
                },
            };
            let mut stop = false;
            for msg in first.into_iter().chain(inbox.try_iter()) {
                if !self.handle(msg) {
                    stop = true;
                    break;
                }
            }
            if stop {
                break;
            }
            let now = Instant::now();
            // After the drain, so a look at the clocks follows every message: one drained in a
            // turn that began before the Mac slept would otherwise wait for the next turn, up to
            // the 30 s route check.
            if let Some(slept) = self.watch.slept(now, self.config.wall_clock.now()) {
                self.recheck(Search::Slept(slept), now);
            }
            self.tick(now);
            self.pump(now);
        }
        self.shutdown(inbox);
    }

    /// False on shutdown.
    fn handle(&mut self, msg: Msg) -> bool {
        let now = Instant::now();
        match msg {
            Msg::Command(command) => self.command(command, now),
            Msg::Done { job, result } => self.done(job, result, now),
            Msg::Notify(notification) => self.notify(&notification, now),
            Msg::Found { player, addr } => self.found(&player, addr, now),
            Msg::Shutdown => return false,
        }
        true
    }

    fn next_deadline(&self) -> Option<Instant> {
        let probes = self
            .reach
            .next_deadline()
            .filter(|_| self.activity != Activity::Hidden);
        [
            self.search_deadline,
            self.ready_by,
            self.notify_deadline,
            self.poll.next_deadline(),
            self.subs.next_deadline(),
            self.membership.next_deadline(),
            probes,
            self.slot_wake,
            self.sleep_reread,
            self.search_retry,
            self.watch.next_deadline(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn tick(&mut self, now: Instant) {
        if let Some(deadline) = self.search_deadline
            && deadline <= now
        {
            self.search_failed(now);
        }
        if self.ready_due(now) {
            self.ready(now);
        }
        if let Some(deadline) = self.notify_deadline
            && deadline <= now
        {
            self.notify_deadline = None;
            info!("no NOTIFY within {NOTIFY_WAIT:?} of subscribing; polling instead");
            self.events = Events::Polling;
            self.poll.start(self.activity, now);
            self.dirty = true;
        }
        let due = self.poll.due(self.activity, now);
        if due.round {
            self.poll_round();
        }
        if due.full {
            self.snapshot(&BTreeSet::new());
        }
        if due.resubscribe {
            self.resubscribe_reachable();
        }
        let requests = self.subs.due(now);
        self.submit_subs(requests);
        for (room, change) in self.membership.expired(now) {
            info!("{room}: {change:?} did not show in the topology within 3 s");
            self.dirty = true;
            self.bulk_failed(&room);
            self.emit(Update::Fault {
                control: ControlKey::Membership(room.clone()),
                room,
                fault: Fault::NotApplied,
            });
        }
        self.settle_bulk();
        if self.activity != Activity::Hidden {
            for room in self.reach.due_probes(now) {
                self.read_room(&room, &[RoomRead::Volume(Channel::Master)], Lane::Read);
            }
        }
        self.maybe_search_again(now);
        if let Some(at) = self.sleep_reread
            && at <= now
        {
            self.reread_sleep_timers(now);
        }
        if self.watch.route_due(now) {
            self.check_route(now);
        }
    }

    fn publish(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let state = self.state();
        // While discovering, only the rooms and what they are made of go out, once the speakers
        // they draw are described (so the UI can prepare the right pictures before Ready); the
        // first reads would be one state each.
        let quiet_startup = state.phase == Phase::Discovering
            && self.published.as_ref().is_some_and(|last| {
                last.phase == Phase::Discovering && (same_rooms(last, &state) || self.describing())
            });
        if quiet_startup || self.published.as_deref() == Some(&state) {
            return;
        }
        let state = Arc::new(state);
        self.published = Some(Arc::clone(&state));
        self.emit(Update::State(state));
    }

    /// Whether a player's description is still being fetched.
    fn describing(&self) -> bool {
        self.jobs
            .values()
            .any(|purpose| matches!(purpose, Purpose::Describe { .. }))
    }

    pub fn emit(&self, update: Update) {
        if self.updates.send(update).is_err() {
            debug!("nobody is listening for household updates");
        }
    }

    pub fn submit(
        &mut self,
        addr: SocketAddrV4,
        work: Work,
        purpose: Purpose,
        lane: Lane,
    ) -> JobId {
        self.submit_with(addr, work, purpose, Timeouts::DEFAULT, lane)
    }

    fn submit_with(
        &mut self,
        addr: SocketAddrV4,
        work: Work,
        purpose: Purpose,
        timeouts: Timeouts,
        lane: Lane,
    ) -> JobId {
        let id = self.next_job;
        self.next_job = self.next_job.wrapping_add(1);
        let gates_ready = matches!(
            purpose,
            Purpose::Room { .. } | Purpose::Group { .. } | Purpose::Describe { .. }
        );
        if self.phase == Phase::Discovering && lane == Lane::Read && gates_ready {
            self.essential.insert(id);
        }
        self.jobs.insert(id, purpose);
        self.pool.submit(Job {
            id,
            addr,
            work,
            timeouts,
            lane,
        });
        id
    }

    fn done(&mut self, id: JobId, result: Result<Outcome, JobError>, now: Instant) {
        let Some(purpose) = self.jobs.remove(&id) else {
            debug!("an answer for job {id}, which nobody waits for");
            return;
        };
        self.essential.remove(&id);
        match purpose {
            Purpose::Topology { from, finding } => self.topology_done(from, finding, result, now),
            Purpose::Describe { player, software } => {
                self.describe_done(player, software, result);
                self.described(now);
            }
            Purpose::Room { room, read, addr } => {
                if self.is_at(&room, addr) {
                    self.room_read_done(&room, read, result, now);
                } else {
                    debug!("dropping {room} {read:?} from {addr}, no longer its address");
                }
            }
            Purpose::Group {
                coordinator,
                read,
                addr,
            } => {
                if self.is_at(&coordinator, addr) {
                    self.group_read_done(&coordinator, read, result, now);
                } else {
                    debug!("dropping {coordinator} {read:?} from {addr}, no longer its address");
                }
            }
            Purpose::Write { key, write, addr } => self.write_done(key, &write, addr, result, now),
            Purpose::Subscribe { key, token, addr } => {
                self.subscribe_done(&key, token, addr, SubKind::Fresh, result, now);
            }
            Purpose::Renew { key, token, addr } => {
                self.subscribe_done(&key, token, addr, SubKind::Renewal, result, now);
            }
            Purpose::Unsubscribe { key } => {
                if let Err(err) = result {
                    debug!(
                        "UNSUBSCRIBE {} {} failed: {err}",
                        key.player,
                        key.service.name()
                    );
                }
            }
        }
        if self.ready_due(now) {
            self.ready(now);
        }
    }

    /// `room` is in the topology at `addr`.
    pub fn is_at(&self, room: &RoomId, addr: SocketAddrV4) -> bool {
        self.rooms
            .get(room)
            .is_some_and(|entry| entry.topo.addr == addr)
    }

    fn ready_due(&self, now: Instant) -> bool {
        self.phase == Phase::Discovering
            && self.topology.is_some()
            && (self.essential.is_empty() || self.ready_by.is_some_and(|at| at <= now))
    }

    /// Once no drawn player is being described while discovering, the reads get [`READY_GRACE`].
    fn described(&mut self, now: Instant) {
        if self.phase != Phase::Discovering || self.describing() {
            return;
        }
        let grace = now + READY_GRACE;
        self.ready_by = Some(self.ready_by.map_or(grace, |by| by.min(grace)));
    }

    fn ready(&mut self, now: Instant) {
        self.phase = Phase::Ready;
        self.dirty = true;
        self.ready_by = None;
        let missing = std::mem::take(&mut self.essential).len();
        let total = now.duration_since(self.started).as_millis();
        let after_first = self.first_player.map_or_else(String::new, |first| {
            format!(
                " ({} ms after the first player)",
                now.duration_since(first).as_millis()
            )
        });
        if missing == 0 {
            info!("ready after {total} ms{after_first}");
        } else {
            info!("ready after {total} ms{after_first}, {missing} first reads still out");
        }
        self.reconcile_subscriptions();
    }

    /// Ask `known`, then the configured seeds, else mDNS, for a topology.
    fn begin_search(&mut self, known: Vec<SocketAddrV4>, now: Instant) {
        self.search_deadline = Some(now + self.config.discovery_timeout);
        self.search_retry = None;
        self.dirty = true;
        let mut candidates = VecDeque::from(known);
        for seed in &self.config.seeds {
            if !candidates.contains(seed) {
                candidates.push_back(*seed);
            }
        }
        self.candidates = candidates;
        if self.config.seeds.is_empty() {
            match Discovery::start(self.msgs.clone()) {
                Ok(discovery) => self.discovery = Some(discovery),
                Err(err) => warn!("{err}; no players can be found"),
            }
        } else if self.first_player.is_none() {
            self.first_player = Some(now);
        }
        self.ask_next();
    }

    /// Look for the household again, unless a search is running. Nothing is torn down: the rooms
    /// stay as they are until a household answers.
    pub fn search(&mut self, why: Search, now: Instant) {
        // SEARCH AGAIN shows the search even when a silent retry is already running.
        if why == Search::Asked && self.phase == Phase::NoneFound {
            self.phase = Phase::Discovering;
            self.dirty = true;
        }
        if self.search_deadline.is_some() {
            return;
        }
        info!("{why}; looking for the household");
        if matches!(why, Search::Moved { .. }) {
            self.failed_searches = 0;
        }
        let known = if why.asks_known_players() {
            self.known_addrs()
        } else {
            Vec::new()
        };
        self.begin_search(known, now);
    }

    /// Something suggests the household moved under us: look again, at once if the route to it
    /// changed, else asking the players we know first.
    pub fn recheck(&mut self, why: Search, now: Instant) {
        if !self.check_route(now) {
            self.search(why, now);
        }
    }

    /// The ZGT host first, then every other room, by address; rooms known to be unreachable
    /// last, since each holds the search for a connect time-out.
    fn known_addrs(&self) -> Vec<SocketAddrV4> {
        let mut rooms: Vec<&RoomId> = self.zgt_host.iter().chain(&self.order).collect();
        rooms.sort_by_key(|room| self.reach.reach(room) != Reach::Ok);
        let mut addrs = Vec::new();
        for room in rooms {
            if let Some(entry) = self.rooms.get(room)
                && !addrs.contains(&entry.topo.addr)
            {
                addrs.push(entry.topo.addr);
            }
        }
        addrs
    }

    fn maybe_search_again(&mut self, now: Instant) {
        if self.search_deadline.is_some() || self.search_retry.is_none_or(|at| at > now) {
            return;
        }
        self.search_retry = None;
        let lost = match self.phase {
            Phase::NoneFound => true,
            Phase::Ready => self.reach.all_down(self.rooms.keys()),
            Phase::Discovering => false,
        };
        if lost {
            self.search(Search::Retry, now);
        }
    }

    /// Look up the local address towards the household; true if it changed, which starts a
    /// search.
    fn check_route(&mut self, now: Instant) -> bool {
        let target = self.route_target();
        let found = local_ip_towards(target);
        match self.watch.route(target, &found) {
            Route::Same => false,
            Route::Changed { from, to } => {
                self.search(Search::Moved { from, to }, now);
                true
            }
        }
    }

    fn route_target(&self) -> SocketAddrV4 {
        self.zgt_host
            .iter()
            .chain(&self.order)
            .find_map(|room| self.rooms.get(room))
            .map(|entry| entry.topo.addr)
            .or_else(|| self.config.seeds.first().copied())
            .unwrap_or(MDNS_GROUP)
    }

    /// The window's visibility changed; coming forward checks the household.
    pub fn set_activity(&mut self, activity: Activity, now: Instant) {
        let forward = visibility(activity) > visibility(self.activity);
        self.activity = activity;
        self.poll.set_activity(activity, now);
        if !forward || self.check_route(now) {
            return;
        }
        if self.phase != Phase::Ready || self.events == Events::Polling {
            return;
        }
        let quiet: Vec<RoomId> = self
            .rooms
            .keys()
            .filter(|room| {
                self.heard
                    .get(*room)
                    .is_none_or(|at| now.saturating_duration_since(*at) >= QUIET_CHECK)
            })
            .cloned()
            .collect();
        if quiet.is_empty() {
            return;
        }
        debug!(
            "probing {} rooms not heard from for {QUIET_CHECK:?}",
            quiet.len()
        );
        self.reach.check(&quiet, now);
    }

    fn found(&mut self, player: &PlayerId, addr: SocketAddrV4, now: Instant) {
        if self.first_player.is_none() {
            self.first_player = Some(now);
            info!(
                "first player {player} at {addr} after {} ms",
                now.duration_since(self.started).as_millis()
            );
        }
        if self.search_deadline.is_none() || self.candidates.contains(&addr) {
            return;
        }
        self.candidates.push_back(addr);
        self.ask_next();
    }

    fn ask_next(&mut self) {
        if self.asking.is_some() {
            return;
        }
        let Some(addr) = self.candidates.pop_front() else {
            return;
        };
        self.asking = Some(addr);
        self.submit(
            addr,
            Work::Soap(vec![actions::get_zone_group_state()]),
            Purpose::Topology {
                from: addr,
                finding: true,
            },
            Lane::Read,
        );
    }

    fn search_failed(&mut self, now: Instant) {
        self.search_deadline = None;
        self.dirty = true;
        self.discovery = None;
        self.candidates.clear();
        let wait = search_retry_after(self.failed_searches);
        self.failed_searches = self.failed_searches.saturating_add(1);
        self.search_retry = Some(now + wait);
        if self.phase == Phase::Ready {
            info!("no player answered the search; trying again in {wait:?}");
            // Whatever is left of the household shows through its probes.
            let rooms: Vec<RoomId> = self.rooms.keys().cloned().collect();
            self.reach.check(&rooms, now);
        } else {
            info!(
                "no player answered within {:?}; trying again in {wait:?}",
                self.config.discovery_timeout
            );
            self.phase = Phase::NoneFound;
        }
    }

    fn found_household(&mut self, from: SocketAddrV4, topology: Topology, now: Instant) {
        self.search_deadline = None;
        self.dirty = true;
        self.search_retry = None;
        self.failed_searches = 0;
        self.candidates.clear();
        self.discovery = None;
        self.watch.forget_route();
        self.local_ip = match local_ip_towards(from) {
            Ok(ip) => {
                if self.local_ip != Some(ip) {
                    info!("players call back on {ip}");
                }
                Some(ip)
            }
            Err(err) => {
                warn!("no local address towards {from}: {err}; events are off");
                None
            }
        };
        let refound = self.phase == Phase::Ready;
        if self.phase == Phase::NoneFound {
            self.phase = Phase::Discovering;
        }
        debug!(
            "topology from {from} after {} ms",
            now.duration_since(self.started).as_millis()
        );
        let read = self.apply_topology(topology);
        // The baseline for the route checks, now: one taken at the next check could already be
        // on the next network.
        let target = self.route_target();
        self.watch.route(target, &local_ip_towards(target));
        if self.phase == Phase::Discovering && self.ready_by.is_none() {
            self.ready_by = Some(now + DESCRIBE_WAIT);
            self.described(now);
        }
        if refound {
            self.resync(&read);
        }
    }

    /// The household answered a search again: subscribe afresh, and re-read every room the
    /// topology did not just read (`read`), since whatever happened while it was in doubt was
    /// missed.
    fn resync(&mut self, read: &BTreeSet<RoomId>) {
        self.events = Events::Starting;
        self.notify_deadline = None;
        self.poll.stop();
        self.dirty = true;
        self.reconcile_subscriptions();
        self.resubscribe_reachable();
        self.snapshot(read);
    }

    /// SUBSCRIBE afresh at every player that answers; an unreachable one is resubscribed when
    /// its probe answers, rather than holding a worker for a connect time-out now.
    fn resubscribe_reachable(&mut self) {
        let reach = &self.reach;
        let requests = self
            .subs
            .resubscribe(|key| reach.reach(&RoomId::new(key.player.clone())) == Reach::Ok);
        self.submit_subs(requests);
    }

    fn topology_done(
        &mut self,
        from: SocketAddrV4,
        finding: bool,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        if finding {
            self.asking = None;
        }
        let parsed = match result {
            Ok(Outcome::Args(args)) => match args.get("ZoneGroupState").map(topology::parse) {
                Some(Ok(topology)) => Some(topology),
                Some(Err(err)) => {
                    warn!("skipping the topology from {from}: {err}");
                    None
                }
                None => {
                    warn!("{from} answered GetZoneGroupState without a ZoneGroupState");
                    None
                }
            },
            Ok(_) => None,
            Err(err) => {
                debug!("GetZoneGroupState on {from} failed: {err}");
                None
            }
        };
        let Some(topology) = parsed else {
            if finding {
                self.ask_next();
                let exhausted = self.asking.is_none()
                    && self.discovery.is_none()
                    && self.search_deadline.is_some();
                if exhausted {
                    self.search_failed(now);
                }
            }
            return;
        };
        if finding {
            self.found_household(from, topology, now);
        } else {
            self.apply_topology(topology);
        }
    }

    /// Rebuild rooms and groups from `topology`; returns the rooms it read in full (new ones and
    /// those at a new address).
    fn apply_topology(&mut self, topology: Topology) -> BTreeSet<RoomId> {
        if self.topology.as_ref() == Some(&topology) {
            return BTreeSet::new();
        }
        self.describe_drawn(&topology);
        let present: BTreeSet<RoomId> = topology.rooms.iter().map(|room| room.id.clone()).collect();
        let gone: Vec<RoomId> = self
            .rooms
            .keys()
            .filter(|room| !present.contains(*room))
            .cloned()
            .collect();
        for room in gone {
            info!("{room} left the topology");
            self.rooms.remove(&room);
            self.heard.remove(&room);
            self.reach.forget(&room);
            if self.membership.cancel(&room) {
                self.bulk_failed(&room);
            }
        }
        self.slots
            .retain(|key, slot| present.contains(key.room()) || slot.is_busy());
        let mut read = BTreeSet::new();
        for room in &topology.rooms {
            if let Some(entry) = self.rooms.get_mut(&room.id) {
                if entry.topo.addr != room.addr {
                    info!(
                        "{} moved from {} to {}",
                        room.name, entry.topo.addr, room.addr
                    );
                    self.reach.forget(&room.id);
                    read.insert(room.id.clone());
                }
                entry.topo = room.clone();
                continue;
            }
            self.rooms
                .insert(room.id.clone(), RoomEntry::new(room.clone()));
            read.insert(room.id.clone());
        }
        let mut groups = BTreeMap::new();
        let mut group_reads = Vec::new();
        for group in &topology.groups {
            let members = self.ordered_members(&group.coordinator, &group.members);
            let entry = if let Some(mut entry) = self.groups.remove(&group.coordinator) {
                entry.id = group.id.clone();
                entry.members = members;
                if read.contains(&group.coordinator) {
                    group_reads.push(group.coordinator.clone());
                }
                entry
            } else {
                group_reads.push(group.coordinator.clone());
                GroupEntry::new(group.id.clone(), group.coordinator.clone(), members)
            };
            groups.insert(group.coordinator.clone(), entry);
        }
        self.groups = groups;
        let placed: Vec<Placed<'_>> = topology
            .rooms
            .iter()
            .filter_map(|room| {
                let coordinator = self
                    .groups
                    .values()
                    .find(|group| group.members.contains(&room.id))?;
                Some(Placed {
                    id: &room.id,
                    name: &room.name,
                    coordinator: &coordinator.coordinator,
                })
            })
            .collect();
        self.order = tray_order(&placed);
        let groups = &self.groups;
        let coordinator_of = |room: &RoomId| {
            groups
                .values()
                .find(|group| group.members.contains(room))
                .map(|group| group.coordinator.clone())
        };
        let alone = |room: &RoomId| groups.values().any(|group| group.members == [room.clone()]);
        self.membership.resolve(coordinator_of, alone);
        self.topology = Some(topology);
        self.dirty = true;
        let rooms: Vec<RoomId> = self
            .order
            .iter()
            .filter(|room| read.contains(*room))
            .cloned()
            .collect();
        self.read_full(&rooms, &group_reads);
        if self.phase == Phase::Ready {
            self.reconcile_subscriptions();
        }
        self.settle_bulk();
        read
    }

    /// Describe each room's main player and first surround, the two the makeup draws, unless
    /// their model is known.
    fn describe_drawn(&mut self, topology: &Topology) {
        for room in &topology.rooms {
            for id in std::iter::once(room.id.player()).chain(room.satellites.first()) {
                let Some(player) = topology.players.iter().find(|player| player.id == *id) else {
                    continue;
                };
                let cached = self
                    .models
                    .contains_key(&(player.id.clone(), player.software.clone()));
                if cached || !self.describing.insert(player.id.clone()) {
                    continue;
                }
                let purpose = Purpose::Describe {
                    player: player.id.clone(),
                    software: player.software.clone(),
                };
                self.submit(player.addr, Work::Describe, purpose, Lane::Read);
            }
        }
    }

    /// The coordinator first, then the other members by name.
    fn ordered_members(&self, coordinator: &RoomId, members: &[RoomId]) -> Vec<RoomId> {
        let name = |room: &RoomId| {
            self.rooms
                .get(room)
                .map_or("", |entry| entry.topo.name.as_str())
        };
        let mut others: Vec<&RoomId> = members
            .iter()
            .filter(|member| *member != coordinator)
            .collect();
        others.sort_by(|a, b| by_name((name(a), a), (name(b), b)));
        std::iter::once(coordinator)
            .chain(others)
            .cloned()
            .collect()
    }

    fn describe_done(
        &mut self,
        player: PlayerId,
        software: String,
        result: Result<Outcome, JobError>,
    ) {
        self.describing.remove(&player);
        match result {
            Ok(Outcome::Description(description)) => {
                if description.id != player {
                    warn!("{player}'s description names {}", description.id);
                }
                self.models.insert((player, software), description.model);
                self.dirty = true;
            }
            Ok(_) => {}
            Err(err) => warn!("no description for {player}: {err}"),
        }
    }

    pub fn read_room(&mut self, room: &RoomId, reads: &[RoomRead], lane: Lane) {
        let Some(addr) = self.rooms.get(room).map(|entry| entry.topo.addr) else {
            return;
        };
        for read in reads {
            let purpose = Purpose::Room {
                room: room.clone(),
                read: *read,
                addr,
            };
            self.submit(addr, Work::Soap(vec![read.action()]), purpose, lane);
        }
    }

    pub fn read_group(&mut self, coordinator: &RoomId, reads: &[GroupRead], lane: Lane) {
        let Some(addr) = self.rooms.get(coordinator).map(|entry| entry.topo.addr) else {
            return;
        };
        for read in reads {
            let purpose = Purpose::Group {
                coordinator: coordinator.clone(),
                read: *read,
                addr,
            };
            self.submit(addr, Work::Soap(vec![read.action()]), purpose, lane);
        }
    }

    /// After a join or leave, look at the topology at once unless an event will tell.
    pub fn read_topology_unless_live(&mut self, room: &RoomId) {
        if self.events == Events::Live {
            return;
        }
        let Some(addr) = self.rooms.get(room).map(|entry| entry.topo.addr) else {
            return;
        };
        self.submit(
            addr,
            Work::Soap(vec![actions::get_zone_group_state()]),
            Purpose::Topology {
                from: addr,
                finding: false,
            },
            Lane::Read,
        );
    }

    fn room_read_done(
        &mut self,
        room: &RoomId,
        read: RoomRead,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        let args = match result {
            Ok(Outcome::Args(args)) => args,
            Ok(_) => return,
            Err(JobError::Soap(SoapError::Fault {
                code: Some(402), ..
            })) if read == RoomRead::Eq(EqType::NightMode) => {
                return self.request_answered(room, now);
            }
            Err(err) => {
                debug!("{room} {read:?} failed: {err}");
                return self.request_failed(room, &err, now);
            }
        };
        self.request_answered(room, now);
        let change = read.change(&args);
        let Some(entry) = self.rooms.get_mut(room) else {
            return;
        };
        entry.absorb(&change, now);
        self.dirty = true;
        let soundbar_alone = entry.topo.satellites.is_empty();
        if read == RoomRead::Eq(EqType::NightMode) && change.night.is_some() && soundbar_alone {
            self.read_room(room, &HOME_THEATRE_READS, Lane::Background);
        }
    }

    fn group_read_done(
        &mut self,
        coordinator: &RoomId,
        read: GroupRead,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        let args = match result {
            Ok(Outcome::Args(args)) => args,
            Ok(_) => return,
            Err(err) => {
                debug!("{coordinator} {read:?} failed: {err}");
                return self.request_failed(coordinator, &err, now);
            }
        };
        self.request_answered(coordinator, now);
        let polling = self.events == Events::Polling;
        let Some(group) = self.groups.get_mut(coordinator) else {
            return;
        };
        self.dirty = true;
        match read {
            GroupRead::Volume => {
                if let Some(volume) = args.get("CurrentVolume").and_then(values::volume) {
                    group.report_volume(volume, now);
                }
            }
            GroupRead::Mute => {
                if let Some(mute) = args.get("CurrentMute").and_then(values::flag) {
                    group.report_mute(mute, now);
                }
            }
            GroupRead::Sleep => apply_sleep(group, &args),
            GroupRead::TransportInfo
            | GroupRead::TransportActions
            | GroupRead::MediaInfo
            | GroupRead::PositionInfo
            | GroupRead::TransportSettings
            | GroupRead::Crossfade => {
                let mut change = TransportChange::default();
                for (name, value) in args.iter() {
                    change.apply(name, value);
                }
                let moved = change.state.is_some() && change.state != group.known.state;
                let new_track =
                    change.track_uri.is_some() && change.track_uri != group.known.track_uri;
                group.absorb(change);
                if polling && read == GroupRead::TransportInfo && moved {
                    self.read_group(coordinator, &GroupRead::TRANSPORT[1..], Lane::Read);
                } else if polling && read == GroupRead::PositionInfo && new_track {
                    // A new track can be a new source (a station, an input): its name is in
                    // the media info.
                    self.read_group(coordinator, &[GroupRead::MediaInfo], Lane::Read);
                }
            }
        }
        self.schedule_sleep_reread(now);
    }

    fn reread_sleep_timers(&mut self, now: Instant) {
        self.sleep_reread = None;
        let running: Vec<RoomId> = self
            .groups
            .values()
            .filter(|group| group.sleep.is_some())
            .map(|group| group.coordinator.clone())
            .collect();
        for coordinator in running {
            self.read_group(&coordinator, &[GroupRead::Sleep], Lane::Background);
        }
        self.schedule_sleep_reread(now);
    }

    fn schedule_sleep_reread(&mut self, now: Instant) {
        let running = self.groups.values().any(|group| group.sleep.is_some());
        self.sleep_reread = match (running, self.sleep_reread) {
            (true, Some(at)) => Some(at),
            (true, None) => Some(now + SLEEP_REREAD),
            (false, _) => None,
        };
    }

    pub fn request_answered(&mut self, room: &RoomId, now: Instant) {
        if !self.rooms.contains_key(room) {
            return;
        }
        self.heard.insert(room.clone(), now);
        if self.reach.answered(room) {
            info!("{room} answers again");
            self.dirty = true;
            self.room_came_back(room);
        }
    }

    /// Count a transport-level failure against the room; SOAP faults prove it is there.
    pub fn request_failed(&mut self, room: &RoomId, err: &JobError, now: Instant) {
        if !self.rooms.contains_key(room) {
            return;
        }
        match err.http() {
            Some(HttpError::Connect(_) | HttpError::TimedOut | HttpError::Io(_)) => {
                if self.reach.failed(room, now, SystemTime::now()) {
                    info!("{room} is unreachable");
                    self.dirty = true;
                    self.room_went_down(room, now);
                }
            }
            Some(HttpError::Malformed(_) | HttpError::TooLarge) | None => {
                self.request_answered(room, now);
            }
        }
    }

    fn room_went_down(&mut self, room: &RoomId, now: Instant) {
        // The rooms share a network: if it went, they went too. Find out now rather than on
        // their next request, which with events live may never come.
        let others: Vec<RoomId> = self
            .rooms
            .keys()
            .filter(|other| *other != room)
            .cloned()
            .collect();
        self.reach.check(&others, now);
        if self.phase != Phase::Ready {
            return;
        }
        if self.zgt_host.as_ref() == Some(room) {
            self.reconcile_subscriptions();
        }
        if self.reach.all_down(self.rooms.keys()) {
            self.search(Search::AllDown, now);
        }
    }

    /// What the room reported while away was lost: read it again and subscribe afresh.
    fn room_came_back(&mut self, room: &RoomId) {
        self.failed_searches = 0;
        let groups: Vec<RoomId> = self
            .groups
            .get(room)
            .map(|_| room.clone())
            .into_iter()
            .collect();
        self.read_full(std::slice::from_ref(room), &groups);
        let player = room.player().clone();
        let requests = self.subs.resubscribe(|key| key.player == player);
        self.submit_subs(requests);
    }

    fn poll_round(&mut self) {
        let reachable: Vec<RoomId> = self
            .order
            .iter()
            .filter(|room| self.reach.reach(room) == Reach::Ok)
            .cloned()
            .collect();
        for room in &reachable {
            self.read_room(
                room,
                &[RoomRead::Volume(Channel::Master), RoomRead::Mute],
                Lane::Read,
            );
            let Some(group) = self.groups.get(room) else {
                continue;
            };
            let playing = matches!(
                group.known.state,
                Some(TransportState::Playing | TransportState::Transitioning)
            );
            let reads: &[GroupRead] = if playing {
                &[
                    GroupRead::TransportInfo,
                    GroupRead::Volume,
                    GroupRead::PositionInfo,
                ]
            } else {
                &[GroupRead::TransportInfo, GroupRead::Volume]
            };
            self.read_group(room, reads, Lane::Read);
        }
        if let Some(addr) = self
            .zgt_candidate()
            .and_then(|room| self.rooms.get(&room))
            .map(|entry| entry.topo.addr)
        {
            let purpose = Purpose::Topology {
                from: addr,
                finding: false,
            };
            self.submit(
                addr,
                Work::Soap(vec![actions::get_zone_group_state()]),
                purpose,
                Lane::Read,
            );
        }
    }

    /// Read every reachable room but `skip` in full, with the group each leads; unreachable
    /// rooms are left to their probes, whose answer reads them.
    fn snapshot(&mut self, skip: &BTreeSet<RoomId>) {
        let rooms: Vec<RoomId> = self
            .order
            .iter()
            .filter(|room| !skip.contains(*room) && self.reach.reach(room) == Reach::Ok)
            .cloned()
            .collect();
        let coordinators: Vec<RoomId> = rooms
            .iter()
            .filter(|room| self.groups.contains_key(*room))
            .cloned()
            .collect();
        self.read_full(&rooms, &coordinators);
    }

    /// Read `rooms` and the groups `coordinators` lead in full: what the screen draws on
    /// [`Lane::Read`], the rest on [`Lane::Background`].
    fn read_full(&mut self, rooms: &[RoomId], coordinators: &[RoomId]) {
        let essential = rooms
            .iter()
            .map(|room| (room.clone(), RoomRead::ESSENTIAL.to_vec()))
            .collect();
        self.read_interleaved(essential, coordinators, &GroupRead::ESSENTIAL, Lane::Read);
        let extras = rooms
            .iter()
            .filter_map(|room| Some((room.clone(), room_extras(&self.rooms.get(room)?.topo))))
            .collect();
        self.read_interleaved(extras, coordinators, &GroupRead::EXTRAS, Lane::Background);
    }

    /// Reads rooms and groups one request per player in turn.
    ///
    /// The pool takes jobs in order, so queueing room by room sent all six workers to one
    /// player at a time, and a player answers six parallel reads in about 120 ms each against
    /// about 35 ms for two. Taking the players in turn spreads the workers over them.
    fn read_interleaved(
        &mut self,
        rooms: Vec<(RoomId, Vec<RoomRead>)>,
        coordinators: &[RoomId],
        group_reads: &'static [GroupRead],
        lane: Lane,
    ) {
        let mut lanes: Vec<(RoomId, Vec<RoomRead>, &'static [GroupRead])> = rooms
            .into_iter()
            .map(|(room, reads)| {
                let group: &'static [GroupRead] = if coordinators.contains(&room) {
                    group_reads
                } else {
                    &[]
                };
                (room, reads, group)
            })
            .collect();
        for coordinator in coordinators {
            if !lanes.iter().any(|(room, _, _)| room == coordinator) {
                lanes.push((coordinator.clone(), Vec::new(), group_reads));
            }
        }
        let longest = lanes
            .iter()
            .map(|(_, reads, group)| reads.len() + group.len())
            .max()
            .unwrap_or(0);
        for turn in 0..longest {
            for (room, reads, group) in &lanes {
                if let Some(read) = reads.get(turn) {
                    self.read_room(room, &[*read], lane);
                } else if let Some(read) = group.get(turn - reads.len()) {
                    self.read_group(room, &[*read], lane);
                }
            }
        }
    }

    /// The room to hold the ZoneGroupTopology subscription and answer topology polls: the
    /// current host while it is reachable, else the first room that is.
    fn zgt_candidate(&self) -> Option<RoomId> {
        let reachable =
            |room: &RoomId| self.rooms.contains_key(room) && self.reach.reach(room) == Reach::Ok;
        let present = |room: &RoomId| self.rooms.contains_key(room);
        self.zgt_host
            .clone()
            .filter(|host| reachable(host))
            .or_else(|| self.order.iter().find(|room| reachable(room)).cloned())
            .or_else(|| self.zgt_host.clone().filter(|host| present(host)))
            .or_else(|| self.order.first().cloned())
    }

    fn reconcile_subscriptions(&mut self) {
        let Some(ip) = self.local_ip else {
            let requests = self.subs.reconcile(&BTreeMap::new());
            self.submit_subs(requests);
            if self.events == Events::Starting {
                self.events = Events::Polling;
                self.poll.start(self.activity, Instant::now());
                self.dirty = true;
            }
            return;
        };
        let host = self.zgt_candidate();
        if host != self.zgt_host
            && let Some(host) = &host
        {
            info!("ZoneGroupTopology events now come from {host}");
        }
        self.zgt_host = host;
        let port = self.gena.port();
        let target = |key: &SubKey, addr: SocketAddrV4| SubTarget {
            addr,
            callback: format!("http://{ip}:{port}/{}/{}", key.player, key.service.name()),
        };
        let mut desired = BTreeMap::new();
        let mut want = |player: &PlayerId, service: Service, addr: SocketAddrV4| {
            let key = SubKey {
                player: player.clone(),
                service,
            };
            let target = target(&key, addr);
            desired.insert(key, target);
        };
        for (room, entry) in &self.rooms {
            want(room.player(), Service::RenderingControl, entry.topo.addr);
        }
        for coordinator in self.groups.keys() {
            let Some(entry) = self.rooms.get(coordinator) else {
                continue;
            };
            want(coordinator.player(), Service::AvTransport, entry.topo.addr);
            want(
                coordinator.player(),
                Service::GroupRenderingControl,
                entry.topo.addr,
            );
        }
        if let Some(host) = &self.zgt_host
            && let Some(entry) = self.rooms.get(host)
        {
            want(host.player(), Service::ZoneGroupTopology, entry.topo.addr);
        }
        let requests = self.subs.reconcile(&desired);
        self.submit_subs(requests);
    }

    fn submit_subs(&mut self, requests: Vec<SubRequest>) {
        for request in requests {
            match request {
                SubRequest::Subscribe { key, target, token } => {
                    let work = Work::Subscribe {
                        service: key.service,
                        callback: target.callback,
                    };
                    let purpose = Purpose::Subscribe {
                        key,
                        token,
                        addr: target.addr,
                    };
                    self.submit(target.addr, work, purpose, Lane::Read);
                }
                SubRequest::Renew {
                    key,
                    addr,
                    sid,
                    token,
                } => {
                    let work = Work::Renew {
                        service: key.service,
                        sid,
                    };
                    let purpose = Purpose::Renew { key, token, addr };
                    self.submit(addr, work, purpose, Lane::Read);
                }
                SubRequest::Unsubscribe { key, addr, sid } => {
                    let work = Work::Unsubscribe {
                        service: key.service,
                        sid,
                    };
                    let purpose = Purpose::Unsubscribe { key };
                    self.submit_with(addr, work, purpose, BEST_EFFORT, Lane::Background);
                }
            }
        }
    }

    fn subscribe_done(
        &mut self,
        key: &SubKey,
        token: Token,
        addr: SocketAddrV4,
        kind: SubKind,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        if self.events == Events::Starting && self.notify_deadline.is_none() {
            self.notify_deadline = Some(now + NOTIFY_WAIT);
        }
        let room = RoomId::new(key.player.clone());
        let here = self.is_at(&room, addr);
        let (player, service) = (&key.player, key.service.name());
        match result {
            Ok(Outcome::Subscribed { sid }) => {
                if here {
                    self.request_answered(&room, now);
                }
                let answer = self.subs.subscribed(key, token, sid.clone(), now);
                if answer == Answer::Current {
                    return debug!("subscribed {player} {service} as {sid}");
                }
                if kind == SubKind::Fresh {
                    debug!("unsubscribing {player} {service} {sid}, which nobody holds any more");
                    let stale = SubRequest::Unsubscribe {
                        key: key.clone(),
                        addr,
                        sid,
                    };
                    self.submit_subs(vec![stale]);
                }
            }
            Ok(_) => {}
            Err(JobError::Status { status: 412, .. }) if kind == SubKind::Renewal => {
                if here {
                    self.request_answered(&room, now);
                }
                if let Some(request) = self.subs.renewal_lost(key, token) {
                    info!("{player} lost the {service} subscription; subscribing afresh");
                    self.submit_subs(vec![request]);
                }
            }
            Err(err) => {
                warn!("SUBSCRIBE {player} {service} failed: {err}");
                self.subs.failed(key, token, now);
                if here {
                    self.request_failed(&room, &err, now);
                }
            }
        }
    }

    /// Apply one NOTIFY from a subscription we hold, matched by SID, or by its callback path
    /// while that subscription's SUBSCRIBE is unanswered (the first NOTIFY can beat the answer).
    /// Any other is a subscription left on a player (an old run, a moved household) and is
    /// dropped: by path alone it could feed another player's events into a room.
    fn notify(&mut self, notification: &Notification, now: Instant) {
        let path =
            callback_target(&notification.path).map(|(player, service)| SubKey { player, service });
        let Some(key) = self.subs.route(notification.sid.as_deref(), path.as_ref()) else {
            debug!(
                "dropping a NOTIFY for {:?} from SID {:?}, which is not a subscription of ours",
                notification.path, notification.sid
            );
            return;
        };
        if self.events != Events::Live {
            info!("events are live");
            self.events = Events::Live;
            self.notify_deadline = None;
            self.poll.stop();
            self.dirty = true;
        }
        debug!(
            "NOTIFY {} {} seq {:?}",
            key.player,
            key.service.name(),
            notification.seq
        );
        let room = RoomId::new(key.player);
        self.request_answered(&room, now);
        match key.service {
            Service::RenderingControl => self.rendering_event(&room, &notification.body, now),
            Service::AvTransport => self.transport_event(&room, &notification.body, now),
            Service::GroupRenderingControl => {
                self.group_rendering_event(&room, &notification.body, now);
            }
            Service::ZoneGroupTopology => self.topology_event(&notification.body),
        }
    }

    fn rendering_event(&mut self, room: &RoomId, body: &str, now: Instant) {
        let vars = match lastchange::parse_last_change(body) {
            Ok(vars) => vars,
            Err(err) => return warn!("skipping a RenderingControl event from {room}: {err}"),
        };
        let Some(entry) = self.rooms.get_mut(room) else {
            return;
        };
        entry.absorb(&RenderingChange::from_vars(&vars), now);
        self.dirty = true;
    }

    fn transport_event(&mut self, coordinator: &RoomId, body: &str, now: Instant) {
        let vars = match lastchange::parse_last_change(body) {
            Ok(vars) => vars,
            Err(err) => return warn!("skipping an AVTransport event from {coordinator}: {err}"),
        };
        let Some(group) = self.groups.get_mut(coordinator) else {
            return;
        };
        let change = TransportChange::from_vars(&vars);
        let new_timer = change
            .sleep_generation
            .is_some_and(|generation| Some(generation) != group.sleep_generation_read);
        group.absorb(change);
        self.dirty = true;
        if new_timer {
            self.read_group(coordinator, &[GroupRead::Sleep], Lane::Read);
        }
        self.schedule_sleep_reread(now);
    }

    fn group_rendering_event(&mut self, coordinator: &RoomId, body: &str, now: Instant) {
        let properties = match lastchange::parse_properties(body) {
            Ok(properties) => properties,
            Err(err) => {
                return warn!("skipping a GroupRenderingControl event from {coordinator}: {err}");
            }
        };
        let Some(group) = self.groups.get_mut(coordinator) else {
            return;
        };
        for (name, value) in properties {
            match name.as_str() {
                "GroupVolume" => {
                    if let Some(volume) = values::volume(&value) {
                        group.report_volume(volume, now);
                    }
                }
                "GroupMute" => {
                    if let Some(mute) = values::flag(&value) {
                        group.report_mute(mute, now);
                    }
                }
                _ => {}
            }
        }
        self.dirty = true;
    }

    fn topology_event(&mut self, body: &str) {
        let properties = match lastchange::parse_properties(body) {
            Ok(properties) => properties,
            Err(err) => return warn!("skipping a ZoneGroupTopology event: {err}"),
        };
        let Some((_, state)) = properties.iter().find(|(name, _)| name == "ZoneGroupState") else {
            return;
        };
        match topology::parse(state) {
            Ok(topology) => {
                self.apply_topology(topology);
            }
            Err(err) => warn!("skipping a ZoneGroupTopology event: {err}"),
        }
    }

    pub fn coordinator_of(&self, room: &RoomId) -> Option<RoomId> {
        self.groups
            .values()
            .find(|group| group.members.contains(room))
            .map(|group| group.coordinator.clone())
    }

    pub fn is_alone(&self, room: &RoomId) -> bool {
        self.groups
            .values()
            .any(|group| group.members == [room.clone()])
    }

    fn makeup(&self, entry: &RoomEntry) -> Makeup {
        let model_of = |player: &PlayerId| {
            let software = self.topology.as_ref().and_then(|topology| {
                topology
                    .players
                    .iter()
                    .find(|candidate| candidate.id == *player)
                    .map(|candidate| candidate.software.clone())
            });
            software.and_then(|software| self.models.get(&(player.clone(), software)).cloned())
        };
        let main = model_of(entry.topo.id.player()).unwrap_or_else(|| Model::Other {
            number: String::new(),
            name: "Speaker".to_owned(),
        });
        let surrounds = entry.topo.satellites.first().map(|first| {
            let model = model_of(first).unwrap_or_else(|| Model::Other {
                number: String::new(),
                name: "Speaker".to_owned(),
            });
            (
                model,
                u8::try_from(entry.topo.satellites.len()).unwrap_or(u8::MAX),
            )
        });
        Makeup {
            main,
            pair: entry.topo.pair,
            surrounds,
            sub: entry.topo.sub,
        }
    }

    pub fn state_groups(&self) -> Vec<Group> {
        self.order
            .iter()
            .filter_map(|room| self.groups.get(room))
            .map(|group| Group {
                id: group.id.clone(),
                coordinator: group.coordinator.clone(),
                members: group.members.clone(),
                volume: group.volume,
                mute: group.mute,
                transport: group.transport(),
            })
            .collect()
    }

    fn state(&self) -> HouseholdState {
        let rooms = self
            .order
            .iter()
            .filter_map(|id| self.rooms.get(id))
            .map(|entry| Room {
                id: entry.topo.id.clone(),
                name: entry.topo.name.clone(),
                makeup: self.makeup(entry),
                reach: self.reach.reach(&entry.topo.id),
                rendering: entry.rendering(),
            })
            .collect();
        HouseholdState {
            phase: self.phase,
            searching: self.search_deadline.is_some(),
            events: self.events,
            rooms,
            groups: self.state_groups(),
            busy: self
                .slots
                .iter()
                .filter(|(_, slot)| slot.is_busy())
                .map(|(key, _)| key.clone())
                .collect(),
            membership: self.membership.snapshot(),
        }
    }

    /// Unsubscribe everything within [`SHUTDOWN_BUDGET`], then stop the threads.
    fn shutdown(mut self, inbox: &flume::Receiver<Msg>) {
        let started = Instant::now();
        let deadline = started + SHUTDOWN_BUDGET;
        self.discovery = None;
        let discarded = self.pool.discard_queued();
        if discarded > 0 {
            debug!("dropped {discarded} queued requests to shut down");
        }
        let mut waiting = BTreeSet::new();
        for request in self.subs.drain() {
            let SubRequest::Unsubscribe { key, addr, sid } = request else {
                continue;
            };
            let work = Work::Unsubscribe {
                service: key.service,
                sid,
            };
            let purpose = Purpose::Unsubscribe { key };
            waiting.insert(self.submit_with(addr, work, purpose, SHUTDOWN_TIMEOUTS, Lane::Write));
        }
        let sent = waiting.len();
        while !waiting.is_empty() {
            match inbox.recv_deadline(deadline) {
                Ok(Msg::Done { job, result }) => {
                    if waiting.remove(&job)
                        && let Err(err) = result
                    {
                        debug!("UNSUBSCRIBE failed: {err}");
                    }
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        if waiting.is_empty() {
            debug!(
                "unsubscribed {sent} in {} ms",
                started.elapsed().as_millis()
            );
        } else {
            warn!(
                "{} of {sent} UNSUBSCRIBEs did not finish within {SHUTDOWN_BUDGET:?}",
                waiting.len()
            );
        }
        self.pool.shutdown(deadline);
    }
}

/// Whether `a` and `b` hold the same rooms, made of the same speakers.
fn same_rooms(a: &HouseholdState, b: &HouseholdState) -> bool {
    a.rooms.len() == b.rooms.len()
        && a.rooms
            .iter()
            .zip(&b.rooms)
            .all(|(a, b)| a.id == b.id && a.name == b.name && a.makeup == b.makeup)
}

/// The wait before searching again after `failed` searches in a row found nobody.
fn search_retry_after(failed: usize) -> Duration {
    SEARCH_RETRY[failed.min(SEARCH_RETRY.len() - 1)]
}

/// How visible the window is, least first.
const fn visibility(activity: Activity) -> u8 {
    match activity {
        Activity::Hidden => 0,
        Activity::Visible => 1,
        Activity::Key => 2,
    }
}

fn apply_sleep(group: &mut GroupEntry, args: &Args) {
    let generation = args
        .get("CurrentSleepTimerGeneration")
        .and_then(|value| value.trim().parse().ok());
    let remaining = match parse_sleep(args.get("RemainingSleepTimerDuration").unwrap_or_default()) {
        Ok(remaining) => remaining,
        Err(err) => return warn!("skipping a sleep timer reading: {err}"),
    };
    group.sleep_generation_read = generation.or(group.sleep_generation_read);
    group.sleep = remaining.map(|remaining| SleepTimer {
        ends_at: SystemTime::now() + remaining,
        generation: generation.unwrap_or_default(),
    });
}

/// `/<uuid>/<service>` → the player and service the callback was registered for.
fn callback_target(path: &str) -> Option<(PlayerId, Service)> {
    let mut parts = path.trim_start_matches('/').split('/');
    let (Some(player), Some(service), None) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    Some((PlayerId::new(player).ok()?, Service::from_name(service)?))
}

/// The address of the interface that routes to `player`: Tailscale on this Mac makes the first
/// interface the wrong one. A routing-table lookup; no packet is sent.
fn local_ip_towards(player: SocketAddrV4) -> std::io::Result<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.connect(player)?;
    match socket.local_addr()? {
        SocketAddr::V4(addr) => Ok(*addr.ip()),
        SocketAddr::V6(addr) => Err(std::io::Error::other(format!(
            "an IPv6 route ({addr}) to an IPv4 player"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::rendering(
        "/RINCON_02AABBCC311101400/RenderingControl",
        Some(Service::RenderingControl)
    )]
    #[case::topology(
        "/RINCON_02AABBCC311101400/ZoneGroupTopology",
        Some(Service::ZoneGroupTopology)
    )]
    #[case::unknown_service("/RINCON_02AABBCC311101400/AlarmClock", None)]
    #[case::extra_segment("/RINCON_02AABBCC311101400/RenderingControl/x", None)]
    #[case::bad_player("/54/MediaRenderer/RenderingControl/Event", None)]
    fn callback_paths_name_player_and_service(
        #[case] path: &str,
        #[case] service: Option<Service>,
    ) {
        assert_eq!(callback_target(path).map(|(_, service)| service), service);
    }

    /// A Mac on a network without speakers searches again, ever more rarely, rather than
    /// showing "No speakers found" for good or searching every 30 s forever.
    #[rstest]
    #[case::first(0, 30)]
    #[case::second(1, 120)]
    #[case::third(2, 600)]
    #[case::stays_at_ten_minutes(40, 600)]
    fn searches_back_off_to_ten_minutes(#[case] failed: usize, #[case] wait_s: u64) {
        assert_eq!(search_retry_after(failed), Duration::from_secs(wait_s));
    }
}
