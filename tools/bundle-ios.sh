#!/bin/sh
# Builds release for an iPhone and wraps it in Sone.app with its icon (docs/architecture.md
# section 11).
#
# usage: tools/bundle-ios.sh [simulator|device|appstore]
#   simulator (default)  target/ios/Sone.app for Xcode's iPhone simulator, signed ad hoc
#   device               target/ios-device/Sone.app for an iPhone in a development profile;
#                        install it with `xcrun devicectl device install app`
#   appstore             target/ios-appstore/Sone.ipa for TestFlight (tools/testflight.sh)
#   DIAL_PROFILE=path.mobileprovision   device and appstore: the provisioning profile, which
#                                       gives the entitlements and the certificate to sign with
#   DIAL_BUILD=42                       CFBundleVersion, which each upload must raise; default
#                                       the Cargo.toml version
#   XCODE=/Applications/Xcode.app       the Xcode whose iOS SDK links the app and whose actool
#                                       compiles assets/Sone.icon
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
CARGO=${CARGO:-$(command -v cargo || echo "$HOME/.cargo/bin/cargo")}
XCODE=${XCODE:-/Applications/Xcode.app}
MODE=${1:-simulator}
case $MODE in
  simulator) TARGET=aarch64-apple-ios-sim SDK=iphonesimulator PLATFORM=iPhoneSimulator OUT=target/ios ;;
  device) TARGET=aarch64-apple-ios SDK=iphoneos PLATFORM=iPhoneOS OUT=target/ios-device ;;
  appstore) TARGET=aarch64-apple-ios SDK=iphoneos PLATFORM=iPhoneOS OUT=target/ios-appstore ;;
  *) echo "usage: tools/bundle-ios.sh [simulator|device|appstore], not $MODE" >&2; exit 2 ;;
esac
APP=$OUT/Sone.app
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
BUILD=${DIAL_BUILD:-$VERSION}
export DEVELOPER_DIR="$XCODE/Contents/Developer"
# The oldest iOS that runs GPUI's iOS backend.
export IPHONEOS_DEPLOYMENT_TARGET=16.0
mkdir -p "$OUT"

if [ "$MODE" != simulator ]; then
  : "${DIAL_PROFILE:?a .mobileprovision for $MODE (docs/architecture.md section 11)}"
  PROFILE_PLIST=$OUT/profile.plist
  security cms -D -i "$DIAL_PROFILE" >"$PROFILE_PLIST"
  # The first of the profile's certificates whose private key is in a keychain here.
  IDENTITY=
  IDENTITIES=$(security find-identity -v -p codesigning)
  i=0
  while plutil -extract "DeveloperCertificates.$i" raw -o - "$PROFILE_PLIST" >"$OUT/cert.b64" 2>/dev/null; do
    SHA=$(base64 --decode -i "$OUT/cert.b64" | shasum -a 1 | cut -d ' ' -f 1 | tr '[:lower:]' '[:upper:]')
    case $IDENTITIES in *"$SHA"*) IDENTITY=$SHA; break ;; esac
    i=$((i + 1))
  done
  rm -f "$OUT/cert.b64"
  if [ -z "$IDENTITY" ]; then
    echo "no keychain here holds the key of a certificate in $DIAL_PROFILE" >&2
    exit 1
  fi
fi

"$CARGO" build --release -p dial --target "$TARGET" >&2

rm -rf "$APP"
mkdir -p "$APP"
cp "target/$TARGET/release/dial" "$APP/Sone"
cp assets/PrivacyInfo.xcprivacy "$APP/"
# App Store Connect turns away a bundle that does not name the SDK and Xcode that built it.
XCODE_VERSION=$(xcodebuild -version | sed -n 's/^Xcode //p')
XCODE_BUILD=$(xcodebuild -version | sed -n 's/^Build version //p')
# 26.1 is 2610, 16.4.1 is 1641.
DT_XCODE=$(echo "$XCODE_VERSION.0.0" | awk -F. '{ printf "%d%d%d", $1, $2, $3 }')
SDK_VERSION=$(xcrun --sdk "$SDK" --show-sdk-version)
SDK_BUILD=$(xcrun --sdk "$SDK" --show-sdk-build-version)
cat >"$APP/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>BuildMachineOSBuild</key><string>$(sw_vers -buildVersion)</string>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleExecutable</key><string>Sone</string>
  <key>CFBundleIdentifier</key><string>dev.harmont.sone</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>Sone</string>
  <key>CFBundleDisplayName</key><string>Sone</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>CFBundleSupportedPlatforms</key><array><string>$PLATFORM</string></array>
  <key>DTCompiler</key><string>com.apple.compilers.llvm.clang.1_0</string>
  <key>DTPlatformBuild</key><string>$SDK_BUILD</string>
  <key>DTPlatformName</key><string>$SDK</string>
  <key>DTPlatformVersion</key><string>$SDK_VERSION</string>
  <key>DTSDKBuild</key><string>$SDK_BUILD</string>
  <key>DTSDKName</key><string>$SDK$SDK_VERSION</string>
  <key>DTXcode</key><string>$DT_XCODE</string>
  <key>DTXcodeBuild</key><string>$XCODE_BUILD</string>
  <key>ITSAppUsesNonExemptEncryption</key><false/>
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
  <key>UIRequiredDeviceCapabilities</key><array><string>arm64</string></array>
  <key>UIRequiresFullScreen</key><true/>
  <key>UISupportedInterfaceOrientations</key><array><string>UIInterfaceOrientationPortrait</string></array>
  <key>UIDeviceFamily</key><array><integer>1</integer></array>
</dict>
</plist>
EOF
# Writes Assets.car and the icon PNGs, and the CFBundleIcons entries to merge into Info.plist.
xcrun actool assets/Sone.icon --compile "$APP" --app-icon Sone --include-all-app-icons \
  --output-partial-info-plist "$OUT/sone-icon.plist" --platform "$SDK" \
  --target-device iphone --minimum-deployment-target "$IPHONEOS_DEPLOYMENT_TARGET" \
  --enable-on-demand-resources NO --errors --warnings --output-format human-readable-text >&2
/usr/libexec/PlistBuddy -c "Merge $OUT/sone-icon.plist" "$APP/Info.plist" >&2
plutil -lint "$APP/Info.plist" >&2

if [ "$MODE" = simulator ]; then
  codesign --force --sign - "$APP" >&2
  echo "$ROOT/$APP"
  exit 0
fi
cp "$DIAL_PROFILE" "$APP/embedded.mobileprovision"
/usr/libexec/PlistBuddy -x -c "Print :Entitlements" "$PROFILE_PLIST" >"$OUT/entitlements.plist"
codesign --force --sign "$IDENTITY" --entitlements "$OUT/entitlements.plist" "$APP" >&2
codesign --verify --strict --verbose=1 "$APP" >&2
if [ "$MODE" = device ]; then
  echo "$ROOT/$APP"
  exit 0
fi
# An .ipa is a zip of Payload/Sone.app.
rm -rf "$OUT/Payload" "$OUT/Sone.ipa"
mkdir "$OUT/Payload"
ditto "$APP" "$OUT/Payload/Sone.app"
(cd "$OUT" && zip -qry Sone.ipa Payload)
rm -rf "$OUT/Payload"
echo "$ROOT/$OUT/Sone.ipa"
