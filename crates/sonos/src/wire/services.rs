use derive_more::Display;
use strum::{EnumString, IntoStaticStr};

#[derive(
    Clone, Copy, Debug, Display, PartialEq, Eq, Hash, PartialOrd, Ord, EnumString, IntoStaticStr,
)]
#[display("{}", self.into_str())]
#[strum(const_into_str)]
pub enum Service {
    RenderingControl,
    GroupRenderingControl,
    #[strum(serialize = "AVTransport")]
    AvTransport,
    ZoneGroupTopology,
}

impl Service {
    pub const fn control_path(self) -> &'static str {
        match self {
            Self::RenderingControl => "/MediaRenderer/RenderingControl/Control",
            Self::GroupRenderingControl => "/MediaRenderer/GroupRenderingControl/Control",
            Self::AvTransport => "/MediaRenderer/AVTransport/Control",
            Self::ZoneGroupTopology => "/ZoneGroupTopology/Control",
        }
    }

    pub const fn event_path(self) -> &'static str {
        match self {
            Self::RenderingControl => "/MediaRenderer/RenderingControl/Event",
            Self::GroupRenderingControl => "/MediaRenderer/GroupRenderingControl/Event",
            Self::AvTransport => "/MediaRenderer/AVTransport/Event",
            Self::ZoneGroupTopology => "/ZoneGroupTopology/Event",
        }
    }

    pub const fn urn(self) -> &'static str {
        match self {
            Self::RenderingControl => "urn:schemas-upnp-org:service:RenderingControl:1",
            Self::GroupRenderingControl => "urn:schemas-upnp-org:service:GroupRenderingControl:1",
            Self::AvTransport => "urn:schemas-upnp-org:service:AVTransport:1",
            Self::ZoneGroupTopology => "urn:schemas-upnp-org:service:ZoneGroupTopology:1",
        }
    }
}
