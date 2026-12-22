//! GENA subscriptions: which exist, where, their SIDs, renewals and retries.
//!
//! The plan is `RenderingControl` per visible room, `AVTransport` and `GroupRenderingControl` per
//! group coordinator, and ZoneGroupTopology once (10 for this household). Each subscription is
//! held at a [`SubTarget`], the player's address and the callback URL; a target that changes (the
//! player moved, the Mac's address changed) makes a new subscription, and the old SID is
//! unsubscribed. Each asks for `Second-1800` and is renewed at 1,500 s. A renewal refused with 412
//! subscribes afresh once; a failed SUBSCRIBE is retried after a minute, doubling up to ten while
//! it keeps failing. The callback URL per (player, service) is stable, so a restart's SUBSCRIBE
//! replaces the stale subscription of the previous run.
//!
//! Every request in flight carries a [`Token`]. An answer whose token is not its key's current one
//! belongs to a subscription dropped or replaced meanwhile ([`Answer::Stale`]); the caller
//! unsubscribes the SID it brought. NOTIFYs are matched to subscriptions by SID
//! ([`Subscriptions::route`]).

use std::collections::BTreeMap;
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};

use crate::model::PlayerId;
use crate::wire::services::Service;

const RENEW_AFTER: Duration = Duration::from_mins(25);
const RETRY_AFTER: Duration = Duration::from_secs(60);
/// The longest wait between retries of a subscription that keeps failing.
const RETRY_MAX: Duration = Duration::from_mins(10);

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SubKey {
    pub player: PlayerId,
    pub service: Service,
}

/// Where a subscription is held and where its events go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubTarget {
    pub addr: SocketAddrV4,
    /// `http://<local ip>:<port>/<uuid>/<service>`.
    pub callback: String,
}

/// Names one SUBSCRIBE or renewal in flight.
pub type Token = u64;

/// A request the actor should hand to the pool.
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

/// Whose a SUBSCRIBE's or renewal's answer is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The key's current request: the SID is recorded.
    Current,
    /// A request whose subscription was dropped or replaced since; nobody holds its SID.
    Stale,
}

#[derive(Debug)]
struct Sub {
    target: SubTarget,
    state: SubState,
    /// Failed attempts in a row, for the back-off.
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
    /// Make the set of subscriptions `desired`: subscribe the new and the moved, unsubscribe the
    /// stale and the moved's old SIDs.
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

    /// A SUBSCRIBE or renewal answered with `sid`.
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

    /// A SUBSCRIBE or renewal failed; a fresh SUBSCRIBE is retried after the back-off.
    pub fn failed(&mut self, key: &SubKey, token: Token, now: Instant) {
        let Some(sub) = self.current(key, token) else {
            return;
        };
        sub.failures = sub.failures.saturating_add(1);
        sub.state = SubState::Failed {
            retry_at: now + retry_after(sub.failures),
        };
    }

    /// A renewal was refused with 412, so the player no longer holds the SID: subscribe afresh
    /// now. Only a renewal; a fresh SUBSCRIBE refused with 412 is [`Self::failed`].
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

    /// Renewals and retries that are due.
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

    /// SUBSCRIBE afresh every subscription `which` selects, as if new; the same callback replaces
    /// each old subscription on the player. Those with a request in flight are left to it.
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

    /// The subscription a NOTIFY belongs to: the one holding its SID, or, while a key's SUBSCRIBE
    /// is unanswered, that key by the callback path (the first NOTIFY can beat the answer).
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

    /// Forget every subscription, returning the unsubscribes for those that hold a SID.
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

/// The wait before the next attempt after `failures` failed ones in a row.
fn retry_after(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(4);
    RETRY_AFTER.saturating_mul(1 << doublings).min(RETRY_MAX)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn key(service: Service) -> SubKey {
        SubKey {
            player: PlayerId::new("RINCON_02AABBCC211301400").unwrap(),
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

    /// The token of the single Subscribe in `requests`.
    #[track_caller]
    fn token_of(requests: &[SubRequest]) -> Token {
        let token = match requests {
            [SubRequest::Subscribe { token, .. }] => Some(*token),
            _ => None,
        };
        assert!(token.is_some(), "expected one Subscribe, got {requests:?}");
        token.unwrap_or_default()
    }

    /// Subscribe `service` and answer it with `sid`.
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

    /// The Mac on a new address (another network, a new lease) calls back somewhere else.
    fn calling_back_on(ip: &str) -> SubTarget {
        SubTarget {
            callback: format!("http://{ip}:3400/RINCON_02AABBCC211301400/RenderingControl"),
            ..target(1400)
        }
    }

    /// A player found at a new address (DHCP, or a rediscovery), or a Mac that calls back on a
    /// new one, must be subscribed afresh with the new target and the old SID dropped, or the
    /// events never arrive again.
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

    /// A SUBSCRIBE whose key the topology dropped while it was in flight leaves a live SID on the
    /// player; its answer is stale so the caller can unsubscribe it.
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

    /// A player that refuses every fresh SUBSCRIBE (412 included) is asked again only after the
    /// back-off, never at once: answering 412 with a new SUBSCRIBE would loop at thousands a
    /// second.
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
