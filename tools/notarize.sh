#!/bin/sh
# Notarizes a Developer ID signed target/Sone.app, staples the ticket and zips the result as
# target/Sone-macos.zip (docs/architecture.md section 11).
#
# usage: DIAL_SIGN_IDENTITY="Developer ID Application" tools/bundle.sh && tools/notarize.sh
#   ASC_KEY_ID, ASC_ISSUER_ID   an App Store Connect API key (Users and Access > Integrations)
#   ASC_KEY_PATH                its .p8; default ~/.appstoreconnect/private_keys/AuthKey_<id>.p8,
#                               where xcrun altool looks too
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
APP=target/Sone.app
ZIP=target/Sone-macos.zip
: "${ASC_KEY_ID:?the id of an App Store Connect API key}"
: "${ASC_ISSUER_ID:?the issuer id of that key}"
KEY=${ASC_KEY_PATH:-$HOME/.appstoreconnect/private_keys/AuthKey_$ASC_KEY_ID.p8}
[ -f "$KEY" ] || { echo "no API key at $KEY; download it from App Store Connect or set ASC_KEY_PATH" >&2; exit 1; }

# The notary takes a zip; the stapled app is zipped again below, so this one is thrown away.
ditto -c -k --keepParent "$APP" "$ZIP"
xcrun notarytool submit "$ZIP" --key "$KEY" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID" \
  --wait --output-format json >target/notary.json
STATUS=$(plutil -extract status raw -o - target/notary.json)
if [ "$STATUS" != Accepted ]; then
  ID=$(plutil -extract id raw -o - target/notary.json)
  echo "notarization $ID came back $STATUS; the notary's log:" >&2
  xcrun notarytool log "$ID" --key "$KEY" --key-id "$ASC_KEY_ID" --issuer "$ASC_ISSUER_ID" >&2
  exit 1
fi
xcrun stapler staple "$APP" >&2
spctl --assess --type execute --verbose=2 "$APP" >&2
rm "$ZIP"
ditto -c -k --keepParent "$APP" "$ZIP"
echo "$ROOT/$ZIP"
