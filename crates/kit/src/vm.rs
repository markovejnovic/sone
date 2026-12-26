use std::{ops::Range, time::Instant};

use derive_more::Display;
use gpui::SharedString;
use nutype::nutype;
pub use sone_art::Art;
use sone_units::{Level, Tone, Volume, VolumeStep};
use strum::IntoStaticStr;

/// Which room a key stands for.
#[derive(Clone, Debug, Display, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomKey(SharedString);

impl RoomKey {
    #[must_use]
    pub const fn new(id: SharedString) -> Self {
        Self(id)
    }
}

/// One typed decimal digit.
#[nutype(
    const_fn,
    validate(less_or_equal = 9),
    derive(Clone, Copy, Debug, Display, PartialEq, Eq, Hash)
)]
pub struct Digit(u8);

impl Digit {
    /// `0` to `9`, in order.
    pub fn all() -> impl Iterator<Item = Self> {
        (0..=9).filter_map(|digit| Self::try_new(digit).ok())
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
    /// The sheet of rooms, while it is up.
    pub rooms: Option<RoomsSheet>,
    pub flashes: Vec<Flash>,
}

/// Which rooms play together, and how loud each is.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomsSheet {
    /// Every room, by name, so that none moves as it joins or leaves.
    pub rooms: Vec<SheetRoom>,
    /// The group's volume, absent for a room on its own.
    pub group: Option<SheetGroup>,
    pub message: Option<SharedString>,
    pub can_group_all: bool,
    pub can_ungroup_all: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetRoom {
    pub room: RoomKey,
    pub name: SharedString,
    pub art: Art,
    pub picture: PictureState,
    pub member: Member,
    /// The room's tick does nothing: it is the only room of its group, or it cannot be moved.
    pub locked: bool,
    /// The speakers have yet to show the change asked of them.
    pub pending: bool,
}

/// Whether a room is in the group the sheet is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    In { volume: Option<Volume>, muted: bool },
    Out { note: SharedString },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetGroup {
    pub volume: Option<Volume>,
    pub muted: bool,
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
}

impl TrayKey {
    #[must_use]
    pub fn offline(&self) -> bool {
        self.picture == PictureState::Offline
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Current {
    pub room: RoomKey,
    pub name: SharedString,
    pub with: Option<With>,
    pub art: Art,
    pub behind: Option<Art>,
    pub picture: PictureState,
    pub flags: Vec<Flag>,
    pub volume: VolumeReadout,
    pub line: Line,
    pub transport: TransportKeys,
    pub muted: bool,
    pub sound: SoundPage,
}

impl Current {
    #[must_use]
    pub fn offline(&self) -> bool {
        self.picture == PictureState::Offline
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct With {
    pub first: SharedString,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PictureState {
    Playing { volume: Volume },
    Muted,
    Paused,
    Offline,
}

/// What the display's numeral reads.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeReadout {
    /// The volume to show and to turn, `None` when there is none to turn.
    pub value: Option<Volume>,
    pub caption: Option<Caption>,
    /// The digits typed so far, if any.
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
    /// Playing, with nothing to pause it by.
    Plate(Plate),
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plate {
    Tv,
    LineIn,
    Source(SharedString),
    Unnamed,
}

impl Plate {
    #[must_use]
    pub fn label(&self) -> SharedString {
        match self {
            Self::Tv => SharedString::new_static("TV AUDIO"),
            Self::LineIn => SharedString::new_static("LINE-IN"),
            Self::Source(name) => name.to_uppercase().into(),
            Self::Unnamed => SharedString::new_static("PLAYING"),
        }
    }
}

/// A sound setting worth a word beside the room's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, IntoStaticStr)]
#[strum(serialize_all = "UPPERCASE", const_into_str)]
pub enum Flag {
    Night,
    Speech,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundPage {
    pub bass: Tone,
    pub treble: Tone,
    pub loudness: bool,
    pub home_theatre: Option<HomeTheatre>,
    pub balance: Option<Tone>,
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
    pub level: Level,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flash {
    pub control: Control,
    pub since: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// The room this far into the tray, from `0`.
    RoomAt(usize),
    TogglePage(Page),
    ToggleRooms,
    /// Adds the room to the selected room's group, or takes it out.
    ToggleMember(RoomKey),
    GroupAll,
    UngroupAll,
    /// One room's own volume, grouped or not.
    RoomVolume(RoomKey, Gesture<Volume>),
    RoomVolumeStep(RoomKey, VolumeStep),
    ToggleRoomMute(RoomKey),
    Back,
    PlayPause,
    Previous,
    Next,
    VolumeStep(VolumeStep),
    Volume(Gesture<Volume>),
    Digit(Digit),
    DeleteDigit,
    CommitEntry,
    StartEntry,
    ToggleMute,
    PauseAll,
    Bass(Gesture<Tone>),
    Treble(Gesture<Tone>),
    Balance(Gesture<Tone>),
    Loudness(bool),
    Night(bool),
    Speech(bool),
    Surround(bool),
    SurroundLevel(Gesture<Level>),
    Sub(bool),
    SubLevel(Gesture<Level>),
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
