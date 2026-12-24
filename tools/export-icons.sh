#!/bin/bash
# Re-export after editing Sone.icon. Only the maintainer needs Xcode, ipsw and ImageMagick.
set -euo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
ictool="$DEVELOPER_DIR/../Applications/Icon Composer.app/Contents/Executables/ictool"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
icon="$PWD/assets/Sone.icon"

# Keep Icon Composer's desktop silhouette, including its transparent corners.
"$ictool" "$icon" --export-image --platform macOS --rendition Default \
    --width 512 --height 512 --scale 1 --output-file "$tmp/desktop.png"
magick "$tmp/desktop.png" -strip -depth 8 "PNG32:$tmp/linux.png"
magick "$tmp/linux.png" -define icon:auto-resize=16,24,32,48,64,256 \
    -define icon:png-compression-size=256 "$tmp/Sone.ico"

# Stores apply their own mask. Use the full square from the compiled iPhone catalog.
xcrun actool "$icon" --compile "$tmp" --app-icon Sone --platform iphoneos \
    --target-device iphone --minimum-deployment-target 16.0 --include-all-app-icons \
    --output-partial-info-plist "$tmp/icons.plist" --output-format human-readable-text
ipsw car "$tmp/Assets.car" --name '*UIAppearanceAny*' --idiom 1 --output "$tmp/store" >/dev/null
magick "$tmp"/store/*.png -resize 512x512 -strip "PNG32:$tmp/listing.png"

# Android uses the original foreground layers over a native top-to-bottom gradient.
jq -er '.groups[].layers[] | select(."image-name" == "1-Enclosure.png") | .fill |
    select(.orientation.start.y == 0 and .orientation.stop.y == 1) |
    ."linear-gradient"[]' "$icon/icon.json" |
    awk -F '[:,]' '{printf "#%02X%02X%02X\n", $2*255+0.5, $3*255+0.5, $4*255+0.5}' > "$tmp/colors"
[ "$(wc -l < "$tmp/colors")" -eq 2 ]
{
    read -r top
    read -r bottom
} < "$tmp/colors"
cat > android/src/main/res/drawable/enclosure.xml <<EOF
<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <gradient android:angle="270" android:startColor="$top" android:endColor="$bottom" />
</shape>
EOF
cp "$tmp/linux.png" assets/linux/com.markovejnovic.sone.png
cp "$tmp/Sone.ico" assets/windows/Sone.ico
cp "$tmp/listing.png" fastlane/metadata/android/en-US/images/icon.png
