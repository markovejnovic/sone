# dial: architecture

dial is a macOS app in Rust on GPUI 0.3 that controls the Sonos speakers on the local network.
The UI is specified in `docs/design.md`; the protocol in `docs/research/sonos.md`; what GPUI can
and cannot do in `docs/research/gpui.md`. This file says how the code is split, what talks to
what, the types at every seam, and how to prove the budgets.

## 0. Decisions

1. **Six crates in one workspace.** A GPUI-free protocol crate (`dial-sonos`) that tests
   headless, a dependency-free art crate (`dial-art`), and four GPUI crates stacked
   `dial-kit` → `dial-ui` → `dial-screens` → `dial` (the binary). Each build unit owns whole
   crates, so units never edit the same file.
2. **Plain `gpui` 0.3.0 + `gpui_platform` 0.3.0** (`font-kit`, `runtime_shaders`); no
   gpui-component (gpui.md section 4.7: 2.4x the build time, +5.4 MB, no runtime gain).
3. **No async runtime.** The household runs on its own threads with blocking `std::net` I/O
   and talks to the UI over `flume` channels; the UI awaits `recv_async` on a GPUI foreground
   task.
4. **Events first, polling as a fallback.** GENA subscriptions keep state live at zero idle
   cost; when no NOTIFY arrives within 3 s (the macOS firewall holds them for unsigned
   binaries), poll at 2 s while the window is key, 10 s while it is visible, never while hidden.
5. **Optimistic UI with a 500 ms quiet window**, coalesced writes (one in flight per player and
   control, latest value wins, 50 ms floor). The policy is two pure types in `dial-sonos`
   (`Slot`, `Overlay`) with property tests.
6. **Screens render a plain view model** (`dial_kit::vm::Vm`) and emit `Intent`s. Only the
   binary knows both the household and the UI; every screen state is reproducible from a named
   fixture without a network.
7. **Agents never change what the speakers play.** `DIAL_READ_ONLY=1` turns every write into a
   logged no-op; fixture mode (`DIAL_STATE`) starts no network at all (section 9).

## 1. Workspace

```
dial/
├── Cargo.toml                  workspace: members, [workspace.dependencies], lints, profiles
├── Cargo.lock                  seeded from the GPUI probe's lockfile
├── rust-toolchain.toml         1.100.0, minimal + rustfmt + clippy
├── clippy.toml
├── .gitignore                  /target, Python caches, .DS_Store
├── crates/
│   ├── sonos/      dial-sonos     discovery, topology, SOAP, GENA, polling, writes, state, overlay
│   ├── art/        dial-art       the speaker SVGs, embedded, and their layout records (generated)
│   ├── kit/        dial-kit       theme, layout maths, view model + fixtures, NSWindow, window shell, shots
│   ├── ui/         dial-ui        keys, legends, icons, pictures, faders, ruler, fault flash, printing, tooltips
│   ├── screens/    dial-screens   display (title row, equalizer, body or page), tray, keypad, pages, key bindings
│   └── dial/       dial           main, Root, present (state → Vm), dispatch (Intent → Command)
├── tools/
│   ├── art/        gen.py, check.py, sheet.sh           (art unit)
│   ├── shot.sh                                          (kit unit)
│   ├── measure.py, metal-floor.swift, bundle.sh, budgets.sh   (integration unit)
└── docs/
```

| Crate | Depends on | Owner (build unit) |
|---|---|---|
| `dial-sonos` | flume, dispatch2, roxmltree, thiserror, log | U1 sonos |
| `dial-art` | nothing | U2 art |
| `dial-kit` | gpui, gpui_platform, objc2*, block2, raw-window-handle, serde, serde_json, dirs, thiserror, log | U3 shell |
| `dial-ui` | dial-kit, dial-art, gpui (gpui_platform for its example) | U4 controls |
| `dial-screens` | dial-ui, dial-kit, gpui (gpui_platform for its render tests) | U5 screens |
| `dial` | dial-sonos, dial-kit, dial-screens, gpui, gpui_platform, flume (async), jiff, env_logger, log, anyhow | U6 integration |

## 2. Toolchain and dependencies

`rust-toolchain.toml`: `channel = "1.100.0"`, `profile = "minimal"`, `components = ["rustfmt",
"clippy"]`. The default nightly cannot build `gpui-macros` (E0658 `trim_prefix`).

Every version is pinned once in `[workspace.dependencies]`; crates use `x.workspace = true`.
`Cargo.lock` was seeded from the GPUI probe's lockfile, so cargo picks the versions already in
the cache.

**The skeleton already exists.** The root `Cargo.toml` (every dependency, lints, profiles),
`rust-toolchain.toml`, `clippy.toml`, `.gitignore`, `Cargo.lock`, and one stub per crate (a
`Cargo.toml` with that crate's dependencies and a one-line `lib.rs` or `main.rs`) are in place,
and `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and
`cargo check --workspace --features dial/shot` pass on it. The root files belong to the
integration unit; each crate's directory, its `Cargo.toml` included, belongs to the unit that
builds it. `members = ["crates/*"]` means every directory under `crates/` must always hold a
valid `Cargo.toml`: never leave a manifest half-written, and build with `-p <crate>` so another
unit's work in progress cannot break yours.

| Crate | Version | Features | Why |
|---|---|---|---|
| `gpui` | 0.3.0 | | the UI |
| `gpui_platform` | 0.3.0 | `font-kit`, `runtime_shaders` | macOS backend. `font-kit`: no text without it. `runtime_shaders`: no Xcode Metal compiler on this Mac |
| `flume` | 0.12.0 | `default-features = false` (sonos); `async` (dial) | channels between the household threads and the UI. Already in GPUI's tree with `async` (gpui_scheduler) |
| `dispatch2` | 0.3.1 | `default-features = false`, `std` | the serial queue `_sonos._tcp` Bonjour replies run on (`dns_sd.h`; SSDP gets no replies on this network); already in GPUI's Apple tree |
| `roxmltree` | 0.21.3 | | SOAP, NOTIFY, LastChange and DIDL parsing; already in GPUI's tree through usvg |
| `thiserror` | 2.0.21 | | typed errors in `dial-sonos` and `dial-kit` (`persist`, `shot`); already in the tree |
| `jiff` | 1.1.1 | `default-features = false`, `std`, `tz-system`, `tzdb-zoneinfo` | local wall-clock times in `dial` (`Stops at 23:40`, `since 18:02`); already in the tree through env_logger |
| `log` | 0.4.35 | | one logging facade for the process: GPUI logs through `log` |
| `env_logger` | 0.11.13 | | the binary's logger; already in the tree |
| `serde` | 1.0.230 | `derive` | the persisted window size and room; already in the tree |
| `serde_json` | 1.0.157 | | same |
| `dirs` | 6.0.0 | | `~/Library/Application Support`; already in the tree |
| `objc2` | 0.6.5 | | NSWindow messages GPUI 0.3 lacks (max size, full screen) and the wake notification; already in the tree |
| `objc2-app-kit` | 0.3.2 | `default-features = false`, `NSWindow`, `NSResponder`, `NSButton`, `NSControl`, `NSView`, `NSGraphics`, `NSAppearance`, `NSWorkspace`, `objc2-core-foundation` | typed AppKit; same |
| `objc2-foundation` | 0.3.2 | `default-features = false`, `NSGeometry`, `NSNotification`, `NSOperation`, `NSString`, `block2`, `objc2-core-foundation`, `std` | `NSSize`, the notification centre; same |
| `block2` | 0.6.2 | | the block `NSWorkspaceDidWakeNotification` calls; already in the tree |
| `raw-window-handle` | 0.6.2 | | reach the NSView behind a GPUI window |
| `anyhow` | 1.0.105 | | errors in `main` only |
| `rstest` (dev) | 0.28.0 | | parametrised tests |
| `proptest` (dev) | 1.12.0 | | properties of the coalescer, the overlay and the layout |

Not used, deliberately: tokio, ureq (10-26 crates for an HTTP client the player's
`Connection: close` reduces to 40 lines), quick-xml, gpui-component, tracing (GPUI logs through
`log`; `tracing-subscriber` would add about ten crates).

Features: `dial-kit` has `shot = ["gpui_platform/test-support", "gpui/test-support"]` (enables
`Window::render_to_image`); `dial-ui` (its gallery) and `dial` forward it
(`shot = ["dial-kit/shot"]`). It is dev only. The `release-shot` profile (`inherits =
"release"`) builds the shot binary in `target/release-shot/` beside `target/release/`, for the
frame rows of `tools/budgets.sh`, in the one target dir.

Profiles (root `Cargo.toml`):

```toml
[profile.dev]
package."*".opt-level = 2   # keeps a debug window responsive

[profile.release]           # the build people use: 6.4 MB measured for a realistic screen
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

Fat LTO makes every release rebuild take about 40 s; develop in `dev`.

Lints (root, `[workspace.lints]`, every crate has `[lints] workspace = true`): `unsafe_code =
"deny"` (allowed with a reason in `dial-kit/src/mac.rs` only), `missing_debug_implementations =
"deny"`, clippy `all = deny`, `pedantic` and `nursery = warn`, `unwrap_used`, `expect_used`,
`panic = warn`, `todo`, `dbg_macro`, `print_stdout`, `print_stderr = deny`,
`unreadable_literal = allow` (hex colours), `derive_partial_eq_without_eq = allow` (GPUI's
`actions!`). CI-equivalent gate for every unit: `cargo fmt --all --check`,
`cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo test -p <crate>`.

## 3. Threads and data flow

```
 main thread (GPUI)                                   dial-sonos threads
 ──────────────────                                   ──────────────────
 dial::Root ─── Command ──────────── flume ─────────▶ sonos-actor ◀── Msg ── sonos-io-0..5   blocking SOAP, SUBSCRIBE,
   │  ▲                                                 │    ▲                                 renew, UNSUBSCRIBE, GETs
   │  └─ foreground task: updates.recv_async() ◀─ Update┘    ├── Msg ── sonos-gena        TcpListener on :3400, NOTIFY
   │                                                         └── Msg ── Bonjour queue     startup and rediscovery only
   ├─ present(&HouseholdState, &Overlay, &UiState, now) -> Vm
   └─ dial_screens::Screen { vm, on_intent } ── Intent ──▶ Root::dispatch -> Overlay + Command
```

- **sonos-actor** owns all household state and every timer. Its loop is
  `msgs.recv_timeout(next_deadline - now)` on one `flume` channel that carries UI commands,
  I/O completions and NOTIFY bodies; it drains the channel before publishing, so a burst of
  events costs one `Update::State`.
- **sonos-io-N** (6 threads) execute one blocking request each: connect timeout 1.5 s, I/O
  timeout 3 s, `set_nodelay`, write once, read to EOF (every response is `Connection: close`).
  Six in flight snapshot the household in about 250 ms.
- **sonos-gena** blocks in `accept()`; reads headers to `\r\n\r\n` and `CONTENT-LENGTH` bytes,
  replies `200 OK`, forwards `(path, SID, SEQ, body)`. Idle cost: nothing.
- **Bonjour** (`dns_sd.h`): the system's mDNSResponder browses and resolves `_sonos._tcp` from
  discovery until the first topology arrives; its replies run on a private dispatch queue, not a
  thread of ours, and dropping the `Discovery` closes the connection on that queue.
- The UI never blocks: it only sends on an unbounded channel and awaits `recv_async`.

Thread budget: GPUI's 5-6 plus actor, six I/O and GENA: 14, with no CPU use while idle.

### 3.1 Startup

1. `main`: logger, `application().run`, the dark theme, key bindings,
   menus, window (section 7). The first frame (blank phase) is up in about 95 ms.
2. `Household::start(config)`: bind the GENA listener (port 3400, else 3401-3409), start the
   actor, browse `_sonos._tcp` with mDNS.
3. First resolved player (97-302 ms here): take `location` and `uuid` from its TXT record,
   `GetZoneGroupState` (about 28 ms, up to a second on the Playbar), stop mDNS. Fetch
   `/xml/device_description.xml` for the players each room draws (its main player and first
   surround; about 40 ms each, in parallel; cached by UUID + `SoftwareVersion` for the session).
   The rooms and what they are made of go out at once, still `Phase::Discovering`, so `dial`
   rasterises their pictures in the background (`Screen::prepare`) before the first `Ready`
   frame needs them.
4. Snapshot in parallel (section 4.3), what the main screen draws first, and publish
   `Phase::Ready` once that is in, or 300 ms after the descriptions, whichever comes first; a
   description still out 1 s after the topology holds it no longer (that room draws the generic
   speaker until it lands). The rest (home theatre, sub, balance) fills in after. Target: first
   live frame within 1 s of launch.
5. Subscribe (section 4.4). Initial NOTIFYs refresh everything again within about 200 ms.
6. If nothing resolves in 10 s: `Phase::NoneFound`, retried after 30 s, 2 min, then every
   10 min. `Command::Rediscover` (SEARCH AGAIN, ⌘R) searches at once.

### 3.2 A volume drag, end to end

1. Pointer move → the ruler emits `Intent::Volume(Gesture::Set(41))`.
2. `Root::dispatch`: `overlay.set(ControlKey::Volume(room), Volume(41), now)`,
   `household.send(Command::Volume { target, change: Change::Set(41) })`, `cx.notify()`. The
   next frame shows 41 (no round trip).
3. Actor: the `(player, Volume)` slot holds `pending = Set(41)`; if nothing is in flight and
   50 ms passed since the last send, hand `SetVolume 41` to the I/O pool. State gains
   `busy ∋ Volume(room)`.
4. Moves at 120 Hz overwrite `pending`; one request is in flight at a time; the final value
   always goes out.
5. Echo NOTIFYs (14-47 ms after each response) update the confirmed volume. `present` keeps
   showing the overlay while the control is busy or within 500 ms of the last user change.
6. 500 ms after the last change with nothing pending, the overlay entry expires and the shown
   value is the device's. Normally they are equal; if another controller moved it, the UI snaps
   once.
7. A fault: `Update::Fault { control, .. }` → overlay entry cleared at once, the control
   flashes, the message line says `Living Room didn't respond`.

## 4. `dial-sonos`

GPUI-free. Everything a test can check without a network is a pure function or a plain state
machine; the actor and threads are thin around them.

```
crates/sonos/
├── src/
│   ├── lib.rs            pub use of the API below; //! names the domain
│   ├── model.rs          ids, values, HouseholdState and everything in it
│   ├── command.rs        Command, Update, ControlKey, Fault, Notice
│   ├── overlay.rs        Overlay (optimistic values, quiet window)
│   ├── slot.rs           Slot (per player and control write coalescing)
│   ├── plan.rs           pure decisions: tray order, makeup labels, play/pause resolution, pause-all plan,
│   │                     source labels, transport availability, sleep parsing
│   ├── household/        mod.rs (Household, Config, WallClock), actor.rs, state.rs (per-room and
│   │                     per-group entries and their reads), writes.rs, subscriptions.rs, poll.rs,
│   │                     membership.rs, reach.rs, watch.rs (route and sleep checks), io.rs (pool),
│   │                     gena.rs (listener), discover.rs
│   └── wire/             mod.rs, http.rs, soap.rs (envelopes, faults), xml.rs, topology.rs,
│                         lastchange.rs, didl.rs, description.rs, actions.rs, values.rs,
│                         services.rs (URLs and URNs)
├── examples/read.rs      read-only household dump against the live speakers
└── tests/                fake_player.rs (a TcpListener speaking canned SOAP and sending NOTIFYs),
                          household.rs, moves.rs (the household changing under a running app),
                          fixtures/ (copied from docs/research/probes/sonos/captures)
```

### 4.1 Public API (the contract `dial` codes against)

Additive changes are fine; record them in the crate docs. Field names and semantics below are
binding.

```rust
// model.rs

/// A player's UPnP id, `RINCON_02AABBCC311101400`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerId(String);                // new() validates the RINCON_ prefix; as_str()

/// A room: the id of its visible player. Only the topology parser constructs one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomId(PlayerId);

/// A ZoneGroup's `ID` attribute, `RINCON_02AABBCC311101400:100000001`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupId(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Volume(u8);                      // 0..=100; new(u8) -> Option<Self>; get(); saturating_step(i16)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tone(i8);                        // -10..=10: bass, treble, balance
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level(i8);                       // -15..=15: surround level, sub gain

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Model { Five, OneSl, Playbar, Play1, Sub, Other { number: String, name: String } }
// from_description(model_number, display_name): displayName first, then modelNumber, so
// S22 and S38 are both OneSl; display_name() -> "Five", "One SL", "Playbar", "Play:1", "Sub"

#[derive(Clone, Debug)]
pub struct HouseholdState {
    pub phase: Phase,
    /// A search for the household runs: at launch, after `Rediscover`, or because it may have
    /// moved (sleep, a route change, every room unreachable). While Ready the rooms stay.
    pub searching: bool,
    pub events: Events,
    /// Visible rooms in tray order: groups together, groups by coordinator name, members by name.
    pub rooms: Vec<Room>,
    pub groups: Vec<Group>,
    /// Controls with a write pending or in flight.
    pub busy: BTreeSet<ControlKey>,
    /// Joins and leaves sent but not yet seen in the topology.
    pub membership: BTreeMap<RoomId, MembershipChange>,
}
pub enum Phase { Discovering, NoneFound, Ready }
pub enum Events { Starting, Live, Polling }
pub enum MembershipChange { Joining { to: RoomId }, Leaving }

pub struct Room {
    pub id: RoomId,
    pub name: String,
    pub makeup: Makeup,
    pub reach: Reach,
    /// `None` until the first read or event lands.
    pub rendering: Option<Rendering>,
}
// cmp_by_name(&self, &Room) -> Ordering: the tray's order, without case, ids breaking ties
pub enum Reach { Ok, Unreachable { since: SystemTime } }

/// What is in a room, from the topology and each player's description.
pub struct Makeup {
    pub main: Model,
    /// A stereo pair (`LF,LF` + `RF,RF`).
    pub pair: bool,
    /// Home-theatre satellites (`LR`, `RR`), by model and count.
    pub surrounds: Option<(Model, u8)>,
    /// `:SW` in the room's channel map.
    pub sub: bool,
}
// label() -> "Playbar + 2 Play:1", "2 Five + Sub", "One SL"

pub struct Rendering {
    pub volume: Volume,
    pub mute: bool,
    pub bass: Tone,
    pub treble: Tone,
    pub loudness: bool,
    /// Stereo pairs only; derived from the LF and RF channel volumes.
    pub balance: Option<Tone>,
    /// The player reports `NightMode` (home-theatre primaries only).
    pub home_theatre: Option<HomeTheatre>,
    /// The room's map has `:SW`. Never inferred from GetEQ, which answers everywhere.
    pub sub: Option<SubSettings>,
}
pub struct HomeTheatre { pub night: bool, pub speech: bool, pub surround: bool, pub surround_tv: Level, pub surround_music: Level }
pub struct SubSettings { pub on: bool, pub gain: Level }

pub struct Group {
    pub id: GroupId,
    pub coordinator: RoomId,
    /// Visible rooms, coordinator first, then by name.
    pub members: Vec<RoomId>,
    pub volume: Option<Volume>,
    pub mute: Option<bool>,
    pub transport: Option<Transport>,
}
pub struct Transport {
    pub state: TransportState,          // Playing, Paused, Stopped, Transitioning
    pub actions: Actions,               // play, pause, stop, next, previous: bool
    pub source: Source,
    pub track: Option<Track>,           // title, artist, album; for radio: station and stream text
    pub play_mode: PlayMode,            // shuffle: bool, repeat: Repeat { Off, All, One }
    /// From `r:CurrentValidPlayModes`. When only polled, derived from the source (a queue: all; else none).
    pub valid: ValidModes,              // shuffle, repeat, repeat_one, crossfade: bool
    pub crossfade: bool,
    pub sleep: Option<SleepTimer>,
}
// is_playing() (Transitioning counts); play_pause() -> Option<PlayPause { Play, Pause, Stop }>:
// pause, else stop, a playing group; play one that is not; None for a playing TV
pub enum Source { Tv(TvInput), LineIn, Spotify, AirPlay, Queue, Radio, Other(String), Nothing }
pub enum TvInput { Optical, Hdmi }
/// A running sleep timer; re-read when `SleepTimerGeneration` changes and every 60 s.
pub struct SleepTimer { pub ends_at: SystemTime, pub generation: u32 }

// command.rs

pub enum Command {
    Transport { room: RoomId, op: TransportOp },   // routed to the room's coordinator
    Volume { target: Target, change: Change<Volume> },
    Mute { target: Target, on: bool },
    /// SnapshotGroupVolume once, before the next group-volume write.
    GroupVolumeDragStart { room: RoomId },
    Bass { room: RoomId, value: Tone },
    Treble { room: RoomId, value: Tone },
    Balance { room: RoomId, value: Tone },
    Loudness { room: RoomId, on: bool },
    Eq { room: RoomId, eq: Eq },
    PlayMode { room: RoomId, mode: PlayMode },
    Crossfade { room: RoomId, on: bool },
    Sleep { room: RoomId, set: SleepSet },
    Join { room: RoomId, to: RoomId },             // to: any member of the target group
    Leave { room: RoomId },
    GroupAll { to: RoomId },
    UngroupAll,
    PauseAll,
    /// Look for the household again, showing Discovering if none was found (SEARCH AGAIN, ⌘R).
    Rediscover,
    /// The Mac woke or its network changed: look again without a word, then subscribe afresh and
    /// re-read every room. The household notices both by itself within 30 s.
    Resync,
    /// Key, Visible, Hidden: sets the polling cadence. Coming forward also checks the route and
    /// probes each room not heard from for a minute.
    Activity(Activity),
}
pub enum Target { Room(RoomId), Group(RoomId) }    // Group: any member; the actor finds the coordinator
pub enum Change<T> { Set(T), Step(i16) }
pub enum TransportOp { PlayPause, Previous, Next }
pub enum Eq { Night(bool), Speech(bool), Surround(bool), SurroundLevel(SurroundTarget, Level), Sub(bool), SubGain(Level) }
pub enum SurroundTarget { Tv, Music }
pub enum SleepSet { For(Duration), Extend(Duration), Off }

pub enum Update {
    State(Arc<HouseholdState>),
    Fault { control: ControlKey, room: RoomId, fault: Fault },
    Notice(Notice),
}
pub enum Fault { Unreachable, Refused { code: u16 }, TimedOut, NotApplied }
/// Grouped and Ungrouped come once the topology shows every change; never when one fails (its
/// Fault::NotApplied says so) or when there was nothing to do.
pub enum Notice { PausedAll { paused: Vec<String>, skipped: Vec<String> }, Grouped { rooms: usize }, Ungrouped }

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ControlKey {
    Volume(RoomId), GroupVolume(RoomId), Mute(RoomId), GroupMute(RoomId),
    Bass(RoomId), Treble(RoomId), Balance(RoomId), Loudness(RoomId),
    Night(RoomId), Speech(RoomId), Surround(RoomId), SurroundLevel(RoomId), Sub(RoomId), SubGain(RoomId),
    PlayMode(RoomId), Crossfade(RoomId), Sleep(RoomId), Transport(RoomId), Membership(RoomId),
}
// Group-scoped keys (GroupVolume, GroupMute, PlayMode, Crossfade, Sleep, Transport) carry the coordinator.

// household/mod.rs

pub struct Config {
    pub writes: Writes,                 // Live or DryRun (log every write, send none)
    /// Players to start from instead of mDNS (tests, `DIAL_SEED`). Empty: discover.
    pub seeds: Vec<SocketAddrV4>,
    /// GENA callback port; the next nine are tried if it is taken. Stable, so a restart's
    /// SUBSCRIBE replaces the previous run's subscriptions.
    pub callback_port: u16,             // 3400
    pub discovery_timeout: Duration,    // 10 s
    /// The wall clock the sleep check compares with `Instant`; WallClock::shifted(Arc<ClockShift>)
    /// lets tests make the Mac seem to have slept (ClockShift::advance).
    pub wall_clock: WallClock,          // WallClock::SYSTEM
}
// Config::new(writes) fills every default
pub enum Writes { Live, DryRun }

/// The live connection; dropping it unsubscribes (500 ms budget) and stops every thread.
pub struct Household { /* commands: flume::Sender<Msg>, actor: Option<JoinHandle<()>> */ }
impl Household {
    pub fn start(config: Config) -> Result<(Self, flume::Receiver<Update>), StartError>;
    pub fn send(&self, command: Command);
}

// overlay.rs: the optimistic layer the UI keeps (section 5)
pub struct Overlay { /* ControlKey -> (Shown, quiet_until) */ }
pub enum Shown { Volume(Volume), Flag(bool), Tone(Tone), Level(Level), PlayMode(PlayMode) }
// From<Volume | bool | Tone | Level | PlayMode> for Shown, and TryFrom<Shown> back (ShownMismatch)
impl Overlay {
    pub const QUIET: Duration = Duration::from_millis(500);
    pub fn set(&mut self, key: ControlKey, value: impl Into<Shown>, now: Instant);
    /// What to draw: the user's value while the control is busy or quiet, else the device's, in
    /// the control's own type (`Volume`, `bool`, ...).
    pub fn shown<T: Into<Shown> + TryFrom<Shown>>(&self, key: &ControlKey, confirmed: T, busy: &BTreeSet<ControlKey>, now: Instant) -> T;
    pub fn get(&self, key: &ControlKey) -> Option<Shown>;
    pub fn clear(&mut self, key: &ControlKey);
    /// Drops entries that are past quiet and not busy.
    pub fn expire(&mut self, busy: &BTreeSet<ControlKey>, now: Instant);
    pub fn next_deadline(&self) -> Option<Instant>;
}
```

### 4.2 Discovery and topology

- mDNS browse `_sonos._tcp.local.`; take TXT `location` (`http://<ip>:1400/xml/device_description.xml`)
  and `uuid`. The SRV port (1443) is the TLS API: ignore it.
- `GetZoneGroupState` on any player; the derivation rules in sonos.md section 4.2 decide players,
  rooms (visible `ZoneGroupMember`s), groups, pairs (`LF,LF`/`RF,RF`), subs (`:SW` in
  `ChannelMapSet` or `HTSatChanMapSet`), satellites (`Satellite` elements) and channels. Player
  addresses come from `Location` (host **and port**, so tests can point at 127.0.0.1).
- Models from each player's description (`displayName` first, then `modelNumber`).
- Look for the household again, without tearing anything down, when it may have moved: the
  route to it changed (a UDP `connect` every 30 s, which sends nothing), the Mac slept (wall
  time ran 10 s or more ahead of `Instant` between two actor turns), `Command::Resync` (dial
  sends it on `NSWorkspaceDidWakeNotification`), `Command::Rediscover`, or every room went
  unreachable (at once). A household that answers is applied topology first: rooms of another
  household leave, rooms at a new address are read there, the callback address is derived
  again, events go back to `Starting` and every reachable player is subscribed afresh. A search
  that finds nobody is retried after 30 s, 2 min, then every 10 min; a route change resets
  that. `HouseholdState::searching` says a search runs.

### 4.3 Snapshot reads

Per visible room (its visible player): `GetVolume Master`, `GetMute`, `GetBass`, `GetTreble`,
`GetLoudness`; stereo pairs `GetVolume LF` and `RF`; `GetEQ NightMode` (402 means no home
theatre; on success also `DialogLevel`, `SurroundEnable`, `SurroundLevel`, `MusicSurroundLevel`);
rooms with `:SW` `GetEQ SubEnable`, `SubGain`.

Per group coordinator: `GetTransportInfo`, `GetCurrentTransportActions`, `GetMediaInfo`,
`GetPositionInfo`, `GetTransportSettings`, `GetCrossfadeMode`,
`GetRemainingSleepTimerDuration`, `GetGroupVolume`, `GetGroupMute`.

Never send AVTransport or GroupRenderingControl to a non-coordinator (701), and nothing to a
satellite or a hidden pair half (803, 503).

### 4.4 Events

- Subscriptions: RenderingControl per visible room; AVTransport and GroupRenderingControl per
  group coordinator; ZoneGroupTopology once (on its current host while that answers, else the
  first reachable room; the topology poll follows it). 10 here.
- `SUBSCRIBE` with `CALLBACK: <http://<local-ip>:<port>/<uuid>/<service>>`, `NT: upnp:event`,
  `TIMEOUT: Second-1800`. The local IP is the source address of a UDP `connect` to a player
  (`local_addr()`): a VPN can make the first interface the wrong choice.
- Renew at 1,500 s with `SID` + `TIMEOUT` only; a renewal answered 412 subscribes afresh. A
  fresh SUBSCRIBE that fails, 412 included, backs off per key: 60 s, doubling to 10 min. An
  answer for a key that was dropped or replaced meanwhile is unsubscribed at once.
- Route NOTIFYs by `SID` (by callback path only while that key's SUBSCRIBE is in flight); a SID
  that is not current is dropped. Parse `LastChange` (RC, AVT), plain properties (GRC), and
  `ZoneGroupState` (ZGT) as sonos.md section 9.4 describes. Map both `SubEnable`/`SubEnabled`
  and `SurroundEnable`/`SurroundEnabled`.
- AVT `r:SleepTimerGeneration` change → read `GetRemainingSleepTimerDuration`.
- A topology change: rebuild rooms and groups, resolve pending membership, move AVT/GRC
  subscriptions to new coordinators (UNSUBSCRIBE the old SID), snapshot new coordinators.
- **Fallback**: no NOTIFY within 3 s of the first successful SUBSCRIBE → `Events::Polling`.
  Poll every 2 s (`Activity::Key`), 10 s (`Visible`), never (`Hidden`): per room
  `GetTransportInfo`, `GetVolume`, `GetMute`, `GetGroupVolume` on coordinators, the position
  of playing coordinators (and `GetMediaInfo` when the track URI changes), plus
  `GetZoneGroupState`; the full snapshot every 30 s while key and every 60 s while visible.
  Re-subscribe every 5 min, reachable players only; the first NOTIFY switches back to `Live`
  and stops polling. Unreachable rooms get probes only.
- Shutdown: UNSUBSCRIBE every SID, 500 ms total budget, then join the threads; the GENA listener
  and discovery get 100-200 ms and are then left blocked, so a request that never ends cannot
  hold quitting up.

### 4.5 Writes: which action each control sends

| Control (Command) | Action, target | Coalescing |
|---|---|---|
| Play/pause (`PlayPause`) | `Pause` if playing and `Pause` offered, else `Stop` if offered; `Play` if not playing. Coordinator | none; refused when neither applies |
| Previous / next | `Previous` / `Next`, coordinator, only when offered | none |
| Room volume, `Set` | `SetVolume`, visible player | latest wins, 50 ms floor |
| Room volume, `Step` | `SetRelativeVolume` (response `NewVolume` is confirmed) | steps summed; a `Set` replaces queued steps, later steps add to it |
| Group volume, `Set` | `SnapshotGroupVolume` once per drag (from `GroupVolumeDragStart`), then `SetGroupVolume`, coordinator | latest wins, 50 ms floor |
| Group volume, `Step` | `SetRelativeGroupVolume`, coordinator | summed |
| Mute / group mute | `SetMute` / `SetGroupMute` | latest wins |
| Bass, treble | `SetBass`, `SetTreble` | latest wins, 50 ms floor |
| Balance | `SetVolume` on channel `LF` and `RF` (`L n`: RF = 100 - 10n; `R n`: LF = 100 - 10n) | latest wins |
| Loudness | `SetLoudness` | latest wins |
| Night, speech, surround on, sub on | `SetEQ NightMode`, `DialogLevel` (0/1), `SurroundEnable`, `SubEnable` | latest wins |
| Surround level | `SetEQ SurroundLevel` (TV) or `MusicSurroundLevel` | latest wins, 50 ms floor |
| Sub gain | `SetEQ SubGain` on the room's visible player | latest wins, 50 ms floor |
| Shuffle, repeat | `SetPlayMode` (`NORMAL`, `REPEAT_ALL`, `REPEAT_ONE`, `SHUFFLE_NOREPEAT`, `SHUFFLE`, `SHUFFLE_REPEAT_ONE`), coordinator | latest wins |
| Crossfade | `SetCrossfadeMode`, coordinator; 712 → `Fault::Refused { code: 712 }` | latest wins |
| Sleep | `ConfigureSleepTimer` `H:MM:SS` (`""` cancels), coordinator; `Extend` adds to the remaining time | latest wins |
| Join | `SetAVTransportURI x-rincon:<target coordinator>` with empty metadata, to the joining room's visible player | one per room; pending until the topology shows it, 3 s time-out → `Fault::NotApplied` |
| Leave | `BecomeCoordinatorOfStandaloneGroup`, to the leaving room's visible player | same |
| Group all | a Join for every visible room not in the target's group | |
| Ungroup all | a Leave for every visible non-coordinator member of every multi-room group | |
| Pause all | for each coordinator that is playing: `Pause` if offered, else `Stop`, else skip; then `Notice::PausedAll` with names | |

dial itself sends none of the play-mode, crossfade, sleep, join, leave, group-all or
ungroup-all writes (its pages for them were removed); dial-sonos keeps them as protocol support.
Pause all is sent from `⌥space`.

`Slot` (one per `(PlayerId, control)`): `pending: Option<Write>`, `in_flight: bool`,
`last_sent: Option<Instant>`. `push(write, now)` merges into `pending`; `ready(now)` yields the
next request when nothing is in flight and 50 ms have passed (else the deadline to wake at);
`complete(now)` clears `in_flight`. Different slots run in parallel. Properties to test: at most
one request in flight per slot; sends at least 50 ms apart; the last value pushed is the last
value sent; a burst of N pushes costs at most `1 + duration / 50 ms` sends.

`Writes::DryRun` logs `dry-run: SetVolume Living Room 41` at info, completes the slot without a
request, and leaves confirmed state untouched (so the overlay snaps back as a no-op would).

### 4.6 Faults and reachability

A connect failure or time-out (a SUBSCRIBE's or renewal's included) is rechecked with a probe
after 1 s; two in a row mark the room `Unreachable`, publish `Fault::Unreachable` for the
control, probe every other room (the household may be gone), and probe the room with `GetVolume`
every 5 s for a minute, then every 30 s. Probes pause while the window is hidden; overdue ones
run when it comes forward. Snapshots skip unreachable rooms. A SOAP fault publishes `Fault::Refused { code }`. Nothing ever
panics on input: every parse returns a typed error, logged with `warn!` and skipped (one bad
NOTIFY never takes the household down).

### 4.7 Tests

- Pure: envelope building; response, fault, topology, LastChange, DIDL and description parsing
  against the captures in `docs/research/probes/sonos/captures/` (copy them to
  `crates/sonos/tests/fixtures/`); source labels; makeup labels; tray order; play/pause
  resolution; pause-all planning; sleep `H:MM:SS` parsing; `Slot` and `Overlay` with `rstest`
  cases plus `proptest` properties.
- Household against fakes: `tests/fake_player.rs` is a `TcpListener` on 127.0.0.1 that serves
  the captured responses (`reads.json`, with addresses rewritten to its own port), records every
  request, answers SUBSCRIBE with a SID and then POSTs a captured NOTIFY to the callback. Cases:
  discovery from seeds to `Phase::Ready` with three rooms, Living Room home theatre, Bedroom pair
  with sub; a 100-step drag costs at most 21 requests and ends on the final value; a fault
  reaches `Update::Fault` and the overlay snaps back; no NOTIFY in 3 s → `Events::Polling`;
  `Drop` unsubscribes.
- Live, read-only: `cargo run -p dial-sonos --example read` discovers, snapshots, subscribes for
  5 s, prints the rooms, groups and any events, unsubscribes and exits, with `Writes::DryRun`.

## 5. Optimistic updates and reconciliation

The UI shows the user's value immediately and keeps showing it while the write is pending, in
flight, or within `Overlay::QUIET` (500 ms) of the last change. Inbound events update the
confirmed state at once, but `Overlay::shown` hides them for a busy control, so echo events
(14-47 ms after each write) never move a fader backwards mid-gesture. After the quiet window the
entry expires and the device value shows; `Root` arms one GPUI timer for
`overlay.next_deadline()` (dropping the previous `Task` cancels it). On `Update::Fault` the entry
is cleared immediately and the control flashes.

That device value cannot step back. A write the player takes becomes the confirmed value at once
and then waits up to 2 s (`ECHO_WAIT` in `household/state.rs`) for the player to report it back;
until it does, a report of any other value for that control is one the player sent before the
write and is dropped. Without this, an event or read answer that left the player before the last
write of a drag, arriving after the overlay expired, showed the start of the drag for a moment
before the echo brought the final value back.

Steps (keys, scroll, ↑ ↓) add to the shown value, so ten quick presses show +10 before the first
response lands; the household sums them into one or two `SetRelativeVolume` requests.

dial does not change membership: rooms are grouped in another app, and the tray bracket and the
grouped display follow the topology.

## 6. The UI crates

### 6.1 `dial-art` (U2)

```rust
/// One speaker drawing: the regular and small SVGs and where the drawing sits in its 160 x 160 viewBox.
#[derive(Clone, Copy, Debug)]
pub struct ArtFile {
    pub stem: &'static str,          // "five-pair"
    pub svg: &'static [u8],
    pub small_svg: &'static [u8],
    pub bounds: [f32; 4],            // x0, y0, x1, y1 of the visible drawing, viewBox units
    pub floor: [f32; 4],             // cx, cy, rx, ry of the floor ellipse, viewBox units
}
pub static ART: &[ArtFile];          // generated: src/generated.rs, written by tools/art/gen.py
pub fn by_stem(stem: &str) -> Option<&'static ArtFile>;
pub const VIEWBOX: f32 = 160.0;
/// Draw `small_svg` when the 160-unit canvas is drawn smaller than this many points.
pub const SMALL_BELOW_PT: f32 = 96.0;
```

Stems: `five`, `five-pair`, `one-sl`, `one-sl-pair`, `play1`, `play1-pair`, `playbar`, `sub`,
`generic`, `generic-pair`; a stereo pair is `<stem>-pair`. Files in
`crates/art/assets/<stem>.svg` and `<stem>-small.svg`, embedded with `include_bytes!`. No
dependencies, so it builds in a second and anything can use it. `tools/art/gen.py` also writes
the regular SVGs and `LAYOUT` block the HTML mockup draws, and `tools/art/check.py` checks all
of it.

### 6.2 `dial-kit` (U3)

| Module | Contents |
|---|---|
| `theme` | `Theme` with one `Hsla` field per token in design.md section 4 (`shell_top`, `ink_2`, `led_ring`, ...), `Theme::dark()` (dial is dark only), `impl Global` |
| `layout` | the algorithm of design.md section 2 in `gpui::Pixels`: `metrics(Size<Pixels>) -> Metrics`, `col_x`, `span`, `page_layout(&Metrics, PageShape) -> PageLayout` (the metrics a page leaves, gap, latch key, need, page y and height) for the Sound page in the display's body, `display_layout(..)`, `title_row(width)`, `fit(bounds, box, cap)` |
| `vm` | the view model and intents (below) |
| `fixtures` | `pub const NAMES: &[&str]`, `pub fn fixture(name: &str) -> Option<Vm>`: one `Vm` per mockup state in `docs/design/final/src/dial.js` `SCREENS` (main, paused, tv, muted, entry, grouped, sound, soundBedroom, soundKitchen, polling, pauseAll, fault, offline, blank, discovering, none; the mock's Group, Mode and Sleep pages have none) |
| `mac` | `ns_window`, `limit_window(window, max)` (setContentMaxSize + FullScreenNone), `report` (the limits read back, for `DIAL_TRACE`), `on_wake(f) -> WakeObserver` (`NSWorkspaceDidWakeNotification` until the observer drops) |
| `persist` | `Saved { version: 1, width, height, room: Option<String> }` in `~/Library/Application Support/dial/state.json`; `load() -> Option<Saved>` (any error: `warn!` and `None`), `update(f)` (load, change, write) |
| `shell` | `Options { size, trace, remember, shot }` with `from_env()` / `from_vars(lookup)` (`DIAL_SIZE`, `DIAL_TRACE`, `DIAL_SHOT`); `open(cx, options, build_root: impl FnOnce(&mut Window, &mut App) -> AnyView)`: WindowOptions, remembered size clamped to the limits, `limit_window`, the dark theme global and AppKit's dark appearance, size persisted 1 s after the last bounds change and on close, quit when the window closes, the shot hook (section 9) |
| `shot` | `force_draw(window, cx)`; `ShotPolicy` (`FIXTURE` allows `DIAL_POINTER`, `LIVE` refuses it; the default without a global is `LIVE`); with feature `shot`: `ShotRequest::from_env(policy, trace)`, `capture(window, path)` |

`vm.rs`, binding for U5 and U6:

```rust
/// A room, named by its visible player's id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RoomKey(pub SharedString);

/// A speaker drawing; `stem()` names its file in `dial-art`. A stereo pair is its own drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Art { Five, FivePair, OneSl, OneSlPair, Play1, Play1Pair, Playbar, Sub, Generic, GenericPair }
// pub const ALL: [Art; 10]; pub const fn stem(self) -> &'static str; sits_low() (Playbar, FivePair)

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
pub enum Phase { Blank, Discovering, NoneFound, Ready }
pub enum Page { Keypad, Sound }
pub struct TrayKey { pub room: RoomKey, pub name: SharedString, pub art: Art, pub picture: PictureState, pub selected: bool, pub offline: bool }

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
    /// The ruler, the mute button and the volume's shortcuts work (false while discovering or offline).
    pub volume_controls: bool,
    pub muted: bool,
    /// The equalizer button opens the Sound page (false while the room does not answer).
    pub equalizer: bool,
    pub sound: SoundPage,
}
pub struct With { pub first: SharedString, pub count: usize }
pub enum PictureState { Playing { volume: u8 }, Muted, Paused, Offline }
/// The numeral, its caption and the ruler.
pub struct Level { pub value: Option<u8>, pub caption: Caption, pub entry: Option<SharedString> }
pub enum Caption { Volume, GroupVolume, Muted, Offline }
/// Drawn before the title: Spotify's mark, or `AIRPLAY` in caps.
pub enum SourceTag { Spotify, AirPlay }
pub enum Line {
    Playing { tag: Option<SourceTag>, title: SharedString, rest: Option<SharedString> },
    Nothing,
    Message(SharedString),
    Offline(SharedString),
}
pub struct TransportKeys { pub previous: bool, pub center: Center, pub next: bool }
pub enum Center { Play, Pause, Stop, Plate(SharedString), Disabled }

pub struct SoundPage { pub bass: i8, pub treble: i8, pub loudness: bool, pub home_theatre: Option<HomeTheatre>, pub balance: Option<i8>, pub sub: Option<Channel> }
pub struct HomeTheatre { pub night: bool, pub speech: bool, pub surround: Channel }
pub struct Channel { pub on: bool, pub level: i8 }

pub struct Flash { pub control: Control, pub since: Instant }
pub enum Control {
    Bass, Treble, Balance, Loudness, Night, Speech, Surround, SurroundLevel, Sub, SubLevel,
}

/// What a screen asks for. The binary turns these into overlay entries and household commands.
pub enum Intent {
    SelectRoom(RoomKey), StepRoom(Direction), RoomAt(usize),
    TogglePage(Page), Back,
    PlayPause, Previous, Next,
    VolumeStep(i16), Volume(Gesture<u8>),
    Digit(u8), DeleteDigit, CommitEntry, StartEntry,
    ToggleMute, PauseAll,
    Bass(Gesture<i8>), Treble(Gesture<i8>), Balance(Gesture<i8>), Loudness(bool),
    Night(bool), Speech(bool), Surround(bool), SurroundLevel(Gesture<i8>), Sub(bool), SubLevel(Gesture<i8>),
    SearchAgain,
}
pub enum Gesture<T> { Begin, Set(T), End }
pub enum Direction { Previous, Next }
```

(Every enum and struct derives `Clone, Debug, PartialEq`; the fieldless ones also `Copy, Eq,
Hash`.)

### 6.3 `dial-ui` (U4)

Components, each a `RenderOnce` struct or a function returning an element, reading colours from
the `Theme` global and sizes from the caller (design.md section 5):

| Module | What |
|---|---|
| `key` | every key variant (raised, accent, function, latch on/off, selected room, plate, ghost, disabled, focus ring), press-on-down / fire-on-up, hold-to-repeat for `-` `+`, LED slot, close glyph, tooltip |
| `flash` | the fault flash: whether it is lit now, waking the view at each edge |
| `legend` | `Tracked` capitals, shaped once and each glyph painted at its shaped x plus `size × em` per glyph before it (one flex child per glyph drifts wide); `Caps` roles; numeral text with `tnum` |
| `icon` | `Icon` enum over `assets/icons/*.svg` (24-unit, one colour) drawn with `svg().data(..)` |
| `picture` | the raster cache (`Pictures` global keyed by stem, variant, device px; the 16 most recently drawn, at most 2.5 MB), `Picture` element with the floor pool, paused, offline and grouped-behind treatments; `Picture::prepare` / `Pictures::prepare` rasterise in the background ahead of the frame that shows them |
| `fader` | the signed fader of design.md 5.6 (tone, levels, balance) with relative drag, click-step, scroll, double-click reset, ⌥ fine, keyboard focus; drag state in `use_keyed_state` |
| `ruler` | the display ruler with its relative drag zone and the numeral's vertical drag |
| `print` | section label, bracket above, tray bracket below |
| `tooltip` | a small view for `.tooltip(..)` |

`examples/gallery.rs` draws every component in every state on one canvas; it is the unit's
screenshot target.

### 6.4 `dial-screens` (U5)

```rust
pub fn bind_keys(cx: &mut App);                 // design.md section 8, context "Dial"; not ⌘Q (the app's)
#[derive(IntoElement)]
pub struct Screen { /* vm: Vm, focus: FocusHandle, on_intent: Rc<dyn Fn(Intent, &mut Window, &mut App)> */ }
impl Screen {
    pub fn new(vm: Vm, focus: FocusHandle, on_intent: impl Fn(Intent, &mut Window, &mut App) + 'static) -> Self;
    /// Rasterises the display's and the tray's pictures for `vm` in the background, before the
    /// frame that first draws them.
    pub fn prepare(vm: &Vm, window: &Window, cx: &mut App);
}
// actions the app binds or puts in its menus: Quit, SearchAgain (⌘R)
```

`Screen` puts `track_focus` and `key_context("Dial")` on its root, renders the title strip,
display (title row with the name, flags and equalizer; body with the readout, the message or
the Sound page), tray and keypad from the `Vm` with `dial_kit::layout`, and turns pointer
gestures and key actions into `Intent`s. When
the focused key or fader leaves the tree it focuses its root again, so the bindings never go
dead. Its shots come from the binary's fixture mode (section 9).

### 6.5 `dial` (U6)

| Module | What |
|---|---|
| `main.rs` | logger (`RUST_LOG`, default `warn,dial=info,dial_sonos=info`), `application().run`, menus (About, Search Again, Quit), ⌘Q, the `ShotPolicy` global (FIXTURE for a fixture, LIVE for the household), `dial_screens::bind_keys`, `dial_kit::shell::open(.., Root::new)` |
| `launch.rs` | every `DIAL_` variable, read once: the mode (fixture or live, writes, seeds), the timings, and the window's `shell::Options` |
| `root.rs` | `Root` entity: `household: Option<Household>` (None in fixture mode), `state: Arc<HouseholdState>`, `overlay: Overlay`, `ui: UiState`, the updates task, the overlay and message timers, window activity → `Command::Activity`, wake → `Command::Resync`, the pictures prepared while discovering, saving the selected room |
| `here.rs` | `Here`, the current room as both present and dispatch see it: its group, who the volume and mute act on, the overlay keys |
| `ui_state.rs` | selected room, page, typed entry (4 s idle cancel), message (3 s), flashes, the group-volume burst, the 400 ms blank |
| `present.rs` | `present(&HouseholdState, &Overlay, &UiState, now) -> Vm`, pure and unit-tested: flags priority, TV plate, transport gating, makeup labels, the offline time (`since 18:02`), messages, a lost household shown as the search |
| `dispatch.rs` | `Intent` → overlay entries, `Command`s and `UiState` changes; it sends no grouping, play-mode or sleep commands |
| `scenes.rs` | tests and `shot` builds: households A, A grouped and B as `HouseholdState`s, and the `DIAL_STATE` scenes drawn from them through `present` |
| `fixtures_match.rs` | test: every dial-kit fixture drawn again from its household through `present`, so a hand-written fixture cannot drift from the app |

## 7. The window (NSWindow)

GPUI 0.3 has `window_min_size` but no maximum. `dial_kit::shell::open`:

1. `WindowOptions { window_bounds: Windowed(centred, remembered size clamped to 300..380 x
   480..660, default 320 x 540), window_min_size: 300 x 480, titlebar: appears_transparent,
   traffic_light_position (14, 14), title "dial" }`.
2. In the `open_window` callback, before building the root: `mac::limit_window(window,
   (380., 660.))` = `setContentMaxSize:` + collection behaviour `FullScreenNone` (full screen
   ignores the maximum). The green button then zooms to 380 x 660 (verified by reading back,
   gpui.md section 2).
3. `mac.rs` is the only `unsafe`: casting `RawWindowHandle::AppKit.ns_view` to `&NSView` to get
   its window, with a `// SAFETY:` line. Module-level `#![allow(unsafe_code, reason = "...")]`.
4. Any programmatic resize goes through a clamp: AppKit applies the limits only to the user.
5. The title strip is `window_control_area(WindowControlArea::Drag)`.

## 8. Assets

- Speaker art: `crates/art/assets/*.svg`, embedded with `include_bytes!` from the generated
  table; 121.9 KB regular, 241 KB with the small set (the budget in check.py and the table test
  is 250 KB). Rasterised at runtime (design.md 5.2).
- Icons: `crates/ui/assets/icons/*.svg`, 24-unit viewBox, one colour (`fill="currentColor"` or
  black; `svg()` uses only alpha), embedded with `include_bytes!`, drawn with `svg().data(..)`.
- No fonts, no images, no asset source, no file I/O at startup except `state.json`.

## 9. Screenshots and safe runs for agents

The screen may be locked and the display asleep; GPUI draws nothing then. Every check below
works anyway.

| Variable | Effect |
|---|---|
| `DIAL_STATE=<fixture>` | fixture mode: render `dial_kit::fixtures::fixture(name)`; no household, no network. A `shot` build also takes the scenes of `crates/dial/src/scenes.rs` (`b`, `bSound`, `offlineSound`, `kitchenTrack`): households drawn through the real `present()` |
| `DIAL_SHOT=<path.png>` | needs `--features shot`. After `DIAL_SHOT_DELAY_MS` (default 300 in fixture mode, 3000 live): apply `DIAL_POINTER`, `force_draw`, `Window::render_to_image()`, save, quit |
| `DIAL_SIZE=WxH` | content size (clamped to the limits) |
| `DIAL_POINTER="move 160,300; down; up"` | synthetic events through `window.dispatch_event` before the shot (hover, pressed, mid-drag); only under `ShotPolicy::FIXTURE`, refused live |
| `DIAL_READ_ONLY` | set to anything, empty and `0` included: live mode with `Writes::DryRun`: reads, subscribes, never writes |
| `DIAL_SEED=192.0.2.11:1400` | skip mDNS |
| `DIAL_TRACE=1` | log `first frame after N ms` (at the next display-link tick, once painted), `household ready after N ms`, the window's activity (`window Key`), the window's limits and, in a shot, `forced draw took N ms` |
| `DIAL_QUIT_AFTER_MS=N` | quit after N ms (launch timing) |

```sh
# one fixture, one size
DIAL_STATE=grouped DIAL_SIZE=320x540 DIAL_SHOT=target/shots/grouped.png \
  cargo run -p dial --features shot
# every fixture, plus a side-by-side with the mockup's dark render
tools/shot.sh            # writes target/shots/<fixture>.png and <fixture>-vs-mock.png
                         # through `cargo run -p dial --features shot` (SHOT_CMD)
# the live household, read-only
DIAL_READ_ONLY=1 DIAL_SHOT=target/shots/live.png cargo run -p dial --features shot
```

`render_to_image` returns GPUI's content only (no traffic lights or window shadow) at device
resolution (640 x 1080 for 320 x 540). When someone is at the Mac and the screen is unlocked,
`screencapture -x -o -l <CGWindowID>` with `docs/research/probes/gpui/tools/winid.swift` captures
the real window, chrome included.

**Live speakers.** People listen to these speakers. Agents run the live app only with
`DIAL_READ_ONLY=1`, never send synthetic input to a live window, and never call a write action
from a test except against the fake player. If a write truly must be exercised, write back
exactly the value just read, on a paused room.

## 10. Performance budgets

Numbers in brackets are what the research measured on this Mac (M4, macOS 27, 2x display).

| Budget | Target | How to verify |
|---|---|---|
| Release binary | ≤ 8 MB [6.4 MB for a realistic screen; dial-sonos alone 1.6 MB] | `cargo build --release -p dial && stat -f %z target/release/dial` |
| Launch to first frame | ≤ 150 ms median of 8, warm cache [93 ms] | `tools/measure.py --launch target/release/dial` (DIAL_TRACE=1, DIAL_QUIT_AFTER_MS=0) |
| Launch to live rooms | ≤ 1.0 s on this network [mDNS 97-302 ms + topology 28 ms + the Playbar's description 400-460 ms; 615 ms median] | `DIAL_TRACE=1 DIAL_READ_ONLY=1`, read `household ready after N ms` |
| Idle CPU | ≤ 0.1 % averaged over 15 s, 10 s after launch [0.000 % occluded] | `tools/measure.py --idle` (`ps -o %cpu`, `top -l 16 -s 1 -stats pid,cpu,idlew`) with `DIAL_READ_ONLY=1`; repeat with the window visible when the screen is unlocked |
| Idle wakeups | ≤ 1 per second [4 in 15 s] | same `top` sample (`idlew`) |
| Memory, idle | phys_footprint ≤ 60 MB [31.2 MB on the vendored GPUI, 36.4 MB on upstream; demo `main`, 2x display, vendor/README.md] | `tools/measure.py --idle` (`footprint -p <pid>`) |
| Memory, peak | ≤ 40 MB above the Metal floor, window visible [87 MB peak over a 65 MB floor: 22 MB, 1x display] | the `footprint` peak minus `tools/measure.py --metal-floor` |
| Threads | ≤ 16 | `ps -M -p <pid> \| tail -n +2 \| wc -l` |
| Idle network | 0 requests in 60 s with events live (renewals only, every 25 min) | `RUST_LOG=dial_sonos=debug` logs each request; count them |
| Drag cost | ≤ 20 requests/s per control, final value always sent [34 requests for 100 moves at 30 ms RTT] | `dial-sonos` fake-player test |
| Textures | ≤ 2.5 MB of rasters | `dial-ui` logs the cache's total bytes at debug |
| Frame cost | full draw ≤ 2 ms in release [0.1-0.4 ms] | `DIAL_TRACE=1` logs the forced draw time in shot mode |
| Cold frame | report only: what the first frame spends rasterising pictures [live: none, prepared while discovering; fixture shots: 16 ms] | `dial_ui=debug` logs each raster `in the frame` or `in the background` |

GPUI is vendored for memory (`vendor/`, patched in by the root `Cargo.toml`): smaller atlas
pages, a smaller first instance buffer, two drawables and a short-lived atlas for undrawn
images. `vendor/README.md` lists each change and what it measured.

The Metal floor is the driver's, not dial's: one empty Metal render pass in a 40-line Swift
program (`tools/metal-floor.swift`) peaks at 64-65 MB on this Mac and falls to 11 MB two seconds
later, and compiling GPUI's shaders adds only 1-2 MB. Any visible window's peak carries it, so
the budget is dial's share above it.

`tools/budgets.sh` (U6) runs all of these and prints a table; it uses `~/.cargo/bin/cargo` for
timings because `cargo` on this PATH is a caching shim.

The macOS firewall holds GENA NOTIFYs for ad-hoc-signed binaries until someone answers "Allow
incoming connections". Until then dial polls (2 s while key) and shows `POLLING`; idle-network
and idle-CPU budgets are measured with events live, which needs that Allow, or with the
`tools/bundle.sh` app signed by one stable identity so one Allow sticks (unverified).

## 11. App bundle

`tools/bundle.sh` (U6) builds release and writes `target/Sone.app`: the `dial` binary as
`Contents/MacOS/Sone`, the icon `assets/Sone.icon` (an Icon Composer document) compiled by
Xcode's `actool` into `Contents/Resources/Assets.car` and `Sone.icns` (`XCODE` names the Xcode,
default `/Applications/Xcode.app`; the Command Line Tools have no `actool`),
`Contents/Info.plist` (`CFBundleName Sone`, `CFBundleIdentifier dev.harmont.sone`,
`CFBundleIconName`/`CFBundleIconFile Sone`, `LSMinimumSystemVersion 14.0`,
`NSHighResolutionCapable`, `NSLocalNetworkUsageDescription "Sone finds and controls the Sonos
speakers on this network."`, `NSBonjourServices [_sonos._tcp]`), then `codesign` with the
hardened runtime: ad hoc by default, or `DIAL_SIGN_IDENTITY` with a secure timestamp. The
hardened runtime needs no entitlements: GPUI's runtime shaders compile in Metal's compiler
service, not in the process. `tools/notarize.sh` sends a Developer ID build to Apple's notary
with an App Store Connect API key, staples the ticket and writes `target/Sone-macos.zip`. A
bundle launched from Finder gets its own Local Network prompt; `cargo run` from a terminal
inherits the terminal's permission.

`tools/bundle-ios.sh [simulator|device|appstore]` builds release for `aarch64-apple-ios-sim` or
`aarch64-apple-ios` and writes a flat iOS bundle: the binary as `Sone`, an Info.plist naming
GPUI's `GPUIIosSceneDelegate` as the scene delegate (`gpui_platform_ios`) with the `DT*` keys App
Store Connect wants (the SDK and Xcode that built it), `assets/PrivacyInfo.xcprivacy` (the
binary calls `stat`, Apple's file timestamp category), and the icon compiled for the platform.
The simulator build is signed ad hoc. `device` and `appstore` take `DIAL_PROFILE`, a
provisioning profile: it is embedded, its `Entitlements` are what the bundle is signed with,
and the identity is the first of its certificates with a private key in a keychain here.
`appstore` also zips `Payload/Sone.app` into `Sone.ipa`, which `tools/testflight.sh` validates
and uploads with `xcrun altool`. On iOS dial-kit's `mac` module is `mac_stub.rs` (no window
limits, no wake observer), the screen lays itself out inside the safe area, and the title row's
name starts at the edge's inset since there are no traffic lights. Discovery goes through
`dns_sd.h`, which iOS allows with `NSBonjourServices` alone; an mDNS socket of the app's own
would need Apple's multicast entitlement.

`.github/workflows/ci.yml` (GitHub Actions, `macos-26` runners) checks, tests and builds both
bundles on every push. A `vX.Y.Z` tag matching Cargo.toml signs the Mac app with Developer ID
and notarizes it, uploads the iPhone app to TestFlight (build number: the run number) and
publishes a release. `tools/ci-keychain.sh` puts each job's signing identity, a base64 `.p12`
from a repository secret, in a throwaway keychain; the workflow's header lists the secrets.

## 12. Conventions

- Typed errors (`thiserror`) in `dial-sonos`, one enum per fallible operation, composed with
  `#[from]`; `anyhow` only in `dial`'s `main`. No reachable panic in library code: `?`, checked
  and saturating arithmetic on anything from the wire.
- Newtypes for ids and ranged values (`PlayerId`, `RoomId`, `Volume`, `Tone`, `Level`); no
  sentinel values (`Option`, explicit variants); exhaustive matches over closed enums.
- `log` macros only; `print_stdout` is denied (examples use `#[allow]` with a reason or log).
- Tests: `rstest` with named cases, `proptest` for the coalescer, overlay and layout; fakes at the
  wire (the fake player), never mocks of our own types.
- Docs: a `//!` on every module naming what it owns; `///` on public items, one line by default.
- `-- ` for dashes in prose; no em-dashes.
