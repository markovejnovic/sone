#!/bin/sh
# Puts one signing identity, a base64 .p12 from a repository secret, in a throwaway keychain that
# codesign searches first. For a GitHub Actions runner; the keychain goes with the runner.
#
# usage: P12_BASE64=... P12_PASSWORD=... tools/ci-keychain.sh
set -eu

: "${P12_BASE64:?the base64 of an exported .p12, from a repository secret}"
: "${P12_PASSWORD:?the password the .p12 was exported with}"
: "${RUNNER_TEMP:?a GitHub Actions runner}"
KEYCHAIN=$RUNNER_TEMP/signing.keychain-db
PASSWORD=$(uuidgen)

printf '%s' "$P12_BASE64" | base64 --decode >"$RUNNER_TEMP/signing.p12"
security create-keychain -p "$PASSWORD" "$KEYCHAIN"
# Unlocked for the runner's 6 hour job limit.
security set-keychain-settings -lut 21600 "$KEYCHAIN"
security unlock-keychain -p "$PASSWORD" "$KEYCHAIN"
security import "$RUNNER_TEMP/signing.p12" -k "$KEYCHAIN" -P "$P12_PASSWORD" -T /usr/bin/codesign
rm "$RUNNER_TEMP/signing.p12"
# The intermediates codesign chains Developer ID and Apple Distribution certificates through;
# an exported .p12 holds only the leaf.
for CA in DeveloperIDG2CA AppleWWDRCAG3; do
  curl -fsSL "https://www.apple.com/certificateauthority/$CA.cer" -o "$RUNNER_TEMP/$CA.cer"
  security import "$RUNNER_TEMP/$CA.cer" -k "$KEYCHAIN"
done
# Lets codesign use the key without a dialog nobody is there to answer.
security set-key-partition-list -S apple-tool:,apple: -s -k "$PASSWORD" "$KEYCHAIN" >/dev/null
security list-keychains -d user -s "$KEYCHAIN" "$HOME/Library/Keychains/login.keychain-db"
security find-identity -v -p codesigning "$KEYCHAIN"
