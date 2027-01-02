//! The one thread that owns what is known of a household.

mod events;
mod reads;
mod search;
mod shutdown;
mod topology;
mod view;
mod writes;

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::{Duration, Instant};

use log::{debug, info};

use self::events::SubKind;
use self::search::Search;
use self::topology::RoomCheck;
use self::writes::{Bulk, Write};
use super::discover::Discovery;
use super::gena::Gena;
use super::io::{Job, JobError, JobId, Lane, Outcome, Pool, Work};
use super::membership::{self, Membership};
use super::poll::{Due, Poll};
use super::reach::Reachability;
use super::state::{GroupEntry, GroupRead, RoomEntry, RoomRead};
use super::subscriptions::{Subscriptions, Token};
use super::watch::{Route, Watch};
use super::{Config, Msg};
use crate::command::{Activity, ControlKey, Fault, Update};
use crate::model::{Events, HouseholdState, Model, Phase, PlayerId, RoomId};
use crate::slot::Slot;
use crate::wire::actions::Channel;
use crate::wire::events::Topic;
use crate::wire::http::Timeouts;
use crate::wire::topology::{Player, Software, Topology};

const READY_GRACE: Duration = Duration::from_millis(300);
const QUIET_CHECK: Duration = Duration::from_mins(1);

#[derive(Debug)]
pub enum Purpose {
    /// Asks a candidate for its household.
    Search {
        from: SocketAddrV4,
    },
    /// Asks the household again how it is grouped.
    Topology {
        from: SocketAddrV4,
    },
    ConfirmMissing {
        from: SocketAddrV4,
    },
    CheckMembership {
        room: RoomId,
        addr: SocketAddrV4,
    },
    Describe(Edition),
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
        topic: Topic,
        token: Token,
        addr: SocketAddrV4,
    },
    Renew {
        topic: Topic,
        token: Token,
        addr: SocketAddrV4,
    },
    Unsubscribe {
        topic: Topic,
    },
}

/// A player as of one firmware version, which its description holds for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Edition {
    player: PlayerId,
    software: Software,
}

impl From<&Player> for Edition {
    fn from(player: &Player) -> Self {
        Self {
            player: player.id.clone(),
            software: player.software.clone(),
        }
    }
}

#[derive(Debug)]
pub struct Actor {
    config: Config,
    msgs: flume::Sender<Msg>,
    updates: flume::Sender<Update>,
    pool: Pool,
    gena: Gena,
    discovery: Option<Discovery>,

    started: Instant,
    first_player: Option<Instant>,
    phase: Phase,
    events: Events,
    activity: Activity,
    local_ip: Option<Ipv4Addr>,
    watch: Watch,

    search_deadline: Option<Instant>,
    candidates: VecDeque<SocketAddrV4>,
    /// Players that refused the search's connection, and when to ask them again.
    refused: Option<(Instant, Vec<SocketAddrV4>)>,
    asking: Option<SocketAddrV4>,
    search_retry: Option<Instant>,
    failed_searches: usize,
    topology: Option<Topology>,
    room_check: Option<RoomCheck>,

    models: HashMap<Edition, Model>,
    describing: BTreeSet<PlayerId>,
    rooms: BTreeMap<RoomId, RoomEntry>,
    groups: BTreeMap<RoomId, GroupEntry>,
    order: Vec<RoomId>,

    jobs: HashMap<JobId, Purpose>,
    next_job: JobId,
    essential: BTreeSet<JobId>,
    ready_by: Option<Instant>,

    slots: BTreeMap<ControlKey, Slot<Write>>,
    slot_wake: Option<Instant>,
    drag_snapshot: BTreeSet<RoomId>,
    membership: Membership,
    bulk: Option<Bulk>,
    subs: Subscriptions,
    zgt_host: Option<RoomId>,
    notify_deadline: Option<Instant>,
    poll: Poll,
    reach: Reachability,
    heard: BTreeMap<RoomId, Instant>,
    sleep_reread: Option<Instant>,

    dirty: bool,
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
            refused: None,
            asking: None,
            search_retry: None,
            failed_searches: 0,
            topology: None,
            room_check: None,
            models: HashMap::new(),
            describing: BTreeSet::new(),
            rooms: BTreeMap::new(),
            groups: BTreeMap::new(),
            order: Vec::new(),
            jobs: HashMap::new(),
            next_job: JobId::default(),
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
        while self.turn(inbox).is_continue() {}
        self.shutdown(inbox);
    }

    /// Publishes, waits for something to do, and does it.
    fn turn(&mut self, inbox: &flume::Receiver<Msg>) -> ControlFlow<()> {
        self.publish();
        let first = match self.next_deadline() {
            Some(deadline) => match inbox.recv_deadline(deadline) {
                Ok(msg) => Some(msg),
                Err(flume::RecvTimeoutError::Timeout) => None,
                Err(flume::RecvTimeoutError::Disconnected) => return ControlFlow::Break(()),
            },
            None => match inbox.recv() {
                Ok(msg) => Some(msg),
                Err(flume::RecvError::Disconnected) => return ControlFlow::Break(()),
            },
        };
        for msg in first.into_iter().chain(inbox.try_iter()) {
            self.handle(msg)?;
        }
        let now = Instant::now();
        if let Some(slept) = self.watch.slept(now, self.config.wall_clock.now()) {
            self.recheck(Search::Slept(slept), now);
        }
        self.tick(now);
        self.pump(now);
        ControlFlow::Continue(())
    }

    fn handle(&mut self, msg: Msg) -> ControlFlow<()> {
        let now = Instant::now();
        match msg {
            Msg::Command(command) => self.command(command, now),
            Msg::Done { job, result } => self.done(job, result, now),
            Msg::Notify(notification) => self.notify(&notification, now),
            Msg::Found { player, addr } => self.found(&player, addr, now),
            Msg::Shutdown => return ControlFlow::Break(()),
        }
        ControlFlow::Continue(())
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
            self.room_check.as_ref().and_then(RoomCheck::deadline),
            probes,
            self.slot_wake,
            self.sleep_reread,
            self.search_retry,
            self.refused.as_ref().map(|(at, _)| *at),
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
        self.ask_refused_again(now);
        if self.ready_due(now) {
            self.ready(now);
        }
        if let Some(deadline) = self.notify_deadline
            && deadline <= now
        {
            self.give_up_on_events(now);
        }
        let due = self.poll.due(self.activity, now);
        if due.contains(Due::ROUND) {
            self.poll_round();
        }
        if due.contains(Due::EVERYTHING) {
            self.snapshot(&BTreeSet::new());
        }
        if due.contains(Due::RESUBSCRIBE) {
            self.resubscribe_reachable();
        }
        let requests = self.subs.due(now);
        self.submit_subs(requests);
        self.expire_membership(now);
        self.check_missing_rooms(now);
        for room in self.membership.due(now) {
            self.check_membership(&room);
        }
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

    fn expire_membership(&mut self, now: Instant) {
        for (room, change) in self.membership.expired(now) {
            info!(
                "{room}: {change:?} did not show in the topology within {:?}",
                membership::TIMEOUT
            );
            self.dirty = true;
            self.bulk_failed(&room);
            self.emit(Update::Fault {
                control: ControlKey::Membership(room.clone()),
                room,
                fault: Fault::NotApplied,
            });
        }
        self.settle_bulk();
    }

    fn describing(&self) -> bool {
        self.jobs
            .values()
            .any(|purpose| matches!(purpose, Purpose::Describe(_)))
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
        let id = self.next_job.advance();
        let gates_ready = matches!(
            purpose,
            Purpose::Room { .. } | Purpose::Group { .. } | Purpose::Describe(_)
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
            Purpose::Search { from } => self.search_answered(from, result, now),
            Purpose::Topology { from } => self.topology_done(from, result, now),
            Purpose::ConfirmMissing { from } => self.rooms_checked(from, id, result, now),
            Purpose::CheckMembership { room, addr } => {
                self.membership_checked(&room, addr, id, result, now);
            }
            Purpose::Describe(edition) => {
                self.describe_done(edition, result);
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
            Purpose::Subscribe { topic, token, addr } => {
                self.subscribe_done(&topic, token, addr, SubKind::Fresh, result, now);
            }
            Purpose::Renew { topic, token, addr } => {
                self.subscribe_done(&topic, token, addr, SubKind::Renewal, result, now);
            }
            Purpose::Unsubscribe { topic } => {
                if let Err(err) = result {
                    debug!(
                        "UNSUBSCRIBE {} {} failed: {err}",
                        topic.player, topic.service
                    );
                }
            }
        }
        if self.ready_due(now) {
            self.ready(now);
        }
    }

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

    pub fn set_activity(&mut self, activity: Activity, now: Instant) {
        let previous = self.activity;
        self.activity = activity;
        self.poll.set_activity(activity, now);
        if activity <= previous || self.check_route(now) != Route::Same {
            return;
        }
        // Let this turn's tick retry only if the household is still missing.
        if previous == Activity::Hidden
            && let Some(retry) = &mut self.search_retry
        {
            *retry = now;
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
}
