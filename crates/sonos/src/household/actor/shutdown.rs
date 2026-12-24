//! Leaving the players with nothing to send to.

use std::collections::BTreeSet;
use std::net::SocketAddrV4;
use std::time::{Duration, Instant};

use log::{debug, warn};

use super::{Actor, Purpose};
use crate::household::Msg;
use crate::household::io::{JobId, Lane, Outcome, Work};
use crate::household::subscriptions::SubRequest;
use crate::wire::events::{Sid, Topic};
use crate::wire::http::Timeouts;

const SHUTDOWN_BUDGET: Duration = Duration::from_millis(500);
const SHUTDOWN_TIMEOUTS: Timeouts = Timeouts {
    connect: Duration::from_millis(200),
    io: Duration::from_millis(250),
};

impl Actor {
    pub fn shutdown(mut self, inbox: &flume::Receiver<Msg>) {
        let started = Instant::now();
        let deadline = started + SHUTDOWN_BUDGET;
        self.discovery = None;
        let discarded = self.pool.discard_queued();
        if !discarded.is_empty() {
            debug!("dropped {} queued requests to shut down", discarded.len());
        }
        for job in &discarded {
            self.jobs.remove(job);
        }
        // A player may be answering a SUBSCRIBE still, with a SID that `drain` cannot know.
        let mut waiting: BTreeSet<JobId> = self
            .jobs
            .iter()
            .filter(|(_, purpose)| matches!(purpose, Purpose::Subscribe { .. }))
            .map(|(job, _)| *job)
            .collect();
        for request in self.subs.drain() {
            let SubRequest::Unsubscribe { topic, addr, sid } = request else {
                continue;
            };
            waiting.insert(self.unsubscribe(topic, addr, sid));
        }
        while !waiting.is_empty() {
            match inbox.recv_deadline(deadline) {
                Ok(Msg::Done { job, result }) => {
                    if !waiting.remove(&job) {
                        continue;
                    }
                    match (result, self.jobs.remove(&job)) {
                        (
                            Ok(Outcome::Subscribed(sid)),
                            Some(Purpose::Subscribe { topic, addr, .. }),
                        ) => {
                            waiting.insert(self.unsubscribe(topic, addr, sid));
                        }
                        (Ok(_), _) => {}
                        (Err(err), _) => debug!("a last request failed: {err}"),
                    }
                }
                Ok(Msg::Command(_) | Msg::Notify(_) | Msg::Found { .. } | Msg::Shutdown) => {}
                Err(_) => break,
            }
        }
        if waiting.is_empty() {
            debug!("unsubscribed in {} ms", started.elapsed().as_millis());
        } else {
            warn!(
                "{} last requests did not finish within {SHUTDOWN_BUDGET:?}",
                waiting.len()
            );
        }
        self.pool.shutdown(deadline);
    }

    fn unsubscribe(&mut self, topic: Topic, addr: SocketAddrV4, sid: Sid) -> JobId {
        let work = Work::Unsubscribe {
            service: topic.service,
            sid,
        };
        let purpose = Purpose::Unsubscribe { topic };
        self.submit_with(addr, work, purpose, SHUTDOWN_TIMEOUTS, Lane::Write)
    }
}
