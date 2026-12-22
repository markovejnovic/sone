#!/bin/sh
# Renders the final mockups with headless Chrome at device scale factor 2 into ../ (docs/design/final).
# usage: ./render.sh               every PNG into docs/design/final (or $OUT)
#        ./render.sh name "query" width height
set -e
cd "$(dirname "$0")"
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
OUT="${OUT:-$(cd .. && pwd)}"   # override to render elsewhere, e.g. OUT=target/shots
shot() {
  out="$OUT/$1.png"; q="$2"; w="$3"; h="$4"
  "$CHROME" --headless --disable-gpu --hide-scrollbars --force-device-scale-factor=2 \
    --allow-file-access-from-files --window-size="$w,$h" --screenshot="$out" \
    "file://$PWD/index.html?$q" >/dev/null 2>&1
  echo "$out"
}
if [ $# -ge 4 ]; then shot "$@"; exit; fi
for t in light dark; do
  shot "01-main-playing-$t"        "v=main&t=$t"          320 540
  shot "02-main-paused-$t"         "v=paused&t=$t"        320 540
  shot "03-group-$t"               "v=group&t=$t"         320 540
  shot "04-sound-living-room-$t"   "v=sound&t=$t"         320 540
  shot "05-discovering-$t"         "v=discovering&t=$t"   320 540
  shot "06-no-speakers-$t"         "v=none&t=$t"          320 540
  shot "07-min-300x480-$t"         "v=main&t=$t&w=300&h=480" 300 480
  shot "08-max-380x660-$t"         "v=main&t=$t&w=380&h=660" 380 660
  S="items=tv,muted,entry,grouped,pauseAll,fault,offline,polling,keys,mode,modeTV,sleep,soundBedroom,soundKitchen,groupPending,blank"
  L="labels=Living Room on TV: play key becomes a plate|Muted|Typing a volume: 3, then Return|Grouped: Living Room %2B Kitchen|After Pause all (⌥space)|A write failed|A room stops answering|Events blocked: polling|Key map (?)|Mode page keeps − MUTE %2B|Mode on TV: not available|Sleep page keeps − MUTE %2B|Sound, Bedroom: pair %2B Sub|Sound, Kitchen: tone only|Adding a room: pending|First 400 ms: nothing drawn"
  shot "09-states-$t" "s=sheet&t=$t&$S&$L" 1452 2420
done
shot 10-fit-at-minimum-light "s=sheet&t=light&items=group:300:480,soundBedroom:300:480,sound:300:480,sleep:300:480,mode:300:480&labels=Group at 300 × 480 (no group fader)|Sound, Bedroom at 300 × 480|Sound, Living Room at 300 × 480|Sleep at 300 × 480|Mode at 300 × 480" 1830 600
shot 11-sizes-light "s=sheet&t=light&items=main:300:480,main:320:540,main:380:660,main:300:660,main:380:480&labels=Minimum 300 × 480|Default 320 × 540|Maximum 380 × 660|300 × 660|380 × 480" 2050 790
shot 11-sizes-dark  "s=sheet&t=dark&items=main:300:480,main:320:540,main:380:660,main:300:660,main:380:480&labels=Minimum 300 × 480|Default 320 × 540|Maximum 380 × 660|300 × 660|380 × 480" 2050 790
shot 12-group-max-light "v=group&t=light&w=380&h=660" 380 660
