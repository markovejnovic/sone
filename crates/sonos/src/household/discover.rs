//! mDNS discovery of `_sonos._tcp`, run until a topology arrives.
//!
//! Each resolved instance carries TXT `uuid` and `location` (the UPnP description on `:1400`);
//! the SRV port is the TLS API and is ignored. One live player is enough: its topology lists the
//! rest, so the actor drops the [`Discovery`] as soon as one answers.
//!
//! The forwarder blocks on the daemon's channel, which ends when the browse is stopped, so a
//! search costs no wakeups of its own.

use std::net::SocketAddrV4;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use log::{debug, warn};
use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent};

use super::Msg;
use crate::model::PlayerId;
use crate::wire::topology::location_addr;

const SERVICE: &str = "_sonos._tcp.local.";
/// How often the daemon looks for new interfaces while a search runs, in seconds: Wi-Fi that
/// joins mid-search is queried within this, and a search lasts at most the discovery time-out.
const INTERFACE_CHECK_SECS: u32 = 2;
/// How long the drop waits for the forwarder once the browse is stopped.
const STOP_WAIT: Duration = Duration::from_millis(200);

#[derive(Debug, thiserror::Error)]
pub enum DiscoveryError {
    #[error("mDNS failed: {0}")]
    Mdns(#[from] mdns_sd::Error),
    #[error("could not start the discovery thread: {0}")]
    Spawn(#[source] std::io::Error),
}

pub struct Discovery {
    daemon: ServiceDaemon,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Discovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Discovery").finish_non_exhaustive()
    }
}

impl Discovery {
    /// Browse `_sonos._tcp` and forward every resolved player to the actor as [`Msg::Found`].
    pub fn start(msgs: flume::Sender<Msg>) -> Result<Self, DiscoveryError> {
        let daemon = ServiceDaemon::new()?;
        daemon.set_ip_check_interval(INTERFACE_CHECK_SECS)?;
        let events = daemon.browse(SERVICE)?;
        let thread = thread::Builder::new()
            .name("sonos-mdns".to_owned())
            .spawn(move || forward(&events, &msgs))
            .map_err(DiscoveryError::Spawn)?;
        Ok(Self {
            daemon,
            thread: Some(thread),
        })
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        // Both end the forwarder's channel: stop_browse sends SearchStopped and drops the sender,
        // and a shut-down daemon drops every sender it holds.
        if let Err(err) = self.daemon.stop_browse(SERVICE) {
            debug!("mDNS stop_browse: {err}");
        }
        if let Err(err) = self.daemon.shutdown() {
            debug!("mDNS shutdown: {err}");
        }
        if let Some(thread) = self.thread.take() {
            super::join_within(thread, STOP_WAIT, "sonos-mdns");
        }
    }
}

fn forward(events: &flume::Receiver<ServiceEvent>, msgs: &flume::Sender<Msg>) {
    while let Ok(event) = events.recv() {
        let service = match event {
            ServiceEvent::ServiceResolved(service) => service,
            ServiceEvent::SearchStopped(_) => return,
            // Started, found but not yet resolved, removed, and whatever later versions add
            // (the enum is non-exhaustive): nothing to forward.
            _ => continue,
        };
        let Some((player, addr)) = resolved(&service) else {
            continue;
        };
        debug!("mDNS found {player} at {addr}");
        if msgs.send(Msg::Found { player, addr }).is_err() {
            return;
        }
    }
}

fn resolved(service: &ResolvedService) -> Option<(PlayerId, SocketAddrV4)> {
    let uuid = service.get_property_val_str("uuid")?;
    let location = service.get_property_val_str("location")?;
    let Ok(player) = PlayerId::new(uuid) else {
        warn!(
            "skipping mDNS instance {}: uuid {uuid:?}",
            service.get_fullname()
        );
        return None;
    };
    let Some(addr) = location_addr(location) else {
        warn!("skipping {player}: location {location:?}");
        return None;
    };
    Some((player, addr))
}
