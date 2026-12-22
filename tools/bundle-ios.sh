#!/bin/sh
# Builds release for the iPhone simulator and wraps it in target/ios/Sone.app with its icon.
#
# usage: tools/bundle-ios.sh
#   XCODE=/Applications/Xcode.app   the Xcode whose iOS SDK links the app and whose actool
#                                   compiles assets/Sone.icon
#
# The bundle is signed ad hoc, which the simulator accepts; a device build needs a real identity
# and a provisioning profile (docs/architecture.md section 11).
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
CARGO=${CARGO:-$(command -v cargo || echo "$HOME/.cargo/bin/cargo")}
XCODE=${XCODE:-/Applications/Xcode.app}
TARGET=aarch64-apple-ios-sim
APP=target/ios/Sone.app
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
export DEVELOPER_DIR="$XCODE/Contents/Developer"
# The oldest iOS that runs GPUI's iOS backend.
export IPHONEOS_DEPLOYMENT_TARGET=16.0

"$CARGO" build --release -p dial --target "$TARGET" >&2

rm -rf "$APP"
mkdir -p "$APP"
cp "target/$TARGET/release/dial" "$APP/Sone"
cat >"$APP/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>Sone</string>
  <key>CFBundleIdentifier</key><string>local.sone</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Sone</string>
  <key>CFBundleDisplayName</key><string>Sone</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleSupportedPlatforms</key><array><string>iPhoneSimulator</string></array>
  <key>MinimumOSVersion</key><string>$IPHONEOS_DEPLOYMENT_TARGET</string>
  <key>NSLocalNetworkUsageDescription</key><string>Sone finds and controls the Sonos speakers on this network.</string>
  <key>NSBonjourServices</key><array><string>_sonos._tcp</string></array>
  <key>UIApplicationSceneManifest</key>
  <dict>
    <key>UIApplicationSupportsMultipleScenes</key><false/>
    <key>UISceneConfigurations</key>
    <dict>
      <key>UIWindowSceneSessionRoleApplication</key>
      <array>
        <dict>
          <key>UISceneConfigurationName</key><string>Default Configuration</string>
          <key>UISceneDelegateClassName</key><string>GPUIIosSceneDelegate</string>
        </dict>
      </array>
    </dict>
  </dict>
  <key>UILaunchScreen</key><dict/>
  <key>UIRequiresFullScreen</key><true/>
  <key>UISupportedInterfaceOrientations</key><array><string>UIInterfaceOrientationPortrait</string></array>
  <key>UIDeviceFamily</key><array><integer>1</integer></array>
</dict>
</plist>
EOF
# Writes Assets.car and the icon PNGs, and the CFBundleIcons entries to merge into Info.plist.
xcrun actool assets/Sone.icon --compile "$APP" --app-icon Sone --include-all-app-icons \
  --output-partial-info-plist target/ios/sone-icon.plist --platform iphonesimulator \
  --target-device iphone --minimum-deployment-target "$IPHONEOS_DEPLOYMENT_TARGET" \
  --enable-on-demand-resources NO --errors --warnings --output-format human-readable-text >&2
/usr/libexec/PlistBuddy -c "Merge target/ios/sone-icon.plist" "$APP/Info.plist" >&2
plutil -lint "$APP/Info.plist" >&2
codesign --force --sign - "$APP" >&2
echo "$ROOT/$APP"
