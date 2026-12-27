#!/bin/bash
set -euo pipefail

app=${1:?Pass a sandboxed Sone.app}
codesign --verify --strict "$app"
plutil -lint -s "$app/Contents/Resources/PrivacyInfo.xcprivacy"
test -s "$app/Contents/Resources/THIRD_PARTY_NOTICES.txt"

# Check the signed bundle, including entitlements actually embedded in the executable.
python3 - "$app" <<'PY'
from pathlib import Path
import plistlib
import subprocess
import sys

app = Path(sys.argv[1])
for entry in app.rglob("*"):
    if entry.is_file() and not entry.stat().st_mode & 0o004:
        sys.exit(f"File would not be readable after installation: {entry.name}")
info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
if info.get("LSApplicationCategoryType") != "public.app-category.music":
    sys.exit("Missing Mac App Store music category")
if not info.get("NSLocalNetworkUsageDescription"):
    sys.exit("Missing local network usage description")

signed = subprocess.check_output(["codesign", "-d", "--entitlements", "-", "--xml", app])
entitlements = plistlib.loads(signed)
expected = plistlib.loads(Path("assets/macos/Sone.entitlements").read_bytes())
profile = app / "Contents/embedded.provisionprofile"
if profile.is_file():
    cms = subprocess.check_output(["security", "cms", "-D", "-i", profile])
    allowed = plistlib.loads(cms)["Entitlements"]
    team = allowed["com.apple.developer.team-identifier"]
    app_id = f'{team}.{info["CFBundleIdentifier"]}'
    if allowed["com.apple.application-identifier"] != app_id:
        sys.exit("Provisioning profile does not match this app")
    expected["com.apple.application-identifier"] = app_id
    expected["com.apple.developer.team-identifier"] = team
if entitlements != expected or entitlements.get("com.apple.security.app-sandbox") is not True:
    sys.exit("Unexpected Mac App Store entitlements")

binary = app / "Contents/MacOS" / info["CFBundleExecutable"]
data = binary.read_bytes()
# The updater carries this key. App Review Guideline 2.4.5 only lets the store update Sone.
if Path("assets/update.pub").read_bytes().splitlines()[1] in data:
    sys.exit(f"{binary.name} can update itself")
for name in (b"_opaqueRectForWindowMoveWhenInTitlebar", b"_windowRestorationOptions",
             b"NSWindowRestorationOptions", b"_zoomFill:",
             b"_windowResizeNorthWestSouthEastCursor", b"_windowResizeNorthEastSouthWestCursor"):
    if name in data:
        sys.exit(f"Private AppKit reference in {binary.name}: {name.decode()}")
PY
