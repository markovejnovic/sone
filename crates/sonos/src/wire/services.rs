//! The four UPnP services dial talks to: control and event URLs, URNs and callback names.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Service {
    RenderingControl,
    GroupRenderingControl,
    AvTransport,
    ZoneGroupTopology,
}

impl Service {
    pub const ALL: [Self; 4] = [
        Self::RenderingControl,
        Self::GroupRenderingControl,
        Self::AvTransport,
        Self::ZoneGroupTopology,
    ];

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

    /// The last segment of the GENA callback path, `/<uuid>/<name>`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::RenderingControl => "RenderingControl",
            Self::GroupRenderingControl => "GroupRenderingControl",
            Self::AvTransport => "AVTransport",
            Self::ZoneGroupTopology => "ZoneGroupTopology",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|service| service.name() == name)
    }
}
