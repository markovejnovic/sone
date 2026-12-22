//! Noticing, without sending anything, that the Mac slept or its network changed.
//!
//! Two cheap signals, both pure decisions over values the actor hands in:
//!
//! - **Sleep.** [`Instant`] is `CLOCK_UPTIME_RAW` on macOS and stops while the Mac sleeps; the
//!   wall clock does not, and neither do the players, which expire subscriptions on it. Every
//!   actor turn compares the two; wall time running ahead by [`SLEEP_GAP`] or more means a sleep.
//! - **Route.** Every [`ROUTE_EVERY`] (and whenever the window comes forward) the actor asks the
//!   routing table which local address reaches the household (a UDP `connect`, which sends no
//!   packet). A different address, or none, means another network or a new lease.
//!
//! Either makes the actor look for the household again. The route check is the only idle cost:
//! one wakeup and four system calls every 30 s, no traffic.

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant, SystemTime};

/// Wall time this far ahead of uptime since the last turn: the Mac slept. Far above scheduling
/// jitter and NTP slewing, far below the 25 minutes a subscription has left at worst.
const SLEEP_GAP: Duration = Duration::from_secs(10);
/// How often the route towards the household is looked up while nothing else wakes the actor.
pub const ROUTE_EVERY: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub struct Watch {
    /// Both clocks at the last turn.
    last_turn: Option<(Instant, SystemTime)>,
    /// The last route looked up: the target and the local address towards it, `None` for none.
    route: Option<(SocketAddrV4, Option<Ipv4Addr>)>,
    next_route_check: Option<Instant>,
}

/// What the route lookup found against the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The same address, or the first lookup towards this target.
    Same,
    /// The local address towards the household changed, or appeared or vanished.
    Changed {
        from: Option<Ipv4Addr>,
        to: Option<Ipv4Addr>,
    },
}

impl Watch {
    /// Note this turn's clocks; how long the Mac slept since the last turn, if it did.
    pub fn slept(&mut self, now: Instant, wall: SystemTime) -> Option<Duration> {
        let last = self.last_turn.replace((now, wall));
        let (then, then_wall) = last?;
        let awake = now.saturating_duration_since(then);
        let passed = wall.duration_since(then_wall).unwrap_or_default();
        let gap = passed.saturating_sub(awake);
        (gap >= SLEEP_GAP).then_some(gap)
    }

    /// Record the local address `found` towards `target` and compare it with the last lookup.
    pub fn route(&mut self, target: SocketAddrV4, found: &io::Result<Ipv4Addr>) -> Route {
        let to = found.as_ref().ok().copied();
        let last = self.route.replace((target, to));
        match last {
            Some((then, from)) if then == target && from != to => Route::Changed { from, to },
            Some(_) | None => Route::Same,
        }
    }

    /// Forget the last route, so the next lookup sets a new baseline (a new household, a new
    /// target).
    pub const fn forget_route(&mut self) {
        self.route = None;
    }

    /// A route check is due by `now`; the next is scheduled.
    pub fn route_due(&mut self, now: Instant) -> bool {
        let due = self.next_route_check.is_none_or(|at| at <= now);
        if due {
            self.next_route_check = Some(now + ROUTE_EVERY);
        }
        due
    }

    pub const fn next_deadline(&self) -> Option<Instant> {
        self.next_route_check
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::awake(30, 30, None)]
    #[case::jitter(30, 31, None)]
    #[case::wall_set_back(30, 0, None)]
    #[case::short_sleep(5, 20, Some(15))]
    #[case::night(30, 8 * 3600, Some(8 * 3600 - 30))]
    fn sleep_is_wall_time_running_ahead_of_uptime(
        #[case] awake_s: u64,
        #[case] wall_s: u64,
        #[case] slept_s: Option<u64>,
    ) {
        let (start, wall) = (Instant::now(), SystemTime::now());
        let mut watch = Watch::default();
        assert_eq!(
            watch.slept(start, wall),
            None,
            "the first turn sets the baseline"
        );
        let slept = watch.slept(
            start + Duration::from_secs(awake_s),
            wall + Duration::from_secs(wall_s),
        );
        assert_eq!(slept, slept_s.map(Duration::from_secs));
    }

    fn addr(last: u8) -> SocketAddrV4 {
        SocketAddrV4::new([192, 0, 2, last].into(), 1400)
    }

    /// Household A's address on its own network.
    const ON_A: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 20);
    /// The Mac's address on household B's network.
    const ON_B: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 23);

    /// Household A's host looked up from network B routes out of B's address (or not at all).
    #[rstest]
    #[case::same_network(Ok(ON_A), Route::Same)]
    #[case::other_network(Ok(ON_B), Route::Changed { from: Some(ON_A), to: Some(ON_B) })]
    #[case::no_route(Err(io::ErrorKind::NetworkUnreachable.into()), Route::Changed { from: Some(ON_A), to: None })]
    fn a_new_local_address_towards_the_household_is_a_move(
        #[case] later: io::Result<Ipv4Addr>,
        #[case] verdict: Route,
    ) {
        let mut watch = Watch::default();
        assert_eq!(watch.route(addr(15), &Ok(ON_A)), Route::Same);
        assert_eq!(watch.route(addr(15), &later), verdict);
    }

    #[test]
    fn a_new_target_sets_a_new_baseline() {
        let mut watch = Watch::default();
        watch.route(addr(15), &Ok(ON_A));
        assert_eq!(
            watch.route(addr(13), &Ok(Ipv4Addr::new(100, 64, 0, 1))),
            Route::Same,
            "a new target routed through Tailscale is a baseline, not a move"
        );
        watch.forget_route();
        assert_eq!(watch.route(addr(13), &Ok(ON_A)), Route::Same);
    }

    #[test]
    fn route_checks_come_every_thirty_seconds() {
        let start = Instant::now();
        let mut watch = Watch::default();
        assert!(watch.route_due(start));
        assert!(!watch.route_due(start + ROUTE_EVERY.saturating_sub(Duration::from_millis(1))));
        assert_eq!(watch.next_deadline(), Some(start + ROUTE_EVERY));
        assert!(watch.route_due(start + ROUTE_EVERY));
    }
}
