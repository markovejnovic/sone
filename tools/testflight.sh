#!/bin/sh
# Uploads target/ios-appstore/Sone.ipa to App Store Connect, where it shows up in TestFlight once
# Apple has processed it (docs/architecture.md section 11).
#
# usage: DIAL_PROFILE=... DIAL_BUILD=42 tools/bundle-ios.sh appstore && tools/testflight.sh
#   ASC_KEY_ID, ASC_ISSUER_ID   an App Store Connect API key; altool reads its .p8 from
#                               ~/.appstoreconnect/private_keys/AuthKey_<id>.p8
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
IPA=target/ios-appstore/Sone.ipa
: "${ASC_KEY_ID:?the id of an App Store Connect API key}"
: "${ASC_ISSUER_ID:?the issuer id of that key}"
KEY=$HOME/.appstoreconnect/private_keys/AuthKey_$ASC_KEY_ID.p8
[ -f "$KEY" ] || { echo "no API key at $KEY; download it from App Store Connect" >&2; exit 1; }

xcrun altool --validate-app --type ios --file "$IPA" \
  --apiKey "$ASC_KEY_ID" --apiIssuer "$ASC_ISSUER_ID" >&2
xcrun altool --upload-app --type ios --file "$IPA" \
  --apiKey "$ASC_KEY_ID" --apiIssuer "$ASC_ISSUER_ID" >&2
