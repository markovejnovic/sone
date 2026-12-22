#!/bin/sh
# usage: render.sh <out.png> <screen> <theme> [w] [h]
# Renders one mockup at device scale factor 2 with headless Chrome.
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=$1; screen=$2; theme=$3; w=${4:-340}; h=${5:-580}
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless --disable-gpu --hide-scrollbars \
  --allow-file-access-from-files --force-device-scale-factor=2 --window-size="$w,$h" \
  --screenshot="$out" "file://$here/index.html?screen=$screen&theme=$theme&w=$w&h=$h" >/dev/null 2>&1
echo "$out"
