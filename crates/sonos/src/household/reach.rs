//! Which rooms answer.
//!
//! Two connect failures or time-outs in a row mark a room unreachable. A first failure is
//! followed by a probe ([`RECHECK`]) rather than left waiting for the next request, which with
//! events live might never come; [`Reachability::check`] probes rooms that have shown no failure,
//! for when the household as a whole is in doubt. An unreachable room is probed with `GetVolume`
//! every 5 s for a minute, then every 30 s. Any answer from its player marks it reachable again.

use std::collections::BTreeMap;
use std::time::{Duration, Instant, SystemTime};

use crate::model::{Reach, RoomId};

const FAILURES: u8 = 2;
/// The probe after a first failure; a player that dropped one request answers the next at once.
const RECHECK: Duration = Duration::from_secs(1);
const FAST_PROBE: Duration = Duration::from_secs(5);
const FAST_FOR: Duration = Duration::from_secs(60);
const SLOW_PROBE: Duration = Duration::from_secs(30);

#[derive(Debug, Default)]
pub struct Reachability {
    /// Rooms with a failure, a probe due, or both; a room that answers leaves the map.
    rooms: BTreeMap<RoomId, RoomReach>,
}

#[derive(Debug, Default)]
struct RoomReach {
    failures: u8,
    /// When to probe next; `None` while a probe's answer is awaited.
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

    /// The room's player answered; true if it was unreachable.
    pub fn answered(&mut self, room: &RoomId) -> bool {
        self.rooms
            .remove(room)
            .is_some_and(|reach| reach.down.is_some())
    }

    /// A request to the room's player failed to connect or timed out; true if that made it
    /// unreachable.
    pub fn failed(&mut self, room: &RoomId, now: Instant, wall: SystemTime) -> bool {
        let reach = self.rooms.entry(room.clone()).or_default();
        reach.failures = reach.failures.saturating_add(1);
        if reach.down.is_some() {
            return false;
        }
        if reach.failures < FAILURES {
            reach.probe_at = Some(now + RECHECK);
            return false;
        }
        reach.down = Some(Down {
            since: wall,
            since_instant: now,
        });
        reach.probe_at = Some(now + FAST_PROBE);
        true
    }

    /// Probe each of `rooms` now unless it already has a failure or a probe of its own.
    pub fn check<'a>(&mut self, rooms: impl IntoIterator<Item = &'a RoomId>, now: Instant) {
        for room in rooms {
            self.rooms.entry(room.clone()).or_insert_with(|| RoomReach {
                failures: 0,
                probe_at: Some(now),
                down: None,
            });
        }
    }

    /// Rooms due a probe. An unreachable room is rescheduled; any other waits for the answer.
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

    /// Every one of `rooms`, and at least one, is unreachable.
    pub fn all_down<'a>(&self, rooms: impl IntoIterator<Item = &'a RoomId>) -> bool {
        let mut any = false;
        let all = rooms.into_iter().all(|room| {
            any = true;
            self.reach(room) != Reach::Ok
        });
        any && all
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
    use super::*;
    use crate::model::PlayerId;

    fn room() -> RoomId {
        RoomId::new(PlayerId::new("RINCON_02AABBCC211301400").unwrap())
    }

    fn other() -> RoomId {
        RoomId::new(PlayerId::new("RINCON_02AABBCC311101400").unwrap())
    }

    #[test]
    fn two_failures_in_a_row_mark_a_room_unreachable() {
        let (start, wall) = (Instant::now(), SystemTime::now());
        let mut reach = Reachability::default();
        assert!(!reach.failed(&room(), start, wall));
        assert_eq!(reach.reach(&room()), Reach::Ok);
        assert!(reach.failed(&room(), start, wall));
        assert_eq!(reach.reach(&room()), Reach::Unreachable { since: wall });
        assert!(reach.answered(&room()));
        assert_eq!(reach.reach(&room()), Reach::Ok);
    }

    #[test]
    fn an_answer_between_failures_resets_the_count() {
        let (start, wall) = (Instant::now(), SystemTime::now());
        let mut reach = Reachability::default();
        reach.failed(&room(), start, wall);
        reach.answered(&room());
        assert!(!reach.failed(&room(), start, wall));
    }

    /// With events live nothing else is sent to a quiet room, so its first failure must bring
    /// the second request itself, or the room stays "reachable" for good.
    #[test]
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

    #[test]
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

    #[test]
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
