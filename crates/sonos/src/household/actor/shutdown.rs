//! Leaving the players with nothing to send to.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use log::{debug, warn};

use super::{Actor, Purpose};
use crate::household::Msg;
use crate::household::io::{Lane, Work};
use crate::household::subscriptions::SubRequest;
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
        if discarded > 0 {
            debug!("dropped {discarded} queued requests to shut down");
        }
        let mut waiting = BTreeSet::new();
        for request in self.subs.drain() {
            let SubRequest::Unsubscribe { topic, addr, sid } = request else {
                continue;
            };
            let work = Work::Unsubscribe {
                service: topic.service,
                sid,
            };
            let purpose = Purpose::Unsubscribe { topic };
            waiting.insert(self.submit_with(addr, work, purpose, SHUTDOWN_TIMEOUTS, Lane::Write));
        }
        let sent = waiting.len();
        while !waiting.is_empty() {
            match inbox.recv_deadline(deadline) {
                Ok(Msg::Done { job, result }) => {
                    if waiting.remove(&job)
                        && let Err(err) = result
                    {
                        debug!("UNSUBSCRIBE failed: {err}");
                    }
                }
                Ok(Msg::Command(_) | Msg::Notify(_) | Msg::Found { .. } | Msg::Shutdown) => {}
                Err(_) => break,
            }
        }
        if waiting.is_empty() {
            debug!(
                "unsubscribed {sent} in {} ms",
                started.elapsed().as_millis()
            );
        } else {
            warn!(
                "{} of {sent} UNSUBSCRIBEs did not finish within {SHUTDOWN_BUDGET:?}",
                waiting.len()
            );
        }
        self.pool.shutdown(deadline);
    }
}
