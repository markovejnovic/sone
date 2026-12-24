use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime};

use crate::model::{Reach, RoomId};

const FAILURES: u8 = 2;
const RECHECK: Duration = Duration::from_secs(1);
const FAST_PROBE: Duration = Duration::from_secs(5);
const FAST_FOR: Duration = Duration::from_secs(60);
const SLOW_PROBE: Duration = Duration::from_secs(30);

/// What an answer or a failure changed about a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Unchanged,
    WentDown,
    CameBack,
}

#[derive(Debug, Default)]
pub struct Reachability {
    rooms: BTreeMap<RoomId, RoomReach>,
}

#[derive(Debug, Default)]
struct RoomReach {
    failures: u8,
    probe_at: Option<Instant>,
    down: Option<Down>,
}

#[derive(Debug)]
struct Down {
    since: SystemTime,
    since_instant: Instant,
}

impl Reachability {
    pub fn reach(&self, room: &RoomId) -> Reach {
        self.rooms
            .get(room)
            .and_then(|reach| reach.down.as_ref())
            .map_or(Reach::Ok, |down| Reach::Unreachable { since: down.since })
    }

    pub fn answered(&mut self, room: &RoomId) -> Turn {
        match self.rooms.remove(room).and_then(|reach| reach.down) {
            Some(_) => Turn::CameBack,
            None => Turn::Unchanged,
        }
    }

    pub fn failed(&mut self, room: &RoomId, now: Instant, wall: SystemTime) -> Turn {
        let reach = self.rooms.entry(room.clone()).or_default();
        reach.failures = reach.failures.saturating_add(1);
        if reach.down.is_some() {
            return Turn::Unchanged;
        }
        if reach.failures < FAILURES {
            reach.probe_at = Some(now + RECHECK);
            return Turn::Unchanged;
        }
        reach.down = Some(Down {
            since: wall,
            since_instant: now,
        });
        reach.probe_at = Some(now + FAST_PROBE);
        Turn::WentDown
    }

    pub fn check<'a>(&mut self, rooms: impl IntoIterator<Item = &'a RoomId>, now: Instant) {
        for room in rooms {
            self.rooms.entry(room.clone()).or_insert_with(|| RoomReach {
                failures: 0,
                probe_at: Some(now),
                down: None,
            });
        }
    }

    /// Makes every room that is down due for a probe.
    pub fn probe_down(&mut self, now: Instant) {
        for reach in self.rooms.values_mut().filter(|reach| reach.down.is_some()) {
            reach.probe_at = Some(now);
        }
    }

    pub fn due_probes(&mut self, now: Instant) -> Vec<RoomId> {
        let mut due = Vec::new();
        for (room, reach) in &mut self.rooms {
            if reach.probe_at.is_none_or(|at| at > now) {
                continue;
            }
            reach.probe_at = reach.down.as_ref().map(|down| {
                let every = if now.duration_since(down.since_instant) < FAST_FOR {
                    FAST_PROBE
                } else {
                    SLOW_PROBE
                };
                now + every
            });
            due.push(room.clone());
        }
        due
    }

    /// Whether there are rooms and none of them answers.
    pub fn all_down<'a>(&self, rooms: impl IntoIterator<Item = &'a RoomId>) -> bool {
        let mut rooms = rooms.into_iter().peekable();
        rooms.peek().is_some() && rooms.all(|room| self.reach(room) != Reach::Ok)
    }

    pub fn forget(&mut self, room: &RoomId) {
        self.rooms.remove(room);
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.rooms.values().filter_map(|reach| reach.probe_at).min()
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::model::PlayerId;

    fn room() -> RoomId {
        RoomId::new(PlayerId::try_new("RINCON_02AABBCC211301400").unwrap())
    }

    fn other() -> RoomId {
        RoomId::new(PlayerId::try_new("RINCON_02AABBCC311101400").unwrap())
    }

    #[rstest]
    fn two_failures_in_a_row_mark_a_room_unreachable() {
        let (start, wall) = (Instant::now(), SystemTime::now());
        let mut reach = Reachability::default();
        assert_eq!(reach.failed(&room(), start, wall), Turn::Unchanged);
        assert_eq!(reach.reach(&room()), Reach::Ok);
        assert_eq!(reach.failed(&room(), start, wall), Turn::WentDown);
        assert_eq!(reach.reach(&room()), Reach::Unreachable { since: wall });
        assert_eq!(reach.answered(&room()), Turn::CameBack);
        assert_eq!(reach.reach(&room()), Reach::Ok);
    }

    #[rstest]
    fn an_answer_between_failures_resets_the_count() {
        let (start, wall) = (Instant::now(), SystemTime::now());
        let mut reach = Reachability::default();
        reach.failed(&room(), start, wall);
        reach.answered(&room());
        assert_eq!(reach.failed(&room(), start, wall), Turn::Unchanged);
    }

    #[rstest]
    fn a_first_failure_is_followed_by_one_probe() {
        let (start, wall) = (Instant::now(), SystemTime::now());
        let mut reach = Reachability::default();
        reach.failed(&room(), start, wall);
        assert_eq!(reach.next_deadline(), Some(start + RECHECK));
        assert_eq!(reach.due_probes(start + RECHECK), vec![room()]);
        assert_eq!(
            reach.next_deadline(),
            None,
            "one probe, then its answer decides"
        );
    }

    #[rstest]
    fn probes_slow_down_after_a_minute() {
        let (start, wall) = (Instant::now(), SystemTime::now());
        let mut reach = Reachability::default();
        reach.failed(&room(), start, wall);
        reach.failed(&room(), start, wall);
        assert_eq!(reach.next_deadline(), Some(start + FAST_PROBE));
        assert_eq!(reach.due_probes(start + FAST_PROBE), vec![room()]);
        assert_eq!(reach.next_deadline(), Some(start + FAST_PROBE * 2));
        let late = start + Duration::from_secs(61);
        assert_eq!(reach.due_probes(late), vec![room()]);
        assert_eq!(reach.next_deadline(), Some(late + SLOW_PROBE));
    }

    #[rstest]
    fn a_check_probes_once_and_leaves_failing_rooms_alone() {
        let (start, wall) = (Instant::now(), SystemTime::now());
        let mut reach = Reachability::default();
        reach.failed(&room(), start, wall);
        reach.failed(&room(), start, wall);
        reach.check([&room(), &other()], start);
        assert_eq!(reach.due_probes(start), vec![other()]);
        assert_eq!(reach.next_deadline(), Some(start + FAST_PROBE));
        assert!(!reach.all_down([&room(), &other()]));
        reach.failed(&other(), start, wall);
        reach.failed(&other(), start, wall);
        assert!(reach.all_down([&room(), &other()]));
        assert!(!reach.all_down(std::iter::empty()));
    }
}
