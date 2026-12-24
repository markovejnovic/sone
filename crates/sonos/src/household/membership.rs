use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::model::{MembershipChange, RoomId};

pub const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Default)]
pub struct Membership {
    pending: BTreeMap<RoomId, Pending>,
}

#[derive(Debug)]
struct Pending {
    change: MembershipChange,
    deadline: Instant,
}

impl Membership {
    pub fn start(&mut self, room: RoomId, change: MembershipChange, now: Instant) {
        let deadline = now + TIMEOUT;
        self.pending.insert(room, Pending { change, deadline });
    }

    /// Forgets the change `room` was waiting for, if any.
    pub fn cancel(&mut self, room: &RoomId) -> Option<MembershipChange> {
        self.pending.remove(room).map(|pending| pending.change)
    }

    pub fn is_pending(&self, room: &RoomId) -> bool {
        self.pending.contains_key(room)
    }

    /// Forgets the changes the topology now shows.
    pub fn resolve(
        &mut self,
        coordinator_of: impl Fn(&RoomId) -> Option<RoomId>,
        alone: impl Fn(&RoomId) -> bool,
    ) {
        self.pending.retain(|room, pending| match &pending.change {
            MembershipChange::Joining { to } => {
                let (mine, theirs) = (coordinator_of(room), coordinator_of(to));
                mine.is_none() || mine != theirs
            }
            MembershipChange::Leaving => !alone(room),
        });
    }

    pub fn expired(&mut self, now: Instant) -> Vec<(RoomId, MembershipChange)> {
        let (expired, pending): (BTreeMap<_, _>, BTreeMap<_, _>) =
            std::mem::take(&mut self.pending)
                .into_iter()
                .partition(|(_, pending)| pending.deadline <= now);
        self.pending = pending;
        expired
            .into_iter()
            .map(|(room, pending)| (room, pending.change))
            .collect()
    }

    pub fn snapshot(&self) -> BTreeMap<RoomId, MembershipChange> {
        self.pending
            .iter()
            .map(|(room, pending)| (room.clone(), pending.change.clone()))
            .collect()
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.pending.values().map(|pending| pending.deadline).min()
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::model::PlayerId;

    fn room(id: &str) -> RoomId {
        RoomId::new(PlayerId::try_new(format!("RINCON_{id}")).unwrap())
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
        membership.resolve(
            |r| {
                Some(if *r == room("K") {
                    room(kitchen_led_by)
                } else {
                    r.clone()
                })
            },
            |r| *r == room("K") && kitchen_alone,
        );
        assert_eq!(membership.snapshot().is_empty(), resolved);
    }

    #[rstest]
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
