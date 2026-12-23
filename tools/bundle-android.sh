#!/bin/sh
set -eu

cd "$(dirname "$0")/../android"
case ${1:-debug} in
  debug) TASK=assembleDebug; APK=debug/Sone-debug.apk ;;
  demo) TASK=assembleDemo; APK=demo/Sone-demo.apk ;;
  release) TASK=assembleRelease; APK=release/Sone-release-unsigned.apk ;;
  *) echo "usage: tools/bundle-android.sh [debug|demo|release]" >&2; exit 2 ;;
esac

export PATH="$PWD/.tools/bin:$HOME/.cargo/bin:$PATH"
if [ -z "${JAVA_HOME:-}" ] && [ -d /opt/homebrew/opt/openjdk@17 ]; then
  export JAVA_HOME=/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home
fi
if [ -z "${ANDROID_HOME:-}" ] && [ -d .tools/sdk ]; then
  export ANDROID_HOME="$PWD/.tools/sdk"
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/build/cargo}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
"${GRADLE:-gradle}" --no-daemon "$TASK" >&2
test -f "build/outputs/apk/$APK"
echo "$PWD/build/outputs/apk/$APK"
