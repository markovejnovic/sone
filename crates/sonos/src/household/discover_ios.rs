use std::thread;
use std::time::Duration;

use astro_dnssd::{BrowseError, ServiceBrowserBuilder};
use log::warn;

use super::{Msg, player_endpoint};

const SERVICE: &str = "_sonos._tcp";
const DOMAIN: &str = "local.";
const STOP_CHECK: Duration = Duration::from_millis(100);

#[derive(Debug, thiserror::Error)]
pub enum DiscoveryError {
    #[error("Bonjour discovery failed: {0}")]
    Bonjour(#[from] BrowseError),
    #[error("could not start discovery: {0}")]
    Thread(#[from] std::io::Error),
}

/// Dropping this stops the search.
#[derive(Debug)]
pub struct Discovery {
    _searching: flume::Sender<()>,
}

impl Discovery {
    pub fn start(msgs: flume::Sender<Msg>) -> Result<Self, DiscoveryError> {
        let browser = ServiceBrowserBuilder::new(SERVICE)
            .with_domain(DOMAIN)
            .browse()?;
        let (searching, stopped) = flume::bounded(0);
        thread::Builder::new()
            .name("sone-bonjour".into())
            .spawn(move || {
                while !stopped.is_disconnected() {
                    let service = match browser.recv_timeout(STOP_CHECK) {
                        Ok(service) => service,
                        Err(BrowseError::Timeout) => continue,
                        Err(err) => {
                            warn!("Bonjour search stopped: {err}");
                            return;
                        }
                    };
                    let Some(txt) = service.txt_record else {
                        continue;
                    };
                    let (Some(uuid), Some(location)) = (txt.get("uuid"), txt.get("location"))
                    else {
                        continue;
                    };
                    if let Some((player, addr)) = player_endpoint(uuid, location)
                        && msgs.send(Msg::Found { player, addr }).is_err()
                    {
                        return;
                    }
                }
            })?;
        Ok(Self {
            _searching: searching,
        })
    }
}
