#!/bin/sh
# Builds release and wraps it in target/Sone.app with its icon (docs/architecture.md section 11).
#
# usage: tools/bundle.sh
#   DIAL_SIGN_IDENTITY="Developer ID Application"   sign with that identity, a secure timestamp
#                                                   and the hardened runtime, which
#                                                   tools/notarize.sh needs; default is ad hoc (-)
#   DIAL_BUILD=42                                   CFBundleVersion; default the Cargo.toml version
#   XCODE=/Applications/Xcode.app                        the Xcode whose actool compiles
#                                                        assets/Sone.icon (Icon Composer); the
#                                                        Command Line Tools have none
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
CARGO=${CARGO:-$(command -v cargo || echo "$HOME/.cargo/bin/cargo")}
APP=target/Sone.app
XCODE=${XCODE:-/Applications/Xcode.app}
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
BUILD=${DIAL_BUILD:-$VERSION}
IDENTITY=${DIAL_SIGN_IDENTITY:--}

"$CARGO" build --release -p dial >&2

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/dial "$APP/Contents/MacOS/Sone"
# Writes Assets.car (the layered icon macOS 26 draws) and Sone.icns (for older systems).
DEVELOPER_DIR="$XCODE/Contents/Developer" xcrun actool assets/Sone.icon \
  --compile "$APP/Contents/Resources" --app-icon Sone --include-all-app-icons \
  --output-partial-info-plist target/sone-icon.plist --platform macosx --target-device mac \
  --minimum-deployment-target 14.0 --enable-on-demand-resources NO \
  --errors --warnings --output-format human-readable-text >&2
cat >"$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Sone</string>
  <key>CFBundleDisplayName</key><string>Sone</string>
  <key>CFBundleIdentifier</key><string>dev.harmont.sone</string>
  <key>CFBundleExecutable</key><string>Sone</string>
  <key>CFBundleIconFile</key><string>Sone</string>
  <key>CFBundleIconName</key><string>Sone</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>Sone finds and controls the Sonos speakers on this network.</string>
  <key>NSBonjourServices</key><array><string>_sonos._tcp</string></array>
</dict>
</plist>
EOF
plutil -lint "$APP/Contents/Info.plist" >&2
if [ "$IDENTITY" = - ]; then
  codesign --force --options runtime --sign - "$APP" >&2
else
  codesign --force --options runtime --timestamp --sign "$IDENTITY" "$APP" >&2
fi
codesign --verify --verbose=1 "$APP" >&2
echo "$ROOT/$APP"
