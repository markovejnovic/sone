mod actor;
// Apple's own browser answers from its cache, and iOS wants an entitlement for an mDNS socket of ours.
#[cfg_attr(target_vendor = "apple", path = "discover_apple.rs")]
mod discover;
mod gena;
mod io;
mod membership;
mod poll;
mod reach;
mod state;
mod subscriptions;
mod watch;

use std::net::SocketAddrV4;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use log::{debug, warn};

use crate::command::{Command, Update};
use crate::model::PlayerId;

fn player_endpoint(uuid: &str, location: &str) -> Option<(PlayerId, SocketAddrV4)> {
    let player = PlayerId::try_new(uuid).ok()?;
    let addr = crate::wire::topology::location_addr(location)?;
    Some((player, addr))
}

#[derive(Clone, Debug)]
pub struct Config {
    pub writes: Writes,
    pub seeds: Vec<SocketAddrV4>,
    pub callback_port: u16,
    pub discovery_timeout: Duration,
    pub wall_clock: WallClock,
}

impl Config {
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

#[derive(Clone, Debug, Default)]
pub struct WallClock {
    shift: Option<Arc<ClockShift>>,
}

impl WallClock {
    pub const SYSTEM: Self = Self { shift: None };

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

#[derive(Debug, Default)]
pub struct ClockShift {
    millis: AtomicU64,
}

impl ClockShift {
    pub fn advance(&self, by: Duration) {
        let by = u64::try_from(by.as_millis()).unwrap_or(u64::MAX);
        self.millis.fetch_add(by, Ordering::Relaxed);
    }

    fn get(&self) -> Duration {
        Duration::from_millis(self.millis.load(Ordering::Relaxed))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Writes {
    Live,
    DryRun,
}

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

#[derive(Debug)]
pub struct Household {
    msgs: flume::Sender<Msg>,
    actor: Option<JoinHandle<()>>,
}

impl Household {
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

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::player_endpoint;

    #[rstest]
    #[case(
        "RINCON_TEST",
        "http://192.0.2.7:1555/xml/device.xml",
        Some("192.0.2.7:1555")
    )]
    #[case(
        "RINCON_TEST",
        "http://192.0.2.7/xml/device.xml",
        Some("192.0.2.7:1400")
    )]
    #[case("other", "http://192.0.2.7:1400/xml/device.xml", None)]
    #[case("RINCON_TEST", "http://invalid.example/xml/device.xml", None)]
    fn discovery_record(
        #[case] uuid: &str,
        #[case] location: &str,
        #[case] expected: Option<&str>,
    ) {
        let actual = player_endpoint(uuid, location);
        assert_eq!(
            actual
                .as_ref()
                .map(|(id, addr)| (id.as_str(), addr.to_string())),
            expected.map(|addr| (uuid, addr.to_owned()))
        );
    }
}
