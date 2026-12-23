# Sone

A light-weight Sonos remote for your Mac.

<p align="center">
  <img src="docs/screenshots/main.png" width="416" alt="Sone shows Harbour Lights playing in the Living Room at volume 40, with buttons for Bedroom and Kitchen.">
  <br>
</p>

Sone directly talks to your speakers, completely avoiding any Sonos servers. I
mostly developed this app because I was annoyed at my roommate's Sonos speakers
requiring an app only to control the volume while watching TV.

> [!NOTE]
>
> This application was built without any reference to any official Sonos
> documentation, APIs or anything similar. I sniffed my LAN to figure out how
> to control the speakers.

## Install Sone

You can grab a copy of Sone from the [Github
Releases](https://github.com/markovejnovic/sone/releases).

Download it, copy the `.app` to your `/Applications` folder, and start the app.

## Usage

Connect your Mac to the same network as your Sonos speakers. Open Sone and
click **Allow** when macOS asks for local network access. All your speakers
should show up.

## Building

Build Sone from source on macOS 15.6 or later.

1. Install [Xcode 26 or later](https://developer.apple.com/xcode/resources/).
2. Install [Rust with rustup](https://rustup.rs/). Accept the defaults.
3. Build the app with `sh tools/bundle.sh`.
