use std::collections::BTreeMap;
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};

use backon::{BackoffBuilder as _, ExponentialBuilder};

use crate::wire::events::{Callback, Sid, Topic};

const RENEW_AFTER: Duration = Duration::from_mins(25);
const RETRY_AFTER: Duration = Duration::from_secs(60);
const RETRY_MAX: Duration = Duration::from_mins(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubTarget {
    /// Where the player is.
    pub player: SocketAddrV4,
    /// Where Sone hears events, as that player sees it.
    pub listener: SocketAddrV4,
}

/// Ties an answer to the request that asked for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Token(u64);

impl Token {
    /// Hands this one out and moves on to the next.
    const fn advance(&mut self) -> Self {
        let token = *self;
        self.0 += 1;
        token
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubRequest {
    Subscribe {
        addr: SocketAddrV4,
        callback: Callback,
        token: Token,
    },
    Renew {
        topic: Topic,
        addr: SocketAddrV4,
        sid: Sid,
        token: Token,
    },
    Unsubscribe {
        topic: Topic,
        addr: SocketAddrV4,
        sid: Sid,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Current,
    Stale,
}

#[derive(Debug)]
struct Sub {
    target: SubTarget,
    state: SubState,
    failures: u32,
}

#[derive(Debug)]
enum SubState {
    Subscribing { token: Token },
    Active { sid: Sid, renew_at: Instant },
    Renewing { sid: Sid, token: Token },
    Failed { retry_at: Instant },
}

impl SubState {
    const fn sid(&self) -> Option<&Sid> {
        match self {
            Self::Active { sid, .. } | Self::Renewing { sid, .. } => Some(sid),
            Self::Subscribing { .. } | Self::Failed { .. } => None,
        }
    }

    const fn token(&self) -> Option<Token> {
        match self {
            Self::Subscribing { token } | Self::Renewing { token, .. } => Some(*token),
            Self::Active { .. } | Self::Failed { .. } => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct Subscriptions {
    subs: BTreeMap<Topic, Sub>,
    next_token: Token,
}

impl Subscriptions {
    pub fn reconcile(&mut self, desired: &BTreeMap<Topic, SubTarget>) -> Vec<SubRequest> {
        let mut requests = Vec::new();
        let stale: Vec<Topic> = self
            .subs
            .iter()
            .filter(|(topic, sub)| desired.get(*topic) != Some(&sub.target))
            .map(|(topic, _)| topic.clone())
            .collect();
        for topic in stale {
            let Some(sub) = self.subs.remove(&topic) else {
                continue;
            };
            if let Some(sid) = sub.state.sid() {
                requests.push(SubRequest::Unsubscribe {
                    topic,
                    addr: sub.target.player,
                    sid: sid.clone(),
                });
            }
        }
        for (topic, target) in desired {
            if self.subs.contains_key(topic) {
                continue;
            }
            let token = self.next_token.advance();
            self.subs.insert(
                topic.clone(),
                Sub {
                    target: *target,
                    state: SubState::Subscribing { token },
                    failures: 0,
                },
            );
            requests.push(subscribe(topic, *target, token));
        }
        requests
    }

    pub fn subscribed(&mut self, topic: &Topic, token: Token, sid: Sid, now: Instant) -> Answer {
        let Some(sub) = self.current(topic, token) else {
            return Answer::Stale;
        };
        sub.state = SubState::Active {
            sid,
            renew_at: now + RENEW_AFTER,
        };
        sub.failures = 0;
        Answer::Current
    }

    pub fn failed(&mut self, topic: &Topic, token: Token, now: Instant) {
        let Some(sub) = self.current(topic, token) else {
            return;
        };
        sub.failures = sub.failures.saturating_add(1);
        sub.state = SubState::Failed {
            retry_at: now + retry_after(sub.failures),
        };
    }

    pub fn renewal_lost(&mut self, topic: &Topic, token: Token) -> Option<SubRequest> {
        let next = self.next_token.advance();
        let sub = self.current(topic, token)?;
        if !matches!(sub.state, SubState::Renewing { .. }) {
            return None;
        }
        sub.state = SubState::Subscribing { token: next };
        Some(subscribe(topic, sub.target, next))
    }

    pub fn due(&mut self, now: Instant) -> Vec<SubRequest> {
        let mut requests = Vec::new();
        for (topic, sub) in &mut self.subs {
            match &sub.state {
                SubState::Active { sid, renew_at } if *renew_at <= now => {
                    let (sid, token) = (sid.clone(), self.next_token.advance());
                    requests.push(SubRequest::Renew {
                        topic: topic.clone(),
                        addr: sub.target.player,
                        sid: sid.clone(),
                        token,
                    });
                    sub.state = SubState::Renewing { sid, token };
                }
                SubState::Failed { retry_at } if *retry_at <= now => {
                    let token = self.next_token.advance();
                    requests.push(subscribe(topic, sub.target, token));
                    sub.state = SubState::Subscribing { token };
                }
                SubState::Active { .. }
                | SubState::Failed { .. }
                | SubState::Subscribing { .. }
                | SubState::Renewing { .. } => {}
            }
        }
        requests
    }

    pub fn resubscribe(&mut self, which: impl Fn(&Topic) -> bool) -> Vec<SubRequest> {
        let mut requests = Vec::new();
        for (topic, sub) in &mut self.subs {
            if !which(topic) || sub.state.token().is_some() {
                continue;
            }
            let token = self.next_token.advance();
            sub.state = SubState::Subscribing { token };
            requests.push(subscribe(topic, sub.target, token));
        }
        requests
    }

    pub fn route(&self, sid: Option<&Sid>, path: Option<&Topic>) -> Option<Topic> {
        if let Some(sid) = sid
            && let Some((topic, _)) = self
                .subs
                .iter()
                .find(|(_, sub)| sub.state.sid() == Some(sid))
        {
            return Some(topic.clone());
        }
        let topic = path?;
        matches!(self.subs.get(topic)?.state, SubState::Subscribing { .. }).then(|| topic.clone())
    }

    pub fn drain(&mut self) -> Vec<SubRequest> {
        std::mem::take(&mut self.subs)
            .into_iter()
            .filter_map(|(topic, sub)| {
                let sid = sub.state.sid()?.clone();
                Some(SubRequest::Unsubscribe {
                    topic,
                    addr: sub.target.player,
                    sid,
                })
            })
            .collect()
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.subs
            .values()
            .filter_map(|sub| match sub.state {
                SubState::Active { renew_at, .. } => Some(renew_at),
                SubState::Failed { retry_at } => Some(retry_at),
                SubState::Subscribing { .. } | SubState::Renewing { .. } => None,
            })
            .min()
    }

    fn current(&mut self, topic: &Topic, token: Token) -> Option<&mut Sub> {
        self.subs
            .get_mut(topic)
            .filter(|sub| sub.state.token() == Some(token))
    }
}

fn subscribe(topic: &Topic, target: SubTarget, token: Token) -> SubRequest {
    SubRequest::Subscribe {
        addr: target.player,
        callback: Callback {
            listener: target.listener,
            topic: topic.clone(),
        },
        token,
    }
}

fn retry_after(failures: u32) -> Duration {
    let retries = usize::try_from(failures.saturating_sub(1)).unwrap_or(usize::MAX);
    ExponentialBuilder::new()
        .with_min_delay(RETRY_AFTER)
        .with_max_delay(RETRY_MAX)
        .with_factor(2.)
        .without_max_times()
        .build()
        .nth(retries)
        .unwrap_or(RETRY_MAX)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::model::PlayerId;
    use crate::wire::services::Service;

    fn topic(service: Service) -> Topic {
        Topic {
            player: PlayerId::try_new("RINCON_02AABBCC211301400").unwrap(),
            service,
        }
    }

    fn sid(sid: &str) -> Sid {
        Sid::try_new(sid).unwrap()
    }

    fn target(port: u16) -> SubTarget {
        SubTarget {
            player: SocketAddrV4::new([192, 0, 2, 13].into(), port),
            listener: SocketAddrV4::new([192, 0, 2, 20].into(), 3400),
        }
    }

    fn desired(services: &[Service]) -> BTreeMap<Topic, SubTarget> {
        services
            .iter()
            .map(|service| (topic(*service), target(1400)))
            .collect()
    }

    #[track_caller]
    fn token_of(requests: &[SubRequest]) -> Token {
        let token = match requests {
            [SubRequest::Subscribe { token, .. }] => Some(*token),
            _ => None,
        };
        assert!(token.is_some(), "expected one Subscribe, got {requests:?}");
        token.unwrap_or_default()
    }

    fn active(subs: &mut Subscriptions, service: Service, held: &str, now: Instant) {
        let token = token_of(&subs.reconcile(&desired(&[service])));
        assert_eq!(
            subs.subscribed(&topic(service), token, sid(held), now),
            Answer::Current
        );
    }

    #[rstest]
    fn reconcile_subscribes_the_new_and_unsubscribes_the_stale() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        active(&mut subs, Service::AvTransport, "uuid:sid-avt", start);
        let second = subs.reconcile(&desired(&[Service::RenderingControl]));
        assert_eq!(
            second.first(),
            Some(&SubRequest::Unsubscribe {
                topic: topic(Service::AvTransport),
                addr: target(1400).player,
                sid: sid("uuid:sid-avt")
            })
        );
        assert!(
            matches!(second.get(1), Some(SubRequest::Subscribe { callback, .. }) if callback.topic == topic(Service::RenderingControl))
        );
    }

    fn calling_back_on(ip: [u8; 4]) -> SubTarget {
        SubTarget {
            listener: SocketAddrV4::new(ip.into(), 3400),
            ..target(1400)
        }
    }

    #[rstest]
    #[case::player_moved(target(1401))]
    #[case::mac_moved(calling_back_on([198, 51, 100, 23]))]
    fn a_new_target_unsubscribes_the_old_sid_and_subscribes_anew(#[case] new: SubTarget) {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        active(&mut subs, Service::RenderingControl, "uuid:old", start);
        let moved = BTreeMap::from([(topic(Service::RenderingControl), new)]);
        let requests = subs.reconcile(&moved);
        assert_eq!(
            requests.first(),
            Some(&SubRequest::Unsubscribe {
                topic: topic(Service::RenderingControl),
                addr: target(1400).player,
                sid: sid("uuid:old")
            })
        );
        assert!(
            matches!(
                requests.get(1),
                Some(SubRequest::Subscribe { addr, callback, .. })
                    if *addr == new.player && callback.listener == new.listener
            ),
            "{requests:?}"
        );
    }

    #[rstest]
    fn an_answer_for_a_dropped_subscribe_is_stale() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        let token = token_of(&subs.reconcile(&desired(&[Service::RenderingControl])));
        assert_eq!(subs.reconcile(&BTreeMap::new()), Vec::new());
        assert_eq!(
            subs.subscribed(
                &topic(Service::RenderingControl),
                token,
                sid("uuid:x"),
                start
            ),
            Answer::Stale
        );
    }

    #[rstest]
    fn renewals_fall_due_at_1500_seconds() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        active(&mut subs, Service::RenderingControl, "uuid:sid", start);
        assert_eq!(subs.due(start + Duration::from_secs(1499)), Vec::new());
        let due = subs.due(start + RENEW_AFTER);
        assert!(
            matches!(due.as_slice(), [SubRequest::Renew { sid, .. }] if sid.as_str() == "uuid:sid"),
            "{due:?}"
        );
        assert_eq!(
            subs.drain().len(),
            1,
            "a renewing subscription still holds its SID"
        );
    }

    #[rstest]
    #[case::first(1, 60)]
    #[case::second(2, 120)]
    #[case::third(3, 240)]
    #[case::fourth(4, 480)]
    #[case::capped(5, 600)]
    #[case::stays_capped(40, 600)]
    fn retries_back_off_to_ten_minutes(#[case] failures: u32, #[case] wait_s: u64) {
        assert_eq!(retry_after(failures), Duration::from_secs(wait_s));
    }

    #[rstest]
    fn a_refused_subscribe_waits_for_its_back_off() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        let mut token = token_of(&subs.reconcile(&desired(&[Service::RenderingControl])));
        let mut now = start;
        for wait in [60, 120, 240] {
            subs.failed(&topic(Service::RenderingControl), token, now);
            assert_eq!(
                subs.renewal_lost(&topic(Service::RenderingControl), token),
                None
            );
            assert_eq!(subs.due(now + Duration::from_secs(wait - 1)), Vec::new());
            now += Duration::from_secs(wait);
            token = token_of(&subs.due(now));
        }
    }

    #[rstest]
    fn a_lost_renewal_subscribes_afresh_once() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        active(&mut subs, Service::RenderingControl, "uuid:sid", start);
        let renew = subs.due(start + RENEW_AFTER);
        let token = match renew.as_slice() {
            [SubRequest::Renew { token, .. }] => Some(*token),
            _ => None,
        };
        assert!(token.is_some(), "expected a renewal, got {renew:?}");
        let fresh = subs.renewal_lost(&topic(Service::RenderingControl), token.unwrap_or_default());
        let fresh_token = token_of(fresh.as_slice());
        assert_eq!(
            subs.renewal_lost(&topic(Service::RenderingControl), fresh_token),
            None,
            "a fresh SUBSCRIBE refused with 412 is a failure, not another renewal"
        );
    }

    #[rstest]
    #[case::by_sid(Some("uuid:a"), None, true)]
    #[case::sid_beats_a_wrong_path(Some("uuid:a"), Some(Service::AvTransport), true)]
    #[case::unknown_sid(Some("uuid:orphan"), Some(Service::RenderingControl), false)]
    #[case::path_while_subscribing(Some("uuid:new"), Some(Service::AvTransport), true)]
    #[case::no_sid_no_path(None, None, false)]
    fn notifies_are_routed_by_sid(
        #[case] named: Option<&str>,
        #[case] path: Option<Service>,
        #[case] routed: bool,
    ) {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        active(&mut subs, Service::RenderingControl, "uuid:a", start);
        let both = desired(&[Service::RenderingControl, Service::AvTransport]);
        assert_eq!(subs.reconcile(&both).len(), 1, "AVTransport is in flight");
        let route = subs.route(named.map(sid).as_ref(), path.map(topic).as_ref());
        assert_eq!(route.is_some(), routed, "{route:?}");
    }

    #[rstest]
    fn drain_unsubscribes_only_what_holds_a_sid() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        let requests = subs.reconcile(&desired(&[
            Service::RenderingControl,
            Service::AvTransport,
            Service::ZoneGroupTopology,
        ]));
        let tokens: BTreeMap<Topic, Token> = requests
            .into_iter()
            .filter_map(|request| match request {
                SubRequest::Subscribe {
                    callback, token, ..
                } => Some((callback.topic, token)),
                SubRequest::Renew { .. } | SubRequest::Unsubscribe { .. } => None,
            })
            .collect();
        let rc = topic(Service::RenderingControl);
        let avt = topic(Service::AvTransport);
        subs.subscribed(&rc, tokens[&rc], sid("uuid:a"), start);
        subs.failed(&avt, tokens[&avt], start);
        assert_eq!(
            subs.drain(),
            vec![SubRequest::Unsubscribe {
                topic: rc,
                addr: target(1400).player,
                sid: sid("uuid:a")
            }]
        );
        assert_eq!(subs.next_deadline(), None);
    }
}
