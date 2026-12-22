//! GENA event bodies: `LastChange` (`RenderingControl`, `AVTransport`) and plain properties
//! (`GroupRenderingControl`, ZoneGroupTopology), and the typed changes reads and events share.
//!
//! A `LastChange` is escaped once inside the property set; an `AVTransport` DIDL value is escaped
//! once more inside that. Variables are matched by local name, so `r:SleepTimerGeneration` is
//! `SleepTimerGeneration`. The `RenderingControl` event spells two EQ types differently from
//! `GetEQ` (`SubEnabled`, `SurroundEnabled`); both spellings map to one field.

use log::warn;

use super::values;
use crate::model::{Actions, Level, PlayMode, Tone, TransportState, ValidModes, Volume};

/// One `LastChange` variable: `<Volume channel="Master" val="32"/>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Var {
    pub name: String,
    pub channel: Option<String>,
    pub val: String,
}

#[derive(Debug, thiserror::Error)]
pub enum EventError {
    #[error("unparsable event: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("no <LastChange> in the property set")]
    NoLastChange,
    #[error("no <InstanceID> in the LastChange")]
    NoInstance,
}

/// The variables of a `LastChange` property set, in document order.
pub fn parse_last_change(propertyset: &str) -> Result<Vec<Var>, EventError> {
    let outer = roxmltree::Document::parse(propertyset)?;
    let last_change = super::xml::descendant(outer.root(), "LastChange")
        .and_then(|node| node.text())
        .ok_or(EventError::NoLastChange)?;
    let inner = roxmltree::Document::parse(last_change)?;
    let instance =
        super::xml::descendant(inner.root(), "InstanceID").ok_or(EventError::NoInstance)?;
    Ok(instance
        .children()
        .filter(roxmltree::Node::is_element)
        .map(|node| Var {
            name: node.tag_name().name().to_owned(),
            channel: node.attribute("channel").map(str::to_owned),
            val: node.attribute("val").unwrap_or_default().to_owned(),
        })
        .collect())
}

/// The `<e:property>` children of a plain property set, as `(name, text)`.
pub fn parse_properties(propertyset: &str) -> Result<Vec<(String, String)>, EventError> {
    let doc = roxmltree::Document::parse(propertyset)?;
    Ok(doc
        .descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "property")
        .flat_map(|property| property.children().filter(roxmltree::Node::is_element))
        .map(|node| {
            (
                node.tag_name().name().to_owned(),
                node.text().unwrap_or_default().to_owned(),
            )
        })
        .collect())
}

/// `RenderingControl` state a read or an event reported; `None` fields were not in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderingChange {
    pub volume: Option<Volume>,
    pub volume_lf: Option<Volume>,
    pub volume_rf: Option<Volume>,
    pub mute: Option<bool>,
    pub bass: Option<Tone>,
    pub treble: Option<Tone>,
    pub loudness: Option<bool>,
    pub night: Option<bool>,
    pub speech: Option<bool>,
    pub surround: Option<bool>,
    pub surround_tv: Option<Level>,
    pub surround_music: Option<Level>,
    pub sub_on: Option<bool>,
    pub sub_gain: Option<Level>,
}

impl RenderingChange {
    pub fn from_vars(vars: &[Var]) -> Self {
        let mut change = Self::default();
        for var in vars {
            change.apply(&var.name, var.channel.as_deref(), &var.val);
        }
        change
    }

    /// Fold one variable in; an unknown name is ignored and a bad value skipped with a warning.
    pub fn apply(&mut self, name: &str, channel: Option<&str>, val: &str) {
        let applied = match (name, channel.unwrap_or("Master")) {
            ("Volume", "Master") => set(&mut self.volume, values::volume(val)),
            ("Volume", "LF") => set(&mut self.volume_lf, values::volume(val)),
            ("Volume", "RF") => set(&mut self.volume_rf, values::volume(val)),
            ("Mute", "Master") => set(&mut self.mute, values::flag(val)),
            ("Bass", _) => set(&mut self.bass, values::tone(val)),
            ("Treble", _) => set(&mut self.treble, values::tone(val)),
            ("Loudness", "Master") => set(&mut self.loudness, values::flag(val)),
            ("NightMode", _) => set(&mut self.night, values::flag(val)),
            ("DialogLevel", _) => set(
                &mut self.speech,
                val.trim().parse::<u8>().ok().map(|level| level > 0),
            ),
            ("SurroundEnable" | "SurroundEnabled", _) => set(&mut self.surround, values::flag(val)),
            ("SurroundLevel", _) => set(&mut self.surround_tv, values::level(val)),
            ("MusicSurroundLevel", _) => set(&mut self.surround_music, values::level(val)),
            ("SubEnable" | "SubEnabled", _) => set(&mut self.sub_on, values::flag(val)),
            ("SubGain", _) => set(&mut self.sub_gain, values::level(val)),
            _ => true,
        };
        if !applied {
            warn!("skipping RenderingControl {name}={val:?}: not a valid value");
        }
    }
}

/// `AVTransport` state a read or an event reported; `None` fields were not in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransportChange {
    pub state: Option<TransportState>,
    pub actions: Option<Actions>,
    pub play_mode: Option<PlayMode>,
    pub crossfade: Option<bool>,
    /// Only events carry it.
    pub valid: Option<ValidModes>,
    /// `AVTransportURI` (`CurrentURI` in `GetMediaInfo`).
    pub uri: Option<String>,
    /// `AVTransportURIMetaData`, DIDL still encoded.
    pub uri_meta: Option<String>,
    /// `CurrentTrackMetaData` (`TrackMetaData` in `GetPositionInfo`), DIDL still encoded.
    pub track_meta: Option<String>,
    /// `CurrentTrackURI` (`TrackURI` in `GetPositionInfo`).
    pub track_uri: Option<String>,
    pub sleep_generation: Option<u32>,
}

impl TransportChange {
    pub fn from_vars(vars: &[Var]) -> Self {
        let mut change = Self::default();
        for var in vars {
            change.apply(&var.name, &var.val);
        }
        change
    }

    /// Fold one variable in, by its event name or its SOAP response name.
    pub fn apply(&mut self, name: &str, val: &str) {
        let applied = match name {
            "TransportState" | "CurrentTransportState" => {
                set(&mut self.state, values::transport_state(val))
            }
            "CurrentTransportActions" | "Actions" => {
                set(&mut self.actions, Some(values::actions(val)))
            }
            "CurrentPlayMode" | "PlayMode" => set(&mut self.play_mode, values::play_mode(val)),
            "CurrentCrossfadeMode" | "CrossfadeMode" => set(&mut self.crossfade, values::flag(val)),
            "CurrentValidPlayModes" => set(&mut self.valid, Some(values::valid_modes(val))),
            "AVTransportURI" | "CurrentURI" => set(&mut self.uri, Some(val.to_owned())),
            "AVTransportURIMetaData" | "CurrentURIMetaData" => {
                set(&mut self.uri_meta, Some(val.to_owned()))
            }
            "CurrentTrackMetaData" | "TrackMetaData" => {
                set(&mut self.track_meta, Some(val.to_owned()))
            }
            "CurrentTrackURI" | "TrackURI" => set(&mut self.track_uri, Some(val.to_owned())),
            "SleepTimerGeneration" | "CurrentSleepTimerGeneration" => {
                set(&mut self.sleep_generation, val.trim().parse().ok())
            }
            _ => true,
        };
        if !applied {
            warn!("skipping AVTransport {name}={val:?}: not a valid value");
        }
    }
}

/// Store `value` if it parsed; false when it did not.
fn set<T>(field: &mut Option<T>, value: Option<T>) -> bool {
    let parsed = value.is_some();
    if parsed {
        *field = value;
    }
    parsed
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::model::Repeat;
    use crate::wire::tests::notify_body;

    fn level(v: i8) -> Option<Level> {
        Level::new(v)
    }

    #[test]
    fn the_playbar_reports_home_theatre_values() {
        let change = RenderingChange::from_vars(&parse_last_change(&notify_body("001")).unwrap());
        assert_eq!(
            change,
            RenderingChange {
                volume: Volume::new(32),
                volume_lf: Volume::new(100),
                volume_rf: Volume::new(100),
                mute: Some(false),
                bass: Tone::new(0),
                treble: Tone::new(0),
                loudness: Some(true),
                night: Some(false),
                speech: Some(false),
                surround: Some(true),
                surround_tv: level(0),
                surround_music: level(0),
                sub_on: Some(true),
                sub_gain: level(0),
            }
        );
    }

    #[rstest]
    #[case::library("005", Volume::new(18))]
    #[case::gallery("007", Volume::new(24))]
    fn speakers_without_home_theatre_report_no_night_mode(
        #[case] capture: &str,
        #[case] volume: Option<Volume>,
    ) {
        let change = RenderingChange::from_vars(&parse_last_change(&notify_body(capture)).unwrap());
        assert_eq!(
            (change.volume, change.night, change.speech, change.surround),
            (volume, None, None, None)
        );
    }

    #[test]
    fn an_incremental_event_carries_only_what_changed() {
        let change = RenderingChange::from_vars(&parse_last_change(&notify_body("029")).unwrap());
        assert_eq!(
            change,
            RenderingChange {
                sub_on: Some(true),
                sub_gain: level(0),
                ..RenderingChange::default()
            }
        );
    }

    #[rstest]
    #[case::sub_enable_soap_spelling("SubEnable")]
    #[case::sub_enabled_event_spelling("SubEnabled")]
    fn both_sub_spellings_map_to_one_field(#[case] name: &str) {
        let mut change = RenderingChange::default();
        change.apply(name, None, "1");
        assert_eq!(change.sub_on, Some(true));
    }

    #[rstest]
    #[case::surround_enable_soap_spelling("SurroundEnable")]
    #[case::surround_enabled_event_spelling("SurroundEnabled")]
    fn both_surround_spellings_map_to_one_field(#[case] name: &str) {
        let mut change = RenderingChange::default();
        change.apply(name, None, "1");
        assert_eq!(change.surround, Some(true));
    }

    #[rstest]
    #[case::library_spotify_paused(
        "008",
        TransportState::Paused,
        Actions { play: true, stop: true, ..Actions::default() },
        "x-sonos-vli:RINCON_02AABBCC211301400:2,spotify:00000000000000000000000000000001"
    )]
    #[case::studio_loft_tv_playing(
        "002",
        TransportState::Playing,
        Actions { play: true, ..Actions::default() },
        "x-sonos-htastream:RINCON_02AABBCC311101400:spdif"
    )]
    #[case::gallery_line_in_paused(
        "010",
        TransportState::Paused,
        Actions { play: true, stop: true, ..Actions::default() },
        "x-rincon-stream:RINCON_02AABBCC121601400:0"
    )]
    fn transport_events_decode(
        #[case] capture: &str,
        #[case] state: TransportState,
        #[case] actions: Actions,
        #[case] uri: &str,
    ) {
        let change = TransportChange::from_vars(&parse_last_change(&notify_body(capture)).unwrap());
        assert_eq!(
            (
                change.state,
                change.actions,
                change.uri.as_deref(),
                change.valid,
                change.sleep_generation
            ),
            (
                Some(state),
                Some(actions),
                Some(uri),
                Some(ValidModes::NONE),
                Some(0)
            )
        );
        assert_eq!(
            (change.play_mode, change.crossfade),
            (
                Some(PlayMode {
                    shuffle: false,
                    repeat: Repeat::Off
                }),
                Some(false)
            )
        );
    }

    #[rstest]
    #[case::studio_loft("003", "32")]
    #[case::gallery("020", "24")]
    fn group_rendering_events_are_plain_properties(#[case] capture: &str, #[case] volume: &str) {
        let properties = parse_properties(&notify_body(capture)).unwrap();
        assert_eq!(
            properties,
            vec![
                ("GroupVolume".to_owned(), volume.to_owned()),
                ("GroupMute".to_owned(), "0".to_owned()),
                ("GroupVolumeChangeable".to_owned(), "1".to_owned()),
            ]
        );
    }

    #[test]
    fn the_topology_event_carries_the_zone_group_state() {
        let properties = parse_properties(&notify_body("004")).unwrap();
        let (_, state) = properties
            .iter()
            .find(|(name, _)| name == "ZoneGroupState")
            .unwrap();
        let topology = crate::wire::topology::parse(state).unwrap();
        assert_eq!(topology.rooms.len(), 3);
    }

    #[rstest]
    #[case::not_xml("<e:propertyset")]
    #[case::no_last_change("<e:propertyset xmlns:e=\"urn:schemas-upnp-org:event-1-0\"/>")]
    #[case::last_change_not_xml("<p><LastChange>&lt;Event</LastChange></p>")]
    #[case::no_instance("<p><LastChange>&lt;Event/&gt;</LastChange></p>")]
    fn bad_events_are_errors_not_panics(#[case] body: &str) {
        assert!(parse_last_change(body).is_err());
    }

    #[test]
    fn bad_values_are_skipped() {
        let mut change = RenderingChange::default();
        change.apply("Volume", Some("Master"), "loud");
        change.apply("Bass", None, "99");
        assert_eq!(change, RenderingChange::default());
    }
}
