//! Turning what players say about each other into rooms and groups.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};

use log::{debug, info, warn};

use super::{Actor, Edition, Purpose};
use crate::household::io::{JobError, JobId, Lane, Outcome, Work};
use crate::household::state::{GroupEntry, GroupRead, RoomEntry};
use crate::model::{Phase, Reach, RoomId};
use crate::plan::{Placed, name_key, tray_order};
use crate::wire::actions;
use crate::wire::topology::{self, Topology};

// A coordinator moving between groups can leave its former followers out
// of several consecutive reports while the players elect a new coordinator.
const ROOM_GRACE: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub(super) struct RoomCheck {
    missing: BTreeSet<RoomId>,
    step: Step,
}

#[derive(Debug)]
enum Step {
    Wait { until: Instant, from: SocketAddrV4 },
    Reading(JobId),
}

impl RoomCheck {
    pub const fn deadline(&self) -> Option<Instant> {
        match self.step {
            Step::Wait { until, .. } => Some(until),
            Step::Reading(_) => None,
        }
    }
}

impl Actor {
    /// The player that moved can see the new group long before the player
    /// sending household events does. Only repeat the read, never the write.
    pub fn check_membership(&mut self, room: &RoomId) {
        if !self.membership.checking_change(room) {
            return;
        }
        let Some(addr) = self.rooms.get(room).map(|entry| entry.topo.addr) else {
            return;
        };
        let purpose = Purpose::CheckMembership {
            room: room.clone(),
            addr,
        };
        let work = Work::Soap(vec![actions::get_zone_group_state()]);
        let id = self.submit(addr, work, purpose, Lane::Read);
        self.membership.checking(room, id);
    }

    pub fn membership_checked(
        &mut self,
        room: &RoomId,
        addr: SocketAddrV4,
        job: JobId,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        let answer = read_answer(addr, result).filter(|_| self.is_at(room, addr));
        let groups = answer.as_ref().map_or(&[][..], |topology| &topology.groups);
        if self.membership.checked(room, job, groups, now)
            && let Some(topology) = answer
        {
            self.apply_topology(topology, now);
        }
    }

    pub fn read_topology(&mut self, from: SocketAddrV4) {
        let work = Work::Soap(vec![actions::get_zone_group_state()]);
        self.submit(from, work, Purpose::Topology { from }, Lane::Read);
    }

    pub fn topology_done(
        &mut self,
        from: SocketAddrV4,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        if let Some(topology) = read_answer(from, result) {
            self.apply_topology(topology, now);
        }
    }

    fn verify_missing(&mut self, missing: BTreeSet<RoomId>, topology: &Topology, now: Instant) {
        // Repeated events must neither count as confirmation nor restart the clock.
        if self
            .room_check
            .as_ref()
            .is_some_and(|check| check.missing == missing)
        {
            return;
        }
        if let Some(room) = topology
            .rooms
            .iter()
            .min_by_key(|room| self.reach.reach(&room.id) != Reach::Ok)
        {
            self.room_check = Some(RoomCheck {
                missing,
                step: Step::Wait {
                    until: now + ROOM_GRACE,
                    from: room.addr,
                },
            });
        }
    }

    pub fn check_missing_rooms(&mut self, now: Instant) {
        let Some(RoomCheck {
            step: Step::Wait { until, from },
            ..
        }) = self.room_check
        else {
            return;
        };
        if now < until {
            return;
        }
        let work = Work::Soap(vec![actions::get_zone_group_state()]);
        let job = self.submit(from, work, Purpose::ConfirmMissing { from }, Lane::Read);
        if let Some(check) = &mut self.room_check {
            check.step = Step::Reading(job);
        }
    }

    pub fn rooms_checked(
        &mut self,
        from: SocketAddrV4,
        job: JobId,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        // A newer complete update (even one identical to our last snapshot)
        // or a different set of missing rooms invalidates this read.
        let Some(check) = self
            .room_check
            .take_if(|check| matches!(check.step, Step::Reading(id) if id == job))
        else {
            return;
        };
        if let Some(topology) = read_answer(from, result) {
            self.consider_topology(topology, now, Some(&check.missing));
        }
    }

    pub fn apply_topology(&mut self, topology: Topology, now: Instant) -> BTreeSet<RoomId> {
        self.consider_topology(topology, now, None)
    }

    /// Keep the last coherent groups and controls until a fresh read confirms
    /// the same absences. Full reports and a switch to another household
    /// never have to wait.
    fn consider_topology(
        &mut self,
        topology: Topology,
        now: Instant,
        confirmed: Option<&BTreeSet<RoomId>>,
    ) -> BTreeSet<RoomId> {
        // An empty report has no coordinator to verify it with. Removing
        // every room would also cancel our only topology subscription.
        if topology.rooms.is_empty() && !self.rooms.is_empty() {
            return BTreeSet::new();
        }
        if self.topology.as_ref() == Some(&topology) {
            self.room_check = None;
            return BTreeSet::new();
        }
        let present: BTreeSet<&RoomId> = topology.rooms.iter().map(|room| &room.id).collect();
        let missing: BTreeSet<RoomId> = self
            .rooms
            .keys()
            .filter(|room| !present.contains(room))
            .cloned()
            .collect();
        // Even a fresh read can be early if a missing room is still
        // switching groups. Its membership checks have their own timeout.
        let verified = confirmed == Some(&missing)
            && !missing.iter().any(|room| self.membership.is_pending(room));
        if !missing.is_empty() && missing.len() < self.rooms.len() && !verified {
            self.verify_missing(missing, &topology, now);
            return BTreeSet::new();
        }
        self.room_check = None;
        self.describe_drawn(&topology);
        self.forget_rooms(missing);
        let read = self.place_rooms(&topology);
        let group_reads = self.place_groups(&topology, &read);
        self.order = self.order_of(&topology);
        self.membership.resolve(&topology.groups);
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

    fn forget_rooms(&mut self, gone: BTreeSet<RoomId>) {
        for room in gone {
            info!("{room} left the topology");
            self.rooms.remove(&room);
            self.heard.remove(&room);
            self.reach.forget(&room);
            if self.membership.cancel(&room).is_some() {
                self.bulk_failed(&room);
            }
        }
        self.slots
            .retain(|key, slot| self.rooms.contains_key(key.room()) || slot.is_busy());
    }

    /// Answers with the rooms that are new or moved.
    fn place_rooms(&mut self, topology: &Topology) -> BTreeSet<RoomId> {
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
        read
    }

    /// Answers with the coordinators whose groups are to be read.
    fn place_groups(&mut self, topology: &Topology, read: &BTreeSet<RoomId>) -> Vec<RoomId> {
        let mut groups = BTreeMap::new();
        let mut group_reads = Vec::new();
        for group in &topology.groups {
            let members = self.ordered_members(&group.coordinator, &group.members);
            let entry = if let Some(mut entry) = self.groups.remove(&group.coordinator) {
                let changed = entry.members != members;
                entry.id = group.id.clone();
                entry.members = members;
                if read.contains(&group.coordinator) {
                    group_reads.push(group.coordinator.clone());
                } else if changed {
                    self.read_group(
                        &group.coordinator,
                        &[GroupRead::Volume, GroupRead::Mute],
                        Lane::Read,
                    );
                }
                entry
            } else {
                group_reads.push(group.coordinator.clone());
                GroupEntry::new(group.id.clone(), group.coordinator.clone(), members)
            };
            groups.insert(group.coordinator.clone(), entry);
        }
        self.groups = groups;
        group_reads
    }

    fn order_of(&self, topology: &Topology) -> Vec<RoomId> {
        let placed: Vec<Placed<'_>> = topology
            .rooms
            .iter()
            .filter(|room| self.coordinator_of(&room.id).is_some())
            .map(|room| Placed {
                id: &room.id,
                name: &room.name,
            })
            .collect();
        tray_order(&placed)
    }

    fn describe_drawn(&mut self, topology: &Topology) {
        for room in &topology.rooms {
            for id in std::iter::once(room.id.player()).chain(room.satellites.first()) {
                let Some(player) = topology.players.iter().find(|player| player.id == *id) else {
                    continue;
                };
                let edition = Edition::from(player);
                if self.models.contains_key(&edition) || !self.describing.insert(player.id.clone())
                {
                    continue;
                }
                self.submit(
                    player.addr,
                    Work::Describe,
                    Purpose::Describe(edition),
                    Lane::Read,
                );
            }
        }
    }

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
        others.sort_by(|a, b| name_key(name(a), a).cmp(&name_key(name(b), b)));
        std::iter::once(coordinator)
            .chain(others)
            .cloned()
            .collect()
    }

    pub fn describe_done(&mut self, edition: Edition, result: Result<Outcome, JobError>) {
        let player = &edition.player;
        self.describing.remove(player);
        match result {
            Ok(Outcome::Description(description)) => {
                if description.id != *player {
                    warn!("{player}'s description names {}", description.id);
                }
                self.models.insert(edition, description.model);
                self.dirty = true;
            }
            Ok(Outcome::Args(_) | Outcome::Subscribed(_) | Outcome::Unsubscribed) => {}
            Err(err) => warn!("no description for {player}: {err}"),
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
}

/// The topology in an answer to `GetZoneGroupState`; an unusable one is logged.
pub fn read_answer(from: SocketAddrV4, result: Result<Outcome, JobError>) -> Option<Topology> {
    let args = match result {
        Ok(Outcome::Args(args)) => args,
        Ok(Outcome::Description(_) | Outcome::Subscribed(_) | Outcome::Unsubscribed) => {
            return None;
        }
        Err(err) => {
            debug!("GetZoneGroupState on {from} failed: {err}");
            return None;
        }
    };
    let Some(state) = args.get("ZoneGroupState") else {
        warn!("{from} answered GetZoneGroupState without a ZoneGroupState");
        return None;
    };
    topology::parse(state)
        .inspect_err(|err| warn!("skipping the topology from {from}: {err}"))
        .ok()
}
