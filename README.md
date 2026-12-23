# Sone

A Sonos remote for your Mac. Skip a track in the kitchen or pause music in every room.

<p align="center">
  <img src="docs/screenshots/main.png" width="416" alt="Sone shows Harbour Lights playing in the Living Room at volume 40, with buttons for Bedroom and Kitchen.">
  <br>
  Type <code>15</code> and press <kbd>Return</kbd>. The volume drops from 40 to 15.
</p>

## Install Sone

<!-- TODO Add the Mac App Store link when Sone is listed. -->

Build Sone from source on macOS 15.6 or later.

1. Install [Xcode 26 or later](https://developer.apple.com/xcode/resources/) in **Applications**. Open it once to finish setup.
2. Install [Rust with rustup](https://rustup.rs/). Accept the defaults.
3. [Download the source ZIP](https://github.com/markovejnovic/sone/archive/refs/heads/main.zip). Unzip it in **Downloads** to get the `sone-main` folder.
4. Open a new **Terminal** window. Paste all three lines and press <kbd>Return</kbd>.

   ```sh
   cd ~/Downloads/sone-main &&
   sh tools/bundle.sh &&
   open -R target/Sone.app
   ```

5. When the build finishes, Finder selects **Sone**. Drag it to **Applications**.

## Control your speakers

Connect your Mac to the same network as your Sonos speakers. Open Sone and click **Allow**
when macOS asks for local network access. Your rooms appear automatically.

Choose music and group rooms in the Sonos app. Then click a room in Sone.
When you see **GROUP VOLUME**, the volume and mute controls apply to the whole group.

- <kbd>Space</kbd> plays or pauses. <kbd>M</kbd> mutes or unmutes.
- <kbd>Option</kbd> + <kbd>Space</kbd> pauses music in every room.
- <kbd>S</kbd> opens the bass and treble controls.

### No speakers found?

Turn on **Sone** in **System Settings → Privacy & Security → Local Network**.
Then click **Search Again**.
