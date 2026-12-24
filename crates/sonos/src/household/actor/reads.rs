//! Asking players what they are set to, and whether they still answer.

use std::collections::BTreeSet;
use std::time::{Duration, Instant, SystemTime};

use log::{debug, info, warn};

use super::{Actor, Purpose, Search};
use crate::command::UpnpCode;
use crate::household::io::{JobError, Lane, Outcome, Work};
use crate::household::reach::Turn;
use crate::household::state::{GroupEntry, GroupRead, HOME_THEATRE_READS, RoomRead, room_extras};
use crate::model::{Events, Phase, Reach, RoomId, SleepTimer, TransportState};
use crate::plan::parse_sleep;
use crate::wire::actions::{Channel, EqType};
use crate::wire::http::HttpError;
use crate::wire::lastchange::TransportChange;
use crate::wire::soap::{Args, SoapError};
use crate::wire::values;

const SLEEP_REREAD: Duration = Duration::from_mins(1);

/// What to ask one room, and the group it leads if any.
#[derive(Debug)]
struct RoomPlan {
    room: RoomId,
    reads: Vec<RoomRead>,
    group_reads: &'static [GroupRead],
}

impl RoomPlan {
    const fn len(&self) -> usize {
        self.reads.len() + self.group_reads.len()
    }
}

impl Actor {
    pub fn read_room(&mut self, room: &RoomId, reads: &[RoomRead], lane: Lane) {
        let Some(addr) = self.rooms.get(room).map(|entry| entry.topo.addr) else {
            return;
        };
        for read in reads {
            let purpose = Purpose::Room {
                room: room.clone(),
                read: *read,
                addr,
            };
            self.submit(addr, Work::Soap(vec![read.action()]), purpose, lane);
        }
    }

    pub fn read_group(&mut self, coordinator: &RoomId, reads: &[GroupRead], lane: Lane) {
        let Some(addr) = self.rooms.get(coordinator).map(|entry| entry.topo.addr) else {
            return;
        };
        for read in reads {
            let purpose = Purpose::Group {
                coordinator: coordinator.clone(),
                read: *read,
                addr,
            };
            self.submit(addr, Work::Soap(vec![read.action()]), purpose, lane);
        }
    }

    pub fn room_read_done(
        &mut self,
        room: &RoomId,
        read: RoomRead,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        let args = match result {
            Ok(Outcome::Args(args)) => args,
            Ok(Outcome::Description(_) | Outcome::Subscribed(_) | Outcome::Unsubscribed) => return,
            Err(JobError::Soap(SoapError::Fault {
                code: Some(UpnpCode::INVALID_ARGS),
                ..
            })) if read == RoomRead::Eq(EqType::NightMode) => {
                return self.request_answered(room, now);
            }
            Err(err) => {
                debug!("{room} {read:?} failed: {err}");
                return self.request_failed(room, &err, now);
            }
        };
        self.request_answered(room, now);
        let change = read.change(&args);
        let Some(entry) = self.rooms.get_mut(room) else {
            return;
        };
        entry.absorb(&change, now);
        self.dirty = true;
        let soundbar_alone = entry.topo.satellites.is_empty();
        if read == RoomRead::Eq(EqType::NightMode) && change.night.is_some() && soundbar_alone {
            self.read_room(room, &HOME_THEATRE_READS, Lane::Background);
        }
    }

    pub fn group_read_done(
        &mut self,
        coordinator: &RoomId,
        read: GroupRead,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        let args = match result {
            Ok(Outcome::Args(args)) => args,
            Ok(Outcome::Description(_) | Outcome::Subscribed(_) | Outcome::Unsubscribed) => return,
            Err(err) => {
                debug!("{coordinator} {read:?} failed: {err}");
                return self.request_failed(coordinator, &err, now);
            }
        };
        self.request_answered(coordinator, now);
        let polling = self.events == Events::Polling;
        let Some(group) = self.groups.get_mut(coordinator) else {
            return;
        };
        self.dirty = true;
        match read {
            GroupRead::Volume => {
                if let Some(volume) = args.get("CurrentVolume").and_then(values::volume) {
                    group.report_volume(volume, now);
                }
            }
            GroupRead::Mute => {
                if let Some(mute) = args.get("CurrentMute").and_then(values::flag) {
                    group.report_mute(mute, now);
                }
            }
            GroupRead::Sleep => apply_sleep(group, &args),
            GroupRead::TransportInfo
            | GroupRead::TransportActions
            | GroupRead::MediaInfo
            | GroupRead::PositionInfo
            | GroupRead::TransportSettings
            | GroupRead::Crossfade => {
                let mut change = TransportChange::default();
                for (name, value) in args.iter() {
                    change.apply(name, value);
                }
                let moved = change.state.is_some() && change.state != group.known.state;
                let new_track =
                    change.track_uri.is_some() && change.track_uri != group.known.track_uri;
                group.absorb(change);
                if polling && read == GroupRead::TransportInfo && moved {
                    self.read_group(coordinator, &GroupRead::AFTER_A_MOVE, Lane::Read);
                } else if polling && read == GroupRead::PositionInfo && new_track {
                    self.read_group(coordinator, &[GroupRead::MediaInfo], Lane::Read);
                }
            }
        }
        self.schedule_sleep_reread(now);
    }

    pub fn reread_sleep_timers(&mut self, now: Instant) {
        self.sleep_reread = None;
        let running: Vec<RoomId> = self
            .groups
            .values()
            .filter(|group| group.sleep.is_some())
            .map(|group| group.coordinator.clone())
            .collect();
        for coordinator in running {
            self.read_group(&coordinator, &[GroupRead::Sleep], Lane::Background);
        }
        self.schedule_sleep_reread(now);
    }

    pub fn schedule_sleep_reread(&mut self, now: Instant) {
        let running = self.groups.values().any(|group| group.sleep.is_some());
        self.sleep_reread = match (running, self.sleep_reread) {
            (true, Some(at)) => Some(at),
            (true, None) => Some(now + SLEEP_REREAD),
            (false, _) => None,
        };
    }

    pub fn request_answered(&mut self, room: &RoomId, now: Instant) {
        if !self.rooms.contains_key(room) {
            return;
        }
        self.heard.insert(room.clone(), now);
        if self.reach.answered(room) == Turn::CameBack {
            info!("{room} answers again");
            self.dirty = true;
            self.room_came_back(room);
        }
    }

    pub fn request_failed(&mut self, room: &RoomId, err: &JobError, now: Instant) {
        if !self.rooms.contains_key(room) {
            return;
        }
        match err.http() {
            Some(HttpError::Connect(_) | HttpError::TimedOut | HttpError::Io(_)) => {
                if self.reach.failed(room, now, SystemTime::now()) == Turn::WentDown {
                    info!("{room} is unreachable");
                    self.dirty = true;
                    self.room_went_down(room, now);
                }
            }
            Some(HttpError::Malformed(_) | HttpError::TooLarge) | None => {
                self.request_answered(room, now);
            }
        }
    }

    fn room_went_down(&mut self, room: &RoomId, now: Instant) {
        let others: Vec<RoomId> = self
            .rooms
            .keys()
            .filter(|other| *other != room)
            .cloned()
            .collect();
        self.reach.check(&others, now);
        if self.phase != Phase::Ready {
            return;
        }
        if self.zgt_host.as_ref() == Some(room) {
            self.reconcile_subscriptions();
        }
        if self.reach.all_down(self.rooms.keys()) {
            self.search(Search::AllDown, now);
        }
    }

    fn room_came_back(&mut self, room: &RoomId) {
        self.failed_searches = 0;
        let groups: Vec<RoomId> = self
            .groups
            .get(room)
            .map(|_| room.clone())
            .into_iter()
            .collect();
        self.read_full(std::slice::from_ref(room), &groups);
        let player = room.player().clone();
        let requests = self.subs.resubscribe(|key| key.player == player);
        self.submit_subs(requests);
    }

    pub fn poll_round(&mut self) {
        let reachable: Vec<RoomId> = self
            .order
            .iter()
            .filter(|room| self.reach.reach(room) == Reach::Ok)
            .cloned()
            .collect();
        for room in &reachable {
            self.read_room(
                room,
                &[RoomRead::Volume(Channel::Master), RoomRead::Mute],
                Lane::Read,
            );
            let Some(group) = self.groups.get(room) else {
                continue;
            };
            let playing = matches!(
                group.known.state,
                Some(TransportState::Playing | TransportState::Transitioning)
            );
            let reads: &[GroupRead] = if playing {
                &[
                    GroupRead::TransportInfo,
                    GroupRead::Volume,
                    GroupRead::PositionInfo,
                ]
            } else {
                &[GroupRead::TransportInfo, GroupRead::Volume]
            };
            self.read_group(room, reads, Lane::Read);
        }
        if let Some(addr) = self
            .zgt_candidate()
            .and_then(|room| self.rooms.get(&room))
            .map(|entry| entry.topo.addr)
        {
            self.read_topology(addr);
        }
    }

    pub fn snapshot(&mut self, skip: &BTreeSet<RoomId>) {
        let rooms: Vec<RoomId> = self
            .order
            .iter()
            .filter(|room| !skip.contains(*room) && self.reach.reach(room) == Reach::Ok)
            .cloned()
            .collect();
        let coordinators: Vec<RoomId> = rooms
            .iter()
            .filter(|room| self.groups.contains_key(*room))
            .cloned()
            .collect();
        self.read_full(&rooms, &coordinators);
    }

    pub fn read_full(&mut self, rooms: &[RoomId], coordinators: &[RoomId]) {
        let essential = plans(rooms, coordinators, &GroupRead::ESSENTIAL, |_| {
            RoomRead::ESSENTIAL.to_vec()
        });
        self.read_interleaved(&essential, Lane::Read);
        let extras = plans(rooms, coordinators, &GroupRead::EXTRAS, |room| {
            self.rooms
                .get(room)
                .map_or_else(Vec::new, |entry| room_extras(&entry.topo))
        });
        self.read_interleaved(&extras, Lane::Background);
    }

    /// Asks every room its first question before any its second.
    fn read_interleaved(&mut self, plans: &[RoomPlan], lane: Lane) {
        let longest = plans.iter().map(RoomPlan::len).max().unwrap_or(0);
        for turn in 0..longest {
            for plan in plans {
                if let Some(read) = plan.reads.get(turn) {
                    self.read_room(&plan.room, &[*read], lane);
                } else if let Some(read) = plan.group_reads.get(turn - plan.reads.len()) {
                    self.read_group(&plan.room, &[*read], lane);
                }
            }
        }
    }
}

fn plans(
    rooms: &[RoomId],
    coordinators: &[RoomId],
    group_reads: &'static [GroupRead],
    reads: impl Fn(&RoomId) -> Vec<RoomRead>,
) -> Vec<RoomPlan> {
    let asked = rooms.iter().map(|room| RoomPlan {
        room: room.clone(),
        reads: reads(room),
        group_reads: if coordinators.contains(room) {
            group_reads
        } else {
            &[]
        },
    });
    let only_leading = coordinators
        .iter()
        .filter(|coordinator| !rooms.contains(coordinator))
        .map(|coordinator| RoomPlan {
            room: coordinator.clone(),
            reads: Vec::new(),
            group_reads,
        });
    asked.chain(only_leading).collect()
}

fn apply_sleep(group: &mut GroupEntry, args: &Args) {
    let generation = args
        .get("CurrentSleepTimerGeneration")
        .and_then(|value| value.trim().parse().ok());
    let remaining = match parse_sleep(args.get("RemainingSleepTimerDuration").unwrap_or_default()) {
        Ok(remaining) => remaining,
        Err(err) => return warn!("skipping a sleep timer reading: {err}"),
    };
    group.sleep_generation_read = generation.or(group.sleep_generation_read);
    group.sleep = remaining.map(|remaining| SleepTimer {
        ends_at: SystemTime::now() + remaining,
    });
}
