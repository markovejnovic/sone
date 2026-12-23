#!/bin/sh
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
OUT=${OUT:-target/shots}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
SHOT_CMD=${SHOT_CMD:-cargo run -q -p dial --features shot --}
SIZES=${SIZES:-320x470}
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
CLEAR_PT=10

picture_overlap() {
  case $2 in
    main | paused | tv | muted | entry | grouped | polling | pauseAll | fault | offline) ;;
    *) return 0 ;;
  esac
  case $3x$4 in
    300x420) display=221 column=92 ;;
    320x470) display=245 column=94 ;;
    380x600) display=364 column=113 ;;
    *) return 0 ;;
  esac
  scale=$(($(magick identify -format %w "$1") / $3))
  left=$(($3 - 34 - column - CLEAR_PT))
  strip="$((CLEAR_PT * scale))x$(((display - 72) * scale))+$((left * scale))+$((48 * scale))"
  inked=$(magick "$1" -crop "$strip" +repage -colorspace Gray -morphology Edge Diamond:1 \
    -threshold 12% -format '%[fx:maxima > 0]' info:)
  [ "$inked" = 0 ] ||
    echo "ink at x $left..$((left + CLEAR_PT)) pt: the picture runs into the numeral or its caption"
}

if [ $# -gt 0 ]; then
  FIXTURES=$*
else
  FIXTURES=$(sed -n '/pub const NAMES/,/];/p' crates/kit/src/fixtures.rs | grep -o '"[^"]*"' | tr -d '"')
fi

failed=0
for fixture in $FIXTURES; do
  for size in $SIZES; do
    w=${size%x*}
    h=${size#*x}
    name="$fixture"
    [ "$size" = 320x470 ] || name="$name-$size"
    shot="$OUT/$name.png"
    mock="$OUT/$name-mock.png"
    rm -f "$shot"
    # shellcheck disable=SC2086
    if ! env DIAL_STATE="$fixture" DIAL_SIZE="$size" DIAL_SHOT="$shot" $SHOT_CMD ||
      [ ! -s "$shot" ]; then
      echo "shot.sh: no shot of $name" >&2
      failed=$((failed + 1))
      continue
    fi
    overlap=$(picture_overlap "$shot" "$fixture" "$w" "$h")
    if [ -n "$overlap" ]; then
      echo "shot.sh: $name: $overlap" >&2
      failed=$((failed + 1))
    fi
    "$CHROME" --headless --disable-gpu --hide-scrollbars --force-device-scale-factor=2 \
      --allow-file-access-from-files --window-size="$w,$h" --screenshot="$mock" \
      "file://$ROOT/tools/mock/index.html?v=$fixture&t=dark&w=$w&h=$h" >/dev/null 2>&1
    magick "$shot" "$mock" -background gray50 -splice 16x0 +append "$OUT/$name-vs-mock.png"
    echo "$OUT/$name-vs-mock.png"
  done
done

if [ "$failed" -gt 0 ]; then
  echo "shot.sh: $failed shot(s) failed" >&2
  exit 1
fi
