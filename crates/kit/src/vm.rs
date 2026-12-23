use std::{ops::Range, time::Instant};

use gpui::SharedString;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomKey(pub SharedString);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Art {
    Five,
    FivePair,
    OneSl,
    OneSlPair,
    Play1,
    Play1Pair,
    Playbar,
    Sub,
    Generic,
    GenericPair,
}

impl Art {
    pub const ALL: [Self; 10] = [
        Self::Five,
        Self::FivePair,
        Self::OneSl,
        Self::OneSlPair,
        Self::Play1,
        Self::Play1Pair,
        Self::Playbar,
        Self::Sub,
        Self::Generic,
        Self::GenericPair,
    ];

    #[must_use]
    pub const fn stem(self) -> &'static str {
        match self {
            Self::Five => "five",
            Self::FivePair => "five-pair",
            Self::OneSl => "one-sl",
            Self::OneSlPair => "one-sl-pair",
            Self::Play1 => "play1",
            Self::Play1Pair => "play1-pair",
            Self::Playbar => "playbar",
            Self::Sub => "sub",
            Self::Generic => "generic",
            Self::GenericPair => "generic-pair",
        }
    }

    #[must_use]
    pub const fn sits_low(self) -> bool {
        match self {
            Self::Playbar | Self::FivePair => true,
            Self::Five
            | Self::OneSl
            | Self::OneSlPair
            | Self::Play1
            | Self::Play1Pair
            | Self::Sub
            | Self::Generic
            | Self::GenericPair => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vm {
    pub phase: Phase,
    pub polling: bool,
    pub tray: Vec<TrayKey>,
    pub bracket: Option<Range<usize>>,
    pub current: Option<Current>,
    pub page: Page,
    pub flashes: Vec<Flash>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Blank,
    Discovering,
    NoneFound,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Keypad,
    Sound,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrayKey {
    pub room: RoomKey,
    pub name: SharedString,
    pub art: Art,
    pub picture: PictureState,
    pub selected: bool,
    pub offline: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Current {
    pub room: RoomKey,
    pub name: SharedString,
    pub with: Option<With>,
    pub art: Art,
    pub behind: Option<Art>,
    pub picture: PictureState,
    pub flags: Vec<SharedString>,
    pub level: Level,
    pub line: Line,
    pub transport: TransportKeys,
    pub volume_controls: bool,
    pub muted: bool,
    pub equalizer: bool,
    pub sound: SoundPage,
}

#[derive(Clone, Debug, PartialEq)]
pub struct With {
    pub first: SharedString,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PictureState {
    Playing { volume: u8 },
    Muted,
    Paused,
    Offline,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    pub value: Option<u8>,
    pub caption: Option<Caption>,
    pub entry: Option<SharedString>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Caption {
    GroupVolume,
    Offline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceTag {
    Spotify,
    AirPlay,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Playing {
        tag: Option<SourceTag>,
        title: SharedString,
        rest: Option<SharedString>,
    },
    Nothing,
    Message(SharedString),
    Offline(SharedString),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TransportKeys {
    pub previous: bool,
    pub center: Center,
    pub next: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Center {
    Play,
    Pause,
    Stop,
    Plate(SharedString),
    Disabled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundPage {
    pub bass: i8,
    pub treble: i8,
    pub loudness: bool,
    pub home_theatre: Option<HomeTheatre>,
    pub balance: Option<i8>,
    pub sub: Option<Channel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HomeTheatre {
    pub night: bool,
    pub speech: bool,
    pub surround: Channel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Channel {
    pub on: bool,
    pub level: i8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flash {
    pub control: Control,
    pub since: Instant,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Control {
    Bass,
    Treble,
    Balance,
    Loudness,
    Night,
    Speech,
    Surround,
    SurroundLevel,
    Sub,
    SubLevel,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    SelectRoom(RoomKey),
    StepRoom(Direction),
    RoomAt(usize),
    TogglePage(Page),
    Back,
    PlayPause,
    Previous,
    Next,
    VolumeStep(i16),
    Volume(Gesture<u8>),
    Digit(u8),
    DeleteDigit,
    CommitEntry,
    StartEntry,
    ToggleMute,
    PauseAll,
    Bass(Gesture<i8>),
    Treble(Gesture<i8>),
    Balance(Gesture<i8>),
    Loudness(bool),
    Night(bool),
    Speech(bool),
    Surround(bool),
    SurroundLevel(Gesture<i8>),
    Sub(bool),
    SubLevel(Gesture<i8>),
    SearchAgain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gesture<T> {
    Begin,
    Set(T),
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Previous,
    Next,
}
