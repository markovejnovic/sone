use std::convert::Infallible;
use std::net::SocketAddrV4;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, SendError, Sender, bounded, select_biased, unbounded};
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
    Subscribe { service: Service, callback: String },
    Renew { service: Service, sid: String },
    Unsubscribe { service: Service, sid: String },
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

pub const SUBSCRIPTION_TIMEOUT: &str = "Second-1800";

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

    fn discard(&self) -> usize {
        [Lane::Write, Lane::Read, Lane::Background]
            .into_iter()
            .map(|lane| self.lanes.of(lane).try_iter().count())
            .sum()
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
            let name = format!("sonos-io-{n}");
            let worker = thread::Builder::new()
                .name(name)
                .spawn(move || work(&inbox, &msgs, writes))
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

    pub fn discard_queued(&self) -> usize {
        self.queue.inbox.discard()
    }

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
                    action.service.into_str(),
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
        service.into_str(),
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

    #[test]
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
        let order: Vec<JobId> = (0..5).map(|_| queue.inbox.next().unwrap().id).collect();
        assert_eq!(order, vec![4, 1, 3, 0, 2]);
    }

    #[test]
    fn a_closed_queue_refuses_jobs_and_wakes_its_workers() {
        let mut queue = Queue::new();
        let inbox = queue.inbox.clone();
        let waiting = thread::spawn(move || inbox.next().map(|job| job.id));
        queue.close();
        assert_eq!(waiting.join().unwrap(), None);
        assert!(queue.push(job(0, Lane::Write)).is_err());
    }

    #[test]
    fn a_closed_queue_starts_nothing_it_still_holds() {
        let mut queue = Queue::new();
        queue.push(job(0, Lane::Write)).unwrap();
        queue.close();
        assert!(queue.inbox.next().is_none());
    }

    #[test]
    fn discarding_empties_every_lane() {
        let queue = Queue::new();
        for (id, lane) in [(0, Lane::Write), (1, Lane::Read), (2, Lane::Background)] {
            queue.push(job(id, lane)).unwrap();
        }
        assert_eq!((queue.inbox.discard(), queue.inbox.discard()), (3, 0));
    }
}
