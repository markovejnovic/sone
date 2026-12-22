//! Commands into writes, writes into SOAP actions, and what a finished write confirms.
//!
//! Each control of each player has one [`Slot`](crate::slot::Slot): room controls go to the
//! room's visible player, group-scoped ones (group volume and mute, transport, play mode,
//! crossfade, sleep) to the coordinator, joins and leaves to the room that moves. The table is
//! architecture.md section 4.5. A write that succeeds updates the confirmed state at once, so a
//! household without events does not snap back until the next poll; in dry-run mode nothing is
//! sent and nothing confirmed.
//! GROUP ALL and UNGROUP ALL report their notice once the topology shows every change ([`Bulk`]),
//! never before: membership is never optimistic.

use std::collections::BTreeSet;
use std::net::SocketAddrV4;
use std::time::{Instant, SystemTime};

use log::{info, warn};

use super::Writes;
use super::actor::{Actor, Purpose, Search};
use super::io::{JobError, Lane, Outcome, Work};
use super::state::GroupRead;
use crate::command::{
    Change, Command, ControlKey, Eq, Fault, Notice, SleepSet, SurroundTarget, Target, Update,
};
use crate::model::{MembershipChange, PlayMode, PlayerId, RoomId, Tone, Volume};
use crate::plan::{TransportAction, balance_channels, pause_all, transport_action};
use crate::slot::{Coalesce, Ready};
use crate::wire::actions::{self, Action, Channel, EqType};
use crate::wire::http::HttpError;
use crate::wire::lastchange::RenderingChange;
use crate::wire::soap::{Args, SoapError};

/// One pending change of one control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Write {
    Volume(Change<Volume>),
    GroupVolume(Change<Volume>),
    Mute(bool),
    GroupMute(bool),
    Bass(Tone),
    Treble(Tone),
    Balance(Tone),
    Loudness(bool),
    Eq(Eq),
    PlayMode(PlayMode),
    Crossfade(bool),
    Sleep(SleepSet),
    Transport(TransportAction),
    Join { coordinator: PlayerId },
    Leave,
}

impl Coalesce for Write {
    fn coalesce(self, later: Self) -> Self {
        match (self, later) {
            (Self::Volume(pending), Self::Volume(later)) => Self::Volume(pending.coalesce(later)),
            (Self::GroupVolume(pending), Self::GroupVolume(later)) => {
                Self::GroupVolume(pending.coalesce(later))
            }
            (Self::Sleep(SleepSet::For(base)), Self::Sleep(SleepSet::Extend(more))) => {
                Self::Sleep(SleepSet::For(base.saturating_add(more)))
            }
            (Self::Sleep(SleepSet::Extend(base)), Self::Sleep(SleepSet::Extend(more))) => {
                Self::Sleep(SleepSet::Extend(base.saturating_add(more)))
            }
            (_, later) => later,
        }
    }
}

/// A GROUP ALL or UNGROUP ALL whose changes are not all in the topology yet.
#[derive(Debug)]
pub struct Bulk {
    kind: BulkKind,
    /// The rooms joining or leaving.
    rooms: BTreeSet<RoomId>,
    /// A change failed; its fault said so, and no notice follows.
    failed: bool,
}

#[derive(Debug)]
enum BulkKind {
    /// Joining the group `leader` is in.
    GroupAll {
        leader: RoomId,
    },
    UngroupAll,
}

/// The fault a failed write reports.
pub const fn fault_of(err: &JobError) -> Fault {
    match err {
        JobError::Soap(SoapError::Fault { status, code }) => Fault::Refused {
            code: match code {
                Some(code) => *code,
                None => *status,
            },
        },
        JobError::Status { status, .. } => Fault::Refused { code: *status },
        JobError::Soap(SoapError::Http(HttpError::Connect(_)))
        | JobError::Http(HttpError::Connect(_)) => Fault::Unreachable,
        JobError::DryRun { .. } => Fault::NotApplied,
        JobError::Soap(
            SoapError::Http(
                HttpError::TimedOut
                | HttpError::Io(_)
                | HttpError::Malformed(_)
                | HttpError::TooLarge,
            )
            | SoapError::Xml(_)
            | SoapError::NoResponse { .. },
        )
        | JobError::Http(
            HttpError::TimedOut | HttpError::Io(_) | HttpError::Malformed(_) | HttpError::TooLarge,
        )
        | JobError::Description(_)
        | JobError::NoSid => Fault::TimedOut,
    }
}

/// The player took the write but answered with a body we could not read.
const fn is_unreadable_success(err: &JobError) -> bool {
    matches!(
        err,
        JobError::Soap(SoapError::Xml(_) | SoapError::NoResponse { .. })
    )
}

impl Actor {
    pub fn command(&mut self, command: Command, now: Instant) {
        match command {
            Command::Transport { room, op } => {
                let Some(coordinator) = self.coordinator_of(&room) else {
                    return unknown(&room);
                };
                let transport = self
                    .groups
                    .get(&coordinator)
                    .and_then(super::state::GroupEntry::transport);
                let key = ControlKey::Transport(coordinator);
                match transport.and_then(|transport| transport_action(op, &transport)) {
                    Some(action) => self.push(key, Write::Transport(action)),
                    None => self.fault(key, Fault::NotApplied),
                }
            }
            Command::Volume {
                target: Target::Room(room),
                change,
            } => self.push_room(room, ControlKey::Volume, Write::Volume(change)),
            Command::Volume {
                target: Target::Group(room),
                change,
            } => {
                self.push_group(&room, ControlKey::GroupVolume, Write::GroupVolume(change));
            }
            Command::Mute {
                target: Target::Room(room),
                on,
            } => self.push_room(room, ControlKey::Mute, Write::Mute(on)),
            Command::Mute {
                target: Target::Group(room),
                on,
            } => self.push_group(&room, ControlKey::GroupMute, Write::GroupMute(on)),
            Command::GroupVolumeDragStart { room } => {
                let Some(coordinator) = self.coordinator_of(&room) else {
                    return unknown(&room);
                };
                self.drag_snapshot.insert(coordinator);
            }
            Command::Bass { room, value } => {
                self.push_room(room, ControlKey::Bass, Write::Bass(value));
            }
            Command::Treble { room, value } => {
                self.push_room(room, ControlKey::Treble, Write::Treble(value));
            }
            Command::Balance { room, value } => {
                self.push_room(room, ControlKey::Balance, Write::Balance(value));
            }
            Command::Loudness { room, on } => {
                self.push_room(room, ControlKey::Loudness, Write::Loudness(on));
            }
            Command::Eq { room, eq } => {
                let key = match eq {
                    Eq::Night(_) => ControlKey::Night,
                    Eq::Speech(_) => ControlKey::Speech,
                    Eq::Surround(_) => ControlKey::Surround,
                    Eq::SurroundLevel(..) => ControlKey::SurroundLevel,
                    Eq::Sub(_) => ControlKey::Sub,
                    Eq::SubGain(_) => ControlKey::SubGain,
                };
                self.push_room(room, key, Write::Eq(eq));
            }
            Command::PlayMode { room, mode } => {
                self.push_group(&room, ControlKey::PlayMode, Write::PlayMode(mode));
            }
            Command::Crossfade { room, on } => {
                self.push_group(&room, ControlKey::Crossfade, Write::Crossfade(on));
            }
            Command::Sleep { room, set } => {
                self.push_group(&room, ControlKey::Sleep, Write::Sleep(set));
            }
            Command::Join { room, to } => self.join(room, &to, now),
            Command::Leave { room } => self.leave(room, now),
            Command::GroupAll { to } => self.group_all(&to, now),
            Command::UngroupAll => self.ungroup_all(now),
            Command::PauseAll => self.pause_all(),
            Command::Rediscover => self.search(Search::Asked, now),
            Command::Resync => self.recheck(Search::Resync, now),
            Command::Activity(activity) => self.set_activity(activity, now),
        }
    }

    fn push_room(&mut self, room: RoomId, key: fn(RoomId) -> ControlKey, write: Write) {
        if !self.rooms.contains_key(&room) {
            return unknown(&room);
        }
        self.push(key(room), write);
    }

    fn push_group(&mut self, room: &RoomId, key: fn(RoomId) -> ControlKey, write: Write) {
        let Some(coordinator) = self.coordinator_of(room) else {
            return unknown(room);
        };
        self.push(key(coordinator), write);
    }

    fn push(&mut self, key: ControlKey, write: Write) {
        self.slots.entry(key).or_default().push(write);
        self.dirty = true;
    }

    fn fault(&self, control: ControlKey, fault: Fault) {
        let room = control.room().clone();
        self.emit(Update::Fault {
            control,
            room,
            fault,
        });
    }

    fn join(&mut self, room: RoomId, to: &RoomId, now: Instant) {
        let (Some(mine), Some(theirs)) = (self.coordinator_of(&room), self.coordinator_of(to))
        else {
            return unknown(&room);
        };
        if mine == theirs {
            return;
        }
        self.membership.start(
            room.clone(),
            MembershipChange::Joining { to: to.clone() },
            now,
        );
        self.push(
            ControlKey::Membership(room),
            Write::Join {
                coordinator: theirs.player().clone(),
            },
        );
    }

    fn leave(&mut self, room: RoomId, now: Instant) {
        if !self.rooms.contains_key(&room) {
            return unknown(&room);
        }
        if self.is_alone(&room) {
            return;
        }
        self.membership
            .start(room.clone(), MembershipChange::Leaving, now);
        self.push(ControlKey::Membership(room), Write::Leave);
    }

    fn group_all(&mut self, to: &RoomId, now: Instant) {
        let Some(leader) = self.coordinator_of(to) else {
            return unknown(to);
        };
        let joining: Vec<RoomId> = self
            .order
            .iter()
            .filter(|room| self.coordinator_of(room).as_ref() != Some(&leader))
            .cloned()
            .collect();
        for room in &joining {
            self.join(room.clone(), to, now);
        }
        self.start_bulk(BulkKind::GroupAll { leader: to.clone() }, joining);
    }

    fn ungroup_all(&mut self, now: Instant) {
        let leaving: Vec<RoomId> = self
            .groups
            .values()
            .filter(|group| group.members.len() > 1)
            .flat_map(|group| {
                group
                    .members
                    .iter()
                    .filter(|member| **member != group.coordinator)
                    .cloned()
            })
            .collect();
        for room in &leaving {
            self.leave(room.clone(), now);
        }
        if leaving.is_empty() {
            return;
        }
        self.start_bulk(BulkKind::UngroupAll, leaving);
    }

    /// Wait for the topology to show the changes to `rooms` (those that went out) before the
    /// notice; with none to wait for, a GROUP ALL is already true and says so.
    fn start_bulk(&mut self, kind: BulkKind, rooms: Vec<RoomId>) {
        let rooms: BTreeSet<RoomId> = rooms
            .into_iter()
            .filter(|room| self.membership.is_pending(room))
            .collect();
        self.bulk = Some(Bulk {
            kind,
            rooms,
            failed: false,
        });
        self.settle_bulk();
    }

    /// A join or leave of `room` failed or timed out.
    pub fn bulk_failed(&mut self, room: &RoomId) {
        if let Some(bulk) = &mut self.bulk
            && bulk.rooms.contains(room)
        {
            bulk.failed = true;
        }
    }

    /// Send the bulk's notice once none of its changes is pending, unless one failed.
    pub fn settle_bulk(&mut self) {
        let Some(bulk) = &self.bulk else {
            return;
        };
        if bulk
            .rooms
            .iter()
            .any(|room| self.membership.is_pending(room))
        {
            return;
        }
        let Some(bulk) = self.bulk.take() else {
            return;
        };
        if bulk.failed {
            return;
        }
        let notice = match bulk.kind {
            BulkKind::GroupAll { leader } => {
                let rooms = self
                    .coordinator_of(&leader)
                    .and_then(|coordinator| self.groups.get(&coordinator))
                    .map_or(1, |group| group.members.len());
                Notice::Grouped { rooms }
            }
            BulkKind::UngroupAll => Notice::Ungrouped,
        };
        self.emit(Update::Notice(notice));
    }

    fn pause_all(&mut self) {
        let groups: Vec<_> = self.state_groups();
        let plan = pause_all(&groups, |room| {
            self.rooms.get(room).map(|entry| entry.topo.name.as_str())
        });
        for (coordinator, action) in plan.writes {
            self.push(ControlKey::Transport(coordinator), Write::Transport(action));
        }
        self.emit(Update::Notice(Notice::PausedAll {
            paused: plan.paused,
            skipped: plan.skipped,
        }));
    }

    /// Hand every slot that may send to the pool (or, in dry-run mode, to the log).
    pub fn pump(&mut self, now: Instant) {
        self.slot_wake = None;
        let keys: Vec<ControlKey> = self.slots.keys().cloned().collect();
        for key in keys {
            let Some(slot) = self.slots.get_mut(&key) else {
                continue;
            };
            match slot.ready(now) {
                Ready::Send(write) => self.send_write(key, write),
                Ready::Wait(at) => {
                    self.slot_wake = Some(self.slot_wake.map_or(at, |wake| wake.min(at)));
                }
                Ready::Idle => {}
            }
        }
    }

    fn send_write(&mut self, key: ControlKey, write: Write) {
        let target = self
            .rooms
            .get(key.room())
            .map(|entry| (entry.topo.addr, entry.topo.name.clone()));
        let Some((addr, name)) = target else {
            warn!(
                "dropping a write for {}, which left the topology",
                key.room()
            );
            self.complete_slot(&key);
            return;
        };
        let actions = self.write_actions(&key, &write);
        if self.config.writes == Writes::DryRun {
            for action in &actions {
                let summary = action.summary();
                let value = if summary.is_empty() {
                    String::new()
                } else {
                    format!(" {summary}")
                };
                info!("dry-run: {} {name}{value}", action.name);
            }
            self.complete_slot(&key);
            self.dirty = true;
            return;
        }
        let purpose = Purpose::Write { key, write, addr };
        self.submit(addr, Work::Soap(actions), purpose, Lane::Write);
    }

    fn complete_slot(&mut self, key: &ControlKey) {
        if let Some(slot) = self.slots.get_mut(key) {
            slot.complete();
        }
    }

    fn write_actions(&mut self, key: &ControlKey, write: &Write) -> Vec<Action> {
        match write {
            Write::Volume(Change::Set(volume)) => {
                vec![actions::set_volume(Channel::Master, *volume)]
            }
            Write::Volume(Change::Step(by)) => vec![actions::set_relative_volume(*by)],
            Write::GroupVolume(Change::Set(volume)) => {
                if self.drag_snapshot.remove(key.room()) {
                    vec![
                        actions::snapshot_group_volume(),
                        actions::set_group_volume(*volume),
                    ]
                } else {
                    vec![actions::set_group_volume(*volume)]
                }
            }
            Write::GroupVolume(Change::Step(by)) => vec![actions::set_relative_group_volume(*by)],
            Write::Mute(on) => vec![actions::set_mute(*on)],
            Write::GroupMute(on) => vec![actions::set_group_mute(*on)],
            Write::Bass(tone) => vec![actions::set_bass(*tone)],
            Write::Treble(tone) => vec![actions::set_treble(*tone)],
            Write::Balance(balance) => {
                let (lf, rf) = balance_channels(*balance);
                vec![
                    actions::set_volume(Channel::Lf, lf),
                    actions::set_volume(Channel::Rf, rf),
                ]
            }
            Write::Loudness(on) => vec![actions::set_loudness(*on)],
            Write::Eq(eq) => vec![eq_action(*eq)],
            Write::PlayMode(mode) => vec![actions::set_play_mode(*mode)],
            Write::Crossfade(on) => vec![actions::set_crossfade_mode(*on)],
            Write::Sleep(set) => {
                let duration = match set {
                    SleepSet::For(duration) => Some(*duration),
                    SleepSet::Extend(more) => {
                        Some(self.sleep_remaining(key.room()).saturating_add(*more))
                    }
                    SleepSet::Off => None,
                };
                vec![actions::configure_sleep_timer(duration)]
            }
            Write::Transport(action) => vec![actions::transport(*action)],
            Write::Join { coordinator } => vec![actions::join(coordinator)],
            Write::Leave => vec![actions::leave()],
        }
    }

    fn sleep_remaining(&self, coordinator: &RoomId) -> std::time::Duration {
        self.groups
            .get(coordinator)
            .and_then(|group| group.sleep)
            .and_then(|timer| timer.ends_at.duration_since(SystemTime::now()).ok())
            .unwrap_or_default()
    }

    /// A write's request to `addr` finished. Only an answer from the room's current address says
    /// anything about the room.
    pub fn write_done(
        &mut self,
        key: ControlKey,
        write: &Write,
        addr: SocketAddrV4,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        self.complete_slot(&key);
        self.dirty = true;
        let room = key.room().clone();
        let here = self.is_at(&room, addr);
        let args = match result {
            Ok(Outcome::Args(args)) => args,
            Ok(Outcome::Description(_) | Outcome::Subscribed { .. } | Outcome::Unsubscribed) => {
                Args::default()
            }
            Err(err) if is_unreadable_success(&err) => {
                warn!("{room} took a write but its answer was unreadable: {err}");
                Args::default()
            }
            Err(err) => {
                warn!("write to {room} failed: {err}");
                if here {
                    self.request_failed(&room, &err, now);
                }
                if matches!(key, ControlKey::Membership(_)) && self.membership.cancel(&room) {
                    self.bulk_failed(&room);
                    self.settle_bulk();
                }
                return self.fault(key, fault_of(&err));
            }
        };
        if !here {
            return;
        }
        self.request_answered(&room, now);
        self.confirm(&key, write, &args, now);
    }

    /// Fold a write the player took into the confirmed state, where it waits for its echo.
    fn confirm(&mut self, key: &ControlKey, write: &Write, args: &Args, now: Instant) {
        let room = key.room().clone();
        let new_volume = args.get("NewVolume").and_then(crate::wire::values::volume);
        if let Some(entry) = self.rooms.get_mut(&room) {
            entry.wrote(&room_change(write, new_volume), now);
        }
        if let Some(group) = self.groups.get_mut(&room) {
            match write {
                Write::GroupVolume(Change::Set(volume)) => group.wrote_volume(*volume, now),
                Write::GroupVolume(Change::Step(_)) => {
                    if let Some(volume) = new_volume {
                        group.wrote_volume(volume, now);
                    }
                }
                Write::GroupMute(on) => group.wrote_mute(*on, now),
                Write::PlayMode(mode) => group.known.play_mode = Some(*mode),
                Write::Crossfade(on) => group.known.crossfade = Some(*on),
                Write::Volume(_)
                | Write::Mute(_)
                | Write::Bass(_)
                | Write::Treble(_)
                | Write::Balance(_)
                | Write::Loudness(_)
                | Write::Eq(_)
                | Write::Sleep(_)
                | Write::Transport(_)
                | Write::Join { .. }
                | Write::Leave => {}
            }
        }
        match write {
            Write::Sleep(_) => self.read_group(&room, &[GroupRead::Sleep], Lane::Read),
            Write::Transport(_) => self.read_group(
                &room,
                &[GroupRead::TransportInfo, GroupRead::TransportActions],
                Lane::Read,
            ),
            Write::Join { .. } | Write::Leave => self.read_topology_unless_live(&room),
            Write::Volume(_)
            | Write::GroupVolume(_)
            | Write::Mute(_)
            | Write::GroupMute(_)
            | Write::Bass(_)
            | Write::Treble(_)
            | Write::Balance(_)
            | Write::Loudness(_)
            | Write::Eq(_)
            | Write::PlayMode(_)
            | Write::Crossfade(_) => {}
        }
    }
}

/// The room values `write` sets, `new_volume` for a step; empty for group-scoped writes.
fn room_change(write: &Write, new_volume: Option<Volume>) -> RenderingChange {
    let none = RenderingChange::default();
    match write {
        Write::Volume(Change::Set(volume)) => RenderingChange {
            volume: Some(*volume),
            ..none
        },
        Write::Volume(Change::Step(_)) => RenderingChange {
            volume: new_volume,
            ..none
        },
        Write::Mute(on) => RenderingChange {
            mute: Some(*on),
            ..none
        },
        Write::Bass(tone) => RenderingChange {
            bass: Some(*tone),
            ..none
        },
        Write::Treble(tone) => RenderingChange {
            treble: Some(*tone),
            ..none
        },
        Write::Balance(balance) => {
            let (lf, rf) = balance_channels(*balance);
            RenderingChange {
                volume_lf: Some(lf),
                volume_rf: Some(rf),
                ..none
            }
        }
        Write::Loudness(on) => RenderingChange {
            loudness: Some(*on),
            ..none
        },
        Write::Eq(Eq::Night(on)) => RenderingChange {
            night: Some(*on),
            ..none
        },
        Write::Eq(Eq::Speech(on)) => RenderingChange {
            speech: Some(*on),
            ..none
        },
        Write::Eq(Eq::Surround(on)) => RenderingChange {
            surround: Some(*on),
            ..none
        },
        Write::Eq(Eq::SurroundLevel(SurroundTarget::Tv, level)) => RenderingChange {
            surround_tv: Some(*level),
            ..none
        },
        Write::Eq(Eq::SurroundLevel(SurroundTarget::Music, level)) => RenderingChange {
            surround_music: Some(*level),
            ..none
        },
        Write::Eq(Eq::Sub(on)) => RenderingChange {
            sub_on: Some(*on),
            ..none
        },
        Write::Eq(Eq::SubGain(level)) => RenderingChange {
            sub_gain: Some(*level),
            ..none
        },
        Write::GroupVolume(_)
        | Write::GroupMute(_)
        | Write::PlayMode(_)
        | Write::Crossfade(_)
        | Write::Sleep(_)
        | Write::Transport(_)
        | Write::Join { .. }
        | Write::Leave => none,
    }
}

fn unknown(room: &RoomId) {
    warn!("dropping a command for {room}, which is not a room in the topology");
}

fn eq_action(eq: Eq) -> Action {
    match eq {
        Eq::Night(on) => actions::set_eq_flag(EqType::NightMode, on),
        Eq::Speech(on) => actions::set_eq_flag(EqType::DialogLevel, on),
        Eq::Surround(on) => actions::set_eq_flag(EqType::SurroundEnable, on),
        Eq::SurroundLevel(SurroundTarget::Tv, level) => {
            actions::set_eq_level(EqType::SurroundLevel, level)
        }
        Eq::SurroundLevel(SurroundTarget::Music, level) => {
            actions::set_eq_level(EqType::MusicSurroundLevel, level)
        }
        Eq::Sub(on) => actions::set_eq_flag(EqType::SubEnable, on),
        Eq::SubGain(level) => actions::set_eq_level(EqType::SubGain, level),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rstest::rstest;

    use super::*;

    fn set(v: u8) -> Write {
        Write::Volume(Change::Set(Volume::new(v).unwrap()))
    }

    #[rstest]
    #[case::volume_steps_add(
        Write::Volume(Change::Step(2)),
        Write::Volume(Change::Step(3)),
        Write::Volume(Change::Step(5))
    )]
    #[case::volume_set_then_step(set(40), Write::Volume(Change::Step(-2)), set(38))]
    #[case::toggle_latest_wins(Write::Mute(true), Write::Mute(false), Write::Mute(false))]
    #[case::sleep_extends_add(
        Write::Sleep(SleepSet::Extend(Duration::from_mins(15))),
        Write::Sleep(SleepSet::Extend(Duration::from_mins(15))),
        Write::Sleep(SleepSet::Extend(Duration::from_mins(30)))
    )]
    #[case::sleep_extend_adds_to_a_preset(
        Write::Sleep(SleepSet::For(Duration::from_mins(30))),
        Write::Sleep(SleepSet::Extend(Duration::from_mins(15))),
        Write::Sleep(SleepSet::For(Duration::from_mins(45)))
    )]
    #[case::sleep_off_wins(
        Write::Sleep(SleepSet::Extend(Duration::from_mins(15))),
        Write::Sleep(SleepSet::Off),
        Write::Sleep(SleepSet::Off)
    )]
    fn writes_coalesce(#[case] pending: Write, #[case] later: Write, #[case] merged: Write) {
        assert_eq!(pending.coalesce(later), merged);
    }

    #[rstest]
    #[case::crossfade_on_spotify(JobError::Soap(SoapError::Fault { status: 500, code: Some(712) }), Fault::Refused { code: 712 })]
    #[case::empty_fault_body(JobError::Soap(SoapError::Fault { status: 500, code: None }), Fault::Refused { code: 500 })]
    #[case::refused_connection(
        JobError::Soap(SoapError::Http(HttpError::Connect(std::io::ErrorKind::ConnectionRefused.into()))),
        Fault::Unreachable
    )]
    #[case::timed_out(JobError::Soap(SoapError::Http(HttpError::TimedOut)), Fault::TimedOut)]
    fn faults_map_from_errors(#[case] err: JobError, #[case] fault: Fault) {
        assert_eq!(fault_of(&err), fault);
    }
}
