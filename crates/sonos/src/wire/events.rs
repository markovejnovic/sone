//! What a player's event subscriptions are named by.

use std::net::SocketAddrV4;
use std::str::FromStr;

use derive_more::Display;
use nutype::nutype;

use super::services::Service;
use crate::model::PlayerId;

/// The name a player gives a subscription, sent back with each event.
#[nutype(
    sanitize(trim),
    validate(not_empty),
    derive(Clone, Debug, Display, Deref, PartialEq, Eq)
)]
pub struct Sid(String);

/// The events of one service on one player, which is also the path they are sent to.
#[derive(Clone, Debug, Display, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[display("/{player}/{service}")]
pub struct Topic {
    pub player: PlayerId,
    pub service: Service,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a callback path (/<player id>/<service>)")]
pub struct InvalidTopic(String);

impl FromStr for Topic {
    type Err = InvalidTopic;

    fn from_str(path: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidTopic(path.to_owned());
        let (player, service) = path
            .strip_prefix('/')
            .and_then(|path| path.split_once('/'))
            .ok_or_else(invalid)?;
        Ok(Self {
            player: PlayerId::try_new(player).map_err(|_| invalid())?,
            service: service.parse().map_err(|_| invalid())?,
        })
    }
}

/// Where a player sends the events of a topic.
#[derive(Clone, Debug, Display, PartialEq, Eq)]
#[display("http://{listener}{topic}")]
pub struct Callback {
    pub listener: SocketAddrV4,
    pub topic: Topic,
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::rendering(
        "/RINCON_02AABBCC311101400/RenderingControl",
        Some(Service::RenderingControl)
    )]
    #[case::topology(
        "/RINCON_02AABBCC311101400/ZoneGroupTopology",
        Some(Service::ZoneGroupTopology)
    )]
    #[case::unknown_service("/RINCON_02AABBCC311101400/AlarmClock", None)]
    #[case::extra_segment("/RINCON_02AABBCC311101400/RenderingControl/x", None)]
    #[case::bad_player("/54/MediaRenderer/RenderingControl/Event", None)]
    fn callback_paths_name_player_and_service(
        #[case] path: &str,
        #[case] service: Option<Service>,
    ) {
        let topic = path.parse::<Topic>().ok();
        assert_eq!(topic.map(|topic| topic.service), service);
    }

    #[rstest]
    fn callback_ends_in_the_path_its_topic_is_read_from() {
        let topic: Topic = "/RINCON_02AABBCC311101400/AVTransport".parse().unwrap();
        let callback = Callback {
            listener: "192.0.2.20:3400".parse().unwrap(),
            topic,
        };
        assert_eq!(
            callback.to_string(),
            "http://192.0.2.20:3400/RINCON_02AABBCC311101400/AVTransport"
        );
    }
}
