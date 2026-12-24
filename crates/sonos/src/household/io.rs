use std::convert::Infallible;
use std::net::SocketAddrV4;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, SendError, Sender, bounded, select_biased, unbounded};
use derive_more::Display;
use log::{debug, warn};
use ureq::http::StatusCode;

use super::{Msg, StartError, Writes};
use crate::wire::actions::{Access, Action};
use crate::wire::description::{self, Description, DescriptionError};
use crate::wire::events::{Callback, Sid};
use crate::wire::http::{self, HttpError, Method, Request, Timeouts};
use crate::wire::services::Service;
use crate::wire::soap::{self, Args, SoapError};

#[derive(Clone, Copy, Debug, Default, Display, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JobId(u64);

impl JobId {
    /// Hands this one out and moves on to the next.
    pub const fn advance(&mut self) -> Self {
        let id = *self;
        self.0 = self.0.wrapping_add(1);
        id
    }
}

#[derive(Debug)]
pub struct Job {
    pub id: JobId,
    pub addr: SocketAddrV4,
    pub work: Work,
    pub timeouts: Timeouts,
    pub lane: Lane,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Write,
    Read,
    Background,
}

#[derive(Debug)]
pub enum Work {
    Soap(Vec<Action>),
    Describe,
    Subscribe(Callback),
    Renew { service: Service, sid: Sid },
    Unsubscribe { service: Service, sid: Sid },
}

#[derive(Debug)]
pub enum Outcome {
    Args(Args),
    Description(Description),
    Subscribed(Sid),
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
    #[error("{method} answered {status}")]
    Status { method: Method, status: StatusCode },
    #[error("SUBSCRIBE answered without a SID")]
    NoSid,
    #[error("refused to send {action} in dry-run mode")]
    DryRun { action: &'static str },
}

impl JobError {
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

const SUBSCRIPTION_TIMEOUT: &str = "Second-1800";
const STOP_POLL: Duration = Duration::from_millis(5);
const THREAD: &str = "sonos-io";

#[derive(Debug)]
struct Lanes<T> {
    write: T,
    read: T,
    background: T,
}

impl<T> Lanes<T> {
    const fn of(&self, lane: Lane) -> &T {
        match lane {
            Lane::Write => &self.write,
            Lane::Read => &self.read,
            Lane::Background => &self.background,
        }
    }
}

#[derive(Clone, Debug)]
struct Inbox {
    closed: Receiver<Infallible>,
    lanes: Arc<Lanes<Receiver<Job>>>,
}

impl Inbox {
    fn next(&self) -> Option<Job> {
        select_biased! {
            recv(self.closed) -> _ => None,
            recv(self.lanes.write) -> job => job.ok(),
            recv(self.lanes.read) -> job => job.ok(),
            recv(self.lanes.background) -> job => job.ok(),
        }
    }

    fn discard(&self) -> Vec<JobId> {
        [Lane::Write, Lane::Read, Lane::Background]
            .into_iter()
            .flat_map(|lane| self.lanes.of(lane).try_iter())
            .map(|job| job.id)
            .collect()
    }
}

#[derive(Debug)]
struct Queue {
    /// Dropping this tells every worker to stop, whatever is still queued.
    open: Option<Sender<Infallible>>,
    lanes: Lanes<Sender<Job>>,
    inbox: Inbox,
}

impl Queue {
    fn new() -> Self {
        let (open, closed) = bounded(0);
        let (write, writes) = unbounded();
        let (read, reads) = unbounded();
        let (background, backgrounds) = unbounded();
        Self {
            open: Some(open),
            lanes: Lanes {
                write,
                read,
                background,
            },
            inbox: Inbox {
                closed,
                lanes: Arc::new(Lanes {
                    write: writes,
                    read: reads,
                    background: backgrounds,
                }),
            },
        }
    }

    fn push(&self, job: Job) -> Result<(), Job> {
        if self.open.is_none() {
            return Err(job);
        }
        self.lanes
            .of(job.lane)
            .send(job)
            .map_err(|SendError(job)| job)
    }

    fn close(&mut self) {
        self.open = None;
    }
}

#[derive(Debug)]
pub struct Pool {
    queue: Queue,
    workers: Vec<JoinHandle<()>>,
}

impl Pool {
    pub const WORKERS: usize = 6;

    pub fn start(writes: Writes, msgs: &flume::Sender<Msg>) -> Result<Self, StartError> {
        let queue = Queue::new();
        let mut workers = Vec::with_capacity(Self::WORKERS);
        for n in 0..Self::WORKERS {
            let inbox = queue.inbox.clone();
            let msgs = msgs.clone();
            let name = format!("{THREAD}-{n}");
            let worker = thread::Builder::new()
                .name(name)
                .spawn(move || work(&inbox, &msgs, writes))
                .map_err(|source| StartError::Spawn {
                    thread: THREAD,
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

    pub fn discard_queued(&self) -> Vec<JobId> {
        self.queue.inbox.discard()
    }

    pub fn shutdown(&mut self, deadline: Instant) {
        self.queue.close();
        while self.workers.iter().any(|worker| !worker.is_finished()) && Instant::now() < deadline {
            thread::sleep(STOP_POLL);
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

fn work(inbox: &Inbox, msgs: &flume::Sender<Msg>, writes: Writes) {
    while let Some(job) = inbox.next() {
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
        Work::Soap(actions) => call_all(job, actions, writes),
        Work::Describe => describe(job),
        Work::Subscribe(callback) => subscribe(job, callback),
        Work::Renew { service, sid } => renew(job, *service, sid),
        Work::Unsubscribe { service, sid } => {
            let headers = [("SID", sid.as_str())];
            gena_request(job, Method::Unsubscribe, *service, &headers)?;
            Ok(Outcome::Unsubscribed)
        }
    }
}

/// Answers with what the last of `actions` returned.
fn call_all(job: &Job, actions: &[Action], writes: Writes) -> Result<Outcome, JobError> {
    let mut last = Args::default();
    for action in actions {
        if writes == Writes::DryRun && action.access == Access::Write {
            return Err(JobError::DryRun {
                action: action.name,
            });
        }
        let started = Instant::now();
        let result = soap::call(job.addr, action, job.timeouts);
        let outcome = match &result {
            Ok(_) => StatusCode::OK.to_string(),
            Err(err) => err.to_string(),
        };
        debug!(
            "POST {} {}#{} {} -> {outcome} in {} ms",
            job.addr,
            action.service,
            action.name,
            action.summary(),
            started.elapsed().as_millis()
        );
        last = result?;
    }
    Ok(Outcome::Args(last))
}

fn describe(job: &Job) -> Result<Outcome, JobError> {
    let request = Request::get(description::PATH);
    let response = http::send(job.addr, request, job.timeouts)?;
    debug!(
        "GET {} {} -> {}",
        job.addr,
        description::PATH,
        response.status
    );
    let response = accepted(request.method, response)?;
    Ok(Outcome::Description(description::parse(&response.body)?))
}

fn subscribe(job: &Job, callback: &Callback) -> Result<Outcome, JobError> {
    let service = callback.topic.service;
    let callback = format!("<{callback}>");
    let headers = [
        ("CALLBACK", callback.as_str()),
        ("NT", "upnp:event"),
        ("TIMEOUT", SUBSCRIPTION_TIMEOUT),
    ];
    let response = gena_request(job, Method::Subscribe, service, &headers)?;
    sid_in(&response)
        .map(Outcome::Subscribed)
        .ok_or(JobError::NoSid)
}

fn renew(job: &Job, service: Service, sid: &Sid) -> Result<Outcome, JobError> {
    let headers = [("SID", sid.as_str()), ("TIMEOUT", SUBSCRIPTION_TIMEOUT)];
    let response = gena_request(job, Method::Subscribe, service, &headers)?;
    let sid = sid_in(&response).unwrap_or_else(|| sid.clone());
    Ok(Outcome::Subscribed(sid))
}

fn sid_in(response: &http::Response) -> Option<Sid> {
    Sid::try_new(response.header("SID")?).ok()
}

fn gena_request(
    job: &Job,
    method: Method,
    service: Service,
    headers: &[(&str, &str)],
) -> Result<http::Response, JobError> {
    let started = Instant::now();
    let request = Request {
        method,
        path: service.event_path(),
        headers,
        body: "",
    };
    let response = http::send(job.addr, request, job.timeouts)?;
    debug!(
        "{method} {} {service} -> {} in {} ms",
        job.addr,
        response.status,
        started.elapsed().as_millis()
    );
    accepted(method, response)
}

fn accepted(method: Method, response: http::Response) -> Result<http::Response, JobError> {
    match response.status {
        StatusCode::OK => Ok(response),
        status => Err(JobError::Status { method, status }),
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn job(id: u64, lane: Lane) -> Job {
        Job {
            id: JobId(id),
            addr: "127.0.0.1:1400".parse().unwrap(),
            work: Work::Describe,
            timeouts: Timeouts::DEFAULT,
            lane,
        }
    }

    #[rstest]
    fn workers_take_the_most_urgent_lane_first() {
        let queue = Queue::new();
        for (id, lane) in [
            (0, Lane::Background),
            (1, Lane::Read),
            (2, Lane::Background),
            (3, Lane::Read),
            (4, Lane::Write),
        ] {
            queue.push(job(id, lane)).unwrap();
        }
        let order: Vec<u64> = (0..5).map(|_| queue.inbox.next().unwrap().id.0).collect();
        assert_eq!(order, vec![4, 1, 3, 0, 2]);
    }

    #[rstest]
    fn a_closed_queue_refuses_jobs_and_wakes_its_workers() {
        let mut queue = Queue::new();
        let inbox = queue.inbox.clone();
        let waiting = thread::spawn(move || inbox.next().map(|job| job.id));
        queue.close();
        assert_eq!(waiting.join().unwrap(), None);
        assert!(queue.push(job(0, Lane::Write)).is_err());
    }

    #[rstest]
    fn a_closed_queue_starts_nothing_it_still_holds() {
        let mut queue = Queue::new();
        queue.push(job(0, Lane::Write)).unwrap();
        queue.close();
        assert!(queue.inbox.next().is_none());
    }

    #[rstest]
    fn discarding_empties_every_lane() {
        let queue = Queue::new();
        for (id, lane) in [(0, Lane::Write), (1, Lane::Read), (2, Lane::Background)] {
            queue.push(job(id, lane)).unwrap();
        }
        assert_eq!(queue.inbox.discard().len(), 3);
        assert_eq!(queue.inbox.discard(), []);
    }
}
