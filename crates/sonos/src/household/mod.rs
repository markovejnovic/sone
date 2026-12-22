//! The live household: the actor thread, its I/O pool, the GENA listener and mDNS discovery.
//!
//! The actor owns all household state and every timer. Its loop is a `recv_timeout` to the next
//! deadline on one channel ([`Msg`]) that carries UI commands, I/O completions, NOTIFY bodies and
//! discovered players; it drains the channel before acting, so a burst of events costs one
//! [`Update::State`]. Six I/O workers each run one blocking request at a time, writes first. The
//! GENA thread blocks in `accept()` and forwards NOTIFYs. A Bonjour browse runs from start (or a
//! rediscovery) until a topology arrives, its replies on a dispatch queue rather than a thread.
//!
//! Every thread is owned: [`Household`] joins the actor on drop, and the actor owns the pool, the
//! listener and the discovery, each of which stops its work on drop. Only the actor is joined
//! without a limit; a thread that does not stop within its bound is left behind, logged, holding
//! nothing but channel ends (see [`join_within`]).

mod actor;
mod discover;
mod gena;
mod io;
mod membership;
mod poll;
mod reach;
mod state;
mod subscriptions;
mod watch;
mod writes;

use std::net::SocketAddrV4;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use log::{debug, warn};

use crate::command::{Command, Update};
use crate::model::PlayerId;

#[derive(Clone, Debug)]
pub struct Config {
    pub writes: Writes,
    /// Players to start from instead of mDNS (tests, `DIAL_SEED`). Empty: discover.
    pub seeds: Vec<SocketAddrV4>,
    /// GENA callback port; the next nine are tried if it is taken. Stable, so a restart's
    /// SUBSCRIBE replaces the previous run's subscriptions.
    pub callback_port: u16,
    /// How long to look before [`crate::Phase::NoneFound`].
    pub discovery_timeout: Duration,
    /// The wall clock the household compares with [`Instant`], which stops while the Mac sleeps,
    /// to notice that it slept.
    pub wall_clock: WallClock,
}

impl Config {
    /// Discover with mDNS, call back on port 3400, give up after 10 s, read the system clock.
    #[must_use]
    pub const fn new(writes: Writes) -> Self {
        Self {
            writes,
            seeds: Vec::new(),
            callback_port: 3400,
            discovery_timeout: Duration::from_secs(10),
            wall_clock: WallClock::SYSTEM,
        }
    }
}

/// Where the household reads the time of day.
///
/// [`WallClock::SYSTEM`] everywhere but tests, which use [`WallClock::shifted`] to make the Mac
/// seem to have slept.
#[derive(Clone, Debug, Default)]
pub struct WallClock {
    shift: Option<Arc<ClockShift>>,
}

impl WallClock {
    pub const SYSTEM: Self = Self { shift: None };

    /// The system clock, plus however far `shift` has been advanced.
    #[must_use]
    pub const fn shifted(shift: Arc<ClockShift>) -> Self {
        Self { shift: Some(shift) }
    }

    #[must_use]
    pub fn now(&self) -> SystemTime {
        let now = SystemTime::now();
        self.shift.as_ref().map_or(now, |shift| now + shift.get())
    }
}

/// How far a [`WallClock::shifted`] clock runs ahead of the system's.
#[derive(Debug, Default)]
pub struct ClockShift {
    millis: AtomicU64,
}

impl ClockShift {
    /// Move the clock forward by `by`, as a sleep of that long would.
    pub fn advance(&self, by: Duration) {
        let by = u64::try_from(by.as_millis()).unwrap_or(u64::MAX);
        self.millis.fetch_add(by, Ordering::Relaxed);
    }

    fn get(&self) -> Duration {
        Duration::from_millis(self.millis.load(Ordering::Relaxed))
    }
}

/// Whether writes reach the speakers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Writes {
    Live,
    /// Log every write (`dry-run: SetVolume Living Room 41`) and send none; reads, subscriptions
    /// and polling run as usual.
    DryRun,
}

/// Errors returned by [`Household::start`].
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("no free GENA callback port in {first}..={last}: {source}")]
    NoCallbackPort {
        first: u16,
        last: u16,
        #[source]
        source: std::io::Error,
    },
    #[error("could not start the {thread} thread: {source}")]
    Spawn {
        thread: &'static str,
        #[source]
        source: std::io::Error,
    },
}

/// What the actor's channel carries.
#[derive(Debug)]
enum Msg {
    Command(Command),
    Done {
        job: io::JobId,
        result: Result<io::Outcome, io::JobError>,
    },
    Notify(gena::Notification),
    Found {
        player: PlayerId,
        addr: SocketAddrV4,
    },
    Shutdown,
}

/// The live connection; dropping it unsubscribes (500 ms budget) and stops every thread.
#[derive(Debug)]
pub struct Household {
    msgs: flume::Sender<Msg>,
    actor: Option<JoinHandle<()>>,
}

impl Household {
    /// Bind the GENA listener, start the threads and begin discovery.
    ///
    /// # Errors
    ///
    /// [`StartError`] when no callback port in `callback_port..=callback_port + 9` is free or a
    /// thread cannot be spawned.
    pub fn start(config: Config) -> Result<(Self, flume::Receiver<Update>), StartError> {
        let (msgs, inbox) = flume::unbounded();
        let (updates, published) = flume::unbounded();
        let listener = gena::Gena::start(config.callback_port, &config.seeds, msgs.clone())?;
        let pool = io::Pool::start(config.writes, &msgs)?;
        let actor = actor::Actor::new(config, msgs.clone(), updates, pool, listener);
        let handle = thread::Builder::new()
            .name("sonos-actor".to_owned())
            .spawn(move || actor.run(&inbox))
            .map_err(|source| StartError::Spawn {
                thread: "sonos-actor",
                source,
            })?;
        Ok((
            Self {
                msgs,
                actor: Some(handle),
            },
            published,
        ))
    }

    /// Hand `command` to the actor; it never blocks.
    pub fn send(&self, command: Command) {
        if self.msgs.send(Msg::Command(command)).is_err() {
            warn!("the household has stopped; dropping a command");
        }
    }
}

impl Drop for Household {
    fn drop(&mut self) {
        if self.msgs.send(Msg::Shutdown).is_err() {
            debug!("the household actor had already stopped");
        }
        if let Some(actor) = self.actor.take()
            && actor.join().is_err()
        {
            warn!("the household actor panicked");
        }
    }
}

/// Join `thread` if it ends within `limit`; otherwise leave it running and say so.
///
/// For threads that block in a call nothing can interrupt (`accept()`, a daemon's channel): they
/// hold only their own sockets and channel ends, and end with the process at the latest, while a
/// join without a limit would hang the quit.
fn join_within(thread: JoinHandle<()>, limit: Duration, name: &str) {
    const POLL: Duration = Duration::from_millis(5);
    let deadline = Instant::now() + limit;
    while !thread.is_finished() && Instant::now() < deadline {
        thread::sleep(POLL);
    }
    if !thread.is_finished() {
        warn!("the {name} thread did not stop within {limit:?}; leaving it");
        return;
    }
    if thread.join().is_err() {
        warn!("the {name} thread panicked");
    }
}
