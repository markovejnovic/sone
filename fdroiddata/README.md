# Sone for F-Droid

The recipe in `metadata/com.markovejnovic.sone.yml` is a private draft for the
[F-Droid data repository](https://gitlab.com/fdroid/fdroiddata). Only that YAML
file goes into a submission. The English listing, icon and four phone screenshots
live in Sone under `fastlane/metadata/android/en-US/`.

## Before the first submission

1. Include the Android build changes and the listing in the release commit.
   Use the full three-part version from `Cargo.toml` and increment
   `soneVersionCode` in `android/gradle.properties` for each Android upload.
   For a first release of 1.0.1 the proposed code is 10001.
2. After an approved release, verify that the tag names that commit and that
   the GitHub release contains `Sone-android.apk`. The current public v1.0.0
   release has no Android asset. The 1.0.0 build in this draft is a local test.
3. Replace the test build's `commit`, `versionName` and `versionCode` with the
   released commit SHA, version and code. Set `CurrentVersion` and
   `CurrentVersionCode` to the same values. Keep only that released build
   for the initial submission.
4. Check the APK with `apksigner verify --verbose --print-certs Sone-android.apk`.
   Its certificate SHA-256 must match `AllowedAPKSigningKeys`. This is the
   app signing certificate. The Play upload certificate is separate.
5. Validate in a configured fdroiddata checkout and on its Linux builder.
   Confirm the rebuilt APK verifies against the signed GitHub asset before
   proposing inclusion. A mismatch needs investigation before submission.

```sh
fdroid readmeta
fdroid lint -f com.markovejnovic.sone
fdroid build --test --latest --stop com.markovejnovic.sone
```

## Local checks

The release targets Android 8 or later on ARM64. The build uses JDK 17,
Gradle 8.11.1, Android API 36, build tools 35.0.0, NDK 29.0.14206865,
cargo-ndk 4.1.2 and the Rust version pinned in `rust-toolchain.toml`.

On macOS, fdroidserver built the draft from a separate local clone. The test
used local tools in place of Debian package installation and skipped downloading
the unpublished GitHub asset. The unsigned APK matched the direct Gradle build
byte for byte. F-Droid's signature comparison also passed using a temporary
signing key. The certificate pin was checked separately against an existing
developer-signed APK. This leaves the Linux build and real release comparison
open.

A disposable repository with a simulated v1.0.1 tag passed
`fdroid checkupdates --auto`. F-Droid read 1.0.1 and 10001 from source and
generated a build entry pointing to that commit.

See [F-Droid's metadata reference](https://f-droid.org/en/docs/Build_Metadata_Reference/),
[reproducible builds](https://f-droid.org/en/docs/Reproducible_Builds/) and
[listing guidelines](https://f-droid.org/en/docs/All_About_Descriptions_Graphics_and_Screenshots/).
