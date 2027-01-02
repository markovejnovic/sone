//! Finding a household, and finding it again once it moved.

use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

use derive_more::Display;
use log::{debug, info, warn};

use super::{Actor, Purpose};
use crate::command::Activity;
use crate::household::discover::Discovery;
use crate::household::io::{JobError, Lane, Outcome, Work};
use crate::household::watch::Route;
use crate::model::{Phase, PlayerId, Reach, RoomId};
use crate::wire::actions;
use crate::wire::http::HttpError;
use crate::wire::topology::Topology;

const DESCRIBE_WAIT: Duration = Duration::from_secs(1);
/// Between asks of a player that refused the connection, while the search lasts.
const REFUSED_RETRY: Duration = Duration::from_millis(500);
const VISIBLE_RETRY_LIMIT: Duration = Duration::from_secs(5);
/// Only back off beyond five seconds while the window is hidden.
const SEARCH_RETRY: [Duration; 5] = [
    Duration::from_secs(1),
    VISIBLE_RETRY_LIMIT,
    Duration::from_secs(30),
    Duration::from_mins(2),
    Duration::from_mins(10),
];
const MDNS_GROUP: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(224, 0, 0, 251), 5353);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Display)]
pub enum Search {
    #[display("asked to search")]
    Asked,
    #[display("asked to resync")]
    Resync,
    #[display("the computer slept for about {} s", _0.as_secs())]
    Slept(Duration),
    #[display(
        "the local address towards the household went from {} to {}",
        ip_or_none(*from),
        ip_or_none(*to)
    )]
    Moved {
        from: Option<Ipv4Addr>,
        to: Option<Ipv4Addr>,
    },
    #[display("every room is unreachable")]
    AllDown,
    #[display("the last search found nobody")]
    Retry,
}

impl Search {
    const fn asks_known_players(self) -> bool {
        match self {
            Self::Asked | Self::Resync | Self::Slept(_) => true,
            Self::Moved { .. } | Self::AllDown | Self::Retry => false,
        }
    }
}

fn ip_or_none(ip: Option<Ipv4Addr>) -> String {
    ip.map_or_else(|| "none".to_owned(), |ip| ip.to_string())
}

impl Actor {
    pub fn begin_search(&mut self, known: Vec<SocketAddrV4>, now: Instant) {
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
        self.refused = None;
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

    pub fn search(&mut self, why: Search, now: Instant) {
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

    pub fn recheck(&mut self, why: Search, now: Instant) {
        if self.check_route(now) == Route::Same {
            self.search(why, now);
        }
    }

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

    pub fn maybe_search_again(&mut self, now: Instant) {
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

    /// Searches when the way to the household changed.
    pub fn check_route(&mut self, now: Instant) -> Route {
        let target = self.route_target();
        let route = self.watch.route(target, &local_ip_towards(target));
        if let Route::Changed { from, to } = route {
            self.search(Search::Moved { from, to }, now);
        }
        route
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

    pub fn found(&mut self, player: &PlayerId, addr: SocketAddrV4, now: Instant) {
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
            Purpose::Search { from: addr },
            Lane::Read,
        );
    }

    pub fn search_answered(
        &mut self,
        from: SocketAddrV4,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        self.asking = None;
        // macOS refuses a new app's first connections until it has settled whether to allow them.
        if self.search_deadline.is_some()
            && result
                .as_ref()
                .is_err_and(|err| matches!(err.http(), Some(HttpError::Connect(_))))
        {
            let (_, players) = self
                .refused
                .get_or_insert_with(|| (now + REFUSED_RETRY, Vec::new()));
            players.push(from);
        }
        if let Some(topology) = super::topology::read_answer(from, result) {
            return self.found_household(from, topology, now);
        }
        self.ask_next();
        let exhausted = self.asking.is_none()
            && self.discovery.is_none()
            && self.refused.is_none()
            && self.search_deadline.is_some();
        if exhausted {
            self.search_failed(now);
        }
    }

    pub fn ask_refused_again(&mut self, now: Instant) {
        let Some((_, players)) = self.refused.take_if(|(at, _)| *at <= now) else {
            return;
        };
        for addr in players {
            if !self.candidates.contains(&addr) {
                self.candidates.push_back(addr);
            }
        }
        self.ask_next();
    }

    pub fn search_failed(&mut self, now: Instant) {
        self.search_deadline = None;
        self.dirty = true;
        self.discovery = None;
        self.candidates.clear();
        self.refused = None;
        let wait = search_retry_after(self.failed_searches, self.activity);
        self.failed_searches = self.failed_searches.saturating_add(1);
        self.search_retry = Some(now + wait);
        if self.phase == Phase::Ready {
            info!("no player answered the search; trying again in {wait:?}");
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
        self.refused = None;
        self.discovery = None;
        self.watch.forget_route();
        self.listen_towards(from);
        let refound = self.phase == Phase::Ready;
        if self.phase == Phase::NoneFound {
            self.phase = Phase::Discovering;
        }
        debug!(
            "topology from {from} after {} ms",
            now.duration_since(self.started).as_millis()
        );
        let read = self.apply_topology(topology, now);
        let target = self.route_target();
        self.watch.route(target, &local_ip_towards(target));
        if self.phase == Phase::Discovering && self.ready_by.is_none() {
            self.ready_by = Some(now + DESCRIBE_WAIT);
            self.described(now);
        }
        if refound {
            // `resync` passes over the rooms that are down, which may be back as well.
            self.reach.probe_down(now);
            self.resync(&read);
        }
    }

    fn listen_towards(&mut self, player: SocketAddrV4) {
        let found = local_ip_towards(player)
            .inspect_err(|err| {
                warn!("no local address towards {player}: {err}; events are off");
            })
            .ok();
        if let Some(ip) = found
            && found != self.local_ip
        {
            info!("players call back on {ip}");
        }
        self.local_ip = found;
    }
}

fn search_retry_after(failed: usize, activity: Activity) -> Duration {
    let wait = SEARCH_RETRY[failed.min(SEARCH_RETRY.len() - 1)];
    match activity {
        Activity::Hidden => wait,
        Activity::Visible | Activity::Key => wait.min(VISIBLE_RETRY_LIMIT),
    }
}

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
    use crate::household::{gena::Gena, io::Pool};
    use crate::{Config, StartError, Writes};

    fn offline() -> Result<Actor, StartError> {
        let (msgs, _inbox) = flume::unbounded();
        let (updates, _published) = flume::unbounded();
        let mut config = Config::new(Writes::DryRun);
        config
            .seeds
            .push(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1400));
        let gena = Gena::start(0, &config.seeds, msgs.clone())?;
        let pool = Pool::start(config.writes, &msgs)?;
        Ok(Actor::new(config, msgs, updates, pool, gena))
    }

    #[rstest]
    #[case::first(0, 1, 1)]
    #[case::second(1, 5, 5)]
    #[case::third(2, 5, 30)]
    #[case::fourth(3, 5, 120)]
    #[case::fifth(4, 5, 600)]
    #[case::later(40, 5, 600)]
    fn search_backoff_depends_on_visibility(
        #[case] failed: usize,
        #[case] visible: u64,
        #[case] hidden: u64,
    ) {
        for activity in [Activity::Key, Activity::Visible] {
            assert_eq!(
                search_retry_after(failed, activity),
                Duration::from_secs(visible)
            );
        }
        assert_eq!(
            search_retry_after(failed, Activity::Hidden),
            Duration::from_secs(hidden)
        );
    }

    #[rstest]
    fn showing_a_hidden_window_brings_a_pending_retry_forward(
        #[values(Activity::Visible, Activity::Key)] activity: Activity,
    ) -> Result<(), StartError> {
        let mut actor = offline()?;
        let now = Instant::now();
        actor.set_activity(Activity::Hidden, now);
        actor.failed_searches = 4;
        actor.search_failed(now);
        assert_eq!(actor.search_retry, Some(now + Duration::from_mins(10)));
        let shown = now + Duration::from_secs(1);
        actor.set_activity(activity, shown);
        assert_eq!(actor.search_retry, Some(shown));
        Ok(())
    }

    #[test]
    fn changing_focus_does_not_restart_discovery() -> Result<(), StartError> {
        let mut actor = offline()?;
        let now = Instant::now();
        actor.set_activity(Activity::Hidden, now);
        actor.set_activity(Activity::Visible, now);
        assert_eq!(actor.search_retry, None);
        actor.search_failed(now);
        actor.set_activity(Activity::Key, now);
        assert_eq!(actor.search_retry, Some(now + Duration::from_secs(1)));
        Ok(())
    }
}
