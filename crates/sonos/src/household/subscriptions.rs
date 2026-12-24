use std::collections::BTreeMap;
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};

use backon::{BackoffBuilder as _, ExponentialBuilder};

use crate::model::PlayerId;
use crate::wire::services::Service;

const RENEW_AFTER: Duration = Duration::from_mins(25);
const RETRY_AFTER: Duration = Duration::from_secs(60);
const RETRY_MAX: Duration = Duration::from_mins(10);

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SubKey {
    pub player: PlayerId,
    pub service: Service,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubTarget {
    pub addr: SocketAddrV4,
    pub callback: String,
}

pub type Token = u64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubRequest {
    Subscribe {
        key: SubKey,
        target: SubTarget,
        token: Token,
    },
    Renew {
        key: SubKey,
        addr: SocketAddrV4,
        sid: String,
        token: Token,
    },
    Unsubscribe {
        key: SubKey,
        addr: SocketAddrV4,
        sid: String,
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
    Active { sid: String, renew_at: Instant },
    Renewing { sid: String, token: Token },
    Failed { retry_at: Instant },
}

impl SubState {
    const fn sid(&self) -> Option<&String> {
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
    subs: BTreeMap<SubKey, Sub>,
    next_token: Token,
}

impl Subscriptions {
    pub fn reconcile(&mut self, desired: &BTreeMap<SubKey, SubTarget>) -> Vec<SubRequest> {
        let mut requests = Vec::new();
        let stale: Vec<SubKey> = self
            .subs
            .iter()
            .filter(|(key, sub)| desired.get(*key) != Some(&sub.target))
            .map(|(key, _)| key.clone())
            .collect();
        for key in stale {
            let Some(sub) = self.subs.remove(&key) else {
                continue;
            };
            if let Some(sid) = sub.state.sid() {
                requests.push(SubRequest::Unsubscribe {
                    key,
                    addr: sub.target.addr,
                    sid: sid.clone(),
                });
            }
        }
        for (key, target) in desired {
            if self.subs.contains_key(key) {
                continue;
            }
            let token = self.token();
            self.subs.insert(
                key.clone(),
                Sub {
                    target: target.clone(),
                    state: SubState::Subscribing { token },
                    failures: 0,
                },
            );
            requests.push(SubRequest::Subscribe {
                key: key.clone(),
                target: target.clone(),
                token,
            });
        }
        requests
    }

    pub fn subscribed(&mut self, key: &SubKey, token: Token, sid: String, now: Instant) -> Answer {
        let Some(sub) = self.current(key, token) else {
            return Answer::Stale;
        };
        sub.state = SubState::Active {
            sid,
            renew_at: now + RENEW_AFTER,
        };
        sub.failures = 0;
        Answer::Current
    }

    pub fn failed(&mut self, key: &SubKey, token: Token, now: Instant) {
        let Some(sub) = self.current(key, token) else {
            return;
        };
        sub.failures = sub.failures.saturating_add(1);
        sub.state = SubState::Failed {
            retry_at: now + retry_after(sub.failures),
        };
    }

    pub fn renewal_lost(&mut self, key: &SubKey, token: Token) -> Option<SubRequest> {
        let next = self.token();
        let sub = self.current(key, token)?;
        if !matches!(sub.state, SubState::Renewing { .. }) {
            return None;
        }
        sub.state = SubState::Subscribing { token: next };
        Some(SubRequest::Subscribe {
            key: key.clone(),
            target: sub.target.clone(),
            token: next,
        })
    }

    pub fn due(&mut self, now: Instant) -> Vec<SubRequest> {
        let mut requests = Vec::new();
        let mut next = self.next_token;
        for (key, sub) in &mut self.subs {
            match &sub.state {
                SubState::Active { sid, renew_at } if *renew_at <= now => {
                    let (sid, token) = (sid.clone(), next);
                    next += 1;
                    requests.push(SubRequest::Renew {
                        key: key.clone(),
                        addr: sub.target.addr,
                        sid: sid.clone(),
                        token,
                    });
                    sub.state = SubState::Renewing { sid, token };
                }
                SubState::Failed { retry_at } if *retry_at <= now => {
                    let token = next;
                    next += 1;
                    requests.push(SubRequest::Subscribe {
                        key: key.clone(),
                        target: sub.target.clone(),
                        token,
                    });
                    sub.state = SubState::Subscribing { token };
                }
                SubState::Active { .. }
                | SubState::Failed { .. }
                | SubState::Subscribing { .. }
                | SubState::Renewing { .. } => {}
            }
        }
        self.next_token = next;
        requests
    }

    pub fn resubscribe(&mut self, which: impl Fn(&SubKey) -> bool) -> Vec<SubRequest> {
        let mut requests = Vec::new();
        let mut next = self.next_token;
        for (key, sub) in &mut self.subs {
            if !which(key) || sub.state.token().is_some() {
                continue;
            }
            let token = next;
            next += 1;
            sub.state = SubState::Subscribing { token };
            requests.push(SubRequest::Subscribe {
                key: key.clone(),
                target: sub.target.clone(),
                token,
            });
        }
        self.next_token = next;
        requests
    }

    pub fn route(&self, sid: Option<&str>, path: Option<&SubKey>) -> Option<SubKey> {
        if let Some(sid) = sid
            && let Some((key, _)) = self
                .subs
                .iter()
                .find(|(_, sub)| sub.state.sid().is_some_and(|held| held == sid))
        {
            return Some(key.clone());
        }
        let key = path?;
        matches!(self.subs.get(key)?.state, SubState::Subscribing { .. }).then(|| key.clone())
    }

    pub fn drain(&mut self) -> Vec<SubRequest> {
        std::mem::take(&mut self.subs)
            .into_iter()
            .filter_map(|(key, sub)| {
                let sid = sub.state.sid()?.clone();
                Some(SubRequest::Unsubscribe {
                    key,
                    addr: sub.target.addr,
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

    fn current(&mut self, key: &SubKey, token: Token) -> Option<&mut Sub> {
        self.subs
            .get_mut(key)
            .filter(|sub| sub.state.token() == Some(token))
    }

    const fn token(&mut self) -> Token {
        let token = self.next_token;
        self.next_token += 1;
        token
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

    fn key(service: Service) -> SubKey {
        SubKey {
            player: PlayerId::try_new("RINCON_02AABBCC211301400").unwrap(),
            service,
        }
    }

    fn target(port: u16) -> SubTarget {
        SubTarget {
            addr: SocketAddrV4::new([192, 0, 2, 13].into(), port),
            callback: "http://192.0.2.20:3400/RINCON_02AABBCC211301400/RenderingControl".to_owned(),
        }
    }

    fn desired(services: &[Service]) -> BTreeMap<SubKey, SubTarget> {
        services
            .iter()
            .map(|service| (key(*service), target(1400)))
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

    fn active(subs: &mut Subscriptions, service: Service, sid: &str, now: Instant) {
        let token = token_of(&subs.reconcile(&desired(&[service])));
        assert_eq!(
            subs.subscribed(&key(service), token, sid.into(), now),
            Answer::Current
        );
    }

    #[test]
    fn reconcile_subscribes_the_new_and_unsubscribes_the_stale() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        active(&mut subs, Service::AvTransport, "uuid:sid-avt", start);
        let second = subs.reconcile(&desired(&[Service::RenderingControl]));
        assert_eq!(
            second.first(),
            Some(&SubRequest::Unsubscribe {
                key: key(Service::AvTransport),
                addr: target(1400).addr,
                sid: "uuid:sid-avt".into()
            })
        );
        assert!(
            matches!(second.get(1), Some(SubRequest::Subscribe { key: k, .. }) if *k == key(Service::RenderingControl))
        );
    }

    fn calling_back_on(ip: &str) -> SubTarget {
        SubTarget {
            callback: format!("http://{ip}:3400/RINCON_02AABBCC211301400/RenderingControl"),
            ..target(1400)
        }
    }

    #[rstest]
    #[case::player_moved(target(1401))]
    #[case::mac_moved(calling_back_on("198.51.100.23"))]
    fn a_new_target_unsubscribes_the_old_sid_and_subscribes_anew(#[case] new: SubTarget) {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        active(&mut subs, Service::RenderingControl, "uuid:old", start);
        let moved = BTreeMap::from([(key(Service::RenderingControl), new.clone())]);
        let requests = subs.reconcile(&moved);
        assert_eq!(
            requests.first(),
            Some(&SubRequest::Unsubscribe {
                key: key(Service::RenderingControl),
                addr: target(1400).addr,
                sid: "uuid:old".into()
            })
        );
        assert!(
            matches!(requests.get(1), Some(SubRequest::Subscribe { target, .. }) if *target == new),
            "{requests:?}"
        );
    }

    #[test]
    fn an_answer_for_a_dropped_subscribe_is_stale() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        let token = token_of(&subs.reconcile(&desired(&[Service::RenderingControl])));
        assert_eq!(subs.reconcile(&BTreeMap::new()), Vec::new());
        assert_eq!(
            subs.subscribed(
                &key(Service::RenderingControl),
                token,
                "uuid:x".into(),
                start
            ),
            Answer::Stale
        );
    }

    #[test]
    fn renewals_fall_due_at_1500_seconds() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        active(&mut subs, Service::RenderingControl, "uuid:sid", start);
        assert_eq!(subs.due(start + Duration::from_secs(1499)), Vec::new());
        let due = subs.due(start + RENEW_AFTER);
        assert!(
            matches!(due.as_slice(), [SubRequest::Renew { sid, .. }] if sid == "uuid:sid"),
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

    #[test]
    fn a_refused_subscribe_waits_for_its_back_off() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        let mut token = token_of(&subs.reconcile(&desired(&[Service::RenderingControl])));
        let mut now = start;
        for wait in [60, 120, 240] {
            subs.failed(&key(Service::RenderingControl), token, now);
            assert_eq!(
                subs.renewal_lost(&key(Service::RenderingControl), token),
                None
            );
            assert_eq!(subs.due(now + Duration::from_secs(wait - 1)), Vec::new());
            now += Duration::from_secs(wait);
            token = token_of(&subs.due(now));
        }
    }

    #[test]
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
        let fresh = subs.renewal_lost(&key(Service::RenderingControl), token.unwrap_or_default());
        let fresh_token = token_of(fresh.as_slice());
        assert_eq!(
            subs.renewal_lost(&key(Service::RenderingControl), fresh_token),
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
        #[case] sid: Option<&str>,
        #[case] path: Option<Service>,
        #[case] routed: bool,
    ) {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        active(&mut subs, Service::RenderingControl, "uuid:a", start);
        let both = desired(&[Service::RenderingControl, Service::AvTransport]);
        assert_eq!(subs.reconcile(&both).len(), 1, "AVTransport is in flight");
        let route = subs.route(sid, path.map(key).as_ref());
        assert_eq!(route.is_some(), routed, "{route:?}");
    }

    #[test]
    fn drain_unsubscribes_only_what_holds_a_sid() {
        let start = Instant::now();
        let mut subs = Subscriptions::default();
        let requests = subs.reconcile(&desired(&[
            Service::RenderingControl,
            Service::AvTransport,
            Service::ZoneGroupTopology,
        ]));
        let tokens: BTreeMap<SubKey, Token> = requests
            .into_iter()
            .filter_map(|request| match request {
                SubRequest::Subscribe { key, token, .. } => Some((key, token)),
                SubRequest::Renew { .. } | SubRequest::Unsubscribe { .. } => None,
            })
            .collect();
        let rc = key(Service::RenderingControl);
        let avt = key(Service::AvTransport);
        subs.subscribed(&rc, tokens[&rc], "uuid:a".into(), start);
        subs.failed(&avt, tokens[&avt], start);
        assert_eq!(
            subs.drain(),
            vec![SubRequest::Unsubscribe {
                key: rc,
                addr: target(1400).addr,
                sid: "uuid:a".into()
            }]
        );
        assert_eq!(subs.next_deadline(), None);
    }
}
