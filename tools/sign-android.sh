#!/bin/sh
# Sign the GitHub APK with the long-lived app key and the Play bundle with its upload key.
set -eu
umask 077
cd "$(dirname "$0")/../android"

: "${ANDROID_APP_P12:?base64 app signing keystore}"
: "${ANDROID_APP_PASSWORD:?app keystore password}"
: "${ANDROID_UPLOAD_P12:?base64 Play upload keystore}"
: "${ANDROID_UPLOAD_PASSWORD:?upload keystore password}"
tools="${ANDROID_HOME:?Android SDK directory}/build-tools/35.0.0"
keys=$(mktemp -d)
trap 'rm -rf "$keys"' EXIT
printf '%s' "$ANDROID_APP_P12" | base64 --decode > "$keys/app.p12"
printf '%s' "$ANDROID_UPLOAD_P12" | base64 --decode > "$keys/upload.p12"
unset ANDROID_APP_P12 ANDROID_UPLOAD_P12

mkdir -p build/signed
apk=build/signed/Sone-android.apk
aab=build/signed/Sone-android.aab
# Android 8+ supports v2. Keep the unsigned APK layout for F-Droid verification.
"$tools/apksigner" sign --alignment-preserved true --v1-signing-enabled false \
    --ks "$keys/app.p12" --ks-key-alias sone-app \
    --ks-pass env:ANDROID_APP_PASSWORD --v4-signing-enabled false \
    --out "$apk" build/outputs/apk/release/Sone-release-unsigned.apk
"$tools/apksigner" verify --verbose --print-certs "$apk"
"$tools/zipalign" -c -P 16 4 "$apk"

jarsigner -keystore "$keys/upload.p12" -storepass:env ANDROID_UPLOAD_PASSWORD \
    -signedjar "$aab" build/outputs/bundle/release/Sone-release.aab sone-upload
jarsigner -verify -strict -keystore "$keys/upload.p12" \
    -storepass:env ANDROID_UPLOAD_PASSWORD "$aab" sone-upload
