//! Joins and leaves in flight: sent, not yet seen in the topology.
//!
//! Membership is never optimistic. A change stays pending until a topology shows it, or for
//! [`TIMEOUT`], after which the actor reports [`crate::Fault::NotApplied`].

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::model::{MembershipChange, RoomId};

pub const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Default)]
pub struct Membership {
    pending: BTreeMap<RoomId, (MembershipChange, Instant)>,
}

impl Membership {
    pub fn start(&mut self, room: RoomId, change: MembershipChange, now: Instant) {
        self.pending.insert(room, (change, now + TIMEOUT));
    }

    pub fn cancel(&mut self, room: &RoomId) -> bool {
        self.pending.remove(room).is_some()
    }

    pub fn is_pending(&self, room: &RoomId) -> bool {
        self.pending.contains_key(room)
    }

    /// Drop the changes `coordinator_of` shows done; true if any was.
    ///
    /// A join is done when the room shares the target's coordinator; a leave when the room leads
    /// a group of its own (`alone`).
    pub fn resolve(
        &mut self,
        coordinator_of: impl Fn(&RoomId) -> Option<RoomId>,
        alone: impl Fn(&RoomId) -> bool,
    ) -> bool {
        let before = self.pending.len();
        self.pending.retain(|room, (change, _)| match change {
            MembershipChange::Joining { to } => {
                let (mine, theirs) = (coordinator_of(room), coordinator_of(to));
                mine.is_none() || mine != theirs
            }
            MembershipChange::Leaving => !alone(room),
        });
        self.pending.len() != before
    }

    /// Remove and return the changes that ran out of time.
    pub fn expired(&mut self, now: Instant) -> Vec<(RoomId, MembershipChange)> {
        let (expired, pending): (BTreeMap<_, _>, BTreeMap<_, _>) =
            std::mem::take(&mut self.pending)
                .into_iter()
                .partition(|(_, (_, deadline))| *deadline <= now);
        self.pending = pending;
        expired
            .into_iter()
            .map(|(room, (change, _))| (room, change))
            .collect()
    }

    pub fn snapshot(&self) -> BTreeMap<RoomId, MembershipChange> {
        self.pending
            .iter()
            .map(|(room, (change, _))| (room.clone(), change.clone()))
            .collect()
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.pending.values().map(|(_, deadline)| *deadline).min()
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::model::PlayerId;

    fn room(id: &str) -> RoomId {
        RoomId::new(PlayerId::new(format!("RINCON_{id}")).unwrap())
    }

    #[rstest]
    #[case::join_seen(MembershipChange::Joining { to: room("L") }, "L", false, true)]
    #[case::join_not_yet(MembershipChange::Joining { to: room("L") }, "K", true, false)]
    #[case::leave_seen(MembershipChange::Leaving, "K", true, true)]
    #[case::leave_not_yet(MembershipChange::Leaving, "L", false, false)]
    fn changes_resolve_when_the_topology_shows_them(
        #[case] change: MembershipChange,
        #[case] kitchen_led_by: &str,
        #[case] kitchen_alone: bool,
        #[case] resolved: bool,
    ) {
        let start = Instant::now();
        let mut membership = Membership::default();
        membership.start(room("K"), change, start);
        let changed = membership.resolve(
            |r| {
                Some(if *r == room("K") {
                    room(kitchen_led_by)
                } else {
                    r.clone()
                })
            },
            |r| *r == room("K") && kitchen_alone,
        );
        assert_eq!(
            (changed, membership.snapshot().is_empty()),
            (resolved, resolved)
        );
    }

    #[test]
    fn a_change_expires_after_three_seconds() {
        let start = Instant::now();
        let mut membership = Membership::default();
        membership.start(room("K"), MembershipChange::Leaving, start);
        assert_eq!(
            membership.expired(start + Duration::from_millis(2999)),
            Vec::new()
        );
        assert_eq!(
            membership.expired(start + TIMEOUT),
            vec![(room("K"), MembershipChange::Leaving)]
        );
        assert_eq!(membership.next_deadline(), None);
    }
}
