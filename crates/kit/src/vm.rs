//! The view model screens render and the intents they emit (docs/architecture.md section 6.2).
//!
//! Only the binary knows both the household and the UI: it builds a [`Vm`] from its state and
//! turns each [`Intent`] into overlay entries and household commands. Every screen state is
//! therefore reproducible from a plain value (see `fixtures`).
//!
//! This listing is binding for dial-screens and dial; architecture.md 6.2 mirrors it, without
//! `Copy`/`Eq`/`Hash` on small all-`Copy` types, `Eq`/`Hash` on [`Control`], and
//! [`Art::sits_low`].

use std::{ops::Range, time::Instant};

use gpui::SharedString;

/// A room, named by its visible player's id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomKey(pub SharedString);

/// A speaker drawing; `stem()` names its file in `dial-art`.
///
/// A stereo pair is its own drawing, `<stem>-pair`: two of the speaker side by side.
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

    /// The file stem in `dial-art` (`five-pair` for [`Art::FivePair`]).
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

    /// Wide, low drawings that the full display sets 2 pt lower (design.md section 2.4). The
    /// One SL, Play:1 and generic pairs are as tall as their single speaker, so they sit level.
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

/// Everything one frame of dial shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Vm {
    pub phase: Phase,
    /// Events are blocked; the title strip shows POLLING.
    pub polling: bool,
    pub tray: Vec<TrayKey>,
    /// Tray indices of the current room's group, when it has two or more rooms.
    pub bracket: Option<Range<usize>>,
    /// The selected room; `None` unless `phase` is `Ready`.
    pub current: Option<Current>,
    pub page: Page,
    /// Controls flashing after a failed write.
    pub flashes: Vec<Flash>,
}

/// Where discovery is (design.md section 7): blank for the first 400 ms, then discovering,
/// then either rooms or nothing after 10 s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Blank,
    Discovering,
    NoneFound,
    Ready,
}

/// What sits under the function row: the operating keys or the Sound page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    Keypad,
    Sound,
}

/// One room key in the tray.
#[derive(Clone, Debug, PartialEq)]
pub struct TrayKey {
    pub room: RoomKey,
    pub name: SharedString,
    pub art: Art,
    /// How the key's picture shows the room: a glow while its group plays, stepped back while
    /// it does not, grey while it does not answer.
    pub picture: PictureState,
    pub selected: bool,
    pub offline: bool,
}

/// The selected room and everything the display, keypad and Sound page show for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Current {
    pub room: RoomKey,
    pub name: SharedString,
    /// The other members: `first` for "+ Kitchen", `count` for "+ 2" and the compact "+ 1".
    pub with: Option<With>,
    pub art: Art,
    /// The first other member's drawing, drawn behind (grouped only).
    pub behind: Option<Art>,
    pub picture: PictureState,
    /// The header's annunciator flags, highest priority first: NIGHT, SPEECH.
    pub flags: Vec<SharedString>,
    pub level: Level,
    pub line: Line,
    pub transport: TransportKeys,
    /// The ruler, the mute button and the volume's keyboard shortcuts work (false while
    /// discovering or offline).
    pub volume_controls: bool,
    pub muted: bool,
    /// The equalizer button opens the Sound page (false while the room does not answer).
    pub equalizer: bool,
    pub sound: SoundPage,
}

/// The other members of the current room's group.
#[derive(Clone, Debug, PartialEq)]
pub struct With {
    pub first: SharedString,
    pub count: usize,
}

/// How the display draws the speaker picture (design.md section 5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PictureState {
    /// A floor pool whose strength follows `volume`.
    Playing {
        volume: u8,
    },
    Muted,
    Paused,
    Offline,
}

/// The numeral, its caption and the ruler.
#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    /// The volume, if the room answers.
    pub value: Option<u8>,
    /// What the numeral is when it is not the room's plain volume, if anything.
    pub caption: Option<Caption>,
    /// Digits typed so far; the display shows them with the caret and a `⏎` hint.
    pub entry: Option<SharedString>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Caption {
    GroupVolume,
    Offline,
}

/// The streaming service a room plays from, shown before the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceTag {
    /// Drawn as Spotify's mark.
    Spotify,
    /// Drawn as `AIRPLAY` in caps.
    AirPlay,
}

/// The now-playing line (design.md section 6.3).
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// `tag` is the streaming service, drawn before the title; `title` is drawn semibold,
    /// `rest` after a gap.
    Playing {
        tag: Option<SourceTag>,
        title: SharedString,
        rest: Option<SharedString>,
    },
    Nothing,
    /// A feedback message, drawn in `ink` for 3 s.
    Message(SharedString),
    Offline(SharedString),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TransportKeys {
    pub previous: bool,
    pub center: Center,
    pub next: bool,
}

/// The centre key of the transport row (design.md section 6.1).
#[derive(Clone, Debug, PartialEq)]
pub enum Center {
    Play,
    Pause,
    Stop,
    /// An inert label plate, `TV AUDIO` or the source in caps.
    Plate(SharedString),
    Disabled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundPage {
    pub bass: i8,
    pub treble: i8,
    pub loudness: bool,
    pub home_theatre: Option<HomeTheatre>,
    /// The balance of a stereo pair.
    pub balance: Option<i8>,
    pub sub: Option<Channel>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HomeTheatre {
    pub night: bool,
    pub speech: bool,
    pub surround: Channel,
}

/// A satellite's switch and level (-15..15).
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

/// A control that can flash after a failed write.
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

/// What a screen asks for. The binary turns these into overlay entries and household commands.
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

/// A continuous control's input: a drag begins, moves the value, and ends.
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
