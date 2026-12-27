#!/bin/sh
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
DMG=target/Sone-macos.dmg
APP=target/Sone.app
: "${ASC_KEY_ID:?the id of an App Store Connect API key}"
: "${ASC_ISSUER_ID:?the issuer id of that key}"
KEY=${ASC_KEY_PATH:-$HOME/.appstoreconnect/private_keys/AuthKey_$ASC_KEY_ID.p8}
[ -f "$KEY" ] || { echo "no API key at $KEY; download it from App Store Connect or set ASC_KEY_PATH" >&2; exit 1; }

xcrun notarytool submit "$DMG" --key "$KEY" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID" \
  --wait --output-format json >target/notary.json
STATUS=$(plutil -extract status raw -o - target/notary.json)
if [ "$STATUS" != Accepted ]; then
  ID=$(plutil -extract id raw -o - target/notary.json)
  echo "notarization $ID came back $STATUS; the notary's log:" >&2
  xcrun notarytool log "$ID" --key "$KEY" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID" >&2
  exit 1
fi
xcrun stapler staple "$DMG" >&2
# The ticket for the image covers the app in it. An update is that app without the image.
xcrun stapler staple "$APP" >&2
COPYFILE_DISABLE=1 tar --no-xattrs -czf target/Sone-macos-update.tar.gz -C target Sone.app
spctl --assess --type open --context context:primary-signature --verbose=2 "$DMG" >&2
echo "$ROOT/$DMG"
