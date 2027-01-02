use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use super::io::JobId;
use super::state::GroupEntry;
use crate::model::{MembershipChange, RoomId};
use crate::wire::topology::GroupTopology;

pub const TIMEOUT: Duration = Duration::from_secs(5);

const FIRST_RETRY: Duration = Duration::from_millis(150);
const MAX_RETRY: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub struct Membership {
    pending: BTreeMap<RoomId, Pending>,
    // The latest desired move per room. It has no timeout until we send it.
    queued: BTreeMap<RoomId, MembershipChange>,
}

#[derive(Debug)]
struct Pending {
    change: MembershipChange,
    deadline: Instant,
    check: Check,
    delay: Duration,
}

#[derive(Debug)]
enum Check {
    AwaitingWrite,
    Reading(JobId),
    RetryAt(Instant),
}

impl Pending {
    fn confirmed(&self, room: &RoomId, groups: &[GroupTopology]) -> bool {
        groups.iter().any(|group| {
            group.members.contains(room)
                && match &self.change {
                    MembershipChange::Joining { to } => group.members.contains(to),
                    MembershipChange::Leaving => group.members.len() == 1,
                }
        })
    }
}

impl Membership {
    pub fn queue(&mut self, room: RoomId, change: MembershipChange) {
        self.queued.insert(room, change);
    }

    /// A notification can beat the write response, or the write can finish
    /// first. Wait for both before using the room's new coordinator.
    pub fn next_ready(
        &mut self,
        groups: &BTreeMap<RoomId, GroupEntry>,
        write_in_flight: impl Fn(&RoomId) -> bool,
    ) -> Option<(RoomId, MembershipChange)> {
        let waiting = |room: &RoomId| self.pending.contains_key(room) || write_in_flight(room);
        // A split may itself be queued behind a join. The room being
        // detached and the rooms left behind need their new coordinators.
        let moving = |room: &RoomId| {
            waiting(room) || self.queued.get(room) == Some(&MembershipChange::Leaving)
        };
        let (room, _) = self.queued.iter().find(|(room, change)| {
            if waiting(room) {
                return false;
            }
            let MembershipChange::Joining { to } = change else {
                return true;
            };
            !moving(to)
                && !groups
                    .values()
                    .any(|g| g.members.contains(to) && moving(&g.coordinator))
        })?;
        self.queued.remove_entry(&room.clone())
    }

    pub fn start(&mut self, room: RoomId, change: MembershipChange, now: Instant) {
        let deadline = now + TIMEOUT;
        self.pending.insert(
            room,
            Pending {
                change,
                deadline,
                check: Check::AwaitingWrite,
                delay: FIRST_RETRY,
            },
        );
    }

    /// Forgets the change `room` was waiting for, if any.
    pub fn cancel(&mut self, room: &RoomId) -> Option<MembershipChange> {
        self.discard_dependents(room);
        let queued = self.queued.remove(room);
        self.pending
            .remove(room)
            .map(|pending| pending.change)
            .or(queued)
    }

    fn discard_dependents(&mut self, room: &RoomId) {
        self.queued
            .retain(|_, change| !matches!(change, MembershipChange::Joining { to } if to == room));
    }

    pub fn is_pending(&self, room: &RoomId) -> bool {
        self.queued.contains_key(room) || self.checking_change(room)
    }

    pub fn checking_change(&self, room: &RoomId) -> bool {
        self.pending.contains_key(room)
    }

    pub fn checking(&mut self, room: &RoomId, job: JobId) {
        if let Some(pending) = self.pending.get_mut(room) {
            pending.check = Check::Reading(job);
        }
    }

    /// A notification may have confirmed the change while this read was in flight.
    /// Ignore replies for completed or superseded requests.
    pub fn checked(
        &mut self,
        room: &RoomId,
        job: JobId,
        groups: &[GroupTopology],
        now: Instant,
    ) -> bool {
        let Some(pending) = self.pending.get_mut(room) else {
            return false;
        };
        if !matches!(pending.check, Check::Reading(id) if id == job) {
            return false;
        }
        // Even a matching group can come from an incomplete household.
        // Only resolve() on an accepted topology stops the retries.
        pending.check = Check::RetryAt(now + pending.delay);
        pending.delay = (pending.delay * 2).min(MAX_RETRY);
        pending.confirmed(room, groups)
    }

    pub fn due(&self, now: Instant) -> Vec<RoomId> {
        self.pending
            .iter()
            .filter(|(_, pending)| matches!(pending.check, Check::RetryAt(at) if at <= now))
            .map(|(room, _)| room.clone())
            .collect()
    }

    pub fn resolve(&mut self, groups: &[GroupTopology]) {
        self.pending
            .retain(|room, pending| !pending.confirmed(room, groups));
    }

    pub fn expired(&mut self, now: Instant) -> Vec<(RoomId, MembershipChange)> {
        let (expired, pending): (BTreeMap<_, _>, BTreeMap<_, _>) =
            std::mem::take(&mut self.pending)
                .into_iter()
                .partition(|(_, pending)| pending.deadline <= now);
        self.pending = pending;
        for room in expired.keys() {
            self.queued.remove(room);
            self.discard_dependents(room);
        }
        expired
            .into_iter()
            .map(|(room, pending)| (room, pending.change))
            .collect()
    }

    pub fn snapshot(&self) -> BTreeMap<RoomId, MembershipChange> {
        self.pending
            .iter()
            .map(|(room, pending)| (room.clone(), pending.change.clone()))
            .chain(
                self.queued
                    .iter()
                    .map(|(room, change)| (room.clone(), change.clone())),
            )
            .collect()
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.pending
            .values()
            .map(|pending| match pending.check {
                Check::RetryAt(at) => pending.deadline.min(at),
                Check::AwaitingWrite | Check::Reading(_) => pending.deadline,
            })
            .min()
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::model::{GroupId, PlayerId};

    fn room(id: &str) -> RoomId {
        RoomId::new(PlayerId::try_new(format!("RINCON_{id}")).unwrap())
    }

    fn group(ids: &[&str]) -> GroupTopology {
        GroupTopology {
            id: GroupId::new("group"),
            coordinator: room(ids[0]),
            members: ids.iter().map(|id| room(id)).collect(),
        }
    }

    #[rstest]
    #[case::join_seen(MembershipChange::Joining { to: room("L") }, &["L", "K"], true)]
    #[case::join_not_yet(MembershipChange::Joining { to: room("L") }, &["K"], false)]
    #[case::leave_seen(MembershipChange::Leaving, &["K"], true)]
    #[case::leave_not_yet(MembershipChange::Leaving, &["L", "K"], false)]
    #[case::wrong_group(MembershipChange::Joining { to: room("L") }, &["B", "K"], false)]
    fn changes_resolve_when_the_topology_shows_them(
        #[case] change: MembershipChange,
        #[case] members: &[&str],
        #[case] resolved: bool,
    ) {
        let mut membership = Membership::default();
        membership.start(room("K"), change, Instant::now());
        membership.resolve(&[group(members)]);
        assert_eq!(membership.snapshot().is_empty(), resolved);
    }

    #[rstest]
    fn quick_regroup_waits_for_a_queued_split_of_the_destination() {
        let mut membership = Membership::default();
        let kitchen = room("K");
        let now = Instant::now();
        membership.start(
            kitchen.clone(),
            MembershipChange::Joining { to: room("L") },
            now,
        );
        membership.queue(kitchen.clone(), MembershipChange::Leaving);
        let join = MembershipChange::Joining {
            to: kitchen.clone(),
        };
        membership.queue(room("B"), join.clone());
        membership.resolve(&[group(&["L", "K"])]);
        let groups = BTreeMap::new();
        assert_eq!(
            membership.next_ready(&groups, |_| false),
            Some((kitchen.clone(), MembershipChange::Leaving))
        );
        membership.start(kitchen, MembershipChange::Leaving, now);
        assert_eq!(membership.next_ready(&groups, |_| false), None);
        membership.resolve(&[group(&["K"]), group(&["L"])]);
        assert_eq!(
            membership.next_ready(&groups, |_| false),
            Some((room("B"), join))
        );
    }

    #[rstest]
    fn quick_regroup_waits_for_the_write_even_when_confirmation_arrives_first() {
        let mut membership = Membership::default();
        let kitchen = room("K");
        membership.start(
            kitchen.clone(),
            MembershipChange::Joining { to: room("L") },
            Instant::now(),
        );
        membership.queue(kitchen.clone(), MembershipChange::Leaving);
        membership.resolve(&[group(&["L", "K"])]);
        assert!(!membership.checking_change(&kitchen));
        assert!(membership.is_pending(&kitchen));
        let groups = BTreeMap::new();
        assert_eq!(
            membership.next_ready(&groups, |room| *room == kitchen),
            None
        );
        assert_eq!(
            membership.next_ready(&groups, |_| false),
            Some((kitchen, MembershipChange::Leaving))
        );
    }

    #[rstest]
    fn quick_regroup_discards_moves_that_depend_on_a_failed_split(
        #[values(false, true)] timeout: bool,
    ) {
        let mut membership = Membership::default();
        let now = Instant::now();
        let kitchen = room("K");
        membership.start(kitchen.clone(), MembershipChange::Leaving, now);
        membership.queue(kitchen.clone(), MembershipChange::Joining { to: room("L") });
        membership.queue(
            room("B"),
            MembershipChange::Joining {
                to: kitchen.clone(),
            },
        );
        membership.queue(room("G"), MembershipChange::Leaving);
        if timeout {
            assert_eq!(
                membership.expired(now + TIMEOUT),
                [(kitchen, MembershipChange::Leaving)]
            );
        } else {
            assert_eq!(membership.cancel(&kitchen), Some(MembershipChange::Leaving));
        }
        assert_eq!(
            membership.snapshot(),
            BTreeMap::from([(room("G"), MembershipChange::Leaving)])
        );
    }

    #[rstest]
    fn checks_wait_for_the_last_answer_and_stop_at_confirmation() {
        let mut jobs = JobId::default();
        let mut membership = Membership::default();
        let start = Instant::now();
        let kitchen = room("K");
        membership.start(kitchen.clone(), MembershipChange::Leaving, start);
        assert_eq!(membership.next_deadline(), Some(start + TIMEOUT));
        let first = jobs.advance();
        membership.checking(&kitchen, first);
        assert_eq!(membership.due(start + Duration::from_secs(1)), []);
        assert!(!membership.checked(&kitchen, first, &[], start));
        let next = start + Duration::from_millis(150);
        assert_eq!(membership.next_deadline(), Some(next));
        assert_eq!(membership.due(start + Duration::from_millis(149)), []);
        assert_eq!(membership.due(next), std::slice::from_ref(&kitchen));
        let second = jobs.advance();
        membership.checking(&kitchen, second);
        let groups = [group(&["K"])];
        membership.resolve(&groups);
        assert_eq!(membership.next_deadline(), None);
        // A fresh change must not inherit the reply still in flight.
        membership.start(kitchen.clone(), MembershipChange::Leaving, next);
        membership.checking(&kitchen, jobs.advance());
        assert!(!membership.checked(&kitchen, second, &groups, next));
        assert_eq!(membership.next_deadline(), Some(next + TIMEOUT));
    }

    #[rstest]
    fn stale_answers_back_off_without_extending_the_deadline() {
        let start = Instant::now();
        let mut membership = Membership::default();
        let mut jobs = JobId::default();
        let kitchen = room("K");
        membership.start(kitchen.clone(), MembershipChange::Leaving, start);
        let mut now = start;
        for ms in [150, 450, 1050, 2050, 3050, 4050, 5000] {
            let job = jobs.advance();
            membership.checking(&kitchen, job);
            assert!(!membership.checked(&kitchen, job, &[group(&["L", "K"])], now));
            now = start + Duration::from_millis(ms);
            assert_eq!(membership.next_deadline(), Some(now));
        }
        assert_eq!(
            membership.expired(now),
            [(kitchen, MembershipChange::Leaving)]
        );
        assert_eq!(membership.next_deadline(), None);
    }

    #[rstest]
    fn a_change_expires_after_five_seconds() {
        let start = Instant::now();
        let mut membership = Membership::default();
        membership.start(room("K"), MembershipChange::Leaving, start);
        assert_eq!(
            membership.expired(start + Duration::from_millis(4999)),
            Vec::new()
        );
        assert_eq!(
            membership.expired(start + TIMEOUT),
            vec![(room("K"), MembershipChange::Leaving)]
        );
        assert_eq!(membership.next_deadline(), None);
    }
}
