use std::time::Duration;

use strum::IntoStaticStr;

use super::services::Service;
use crate::model::{Level, PlayMode, PlayerId, Tone, Volume, VolumeStep};
use crate::plan::{TransportAction, format_sleep};

/// Whether an action changes anything on the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Access {
    Read,
    Write,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub service: Service,
    pub access: Access,
    pub name: &'static str,
    pub args: Vec<(&'static str, String)>,
}

impl Action {
    pub fn summary(&self) -> String {
        self.args
            .iter()
            .filter(|(name, value)| {
                *name != "InstanceID" && !(*name == "Channel" && value == "Master")
            })
            .map(|(name, value)| match *name {
                "Speed" | "CurrentURIMetaData" => String::new(),
                _ if value.is_empty() => "\"\"".to_owned(),
                _ => value.clone(),
            })
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, IntoStaticStr)]
#[strum(const_into_str)]
pub enum Channel {
    Master,
    #[strum(serialize = "LF")]
    Lf,
    #[strum(serialize = "RF")]
    Rf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, IntoStaticStr)]
#[strum(const_into_str)]
pub enum EqType {
    NightMode,
    DialogLevel,
    SurroundEnable,
    SurroundLevel,
    MusicSurroundLevel,
    SubEnable,
    SubGain,
}

type Arguments = Vec<(&'static str, String)>;

fn read(service: Service, name: &'static str, extra: Arguments) -> Action {
    on_instance(service, Access::Read, name, extra)
}

fn write(service: Service, name: &'static str, extra: Arguments) -> Action {
    on_instance(service, Access::Write, name, extra)
}

/// Players hold one instance of each service, `0`.
fn on_instance(service: Service, access: Access, name: &'static str, extra: Arguments) -> Action {
    let mut args = vec![("InstanceID", "0".to_owned())];
    args.extend(extra);
    Action {
        service,
        access,
        name,
        args,
    }
}

fn flag(on: bool) -> String {
    if on { "1" } else { "0" }.to_owned()
}

fn channel(channel: Channel) -> (&'static str, String) {
    ("Channel", channel.into_str().to_owned())
}

pub const fn get_zone_group_state() -> Action {
    Action {
        service: Service::ZoneGroupTopology,
        access: Access::Read,
        name: "GetZoneGroupState",
        args: Vec::new(),
    }
}

pub fn get_volume(on: Channel) -> Action {
    read(Service::RenderingControl, "GetVolume", vec![channel(on)])
}

pub fn set_volume(on: Channel, volume: Volume) -> Action {
    write(
        Service::RenderingControl,
        "SetVolume",
        vec![channel(on), ("DesiredVolume", volume.to_string())],
    )
}

pub fn set_relative_volume(by: VolumeStep) -> Action {
    write(
        Service::RenderingControl,
        "SetRelativeVolume",
        vec![channel(Channel::Master), ("Adjustment", by.0.to_string())],
    )
}

pub fn get_mute() -> Action {
    read(
        Service::RenderingControl,
        "GetMute",
        vec![channel(Channel::Master)],
    )
}

pub fn set_mute(on: bool) -> Action {
    write(
        Service::RenderingControl,
        "SetMute",
        vec![channel(Channel::Master), ("DesiredMute", flag(on))],
    )
}

pub fn get_bass() -> Action {
    read(Service::RenderingControl, "GetBass", Vec::new())
}

pub fn set_bass(bass: Tone) -> Action {
    write(
        Service::RenderingControl,
        "SetBass",
        vec![("DesiredBass", bass.to_string())],
    )
}

pub fn get_treble() -> Action {
    read(Service::RenderingControl, "GetTreble", Vec::new())
}

pub fn set_treble(treble: Tone) -> Action {
    write(
        Service::RenderingControl,
        "SetTreble",
        vec![("DesiredTreble", treble.to_string())],
    )
}

pub fn get_loudness() -> Action {
    read(
        Service::RenderingControl,
        "GetLoudness",
        vec![channel(Channel::Master)],
    )
}

pub fn set_loudness(on: bool) -> Action {
    write(
        Service::RenderingControl,
        "SetLoudness",
        vec![channel(Channel::Master), ("DesiredLoudness", flag(on))],
    )
}

pub fn get_eq(eq: EqType) -> Action {
    read(
        Service::RenderingControl,
        "GetEQ",
        vec![("EQType", eq.into_str().to_owned())],
    )
}

pub fn set_eq_flag(eq: EqType, on: bool) -> Action {
    write(
        Service::RenderingControl,
        "SetEQ",
        vec![
            ("EQType", eq.into_str().to_owned()),
            ("DesiredValue", flag(on)),
        ],
    )
}

pub fn set_eq_level(eq: EqType, level: Level) -> Action {
    write(
        Service::RenderingControl,
        "SetEQ",
        vec![
            ("EQType", eq.into_str().to_owned()),
            ("DesiredValue", level.to_string()),
        ],
    )
}

pub fn get_transport_info() -> Action {
    read(Service::AvTransport, "GetTransportInfo", Vec::new())
}

pub fn get_current_transport_actions() -> Action {
    read(
        Service::AvTransport,
        "GetCurrentTransportActions",
        Vec::new(),
    )
}

pub fn get_media_info() -> Action {
    read(Service::AvTransport, "GetMediaInfo", Vec::new())
}

pub fn get_position_info() -> Action {
    read(Service::AvTransport, "GetPositionInfo", Vec::new())
}

pub fn get_transport_settings() -> Action {
    read(Service::AvTransport, "GetTransportSettings", Vec::new())
}

pub fn get_crossfade_mode() -> Action {
    read(Service::AvTransport, "GetCrossfadeMode", Vec::new())
}

pub fn get_remaining_sleep_timer_duration() -> Action {
    read(
        Service::AvTransport,
        "GetRemainingSleepTimerDuration",
        Vec::new(),
    )
}

pub fn transport(op: TransportAction) -> Action {
    let extra = match op {
        TransportAction::Play => vec![("Speed", "1".to_owned())],
        TransportAction::Pause
        | TransportAction::Stop
        | TransportAction::Next
        | TransportAction::Previous => Vec::new(),
    };
    write(Service::AvTransport, op.into_str(), extra)
}

pub fn set_play_mode(mode: PlayMode) -> Action {
    write(
        Service::AvTransport,
        "SetPlayMode",
        vec![("NewPlayMode", <&str>::from(mode).to_owned())],
    )
}

pub fn set_crossfade_mode(on: bool) -> Action {
    write(
        Service::AvTransport,
        "SetCrossfadeMode",
        vec![("CrossfadeMode", flag(on))],
    )
}

pub fn configure_sleep_timer(duration: Option<Duration>) -> Action {
    write(
        Service::AvTransport,
        "ConfigureSleepTimer",
        vec![(
            "NewSleepTimerDuration",
            duration.map_or_else(String::new, format_sleep),
        )],
    )
}

pub fn join(coordinator: &PlayerId) -> Action {
    write(
        Service::AvTransport,
        "SetAVTransportURI",
        vec![
            ("CurrentURI", format!("x-rincon:{coordinator}")),
            ("CurrentURIMetaData", String::new()),
        ],
    )
}

pub fn leave() -> Action {
    write(
        Service::AvTransport,
        "BecomeCoordinatorOfStandaloneGroup",
        Vec::new(),
    )
}

pub fn get_group_volume() -> Action {
    read(Service::GroupRenderingControl, "GetGroupVolume", Vec::new())
}

pub fn set_group_volume(volume: Volume) -> Action {
    write(
        Service::GroupRenderingControl,
        "SetGroupVolume",
        vec![("DesiredVolume", volume.to_string())],
    )
}

pub fn set_relative_group_volume(by: VolumeStep) -> Action {
    write(
        Service::GroupRenderingControl,
        "SetRelativeGroupVolume",
        vec![("Adjustment", by.0.to_string())],
    )
}

pub fn snapshot_group_volume() -> Action {
    write(
        Service::GroupRenderingControl,
        "SnapshotGroupVolume",
        Vec::new(),
    )
}

pub fn get_group_mute() -> Action {
    read(Service::GroupRenderingControl, "GetGroupMute", Vec::new())
}

pub fn set_group_mute(on: bool) -> Action {
    write(
        Service::GroupRenderingControl,
        "SetGroupMute",
        vec![("DesiredMute", flag(on))],
    )
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn volume(v: u8) -> Volume {
        Volume::try_new(v).unwrap()
    }

    #[rstest]
    #[case::set_volume(set_volume(Channel::Master, volume(41)), "41")]
    #[case::balance_channel(set_volume(Channel::Rf, volume(80)), "RF 80")]
    #[case::eq(set_eq_flag(EqType::NightMode, true), "NightMode 1")]
    #[case::sleep(configure_sleep_timer(Some(Duration::from_mins(30))), "0:30:00")]
    #[case::sleep_off(configure_sleep_timer(None), "\"\"")]
    #[case::join(join(&PlayerId::try_new("RINCON_02AABBCC311101400").unwrap()), "x-rincon:RINCON_02AABBCC311101400")]
    #[case::play(transport(TransportAction::Play), "")]
    fn summaries_name_the_value(#[case] action: Action, #[case] summary: &str) {
        assert_eq!(action.summary(), summary);
    }

    #[rstest]
    #[case::get(get_volume(Channel::Master), Access::Read)]
    #[case::get_eq(get_eq(EqType::SubGain), Access::Read)]
    #[case::set(set_mute(true), Access::Write)]
    #[case::snapshot(snapshot_group_volume(), Access::Write)]
    #[case::configure(configure_sleep_timer(None), Access::Write)]
    #[case::leave(leave(), Access::Write)]
    fn reads_are_told_from_writes(#[case] action: Action, #[case] access: Access) {
        assert_eq!(action.access, access);
    }
}
