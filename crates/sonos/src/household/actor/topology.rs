//! Turning what players say about each other into rooms and groups.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddrV4;

use log::{debug, info, warn};

use super::{Actor, Edition, Purpose};
use crate::household::io::{JobError, Lane, Outcome, Work};
use crate::household::state::{GroupEntry, RoomEntry};
use crate::model::{Events, Phase, RoomId};
use crate::plan::{Placed, name_key, tray_order};
use crate::wire::actions;
use crate::wire::topology::{self, Topology};

impl Actor {
    pub fn read_topology_unless_live(&mut self, room: &RoomId) {
        if self.events == Events::Live {
            return;
        }
        let Some(addr) = self.rooms.get(room).map(|entry| entry.topo.addr) else {
            return;
        };
        self.read_topology(addr);
    }

    pub fn read_topology(&mut self, from: SocketAddrV4) {
        let work = Work::Soap(vec![actions::get_zone_group_state()]);
        self.submit(from, work, Purpose::Topology { from }, Lane::Read);
    }

    pub fn topology_done(&mut self, from: SocketAddrV4, result: Result<Outcome, JobError>) {
        if let Some(topology) = read_answer(from, result) {
            self.apply_topology(topology);
        }
    }

    /// Takes on `topology` and answers with the rooms it is reading afresh.
    pub fn apply_topology(&mut self, topology: Topology) -> BTreeSet<RoomId> {
        if self.topology.as_ref() == Some(&topology) {
            return BTreeSet::new();
        }
        self.describe_drawn(&topology);
        self.forget_rooms_missing_from(&topology);
        let read = self.place_rooms(&topology);
        let group_reads = self.place_groups(&topology, &read);
        self.order = self.order_of(&topology);
        self.resolve_membership();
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

    fn forget_rooms_missing_from(&mut self, topology: &Topology) {
        let present: BTreeSet<&RoomId> = topology.rooms.iter().map(|room| &room.id).collect();
        let gone: Vec<RoomId> = self
            .rooms
            .keys()
            .filter(|room| !present.contains(room))
            .cloned()
            .collect();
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
            .retain(|key, slot| present.contains(key.room()) || slot.is_busy());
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
                entry.id = group.id.clone();
                entry.members = members;
                if read.contains(&group.coordinator) {
                    group_reads.push(group.coordinator.clone());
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
        let coordinators: Vec<Option<RoomId>> = topology
            .rooms
            .iter()
            .map(|room| self.coordinator_of(&room.id))
            .collect();
        let placed: Vec<Placed<'_>> = topology
            .rooms
            .iter()
            .zip(&coordinators)
            .filter_map(|(room, coordinator)| {
                Some(Placed {
                    id: &room.id,
                    name: &room.name,
                    coordinator: coordinator.as_ref()?,
                })
            })
            .collect();
        tray_order(&placed)
    }

    fn resolve_membership(&mut self) {
        let mut membership = std::mem::take(&mut self.membership);
        membership.resolve(|room| self.coordinator_of(room), |room| self.is_alone(room));
        self.membership = membership;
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
