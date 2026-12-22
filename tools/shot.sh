#!/bin/sh
# Shoots dial in every fixture and sets each shot beside its HTML mockup's dark render.
#
# usage: tools/shot.sh [fixture ...]        every fixture (or the ones named)
#   SIZES="320x470 300x420 380x600"  OUT=target/shots
#   SHOT_CMD="cargo run -q -p dial --features shot --"
#
# For each fixture and size it writes, under $OUT:
#   <name>.png          dial's frame (DIAL_STATE, DIAL_SIZE, DIAL_SHOT)
#   <name>-mock.png     the mockup, from docs/design/final/src/render.sh
#   <name>-vs-mock.png  dial on the left, the mockup on the right
# where <name> is <fixture>, plus -<W>x<H> for any size but 320x470.
# Fixture mode starts no network, so this never touches the speakers.
#
# It fails when a shot is missing or a check below fails on one.
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
OUT=${OUT:-target/shots}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
SHOT_CMD=${SHOT_CMD:-cargo run -q -p dial --features shot --}
SIZES=${SIZES:-320x470}
RENDER="$ROOT/docs/design/final/src/render.sh"
# The strip, in points, left of the readout column that must stay clear of ink. The layout
# leaves 14 between the picture and the column; 10 allows for edge blur and a caption set a
# little wider than the column.
CLEAR_PT=10

# Prints why the full display's picture runs into the numeral or its caption (design.md 2.4),
# or nothing. Takes the shot, its fixture, and the window's width and height in points.
#
# The readout column is the numeral box or dial_kit::layout::CAPTION_BOX, whichever is wider,
# right-aligned 14 in from the display's edge. The CLEAR_PT strip left of it must hold no ink
# over the display body. Ink is where the shot has edges, so the glow behind the picture does
# not count. Only keypad fixtures with a numeral are checked, at design.md 2.2's sizes.
picture_overlap() {
  case $2 in
    main | paused | tv | muted | entry | grouped | polling | pauseAll | fault | offline) ;;
    *) return 0 ;;
  esac
  # The main display's height and the readout column's width, per size.
  case $3x$4 in
    300x420) display=221 column=92 ;;
    320x470) display=245 column=94 ;;
    380x600) display=364 column=113 ;;
    *) return 0 ;;
  esac
  scale=$(($(magick identify -format %w "$1") / $3))
  # In window points: the column's right edge is 34 in (the 12 margin and the 22 inset); the
  # body runs from 10 under the 38 title strip to 62 over its bottom.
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
  # The source of truth is dial_kit::fixtures::NAMES.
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
    # SHOT_CMD is a command line: split it into words on purpose.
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
    OUT="$OUT" "$RENDER" "$name-mock" "v=$fixture&t=dark&w=$w&h=$h" "$w" "$h" >/dev/null
    magick "$shot" "$mock" -background gray50 -splice 16x0 +append "$OUT/$name-vs-mock.png"
    echo "$OUT/$name-vs-mock.png"
  done
done

if [ "$failed" -gt 0 ]; then
  echo "shot.sh: $failed shot(s) failed" >&2
  exit 1
fi
