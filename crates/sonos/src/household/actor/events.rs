//! Hearing of changes from the players themselves.

use std::collections::{BTreeMap, BTreeSet};
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};

use log::{debug, info, warn};
use ureq::http::StatusCode;

use super::{Actor, Purpose};
use crate::household::gena::Notification;
use crate::household::io::{JobError, Lane, Outcome, Work};
use crate::household::state::GroupRead;
use crate::household::subscriptions::{Answer, SubRequest, SubTarget, Token};
use crate::model::{Events, Reach, RoomId};
use crate::wire::events::Topic;
use crate::wire::http::Timeouts;
use crate::wire::lastchange::{self, RenderingChange, TransportChange};
use crate::wire::services::Service;
use crate::wire::{topology, values};

const NOTIFY_WAIT: Duration = Duration::from_secs(3);
const BEST_EFFORT: Timeouts = Timeouts {
    connect: Duration::from_millis(300),
    io: Duration::from_secs(1),
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubKind {
    Fresh,
    Renewal,
}

impl Actor {
    pub fn give_up_on_events(&mut self, now: Instant) {
        self.notify_deadline = None;
        info!("no NOTIFY within {NOTIFY_WAIT:?} of subscribing; polling instead");
        self.start_polling(now);
    }

    fn start_polling(&mut self, now: Instant) {
        self.events = Events::Polling;
        self.poll.start(self.activity, now);
        self.dirty = true;
    }

    pub fn resync(&mut self, read: &BTreeSet<RoomId>) {
        self.events = Events::Starting;
        self.notify_deadline = None;
        self.poll.stop();
        self.dirty = true;
        self.reconcile_subscriptions();
        self.resubscribe_reachable();
        self.snapshot(read);
    }

    pub fn resubscribe_reachable(&mut self) {
        let reach = &self.reach;
        let requests = self
            .subs
            .resubscribe(|topic| reach.reach(&RoomId::new(topic.player.clone())) == Reach::Ok);
        self.submit_subs(requests);
    }

    pub fn zgt_candidate(&self) -> Option<RoomId> {
        let reachable =
            |room: &RoomId| self.rooms.contains_key(room) && self.reach.reach(room) == Reach::Ok;
        let present = |room: &RoomId| self.rooms.contains_key(room);
        self.zgt_host
            .clone()
            .filter(|host| reachable(host))
            .or_else(|| self.order.iter().find(|room| reachable(room)).cloned())
            .or_else(|| self.zgt_host.clone().filter(|host| present(host)))
            .or_else(|| self.order.first().cloned())
    }

    pub fn reconcile_subscriptions(&mut self) {
        let Some(ip) = self.local_ip else {
            let requests = self.subs.reconcile(&BTreeMap::new());
            self.submit_subs(requests);
            if self.events == Events::Starting {
                self.start_polling(Instant::now());
            }
            return;
        };
        let host = self.zgt_candidate();
        if host != self.zgt_host
            && let Some(host) = &host
        {
            info!("ZoneGroupTopology events now come from {host}");
        }
        self.zgt_host = host;
        let listener = SocketAddrV4::new(ip, self.gena.port());
        let mut desired = BTreeMap::new();
        let mut want = |room: &RoomId, service: Service, player: SocketAddrV4| {
            let topic = Topic {
                player: room.player().clone(),
                service,
            };
            desired.insert(topic, SubTarget { player, listener });
        };
        for (room, entry) in &self.rooms {
            want(room, Service::RenderingControl, entry.topo.addr);
        }
        for coordinator in self.groups.keys() {
            let Some(entry) = self.rooms.get(coordinator) else {
                continue;
            };
            want(coordinator, Service::AvTransport, entry.topo.addr);
            want(coordinator, Service::GroupRenderingControl, entry.topo.addr);
        }
        if let Some(host) = &self.zgt_host
            && let Some(entry) = self.rooms.get(host)
        {
            want(host, Service::ZoneGroupTopology, entry.topo.addr);
        }
        let requests = self.subs.reconcile(&desired);
        self.submit_subs(requests);
    }

    pub fn submit_subs(&mut self, requests: Vec<SubRequest>) {
        for request in requests {
            match request {
                SubRequest::Subscribe {
                    addr,
                    callback,
                    token,
                } => {
                    let purpose = Purpose::Subscribe {
                        topic: callback.topic.clone(),
                        token,
                        addr,
                    };
                    self.submit(addr, Work::Subscribe(callback), purpose, Lane::Read);
                }
                SubRequest::Renew {
                    topic,
                    addr,
                    sid,
                    token,
                } => {
                    let work = Work::Renew {
                        service: topic.service,
                        sid,
                    };
                    let purpose = Purpose::Renew { topic, token, addr };
                    self.submit(addr, work, purpose, Lane::Read);
                }
                SubRequest::Unsubscribe { topic, addr, sid } => {
                    let work = Work::Unsubscribe {
                        service: topic.service,
                        sid,
                    };
                    let purpose = Purpose::Unsubscribe { topic };
                    self.submit_with(addr, work, purpose, BEST_EFFORT, Lane::Background);
                }
            }
        }
    }

    pub fn subscribe_done(
        &mut self,
        topic: &Topic,
        token: Token,
        addr: SocketAddrV4,
        kind: SubKind,
        result: Result<Outcome, JobError>,
        now: Instant,
    ) {
        if self.events == Events::Starting && self.notify_deadline.is_none() {
            self.notify_deadline = Some(now + NOTIFY_WAIT);
        }
        let room = RoomId::new(topic.player.clone());
        let here = self.is_at(&room, addr);
        let Topic { player, service } = topic;
        match result {
            Ok(Outcome::Subscribed(sid)) => {
                if here {
                    self.request_answered(&room, now);
                }
                let answer = self.subs.subscribed(topic, token, sid.clone(), now);
                if answer == Answer::Current {
                    return debug!("subscribed {player} {service} as {sid}");
                }
                if kind == SubKind::Fresh {
                    debug!("unsubscribing {player} {service} {sid}, which nobody holds any more");
                    let stale = SubRequest::Unsubscribe {
                        topic: topic.clone(),
                        addr,
                        sid,
                    };
                    self.submit_subs(vec![stale]);
                }
            }
            Ok(Outcome::Args(_) | Outcome::Description(_) | Outcome::Unsubscribed) => {}
            Err(JobError::Status {
                status: StatusCode::PRECONDITION_FAILED,
                ..
            }) if kind == SubKind::Renewal => {
                if here {
                    self.request_answered(&room, now);
                }
                if let Some(request) = self.subs.renewal_lost(topic, token) {
                    info!("{player} lost the {service} subscription; subscribing afresh");
                    self.submit_subs(vec![request]);
                }
            }
            Err(err) => {
                warn!("SUBSCRIBE {player} {service} failed: {err}");
                self.subs.failed(topic, token, now);
                if here {
                    self.request_failed(&room, &err, now);
                }
            }
        }
    }

    pub fn notify(&mut self, notification: &Notification, now: Instant) {
        let named = notification.path.parse().ok();
        let Some(topic) = self.subs.route(notification.sid.as_ref(), named.as_ref()) else {
            debug!(
                "dropping a NOTIFY for {:?} from SID {:?}, which is not a subscription of ours",
                notification.path, notification.sid
            );
            return;
        };
        if self.events != Events::Live {
            info!("events are live");
            self.events = Events::Live;
            self.notify_deadline = None;
            self.poll.stop();
            self.dirty = true;
        }
        debug!(
            "NOTIFY {} {} seq {:?}",
            topic.player, topic.service, notification.seq
        );
        let room = RoomId::new(topic.player);
        self.request_answered(&room, now);
        match topic.service {
            Service::RenderingControl => self.rendering_event(&room, &notification.body, now),
            Service::AvTransport => self.transport_event(&room, &notification.body, now),
            Service::GroupRenderingControl => {
                self.group_rendering_event(&room, &notification.body, now);
            }
            Service::ZoneGroupTopology => self.topology_event(&notification.body, now),
        }
    }

    fn rendering_event(&mut self, room: &RoomId, body: &str, now: Instant) {
        let vars = match lastchange::parse_last_change(body) {
            Ok(vars) => vars,
            Err(err) => return warn!("skipping a RenderingControl event from {room}: {err}"),
        };
        let Some(entry) = self.rooms.get_mut(room) else {
            return;
        };
        entry.absorb(&RenderingChange::from_vars(&vars), now);
        self.dirty = true;
    }

    fn transport_event(&mut self, coordinator: &RoomId, body: &str, now: Instant) {
        let vars = match lastchange::parse_last_change(body) {
            Ok(vars) => vars,
            Err(err) => return warn!("skipping an AVTransport event from {coordinator}: {err}"),
        };
        let Some(group) = self.groups.get_mut(coordinator) else {
            return;
        };
        let change = TransportChange::from_vars(&vars);
        let new_timer = change
            .sleep_generation
            .is_some_and(|generation| Some(generation) != group.sleep_generation_read);
        group.absorb(change);
        self.dirty = true;
        if new_timer {
            self.read_group(coordinator, &[GroupRead::Sleep], Lane::Read);
        }
        self.schedule_sleep_reread(now);
    }

    fn group_rendering_event(&mut self, coordinator: &RoomId, body: &str, now: Instant) {
        let properties = match lastchange::parse_properties(body) {
            Ok(properties) => properties,
            Err(err) => {
                return warn!("skipping a GroupRenderingControl event from {coordinator}: {err}");
            }
        };
        let Some(group) = self.groups.get_mut(coordinator) else {
            return;
        };
        for (name, value) in properties {
            match name.as_str() {
                "GroupVolume" => {
                    if let Some(volume) = values::volume(&value) {
                        group.report_volume(volume, now);
                    }
                }
                "GroupMute" => {
                    if let Some(mute) = values::flag(&value) {
                        group.report_mute(mute, now);
                    }
                }
                // Whether the group's volume is fixed, which Sone does not show.
                _ => {}
            }
        }
        self.dirty = true;
    }

    fn topology_event(&mut self, body: &str, now: Instant) {
        let properties = match lastchange::parse_properties(body) {
            Ok(properties) => properties,
            Err(err) => return warn!("skipping a ZoneGroupTopology event: {err}"),
        };
        let Some((_, state)) = properties.iter().find(|(name, _)| name == "ZoneGroupState") else {
            return;
        };
        match topology::parse(state) {
            Ok(topology) => {
                self.apply_topology(topology, now);
            }
            Err(err) => warn!("skipping a ZoneGroupTopology event: {err}"),
        }
    }
}
