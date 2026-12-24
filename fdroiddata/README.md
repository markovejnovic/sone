# Sone for F-Droid

The recipe in `metadata/com.markovejnovic.sone.yml` tracks the Android release
tag. The English listing, icon, screenshots and changelog live in
`fastlane/metadata/android/en-US/`.

## Release and submission

1. Keep the three-part version in `Cargo.toml` and increment `soneVersionCode` in
   `android/gradle.properties` for each Android upload. Add release notes under
   `changelogs/<versionCode>.txt`.
2. Check that the recipe's build and current version fields agree with the
   source. Tag the release as `v<version>`. The GitHub release workflow publishes
   the signed `Sone-android.apk` and checksums.
3. Verify the downloaded APK with `apksigner verify --verbose --print-certs
   Sone-android.apk`. Its certificate SHA-256 must match `AllowedAPKSigningKeys`.
   The Play upload certificate is separate.
4. For the initial submission, copy only the YAML file to a checkout of
   [fdroiddata](https://gitlab.com/fdroid/fdroiddata). Replace the tag in
   `commit` with the full commit SHA from `git rev-parse 'v1.0.1^{commit}'`
   in the Sone repository.
5. Run the following checks and verify the Linux rebuild against the signed
   release APK before requesting inclusion.

```sh
fdroid readmeta
fdroid lint -f com.markovejnovic.sone
fdroid build --test --latest --stop com.markovejnovic.sone
```

## Build environment

The release targets Android 8 or later on ARM64. It uses JDK 17, Gradle 8.11.1,
Android API 36, build tools 35.0.0, NDK 29.0.14206865, cargo-ndk 4.1.2 and
the Rust version pinned in `rust-toolchain.toml`.

See [F-Droid's metadata reference](https://f-droid.org/en/docs/Build_Metadata_Reference/),
[reproducible builds](https://f-droid.org/en/docs/Reproducible_Builds/) and
[listing guidelines](https://f-droid.org/en/docs/All_About_Descriptions_Graphics_and_Screenshots/).
