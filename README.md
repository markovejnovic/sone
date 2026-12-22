# Sone

Named for the sone, the unit of how loud a sound seems. The code still says dial: the crates,
the `dial` binary and the `DIAL_*` variables.

A pocket calculator for the house: a small macOS app, in Rust on GPUI 0.3, that controls the
Sonos speakers on this network. The top of the window is a display with the selected room's
speakers, what is playing, the volume as one big numeral over a ruler with a knob and a mute
button, and an equalizer button that opens the Sound page; under it are a tray of room keys and
the transport keys. Type a number and press Return to set the volume.

| Playing | Grouped | Sound | Sound, compact | One stereo pair |
|---|---|---|---|---|
| ![Living Room playing](docs/screenshots/main.png) | ![Living Room and Kitchen, grouped in the Sonos app](docs/screenshots/grouped.png) | ![The Sound page of a home theatre](docs/screenshots/sound.png) | ![The Bedroom's Sound page, the display compact](docs/screenshots/sound-bedroom.png) | ![A household of one stereo pair](docs/screenshots/household-b.png) |

The window is calculator-sized and resizes only between 300 x 420 and 380 x 600 points.

The spec lives in `docs/`: `design.md` (the UI), `architecture.md` (crates, threads, budgets),
`research/` (what GPUI and the speakers actually do), and the mockups in `docs/design/final/`.

## What it does

dial controls what is already playing; it does not browse sources or queues, and it does not
group rooms, set play modes or run a sleep timer: do those in the Sonos app.

- **Rooms**: one key per room with a drawing of its speakers (a stereo pair, a soundbar with its
  surrounds, a sub) that glows while the room plays; the selected room fills the display.
- **Groups**: rooms grouped in the Sonos app show as `Living Room + Kitchen`, with the member's
  drawing behind and a bracket under their keys; the numeral, the ruler and mute act on the
  whole group.
- **Volume**: drag the ruler's knob, scroll, `↑` `↓`, or type digits and Return; the mute
  button at the ruler's right end, or `m`.
- **Transport**: play and pause, previous and next; a room on TV shows an inert `TV AUDIO` plate.
  `⌥space` pauses every room.
- **Sound page** (the equalizer button on the display, or `s`): bass, treble, loudness; balance
  for a stereo pair; sub level; on a home theatre, night sound, speech enhancement and the
  surround level.

## Run

```sh
cargo run -p dial --release
```

or build the app and open it:

```sh
tools/bundle.sh && open target/Sone.app
```

The first launch of the app asks to find devices on the local network; answer Allow, or dial
finds no speakers (`cargo run` from a terminal uses the terminal's permission instead).

dial finds the players with mDNS (`_sonos._tcp`), reads every room, subscribes to events and
shows the first room that is playing (or the one you picked last time). Keys: `space` play and
pause, `⌥space` pause every room, `↑` `↓` volume, digits then `return` to type a volume, `m`
mute, `←` `→` rooms, `s` the Sound page, `⌘R` search again.

When the Mac wakes or moves to another network, dial looks for the household again and shows
whichever it finds; while every room is unreachable it shows the search, then `No speakers
found`, and keeps retrying (at once, after 30 s, 2 min, then every 10 min).

`DIAL_SEED=192.0.2.11` skips mDNS; `RUST_LOG=dial_sonos=debug` logs every request.

## Screenshots without a network

Every screen state is a named fixture (`dial_kit::fixtures::NAMES`). Fixture mode starts no
household at all. A `shot` build also takes the presenter's own scenes (`crates/dial/src/scenes.rs`:
`b`, `bSound`, `offlineSound`, `kitchenTrack`), household states drawn through the same
`present()` the live app runs:

```sh
DIAL_STATE=grouped DIAL_SIZE=320x470 DIAL_SHOT=target/shots/grouped.png \
  cargo run -p dial --features shot
tools/shot.sh                     # every fixture beside its mockup
SIZES="300x420 380x600" tools/shot.sh main grouped sound
```

The mockups beside the shots predate the removal of GROUP, MODE and SLEEP, so they still draw
four function keys.

Shots render offscreen (`Window::render_to_image`), so they work with the screen locked.

## Read-only live runs

People listen to these speakers. Anything automated runs the live app with `DIAL_READ_ONLY=1`:
the household reads and subscribes but sends no write (each one is logged as `dry-run: ...`).
Live shots wait 3 s for discovery and refuse `DIAL_POINTER`, so no synthetic input reaches a
real speaker.

```sh
DIAL_READ_ONLY=1 DIAL_TRACE=1 DIAL_SHOT=target/shots/live.png cargo run -p dial --features shot
```

`DIAL_TRACE=1` logs `first frame after N ms` (once it is painted), `household ready after N ms`
and the window's activity as it changes.

## Budgets

```sh
tools/budgets.sh
```

builds release and prints the table of `docs/architecture.md` section 10: binary size, launch to
first frame, launch to live rooms, idle CPU and wakeups, memory (peak as dial's share above the
Metal floor, `tools/metal-floor.swift`), threads, idle network, drag cost, textures, the cold
first frame and the warm frame cost. The live rows run read-only, and the table says whether the
display slept or the screen was locked, which flatters memory and idle numbers. Run it when the
Mac is otherwise quiet.

## App bundle

```sh
tools/bundle.sh                                     # target/Sone.app, signed ad hoc
DIAL_SIGN_IDENTITY="Developer ID Application" tools/bundle.sh && tools/notarize.sh
tools/bundle-ios.sh                                 # target/ios/Sone.app, the iPhone simulator
DIAL_PROFILE=dev.mobileprovision tools/bundle-ios.sh device    # an iPhone in the profile
DIAL_PROFILE=store.mobileprovision DIAL_BUILD=7 tools/bundle-ios.sh appstore && tools/testflight.sh
```

All need Xcode (`XCODE=`, default `/Applications/Xcode.app`) for the icon; the iPhone builds
also link against its iOS SDK. To try the iPhone app, boot a simulator and drag
`target/ios/Sone.app` onto it, or `xcrun simctl install booted target/ios/Sone.app`; on a
phone, `xcrun devicectl device install app --device <id> target/ios-device/Sone.app`.
`tools/notarize.sh` and `tools/testflight.sh` take an App Store Connect API key (`ASC_KEY_ID`,
`ASC_ISSUER_ID`, its `.p8` in `~/.appstoreconnect/private_keys/`).

## CI and releases

`.github/workflows/ci.yml` runs on every push and pull request: formatting, clippy (with and
without `shot`), docs, shellcheck and the tests, then builds both apps and attaches
`Sone-macos.zip` and `Sone-ios-simulator.zip` to the run. Pushing a tag `vX.Y.Z` that matches
Cargo.toml's version signs the Mac app with Developer ID and notarizes it, uploads the iPhone app
to TestFlight, and publishes a GitHub Release with both zips and their checksums. The secrets a
tag needs are listed at the top of the workflow.

## The firewall

The speakers push changes to dial over HTTP (GENA NOTIFY on port 3400). The macOS firewall holds
those for an unsigned or ad-hoc-signed binary until someone answers "Allow incoming
connections". Until then dial polls (every 2 s while its window is key, 10 s while visible,
never while hidden) and the title strip says `POLLING`. Allow dial in System Settings › Network
› Firewall; a bundle signed with one stable identity (`DIAL_SIGN_IDENTITY`) keeps that answer
across rebuilds.

## Layout

| Crate | What |
|---|---|
| `dial-sonos` | the household: discovery, topology, SOAP, GENA, polling, coalesced writes; no GPUI |
| `dial-art` | the speaker drawings, embedded |
| `dial-kit` | theme, layout maths, view model and fixtures, the window shell, shots |
| `dial-ui` | keys, LEDs, legends, icons, pictures, faders, the ruler, printing |
| `dial-screens` | every screen and page, drawn from the view model; key bindings |
| `dial` | the binary: household state to view model (`present`), intents to commands (`dispatch`) |
