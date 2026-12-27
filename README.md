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

I just wanted to turn down my roommate's Sonos speakers while watching TV, but
I couldn't be bothered to install the Sonos app and go log in and deal with all
that. I just wanted to control speaker volume. I ended up reverse-engineering
the Sonos speaker protocol and implementing a cross-platform Rust app.

## Install Sone

### Mac

You'll need a Mac with Apple silicon running macOS 14 or later.

1. Open [GitHub Releases](https://github.com/markovejnovic/sone/releases).
2. Under **Assets** in the latest release, download `Sone-macos.dmg`.
3. Open it, drag **Sone** into **Applications**, and open **Sone**.

<!-- TODO Add the Mac App Store link when Sone is listed. -->

This Sone updates itself. To stop that, turn off **Update Automatically** in Settings.

Click the gear at the top right or press **⌘,** to open Settings. Turn on **Show in Menu Bar**
to move Sone out of the Dock. A slash through the speaker means the selected room or group
is muted. The bar beside it shows the volume. Hover for the percentage.

Click the icon to open the remote while keeping keyboard focus in your current app.
Click inside the remote to use Sone’s keyboard shortcuts. Press **Esc**, click outside,
or click the icon again to hide it. Turn the setting off to return to the Dock.

The button to the left of the volume slider opens the sound controls. Click the back arrow or
press **S** to return to volume.

### Windows

You'll need 64-bit Windows 10 or 11. Download `Sone-windows.exe` from
[GitHub Releases](https://github.com/markovejnovic/sone/releases) and open it.
Sone isn't signed. You need to grant local firewall permissions.

Sone updates itself wherever you keep it. To stop that, set the environment variable
`SONE_NO_UPDATE` to `1`.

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

Sone updates itself as long as you can write to the folder you unpacked it into. To stop that,
set the environment variable `SONE_NO_UPDATE` to `1`.

### iPhone

Coming soon.

### Android

On an ARM64 phone running Android 8 or later, open
[GitHub Releases](https://github.com/markovejnovic/sone/releases).
If the release includes an APK, download it and tap it to install.
Otherwise, [build the APK](#build-from-source).

## Find your speakers

Connect to the same network as your speakers. Open Sone and allow local
network access if prompted. Select a room and drag the volume slider.

If no rooms appear, check that you're on your home Wi-Fi and select
**Rescan Network**. Guest networks can block speaker discovery.

## Build from source

A Sone you build yourself doesn't update itself.

### Apple

To build for **Mac or iPhone Simulator**, install [Xcode 26 or
later](https://developer.apple.com/xcode/resources/) on macOS 15.6 or later.
Open Xcode once to finish setup. Run `cargo mac` to build the Mac app,
`cargo mac dmg` for a disk image, or `cargo ios` for the iPhone simulator.

To test the Mac App Store sandbox locally, run `cargo mac sandbox` and
open `target/mac-sandbox/Sone.app`. Use **Sone → Try Demo** to explore
the controls without speakers. Run `tools/check-mac-store.sh target/mac-sandbox/Sone.app`
to check the signature, sandbox permissions, and known private AppKit references.

For a Mac App Store package, install Apple Distribution and Mac Installer
Distribution identities in your keychain. Set `SONE_MAC_PROFILE` to the path
of Sone’s Mac App Store Connect provisioning profile and choose an unused
build number. For example, `SONE_BUILD=17 cargo mac appstore` produces
`target/mac-appstore/Sone.pkg`. The profile selects the app signing identity.
Set `SONE_MAC_INSTALLER_IDENTITY` if you have multiple installer certificates.
This command only builds and signs the package.

### Windows

Ensure you have [Rust](https://rustup.rs) and the **Desktop development with
C++** workload of Visual Studio 2022. Then run `cargo windows`.

### Linux

Make sure you have the following installed.

```sh
sudo apt install build-essential pkg-config libfontconfig-dev libwayland-dev \
  libx11-xcb-dev libxkbcommon-x11-dev
```

Then, simply run `cargo linux`.

### Android

Android builds use JDK 17, Gradle 8.11.1, Android SDK 36, Build Tools
35.0.0, and NDK 29.0.14206865. Set `ANDROID_HOME` to your SDK folder. Other
versions will likely work.

```sh
rustup target add aarch64-linux-android
cargo install cargo-ndk --version 4.1.2 --locked
cargo android
```

## Contributions

This is a slop codebase, so slop is welcome.

Show the issue you're fixing, include screenshots from macOS, iOS, and
Android, and make sure CI passes.
