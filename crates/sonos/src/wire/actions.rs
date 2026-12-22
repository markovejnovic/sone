//! Every SOAP action dial sends, with its arguments in SCPD order.

use std::time::Duration;

use super::services::Service;
use crate::model::{Level, PlayMode, PlayerId, Repeat, Tone, Volume};
use crate::plan::{TransportAction, format_sleep};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub service: Service,
    pub name: &'static str,
    /// In SCPD order; values are unescaped.
    pub args: Vec<(&'static str, String)>,
}

impl Action {
    /// Reads change nothing on the player; everything else is a write.
    pub fn is_read(&self) -> bool {
        self.name.starts_with("Get")
    }

    /// The arguments a person cares about: `NightMode 1`, `LF 100`, `41`.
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

/// A `RenderingControl` volume channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Master,
    Lf,
    Rf,
}

impl Channel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Master => "Master",
            Self::Lf => "LF",
            Self::Rf => "RF",
        }
    }
}

/// The `EQType`s dial reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EqType {
    NightMode,
    DialogLevel,
    SurroundEnable,
    SurroundLevel,
    MusicSurroundLevel,
    SubEnable,
    SubGain,
}

impl EqType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NightMode => "NightMode",
            Self::DialogLevel => "DialogLevel",
            Self::SurroundEnable => "SurroundEnable",
            Self::SurroundLevel => "SurroundLevel",
            Self::MusicSurroundLevel => "MusicSurroundLevel",
            Self::SubEnable => "SubEnable",
            Self::SubGain => "SubGain",
        }
    }
}

fn action(service: Service, name: &'static str, extra: Vec<(&'static str, String)>) -> Action {
    let mut args = vec![("InstanceID", "0".to_owned())];
    args.extend(extra);
    Action {
        service,
        name,
        args,
    }
}

fn rc(name: &'static str, extra: Vec<(&'static str, String)>) -> Action {
    action(Service::RenderingControl, name, extra)
}

fn avt(name: &'static str, extra: Vec<(&'static str, String)>) -> Action {
    action(Service::AvTransport, name, extra)
}

fn grc(name: &'static str, extra: Vec<(&'static str, String)>) -> Action {
    action(Service::GroupRenderingControl, name, extra)
}

fn flag(on: bool) -> String {
    if on { "1" } else { "0" }.to_owned()
}

fn channel(channel: Channel) -> (&'static str, String) {
    ("Channel", channel.as_str().to_owned())
}

pub const fn get_zone_group_state() -> Action {
    Action {
        service: Service::ZoneGroupTopology,
        name: "GetZoneGroupState",
        args: Vec::new(),
    }
}

pub fn get_volume(on: Channel) -> Action {
    rc("GetVolume", vec![channel(on)])
}

pub fn set_volume(on: Channel, volume: Volume) -> Action {
    rc(
        "SetVolume",
        vec![channel(on), ("DesiredVolume", volume.get().to_string())],
    )
}

pub fn set_relative_volume(by: i16) -> Action {
    rc(
        "SetRelativeVolume",
        vec![channel(Channel::Master), ("Adjustment", by.to_string())],
    )
}

pub fn get_mute() -> Action {
    rc("GetMute", vec![channel(Channel::Master)])
}

pub fn set_mute(on: bool) -> Action {
    rc(
        "SetMute",
        vec![channel(Channel::Master), ("DesiredMute", flag(on))],
    )
}

pub fn get_bass() -> Action {
    rc("GetBass", Vec::new())
}

pub fn set_bass(bass: Tone) -> Action {
    rc("SetBass", vec![("DesiredBass", bass.get().to_string())])
}

pub fn get_treble() -> Action {
    rc("GetTreble", Vec::new())
}

pub fn set_treble(treble: Tone) -> Action {
    rc(
        "SetTreble",
        vec![("DesiredTreble", treble.get().to_string())],
    )
}

pub fn get_loudness() -> Action {
    rc("GetLoudness", vec![channel(Channel::Master)])
}

pub fn set_loudness(on: bool) -> Action {
    rc(
        "SetLoudness",
        vec![channel(Channel::Master), ("DesiredLoudness", flag(on))],
    )
}

pub fn get_eq(eq: EqType) -> Action {
    rc("GetEQ", vec![("EQType", eq.as_str().to_owned())])
}

pub fn set_eq_flag(eq: EqType, on: bool) -> Action {
    rc(
        "SetEQ",
        vec![
            ("EQType", eq.as_str().to_owned()),
            ("DesiredValue", flag(on)),
        ],
    )
}

pub fn set_eq_level(eq: EqType, level: Level) -> Action {
    rc(
        "SetEQ",
        vec![
            ("EQType", eq.as_str().to_owned()),
            ("DesiredValue", level.get().to_string()),
        ],
    )
}

pub fn get_transport_info() -> Action {
    avt("GetTransportInfo", Vec::new())
}

pub fn get_current_transport_actions() -> Action {
    avt("GetCurrentTransportActions", Vec::new())
}

pub fn get_media_info() -> Action {
    avt("GetMediaInfo", Vec::new())
}

pub fn get_position_info() -> Action {
    avt("GetPositionInfo", Vec::new())
}

pub fn get_transport_settings() -> Action {
    avt("GetTransportSettings", Vec::new())
}

pub fn get_crossfade_mode() -> Action {
    avt("GetCrossfadeMode", Vec::new())
}

pub fn get_remaining_sleep_timer_duration() -> Action {
    avt("GetRemainingSleepTimerDuration", Vec::new())
}

pub fn transport(op: TransportAction) -> Action {
    let extra = match op {
        TransportAction::Play => vec![("Speed", "1".to_owned())],
        TransportAction::Pause
        | TransportAction::Stop
        | TransportAction::Next
        | TransportAction::Previous => Vec::new(),
    };
    avt(op.name(), extra)
}

pub fn set_play_mode(mode: PlayMode) -> Action {
    avt(
        "SetPlayMode",
        vec![("NewPlayMode", play_mode_to_wire(mode).to_owned())],
    )
}

pub fn set_crossfade_mode(on: bool) -> Action {
    avt("SetCrossfadeMode", vec![("CrossfadeMode", flag(on))])
}

/// `None` cancels the timer.
pub fn configure_sleep_timer(duration: Option<Duration>) -> Action {
    avt(
        "ConfigureSleepTimer",
        vec![(
            "NewSleepTimerDuration",
            duration.map_or_else(String::new, format_sleep),
        )],
    )
}

/// Join the group `coordinator` leads.
pub fn join(coordinator: &PlayerId) -> Action {
    avt(
        "SetAVTransportURI",
        vec![
            ("CurrentURI", format!("x-rincon:{coordinator}")),
            ("CurrentURIMetaData", String::new()),
        ],
    )
}

pub fn leave() -> Action {
    avt("BecomeCoordinatorOfStandaloneGroup", Vec::new())
}

pub fn get_group_volume() -> Action {
    grc("GetGroupVolume", Vec::new())
}

pub fn set_group_volume(volume: Volume) -> Action {
    grc(
        "SetGroupVolume",
        vec![("DesiredVolume", volume.get().to_string())],
    )
}

pub fn set_relative_group_volume(by: i16) -> Action {
    grc(
        "SetRelativeGroupVolume",
        vec![("Adjustment", by.to_string())],
    )
}

pub fn snapshot_group_volume() -> Action {
    grc("SnapshotGroupVolume", Vec::new())
}

pub fn get_group_mute() -> Action {
    grc("GetGroupMute", Vec::new())
}

pub fn set_group_mute(on: bool) -> Action {
    grc("SetGroupMute", vec![("DesiredMute", flag(on))])
}

/// The `PlayMode` value for shuffle and repeat.
pub const fn play_mode_to_wire(mode: PlayMode) -> &'static str {
    match (mode.shuffle, mode.repeat) {
        (false, Repeat::Off) => "NORMAL",
        (false, Repeat::All) => "REPEAT_ALL",
        (false, Repeat::One) => "REPEAT_ONE",
        (true, Repeat::Off) => "SHUFFLE_NOREPEAT",
        (true, Repeat::All) => "SHUFFLE",
        (true, Repeat::One) => "SHUFFLE_REPEAT_ONE",
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    fn volume(v: u8) -> Volume {
        Volume::new(v).unwrap()
    }

    #[rstest]
    #[case::set_volume(set_volume(Channel::Master, volume(41)), "41")]
    #[case::balance_channel(set_volume(Channel::Rf, volume(80)), "RF 80")]
    #[case::eq(set_eq_flag(EqType::NightMode, true), "NightMode 1")]
    #[case::sleep(configure_sleep_timer(Some(Duration::from_mins(30))), "0:30:00")]
    #[case::sleep_off(configure_sleep_timer(None), "\"\"")]
    #[case::join(join(&PlayerId::new("RINCON_02AABBCC311101400").unwrap()), "x-rincon:RINCON_02AABBCC311101400")]
    #[case::play(transport(TransportAction::Play), "")]
    fn summaries_name_the_value(#[case] action: Action, #[case] summary: &str) {
        assert_eq!(action.summary(), summary);
    }

    #[rstest]
    #[case::get(get_volume(Channel::Master), true)]
    #[case::get_eq(get_eq(EqType::SubGain), true)]
    #[case::set(set_mute(true), false)]
    #[case::snapshot(snapshot_group_volume(), false)]
    #[case::configure(configure_sleep_timer(None), false)]
    #[case::leave(leave(), false)]
    fn reads_are_told_from_writes(#[case] action: Action, #[case] read: bool) {
        assert_eq!(action.is_read(), read);
    }
}
