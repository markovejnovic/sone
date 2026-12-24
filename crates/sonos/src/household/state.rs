use std::time::{Duration, Instant};

use log::{debug, warn};

use crate::model::{
    GroupId, HomeTheatre, Level, Rendering, RoomId, SleepTimer, Source, SubSettings, Track,
    Transport, Volume,
};
use crate::plan::{Stereo, classify_source, derived_valid_modes};
use crate::wire::actions::{self, Action, Channel, EqType};
use crate::wire::didl::{self, Didl};
use crate::wire::lastchange::{RenderingChange, TransportChange};
use crate::wire::soap::Args;
use crate::wire::topology::RoomTopology;

const ECHO_WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
struct Awaiting<C> {
    values: C,
    until: Option<Instant>,
}

impl<C: Default> Awaiting<C> {
    fn at(&mut self, now: Instant) -> &mut C {
        if self.until.is_some_and(|until| now >= until) {
            *self = Self::default();
        }
        &mut self.values
    }

    fn renew(&mut self, now: Instant) -> &mut C {
        self.until = Some(now + ECHO_WAIT);
        &mut self.values
    }
}

/// The report is older than the last write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stale;

fn take<T: Copy + PartialEq>(
    known: &mut Option<T>,
    awaited: &mut Option<T>,
    reported: Option<T>,
) -> Result<(), Stale> {
    let Some(value) = reported else {
        return Ok(());
    };
    if awaited.is_some_and(|wrote| wrote != value) {
        return Err(Stale);
    }
    *awaited = None;
    *known = Some(value);
    Ok(())
}

macro_rules! rendering_fields {
    ($apply:ident) => {
        $apply!(volume);
        $apply!(volume_lf);
        $apply!(volume_rf);
        $apply!(mute);
        $apply!(bass);
        $apply!(treble);
        $apply!(loudness);
        $apply!(night);
        $apply!(speech);
        $apply!(surround);
        $apply!(surround_tv);
        $apply!(surround_music);
        $apply!(sub_on);
        $apply!(sub_gain);
    };
}

#[derive(Debug)]
pub struct RoomEntry {
    pub topo: RoomTopology,
    pub known: RenderingChange,
    awaiting: Awaiting<RenderingChange>,
}

impl RoomEntry {
    pub fn new(topo: RoomTopology) -> Self {
        Self {
            topo,
            known: RenderingChange::default(),
            awaiting: Awaiting::default(),
        }
    }

    pub fn absorb(&mut self, change: &RenderingChange, now: Instant) {
        let awaited = self.awaiting.at(now);
        let known = &mut self.known;
        let mut stale = false;
        macro_rules! absorb {
            ($field:ident) => {
                stale |= take(&mut known.$field, &mut awaited.$field, change.$field).is_err();
            };
        }
        rendering_fields!(absorb);
        if stale {
            debug!(
                "{}: dropping a report older than the last write: {change:?}",
                self.topo.name
            );
        }
    }

    pub fn wrote(&mut self, change: &RenderingChange, now: Instant) {
        let awaited = self.awaiting.renew(now);
        let known = &mut self.known;
        macro_rules! wrote {
            ($field:ident) => {
                if let Some(value) = change.$field {
                    known.$field = Some(value);
                    awaited.$field = Some(value);
                }
            };
        }
        rendering_fields!(wrote);
    }

    pub fn rendering(&self) -> Option<Rendering> {
        let known = &self.known;
        Some(Rendering {
            volume: known.volume?,
            mute: known.mute?,
            bass: known.bass?,
            treble: known.treble?,
            loudness: known.loudness?,
            balance: if self.topo.pair {
                known
                    .volume_lf
                    .zip(known.volume_rf)
                    .map(|(left, right)| Stereo { left, right }.balance())
            } else {
                None
            },
            home_theatre: known.night.map(|night| HomeTheatre {
                night,
                speech: known.speech.unwrap_or(false),
                surround: known.surround.unwrap_or(false),
                surround_tv: known.surround_tv.unwrap_or(Level::ZERO),
                surround_music: known.surround_music.unwrap_or(Level::ZERO),
            }),
            sub: if self.topo.sub {
                known.sub_on.map(|on| SubSettings {
                    on,
                    gain: known.sub_gain.unwrap_or(Level::ZERO),
                })
            } else {
                None
            },
        })
    }
}

#[derive(Debug)]
pub struct GroupEntry {
    pub id: GroupId,
    pub coordinator: RoomId,
    pub members: Vec<RoomId>,
    pub volume: Option<Volume>,
    pub mute: Option<bool>,
    pub known: TransportChange,
    pub source_didl: Option<Didl>,
    pub track_didl: Option<Didl>,
    pub sleep: Option<SleepTimer>,
    pub sleep_generation_read: Option<u32>,
    awaiting: Awaiting<GroupLevels>,
}

#[derive(Debug, Default)]
struct GroupLevels {
    volume: Option<Volume>,
    mute: Option<bool>,
}

impl GroupEntry {
    pub fn new(id: GroupId, coordinator: RoomId, members: Vec<RoomId>) -> Self {
        Self {
            id,
            coordinator,
            members,
            volume: None,
            mute: None,
            known: TransportChange::default(),
            source_didl: None,
            track_didl: None,
            sleep: None,
            sleep_generation_read: None,
            awaiting: Awaiting::default(),
        }
    }

    pub fn report_volume(&mut self, volume: Volume, now: Instant) {
        let awaited = &mut self.awaiting.at(now).volume;
        if take(&mut self.volume, awaited, Some(volume)).is_err() {
            debug!(
                "{}: dropping group volume {volume:?}, older than the last write",
                self.coordinator
            );
        }
    }

    pub fn report_mute(&mut self, mute: bool, now: Instant) {
        let awaited = &mut self.awaiting.at(now).mute;
        if take(&mut self.mute, awaited, Some(mute)).is_err() {
            debug!(
                "{}: dropping group mute {mute}, older than the last write",
                self.coordinator
            );
        }
    }

    pub fn wrote_volume(&mut self, volume: Volume, now: Instant) {
        self.volume = Some(volume);
        self.awaiting.renew(now).volume = Some(volume);
    }

    pub fn wrote_mute(&mut self, mute: bool, now: Instant) {
        self.mute = Some(mute);
        self.awaiting.renew(now).mute = Some(mute);
    }

    pub fn absorb(&mut self, change: TransportChange) {
        if let Some(meta) = &change.uri_meta {
            self.source_didl = decode(meta);
        }
        if let Some(meta) = &change.track_meta {
            self.track_didl = decode(meta);
        }
        let known = &mut self.known;
        known.state = change.state.or(known.state);
        known.actions = change.actions.or(known.actions);
        known.play_mode = change.play_mode.or(known.play_mode);
        known.crossfade = change.crossfade.or(known.crossfade);
        known.valid = change.valid.or(known.valid);
        known.uri = change.uri.or_else(|| known.uri.take());
        known.uri_meta = change.uri_meta.or_else(|| known.uri_meta.take());
        known.track_meta = change.track_meta.or_else(|| known.track_meta.take());
        known.track_uri = change.track_uri.or_else(|| known.track_uri.take());
        known.sleep_generation = change.sleep_generation.or(known.sleep_generation);
    }

    pub fn transport(&self) -> Option<Transport> {
        let known = &self.known;
        let source = classify_source(known.uri.as_deref().unwrap_or_default());
        Some(Transport {
            state: known.state?,
            actions: known.actions.unwrap_or_default(),
            track: self.track(&source),
            play_mode: known.play_mode.unwrap_or_default(),
            valid: known.valid.unwrap_or_else(|| derived_valid_modes(&source)),
            crossfade: known.crossfade.unwrap_or(false),
            sleep: self.sleep,
            source,
        })
    }

    fn track(&self, source: &Source) -> Option<Track> {
        match source {
            Source::Tv(_) | Source::LineIn | Source::Nothing => None,
            Source::Radio => Some(Track {
                title: self.source_didl.as_ref()?.title.clone()?,
                artist: self
                    .track_didl
                    .as_ref()
                    .and_then(|didl| didl.stream_content.clone()),
                album: None,
            }),
            Source::Spotify | Source::AirPlay | Source::Queue | Source::Other(_) => {
                let didl = self.track_didl.as_ref()?;
                Some(Track {
                    title: didl.title.clone()?,
                    artist: didl.creator.clone(),
                    album: didl.album.clone(),
                })
            }
        }
    }
}

fn decode(meta: &str) -> Option<Didl> {
    didl::parse(meta).unwrap_or_else(|err| {
        warn!("skipping unparsable track metadata: {err}");
        None
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomRead {
    Volume(Channel),
    Mute,
    Bass,
    Treble,
    Loudness,
    Eq(EqType),
}

impl RoomRead {
    pub const ESSENTIAL: [Self; 5] = [
        Self::Volume(Channel::Master),
        Self::Mute,
        Self::Bass,
        Self::Treble,
        Self::Loudness,
    ];

    pub fn action(self) -> Action {
        match self {
            Self::Volume(channel) => actions::get_volume(channel),
            Self::Mute => actions::get_mute(),
            Self::Bass => actions::get_bass(),
            Self::Treble => actions::get_treble(),
            Self::Loudness => actions::get_loudness(),
            Self::Eq(eq) => actions::get_eq(eq),
        }
    }

    pub fn change(self, args: &Args) -> RenderingChange {
        let mut change = RenderingChange::default();
        let (name, channel, arg) = match self {
            Self::Volume(channel) => ("Volume", Some(channel.into_str()), "CurrentVolume"),
            Self::Mute => ("Mute", None, "CurrentMute"),
            Self::Bass => ("Bass", None, "CurrentBass"),
            Self::Treble => ("Treble", None, "CurrentTreble"),
            Self::Loudness => ("Loudness", None, "CurrentLoudness"),
            Self::Eq(eq) => (eq.into_str(), None, "CurrentValue"),
        };
        if let Some(value) = args.get(arg) {
            change.apply(name, channel, value);
        }
        change
    }
}

pub fn room_extras(topo: &RoomTopology) -> Vec<RoomRead> {
    let mut reads = vec![RoomRead::Eq(EqType::NightMode)];
    if topo.pair {
        reads.extend([RoomRead::Volume(Channel::Lf), RoomRead::Volume(Channel::Rf)]);
    }
    if topo.sub {
        reads.extend([
            RoomRead::Eq(EqType::SubEnable),
            RoomRead::Eq(EqType::SubGain),
        ]);
    }
    if !topo.satellites.is_empty() {
        reads.extend(HOME_THEATRE_READS);
    }
    reads
}

pub const HOME_THEATRE_READS: [RoomRead; 4] = [
    RoomRead::Eq(EqType::DialogLevel),
    RoomRead::Eq(EqType::SurroundEnable),
    RoomRead::Eq(EqType::SurroundLevel),
    RoomRead::Eq(EqType::MusicSurroundLevel),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupRead {
    TransportInfo,
    TransportActions,
    MediaInfo,
    PositionInfo,
    TransportSettings,
    Crossfade,
    Sleep,
    Volume,
    Mute,
}

impl GroupRead {
    pub const ESSENTIAL: [Self; 6] = [
        Self::TransportInfo,
        Self::TransportActions,
        Self::MediaInfo,
        Self::PositionInfo,
        Self::Volume,
        Self::Mute,
    ];

    pub const EXTRAS: [Self; 3] = [Self::TransportSettings, Self::Crossfade, Self::Sleep];

    /// What a changed transport state leaves out of date.
    pub const AFTER_A_MOVE: [Self; 3] =
        [Self::TransportActions, Self::MediaInfo, Self::PositionInfo];

    pub fn action(self) -> Action {
        match self {
            Self::TransportInfo => actions::get_transport_info(),
            Self::TransportActions => actions::get_current_transport_actions(),
            Self::MediaInfo => actions::get_media_info(),
            Self::PositionInfo => actions::get_position_info(),
            Self::TransportSettings => actions::get_transport_settings(),
            Self::Crossfade => actions::get_crossfade_mode(),
            Self::Sleep => actions::get_remaining_sleep_timer_duration(),
            Self::Volume => actions::get_group_volume(),
            Self::Mute => actions::get_group_mute(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddrV4};

    use rstest::rstest;

    use super::*;
    use crate::model::PlayerId;

    const WROTE: u8 = 90;

    fn room_id() -> RoomId {
        RoomId::new(PlayerId::try_new("RINCON_02AABBCC311101400").expect("a valid player id"))
    }

    fn volume(v: u8) -> Volume {
        Volume::try_new(v).expect("a volume in 0..=100")
    }

    fn room_volume(v: u8) -> RenderingChange {
        RenderingChange {
            volume: Some(volume(v)),
            ..RenderingChange::default()
        }
    }

    #[rstest]
    #[case::a_stale_report_before_the_echo(&[(600, 44)], WROTE)]
    #[case::earlier_writes_echoing_late(&[(30, 88), (60, 89)], WROTE)]
    #[case::stale_then_the_echo(&[(600, 44), (700, 90)], WROTE)]
    #[case::the_echo_then_another_controller(&[(50, 90), (900, 50)], 50)]
    #[case::a_report_after_the_wait(&[(2_100, 44)], 44)]
    fn a_room_write_waits_for_its_echo(#[case] reports: &[(u64, u8)], #[case] expected: u8) {
        let start = Instant::now();
        let mut entry = RoomEntry::new(RoomTopology {
            id: room_id(),
            name: "Living Room".into(),
            group: GroupId::new("RINCON_02AABBCC311101400:1"),
            addr: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1400),
            pair: false,
            satellites: Vec::new(),
            sub: false,
        });
        entry.absorb(&room_volume(44), start);
        entry.wrote(&room_volume(WROTE), start);
        for &(after_ms, v) in reports {
            entry.absorb(&room_volume(v), start + Duration::from_millis(after_ms));
        }
        assert_eq!(entry.known.volume, Some(volume(expected)));
    }

    #[rstest]
    #[case::a_stale_report_before_the_echo(&[(600, 44)], WROTE)]
    #[case::stale_then_the_echo(&[(600, 44), (700, 90)], WROTE)]
    #[case::the_echo_then_another_controller(&[(50, 90), (900, 50)], 50)]
    #[case::a_report_after_the_wait(&[(2_100, 44)], 44)]
    fn a_group_volume_write_waits_for_its_echo(
        #[case] reports: &[(u64, u8)],
        #[case] expected: u8,
    ) {
        let start = Instant::now();
        let mut group = GroupEntry::new(
            GroupId::new("RINCON_02AABBCC311101400:1"),
            room_id(),
            vec![room_id()],
        );
        group.report_volume(volume(44), start);
        group.wrote_volume(volume(WROTE), start);
        for &(after_ms, v) in reports {
            group.report_volume(volume(v), start + Duration::from_millis(after_ms));
        }
        assert_eq!(group.volume, Some(volume(expected)));
    }
}
