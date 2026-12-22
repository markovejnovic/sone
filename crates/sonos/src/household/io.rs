//! The I/O pool: six workers, each running one blocking request (or a short sequence) at a time.
//!
//! Every response is `Connection: close`, so a worker connects, writes once and reads to the end;
//! six in flight snapshot the household in about 250 ms. A free worker takes the oldest job of the
//! most urgent [`Lane`], so a user's write never waits behind a snapshot, and the reads the first
//! frame needs never wait behind the rest. In dry-run mode the pool refuses any SOAP action that
//! is not a read, whatever the actor asks: the last line of defence for the speakers people are
//! listening to.

use std::collections::VecDeque;
use std::net::SocketAddrV4;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use log::{debug, warn};

use super::{Msg, StartError, Writes};
use crate::wire::actions::Action;
use crate::wire::description::{self, Description, DescriptionError};
use crate::wire::http::{self, HttpError, Timeouts};
use crate::wire::services::Service;
use crate::wire::soap::{self, Args, SoapError};

pub type JobId = u64;

#[derive(Debug)]
pub struct Job {
    pub id: JobId,
    pub addr: SocketAddrV4,
    pub work: Work,
    pub timeouts: Timeouts,
    pub lane: Lane,
}

/// How urgent a job is, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    /// What the user just did, and the UNSUBSCRIBEs of a shutdown.
    Write,
    /// Topology, the reads the screen draws from, subscriptions and probes.
    Read,
    /// The rest of a snapshot, and UNSUBSCRIBEs nobody waits for.
    Background,
}

impl Lane {
    const ALL: [Self; 3] = [Self::Write, Self::Read, Self::Background];

    const fn index(self) -> usize {
        match self {
            Self::Write => 0,
            Self::Read => 1,
            Self::Background => 2,
        }
    }
}

#[derive(Debug)]
pub enum Work {
    /// Run in order, stopping at the first failure; the outcome is the last action's arguments.
    Soap(Vec<Action>),
    Describe,
    Subscribe {
        service: Service,
        callback: String,
    },
    Renew {
        service: Service,
        sid: String,
    },
    Unsubscribe {
        service: Service,
        sid: String,
    },
}

#[derive(Debug)]
pub enum Outcome {
    Args(Args),
    Description(Description),
    Subscribed { sid: String },
    Unsubscribed,
}

#[derive(Debug, thiserror::Error)]
pub enum JobError {
    #[error(transparent)]
    Soap(#[from] SoapError),
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error(transparent)]
    Description(#[from] DescriptionError),
    #[error("{method} answered HTTP {status}")]
    Status { method: &'static str, status: u16 },
    #[error("SUBSCRIBE answered without a SID")]
    NoSid,
    #[error("refused to send {action} in dry-run mode")]
    DryRun { action: &'static str },
}

impl JobError {
    /// The transport-level failure behind this error, if that is what it was.
    pub const fn http(&self) -> Option<&HttpError> {
        match self {
            Self::Soap(SoapError::Http(err)) | Self::Http(err) => Some(err),
            Self::Soap(
                SoapError::Fault { .. } | SoapError::Xml(_) | SoapError::NoResponse { .. },
            )
            | Self::Description(_)
            | Self::Status { .. }
            | Self::NoSid
            | Self::DryRun { .. } => None,
        }
    }
}

/// `TIMEOUT` asked of every subscription; renewed well before it runs out.
pub const SUBSCRIPTION_TIMEOUT: &str = "Second-1800";

/// The jobs not yet taken, one queue per [`Lane`], shared by the actor and the workers.
#[derive(Debug, Default)]
struct Queue {
    state: Mutex<Lanes>,
    ready: Condvar,
}

#[derive(Debug, Default)]
struct Lanes {
    queued: [VecDeque<Job>; 3],
    closed: bool,
}

impl Queue {
    /// The lanes; no thread panics while holding them, so a poisoned lock still holds whole
    /// queues.
    fn lanes(&self) -> MutexGuard<'_, Lanes> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, job: Job) -> Result<(), Job> {
        let mut lanes = self.lanes();
        if lanes.closed {
            return Err(job);
        }
        lanes.queued[job.lane.index()].push_back(job);
        drop(lanes);
        self.ready.notify_one();
        Ok(())
    }

    /// The next job by urgency, waiting for one; `None` once the queue is closed.
    fn pop(&self) -> Option<Job> {
        let mut lanes = self.lanes();
        loop {
            if lanes.closed {
                return None;
            }
            let next = Lane::ALL
                .into_iter()
                .find_map(|lane| lanes.queued[lane.index()].pop_front());
            if next.is_some() {
                return next;
            }
            lanes = self
                .ready
                .wait(lanes)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn discard(&self) -> usize {
        let mut lanes = self.lanes();
        lanes
            .queued
            .iter_mut()
            .map(|lane| lane.drain(..).count())
            .sum()
    }

    fn close(&self) {
        self.lanes().closed = true;
        self.ready.notify_all();
    }
}

#[derive(Debug)]
pub struct Pool {
    queue: Arc<Queue>,
    workers: Vec<JoinHandle<()>>,
}

impl Pool {
    pub const WORKERS: usize = 6;

    pub fn start(writes: Writes, msgs: &flume::Sender<Msg>) -> Result<Self, StartError> {
        let queue = Arc::new(Queue::default());
        let mut workers = Vec::with_capacity(Self::WORKERS);
        for n in 0..Self::WORKERS {
            let queue = Arc::clone(&queue);
            let msgs = msgs.clone();
            let name = format!("sonos-io-{n}");
            let worker = thread::Builder::new()
                .name(name)
                .spawn(move || work(&queue, &msgs, writes))
                .map_err(|source| StartError::Spawn {
                    thread: "sonos-io",
                    source,
                })?;
            workers.push(worker);
        }
        Ok(Self { queue, workers })
    }

    pub fn submit(&self, job: Job) {
        if let Err(job) = self.queue.push(job) {
            warn!(
                "the I/O pool has stopped; dropping a request to {}",
                job.addr
            );
        }
    }

    /// Drop every job no worker has taken yet; their answers never come.
    pub fn discard_queued(&self) -> usize {
        self.queue.discard()
    }

    /// Drop the jobs not yet taken and join the workers that finish by `deadline`.
    ///
    /// A worker still blocked in a request to a dead player is left to its time-out: it holds
    /// only channel ends and exits as soon as the request ends.
    pub fn shutdown(&mut self, deadline: Instant) {
        self.queue.close();
        while self.workers.iter().any(|worker| !worker.is_finished()) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        for worker in self.workers.drain(..) {
            if !worker.is_finished() {
                debug!("leaving an I/O worker to finish its request");
                continue;
            }
            if worker.join().is_err() {
                warn!("an I/O worker panicked");
            }
        }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.shutdown(Instant::now());
    }
}

fn work(queue: &Queue, msgs: &flume::Sender<Msg>, writes: Writes) {
    while let Some(job) = queue.pop() {
        let result = execute(&job, writes);
        if msgs
            .send(Msg::Done {
                job: job.id,
                result,
            })
            .is_err()
        {
            return;
        }
    }
}

fn execute(job: &Job, writes: Writes) -> Result<Outcome, JobError> {
    match &job.work {
        Work::Soap(actions) => {
            let mut last = Args::default();
            for action in actions {
                if writes == Writes::DryRun && !action.is_read() {
                    return Err(JobError::DryRun {
                        action: action.name,
                    });
                }
                let started = Instant::now();
                let result = soap::call(job.addr, action, job.timeouts);
                let outcome = match &result {
                    Ok(_) => "200".to_owned(),
                    Err(err) => err.to_string(),
                };
                debug!(
                    "POST {} {}#{} {} -> {outcome} in {} ms",
                    job.addr,
                    action.service.name(),
                    action.name,
                    action.summary(),
                    started.elapsed().as_millis()
                );
                last = result?;
            }
            Ok(Outcome::Args(last))
        }
        Work::Describe => {
            let response = http::send(job.addr, "GET", description::PATH, &[], "", job.timeouts)?;
            debug!(
                "GET {} {} -> {}",
                job.addr,
                description::PATH,
                response.status
            );
            if response.status != 200 {
                return Err(JobError::Status {
                    method: "GET",
                    status: response.status,
                });
            }
            Ok(Outcome::Description(description::parse(&response.body)?))
        }
        Work::Subscribe { service, callback } => {
            let callback = format!("<{callback}>");
            let headers = [
                ("CALLBACK", callback.as_str()),
                ("NT", "upnp:event"),
                ("TIMEOUT", SUBSCRIPTION_TIMEOUT),
            ];
            let response = gena_request(job, "SUBSCRIBE", *service, &headers)?;
            let sid = response
                .header("SID")
                .filter(|sid| !sid.is_empty())
                .ok_or(JobError::NoSid)?;
            Ok(Outcome::Subscribed {
                sid: sid.to_owned(),
            })
        }
        Work::Renew { service, sid } => {
            let response = gena_request(
                job,
                "SUBSCRIBE",
                *service,
                &[("SID", sid), ("TIMEOUT", SUBSCRIPTION_TIMEOUT)],
            )?;
            let sid = response.header("SID").unwrap_or(sid);
            Ok(Outcome::Subscribed {
                sid: sid.to_owned(),
            })
        }
        Work::Unsubscribe { service, sid } => {
            gena_request(job, "UNSUBSCRIBE", *service, &[("SID", sid)])?;
            Ok(Outcome::Unsubscribed)
        }
    }
}

fn gena_request(
    job: &Job,
    method: &'static str,
    service: Service,
    headers: &[(&str, &str)],
) -> Result<http::Response, JobError> {
    let started = Instant::now();
    let response = http::send(
        job.addr,
        method,
        service.event_path(),
        headers,
        "",
        job.timeouts,
    )?;
    debug!(
        "{method} {} {} -> {} in {} ms",
        job.addr,
        service.name(),
        response.status,
        started.elapsed().as_millis()
    );
    if response.status != 200 {
        return Err(JobError::Status {
            method,
            status: response.status,
        });
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: JobId, lane: Lane) -> Job {
        Job {
            id,
            addr: "127.0.0.1:1400".parse().unwrap(),
            work: Work::Describe,
            timeouts: Timeouts::DEFAULT,
            lane,
        }
    }

    /// A write queued behind a snapshot is taken first, and each lane keeps its order.
    #[test]
    fn workers_take_the_most_urgent_lane_first() {
        let queue = Queue::default();
        for (id, lane) in [
            (0, Lane::Background),
            (1, Lane::Read),
            (2, Lane::Background),
            (3, Lane::Read),
            (4, Lane::Write),
        ] {
            queue.push(job(id, lane)).unwrap();
        }
        let order: Vec<JobId> =
            std::iter::from_fn(|| queue.has_queued().then(|| queue.pop().unwrap().id)).collect();
        assert_eq!(order, vec![4, 1, 3, 0, 2]);
    }

    #[test]
    fn a_closed_queue_refuses_jobs_and_wakes_its_workers() {
        let queue = Arc::new(Queue::default());
        let waiting = {
            let queue = Arc::clone(&queue);
            thread::spawn(move || queue.pop().map(|job| job.id))
        };
        queue.close();
        assert_eq!(waiting.join().unwrap(), None);
        assert!(queue.push(job(0, Lane::Write)).is_err());
    }

    impl Queue {
        fn has_queued(&self) -> bool {
            self.lanes().queued.iter().any(|lane| !lane.is_empty())
        }
    }
}
