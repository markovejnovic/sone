use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::{Duration, Instant, SystemTime};

const SLEEP_GAP: Duration = Duration::from_secs(10);
pub const ROUTE_EVERY: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub struct Watch {
    last_turn: Option<(Instant, SystemTime)>,
    route: Option<(SocketAddrV4, Option<Ipv4Addr>)>,
    next_route_check: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Same,
    Changed {
        from: Option<Ipv4Addr>,
        to: Option<Ipv4Addr>,
    },
}

impl Watch {
    pub fn slept(&mut self, now: Instant, wall: SystemTime) -> Option<Duration> {
        let last = self.last_turn.replace((now, wall));
        let (then, then_wall) = last?;
        let awake = now.saturating_duration_since(then);
        let passed = wall.duration_since(then_wall).unwrap_or_default();
        let gap = passed.saturating_sub(awake);
        (gap >= SLEEP_GAP).then_some(gap)
    }

    pub fn route(&mut self, target: SocketAddrV4, found: &io::Result<Ipv4Addr>) -> Route {
        let to = found.as_ref().ok().copied();
        let last = self.route.replace((target, to));
        match last {
            Some((then, from)) if then == target && from != to => Route::Changed { from, to },
            Some(_) | None => Route::Same,
        }
    }

    pub const fn forget_route(&mut self) {
        self.route = None;
    }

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

    const ON_A: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 20);
    const ON_B: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 23);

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

    #[rstest]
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

    #[rstest]
    fn route_checks_come_every_thirty_seconds() {
        let start = Instant::now();
        let mut watch = Watch::default();
        assert!(watch.route_due(start));
        assert!(!watch.route_due(start + ROUTE_EVERY.saturating_sub(Duration::from_millis(1))));
        assert_eq!(watch.next_deadline(), Some(start + ROUTE_EVERY));
        assert!(watch.route_due(start + ROUTE_EVERY));
    }
}
