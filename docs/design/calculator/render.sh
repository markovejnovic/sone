#!/bin/sh
# Renders the mockups with headless Chrome at device scale factor 2.
# usage: ./render.sh name "query" width height
set -e
cd "$(dirname "$0")"
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
shot() {
  out="$PWD/png/$1.png"; q="$2"; w="$3"; h="$4"
  "$CHROME" --headless --disable-gpu --hide-scrollbars --force-device-scale-factor=2 \
    --allow-file-access-from-files --window-size="$w,$h" --screenshot="$out" \
    "file://$PWD/index.html?$q" >/dev/null 2>&1
  echo "$out"
}
mkdir -p png
if [ $# -ge 4 ]; then shot "$@"; exit; fi
shot a-main-light      "v=main&t=light"   320 540
shot a-main-dark       "v=main&t=dark"    320 540
shot b-group-light     "v=group&t=light"  320 540
shot b-group-dark      "v=group&t=dark"   320 540
shot c-sound-light     "v=sound&t=light"  320 540
shot c-sound-dark      "v=sound&t=dark"   320 540
shot c-sleep-light     "v=sleep&t=light"  320 540
shot c-mode-light      "v=mode&t=light"   320 540
shot c-sound-bedroom-dark "v=soundBedroom&t=dark" 320 540
shot d-main-min-light  "v=main&t=light&w=300&h=480" 300 480
shot d-main-max-light  "v=main&t=light&w=380&h=660" 380 660
shot d-main-min-dark   "v=main&t=dark&w=300&h=480"  300 480
shot d-main-max-dark   "v=main&t=dark&w=380&h=660"  380 660
# states board: 4 x 3 windows at the default size
S="items=discovering,none,offline,paused,grouped,tv,muted,entry,keys,soundKitchen,modeTV,soundBedroom"
L="labels=Discovering|No speakers found|A room goes offline|Paused (stereo pair, line-in)|Grouped: Living Room %2B Kitchen|TV source: transport gated|Muted|Typing a volume: 3, then Return|Hold ⌘: the key map|Sound, Kitchen (no home theatre)|Mode, TV source (disabled)|Sound, Bedroom (pair %2B Sub)"
shot e-states-light "s=sheet&t=light&$S&$L" 1452 1812
shot e-states-dark  "s=sheet&t=dark&$S&$L"  1452 1812
# extremes and the tallest pages at the minimum size
shot f-extremes-light "s=sheet&t=light&items=main:300:660,main:380:480,group:300:480,soundBedroom:300:480,sound:300:480&labels=Narrow, tall 300 × 660|Wide, short 380 × 480|Group at minimum (compact form)|Sound, Bedroom at minimum (compact form)|Sound, Living Room at minimum" 1830 760
# min / max side by side with default, for comparison
shot d-sizes-light "s=sheet&t=light&items=main:300:480,main:320:540,main:380:660&labels=Minimum 300 × 480|Default 320 × 540|Maximum 380 × 660" 1220 760
shot d-sizes-dark  "s=sheet&t=dark&items=main:300:480,main:320:540,main:380:660&labels=Minimum 300 × 480|Default 320 × 540|Maximum 380 × 660" 1220 760
