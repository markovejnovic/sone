//! What the household looks like to everyone else.

use std::sync::Arc;

use super::Actor;
use crate::command::Update;
use crate::household::state::RoomEntry;
use crate::model::{Group, HouseholdState, Makeup, Model, Phase, PlayerId, Room, Surrounds};

impl Actor {
    pub fn publish(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let state = self.state();
        let quiet_startup = state.phase == Phase::Discovering
            && self.published.as_ref().is_some_and(|last| {
                last.phase == Phase::Discovering && (same_rooms(last, &state) || self.describing())
            });
        if quiet_startup || self.published.as_deref() == Some(&state) {
            return;
        }
        let state = Arc::new(state);
        self.published = Some(Arc::clone(&state));
        self.emit(Update::State(state));
    }

    fn makeup(&self, entry: &RoomEntry) -> Makeup {
        let satellites = &entry.topo.satellites;
        Makeup {
            main: self.model_of(entry.topo.id.player()),
            pair: entry.topo.pair,
            surrounds: satellites.first().map(|first| Surrounds {
                model: self.model_of(first),
                count: satellites.len(),
            }),
            sub: entry.topo.sub,
        }
    }

    fn model_of(&self, id: &PlayerId) -> Model {
        self.topology
            .iter()
            .flat_map(|topology| &topology.players)
            .find(|player| player.id == *id)
            .and_then(|player| self.models.get(&player.into()))
            .cloned()
            .unwrap_or(Model::Unknown)
    }

    pub fn state_groups(&self) -> Vec<Group> {
        self.order
            .iter()
            .filter_map(|room| self.groups.get(room))
            .map(|group| Group {
                id: group.id.clone(),
                coordinator: group.coordinator.clone(),
                members: group.members.clone(),
                volume: group.volume,
                mute: group.mute,
                transport: group.transport(),
            })
            .collect()
    }

    fn state(&self) -> HouseholdState {
        let rooms = self
            .order
            .iter()
            .filter_map(|id| self.rooms.get(id))
            .map(|entry| Room {
                id: entry.topo.id.clone(),
                name: entry.topo.name.clone(),
                makeup: self.makeup(entry),
                reach: self.reach.reach(&entry.topo.id),
                rendering: entry.rendering(),
            })
            .collect();
        HouseholdState {
            phase: self.phase,
            searching: self.search_deadline.is_some(),
            events: self.events,
            rooms,
            groups: self.state_groups(),
            busy: self
                .slots
                .iter()
                .filter(|(_, slot)| slot.is_busy())
                .map(|(key, _)| key.clone())
                .collect(),
            membership: self.membership.snapshot(),
        }
    }
}

fn same_rooms(a: &HouseholdState, b: &HouseholdState) -> bool {
    a.rooms.len() == b.rooms.len()
        && a.rooms
            .iter()
            .zip(&b.rooms)
            .all(|(a, b)| a.id == b.id && a.name == b.name && a.makeup == b.makeup)
}
