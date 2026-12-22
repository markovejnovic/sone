//! The Sonos household on the local network, without GPUI.
//!
//! [`Household::start`] finds the players (mDNS `_sonos._tcp`, or [`Config::seeds`]), reads the
//! topology and a snapshot of every room, subscribes to events (falling back to polling when no
//! NOTIFY arrives), and publishes a [`HouseholdState`] after every batch of changes on the
//! [`Update`] channel. [`Household::send`] takes [`Command`]s; writes are coalesced per player and
//! control (one in flight, latest value wins, 50 ms floor). [`Overlay`] is the optimistic layer
//! the UI keeps over the published state.
//!
//! Everything runs on plain threads with blocking `std::net` I/O: one actor that owns the state
//! and every timer, six I/O workers and one GENA listener; discovery is a Bonjour browse whose
//! replies run on a dispatch queue.
//!
//! Additions to the contract in `docs/architecture.md` section 4.1:
//!
//! - [`RoomId::new`], [`GroupId::new`] and [`PlayerId::new`] are public, so the UI's tests can
//!   build a [`HouseholdState`] by hand; the household itself only hands out ids from the topology.
//! - [`Config::new`] fills the defaults (no seeds, callback port 3400, 10 s discovery, the system
//!   clock) around the one choice that must be explicit, [`Writes`]. [`WallClock::shifted`] and
//!   [`ClockShift`] let tests make the Mac seem to have slept.
//! - [`Command::Resync`] tells the household the Mac woke or its network changed; it notices both
//!   itself within 30 s.
//! - [`Activity`], [`Track`], [`PlayMode`], [`Repeat`], [`ValidModes`], [`Actions`],
//!   [`TransportState`] and [`TvInput`] are spelled out as types; [`Overlay::get`],
//!   [`HouseholdState::room`], [`HouseholdState::group_of`], [`ControlKey::room`],
//!   [`Volume::clamped`], [`Tone::clamped`] and [`Level::clamped`] are conveniences.
//! - The household's own rules, for the UI to draw by: [`Transport::is_playing`],
//!   [`Transport::play_pause`] (what the centre key does, a [`PlayPause`]) and
//!   [`Room::cmp_by_name`] (the tray's name order).
//! - [`HouseholdState::searching`] says a search runs, so the UI can tell a lost household (every
//!   room unreachable) that is being looked for from one that was not found.
//! - [`StartError`] says why the household could not start.
//! - Model types derive `PartialEq` and `Eq` as well, so states compare (the household publishes
//!   only states that differ from the last one); [`HouseholdState::discovering`] is the state
//!   before anything is found; [`Overlay`] implements `Default`, and [`Overlay::shown`] takes and
//!   returns the control's own type (`Volume`, `bool`, ...) as well as [`Shown`].
//!
//! Semantics the signatures do not carry: [`Fault::Refused`] holds the UPnP `errorCode`, or the
//! HTTP status when the fault body has none; [`Fault::NotApplied`] also answers a transport key
//! the source does not offer (TV play/pause). [`Notice::PausedAll`] names every room of each group
//! it paused or skipped; [`Notice::Grouped`] and [`Notice::Ungrouped`] come once the topology
//! shows every change, never when one fails (its [`Fault::NotApplied`] says so) nor when there was
//! nothing to do. While [`Phase::Discovering`], the rooms go out once the speakers they draw are
//! described (at most 1 s after the topology); [`Phase::Ready`] comes once what the main screen
//! draws is in (volume, mute, tone, loudness; transport, source, track, group volume), or 300 ms
//! after the descriptions; home theatre, sub and balance follow. Models are recognised by
//! `displayName` first, so a One SL reports [`Model::OneSl`] whatever its `modelNumber` (`S22`,
//! `S38`).

mod command;
mod household;
mod model;
mod overlay;
mod plan;
mod slot;
mod wire;

pub use command::{
    Activity, Change, Command, ControlKey, Eq, Fault, Notice, SleepSet, SurroundTarget, Target,
    TransportOp, Update,
};
pub use household::{ClockShift, Config, Household, StartError, WallClock, Writes};
pub use model::{
    Actions, Events, Group, GroupId, HomeTheatre, HouseholdState, InvalidPlayerId, Level, Makeup,
    MembershipChange, Model, Phase, PlayMode, PlayerId, Reach, Rendering, Repeat, Room, RoomId,
    SleepTimer, Source, SubSettings, Tone, Track, Transport, TransportState, TvInput, ValidModes,
    Volume,
};
pub use overlay::{Overlay, Shown, ShownMismatch};
pub use plan::PlayPause;
