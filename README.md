# Sone

A lightweight Sonos remote for Mac, Windows, Linux, iPhone, and Android.

Sone talks directly to your speakers over your local network. No Sonos sign-in
required!

<p align="center">
  <img src="assets/screenshot.png" width="416" alt="Sone shows Harbour Lights playing in the Living Room at volume 40, with buttons for Bedroom and Kitchen.">
</p>

> [!WARNING]
> Sone is 100% vibe-coded. I haven't read a single line of the code.
> Use it at your own discretion.

I just wanted to turn down my roommate's speakers while watching TV. I sniffed
the traffic from/to my Sonos speakers and reverse-engineered the protocol. I
didn't use the official Sonos API or documentation.

## Install Sone

### Mac

You'll need a Mac with Apple silicon running macOS 14 or later.

1. Open [GitHub Releases](https://github.com/markovejnovic/sone/releases).
2. Under **Assets** in the latest release, download `Sone-macos.zip`.
3. Unzip it, drag **Sone** into **Applications**, and open it.

<!-- TODO Add the Mac App Store link when Sone is listed. -->

### Windows

You'll need 64-bit Windows 10 or 11. Download `Sone-windows.exe` from
[GitHub Releases](https://github.com/markovejnovic/sone/releases) and open it.
Sone isn't signed, so Windows may ask you to confirm: select **More info**,
then **Run anyway**. If Windows Firewall asks, allow access on private networks.

### Linux

You'll need a 64-bit Intel or AMD computer with a Vulkan or OpenGL driver, and
Ubuntu 24.04, Debian 13, Fedora 40, or anything newer. Download
`Sone-linux-x86_64.tar.gz` from
[GitHub Releases](https://github.com/markovejnovic/sone/releases) and unpack it:

```sh
mkdir -p ~/.local
tar -xzf Sone-linux-x86_64.tar.gz -C ~/.local
```

Open **Sone** from your apps. If it isn't there, log out and back in.

### iPhone

If you have a TestFlight invitation, open it on your iPhone and tap **Install**.
The `Sone-ios-simulator.zip` download runs only in Xcode's Simulator on a Mac.

### Android

On an ARM64 phone running Android 8 or later, open
[GitHub Releases](https://github.com/markovejnovic/sone/releases).
If the release includes an APK, download it and tap it to install.
Otherwise, [build the APK](#build-from-source).

## Find your speakers

Connect to the same network as your speakers. Open Sone and allow local
network access if prompted. Select a room and drag the volume slider.

If no rooms appear, check that you're on your home Wi-Fi and select
**Search Again**. Guest networks can block speaker discovery.

## Build from source

To build for **Mac or iPhone Simulator**, install
[Xcode 26 or later](https://developer.apple.com/xcode/resources/) on
macOS 15.6 or later. Open Xcode once to finish setup.

| Target | Build command | Output |
| --- | --- | --- |
| Mac | `cargo mac` | `target/Sone.app` |
| iPhone Simulator | `cargo ios` | `target/ios/Sone.app` |

Build for **Windows** on Windows, with
[Rust](https://rustup.rs) and the **Desktop development with C++** workload of
Visual Studio 2022 or its Build Tools. Build for **Linux** on Linux; on Ubuntu
or Debian, install the libraries first:

```sh
sudo apt install build-essential pkg-config libfontconfig-dev libwayland-dev \
  libx11-xcb-dev libxkbcommon-x11-dev
```

| Target | Build command | Output |
| --- | --- | --- |
| Windows | `cargo windows` | `target/Sone-windows.exe` |
| Linux | `cargo linux` | `target/Sone-linux-x86_64.tar.gz` |

**Android** builds use JDK 17, Gradle 8.11.1, Android SDK 36, Build Tools
35.0.0, and NDK 29.0.14206865. Set `ANDROID_HOME` to your SDK folder.

```sh
rustup target add aarch64-linux-android
cargo install cargo-ndk --version 4.1.2 --locked
cargo android
```

Copy `android/build/outputs/apk/debug/Sone-debug.apk` to your phone and
tap it to install.

## Contributions

This is a slop codebase, so slop is welcome.

Show the issue you're fixing, include screenshots from macOS, iOS, and
Android, and make sure CI passes.
