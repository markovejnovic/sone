use std::thread;

use mdns_sd::{ServiceDaemon, ServiceEvent};

use super::{Msg, player_endpoint};

const SERVICE: &str = "_sonos._tcp.local.";

#[derive(Debug, thiserror::Error)]
pub enum DiscoveryError {
    #[error("mDNS discovery failed: {0}")]
    Mdns(#[from] mdns_sd::Error),
    #[error("could not start discovery: {0}")]
    Thread(#[from] std::io::Error),
}

pub struct Discovery(ServiceDaemon);

impl std::fmt::Debug for Discovery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Discovery").finish_non_exhaustive()
    }
}

impl Discovery {
    pub fn start(msgs: flume::Sender<Msg>) -> Result<Self, DiscoveryError> {
        let discovery = Self(ServiceDaemon::new()?);
        let events = discovery.0.browse(SERVICE)?;
        thread::Builder::new()
            .name("sone-mdns".into())
            .spawn(move || {
                while let Ok(event) = events.recv() {
                    let ServiceEvent::ServiceResolved(service) = event else {
                        continue;
                    };
                    let (Some(uuid), Some(location)) = (
                        service.get_property_val_str("uuid"),
                        service.get_property_val_str("location"),
                    ) else {
                        continue;
                    };
                    if let Some((player, addr)) = player_endpoint(uuid, location)
                        && msgs.send(Msg::Found { player, addr }).is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(discovery)
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.0.shutdown();
    }
}
