#!/bin/sh
# Measures dial against every budget of docs/architecture.md section 10 and prints a table.
#
# usage: tools/budgets.sh
#   SKIP_BUILD=1     use the binaries already built
#   SKIP_FRAME=1     skip the release shot build that the frame rows need (the release-shot
#                    profile: a second fat-LTO build of every crate, a few minutes the first time)
#   IDLE_SECONDS=60  the idle window (CPU, wakeups, network)
#
# Live rows run the household with DIAL_READ_ONLY=1: dial reads and subscribes, never writes.
# Builds use ~/.cargo/bin/cargo, not the caching `cargo` shim on PATH, so the timed binaries are
# the ones cargo itself built, all in the one target dir.
#
# GPUI draws nothing while the display sleeps or the session is locked, which flatters the peak
# memory and the idle numbers; the table says what the screen was doing, and the peak row only
# passes with the display on and the window visible.
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
CARGO=${CARGO:-$HOME/.cargo/bin/cargo}
IDLE_SECONDS=${IDLE_SECONDS:-60}
BIN=target/release/dial
SHOT_BIN=target/release-shot/dial
SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/dial-budgets.XXXXXX")

if [ -z "${SKIP_BUILD:-}" ]; then
  "$CARGO" build --release -p dial >&2
  if [ -z "${SKIP_FRAME:-}" ]; then
    "$CARGO" build --profile release-shot -p dial --features shot >&2
  fi
fi

json() { python3 -c "import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])" "$1" "$2"; }
# pass VALUE OP LIMIT: PASS or FAIL ("nan" fails)
check() { python3 -c "import sys,operator as o; v=float(sys.argv[1]); print('PASS' if v==v and getattr(o,sys.argv[2])(v,float(sys.argv[3])) else 'FAIL')" "$1" "$2" "$3"; }
rows=""
row() { rows="$rows$(printf '| %s | %s | %s | %s |' "$1" "$2" "$3" "$4")
"; }

echo "budgets.sh: binary size" >&2
size=$(stat -f %z "$BIN")
mb=$(python3 -c "print(f'{$size/1e6:.2f}')")
row "Release binary" "≤ 8 MB" "$mb MB" "$(check "$mb" le 8)"

echo "budgets.sh: the Metal floor" >&2
python3 tools/measure.py --metal-floor >"$SCRATCH/floor.json"
floor=$(json "$SCRATCH/floor.json" metal_floor_mb)

echo "budgets.sh: launch to first frame (8 runs)" >&2
python3 tools/measure.py --launch "$BIN" --runs 8 >"$SCRATCH/launch.json"
first=$(python3 -c "import json; print(f\"{json.load(open('$SCRATCH/launch.json'))['first_frame_ms']:.1f}\")")
row "Launch to first frame" "≤ 150 ms (median of 8)" "$first ms" "$(check "$first" le 150)"

echo "budgets.sh: launch to live rooms (3 runs)" >&2
python3 tools/measure.py --ready "$BIN" --runs 3 >"$SCRATCH/ready.json"
ready=$(python3 -c "import json; d=json.load(open('$SCRATCH/ready.json')); print(f\"{d['ready_ms']:.0f}\")")
rooms=$(json "$SCRATCH/ready.json" rooms)
row "Launch to live rooms" "≤ 1000 ms" "$ready ms ($rooms rooms, median of 3)" "$(check "$ready" le 1000)"

echo "budgets.sh: idle (${IDLE_SECONDS} s after events go live and 10 s settle)" >&2
python3 tools/measure.py --idle "$BIN" --seconds "$IDLE_SECONDS" >"$SCRATCH/idle.json"
f() { python3 -c "import json; print(f\"{json.load(open('$SCRATCH/idle.json'))['$1']:$2}\")"; }
events=$(json "$SCRATCH/idle.json" events)
cpu=$(f idle_cpu_percent .3f)
wake=$(f idle_wakeups_per_s .2f)
foot=$(f footprint_mb .1f)
peak=$(f footprint_peak_mb .1f)
threads=$(json "$SCRATCH/idle.json" threads)
requests=$(json "$SCRATCH/idle.json" idle_requests)
window=$(json "$SCRATCH/idle.json" window)
asleep=$(json "$SCRATCH/idle.json" display_asleep)
locked=$(json "$SCRATCH/idle.json" screen_locked)
screen="window $window, display asleep $asleep, locked $locked"
share=$(python3 -c "print(f'{$peak - $floor:.1f}')")
row "Idle CPU" "≤ 0.1 % (occluded or visible)" "$cpu % over ${IDLE_SECONDS} s, events $events; $screen" "$(check "$cpu" le 0.1)"
row "Idle wakeups" "≤ 1 per second" "$wake /s" "$(check "$wake" le 1)"
row "Memory, idle" "phys_footprint ≤ 60 MB" "$foot MB" "$(check "$foot" le 60)"
if [ "$asleep" = False ] && [ "$locked" = False ] && [ "$window" != hidden ]; then
  peak_result=$(check "$share" le 40)
else
  peak_result="N/A (needs the display on and the window visible)"
fi
row "Memory, peak" "≤ 40 MB above the Metal floor, window visible" "$peak MB peak - $floor MB floor = $share MB; $screen" "$peak_result"
row "Threads" "≤ 16" "$threads" "$(check "$threads" le 16)"
if [ "$events" = live ]; then
  row "Idle network" "0 requests in ${IDLE_SECONDS} s, events live" "$requests requests" "$(check "$requests" le 0)"
else
  row "Idle network" "0 requests in ${IDLE_SECONDS} s, events live" "$requests requests while $events" "N/A (needs live events)"
fi

echo "budgets.sh: drag cost (dial-sonos fake player)" >&2
if "$CARGO" test -q -p dial-sonos --test household a_volume_drag_costs_at_most_21_requests >"$SCRATCH/drag.log" 2>&1; then
  row "Drag cost" "≤ 20 requests/s, final value sent" "≤ 1 + span/50 ms SetVolume, last = final (test passed)" "PASS"
else
  row "Drag cost" "≤ 20 requests/s, final value sent" "test failed: $SCRATCH/drag.log" "FAIL"
fi

if [ -x "$SHOT_BIN" ]; then
  echo "budgets.sh: textures, cold and warm frames (fixture shots, release)" >&2
  bytes=0
  draw=0
  cold=0
  for fixture in main grouped sound; do
    DIAL_STATE=$fixture DIAL_SIZE=380x660 DIAL_TRACE=1 DIAL_SHOT="$SCRATCH/$fixture.png" \
      RUST_LOG=warn,dial_ui=debug,dial_kit=info "$SHOT_BIN" >"$SCRATCH/$fixture.log" 2>&1
    b=$(sed -n 's/.*rasters, \([0-9]*\) bytes.*/\1/p' "$SCRATCH/$fixture.log" | tail -n 1)
    d=$(sed -n 's/.*forced draw took \([0-9.]*\) ms.*/\1/p' "$SCRATCH/$fixture.log" | tail -n 1)
    # The rasters the first frame made itself: every `in the frame` before the forced draw.
    c=$(sed -n '/forced draw took/q; s/.*rasterised .* in the frame in \([0-9.]*\) ms.*/\1/p' \
      "$SCRATCH/$fixture.log" | python3 -c "import sys; print(sum(float(x) for x in sys.stdin))")
    bytes=$(python3 -c "print(max($bytes, ${b:-0}))")
    draw=$(python3 -c "print(max($draw, ${d:-0}))")
    cold=$(python3 -c "print(max($cold, ${c:-0}))")
  done
  tex=$(python3 -c "print(f'{$bytes/1e6:.2f}')")
  cold=$(python3 -c "print(f'{$cold:.1f}')")
  row "Textures" "≤ 2.5 MB of rasters" "$tex MB (largest of main, grouped, sound at 380 x 660)" "$(check "$tex" le 2.5)"
  row "Cold frame" "report: first frame's rasterising" "$cold ms (most of main, grouped, sound; live launches prepare in the background)" "report"
  row "Frame cost" "full draw ≤ 2 ms, release" "$draw ms (slowest forced draw of the three)" "$(check "$draw" le 2)"
else
  row "Textures" "≤ 2.5 MB of rasters" "not measured: no release shot build" "N/A"
  row "Cold frame" "report: first frame's rasterising" "not measured: no release shot build" "N/A"
  row "Frame cost" "full draw ≤ 2 ms, release" "not measured: no release shot build" "N/A"
fi

printf '| Budget | Target | Measured | Result |\n|---|---|---|---|\n%s' "$rows"
echo "budgets.sh: raw measurements in $SCRATCH" >&2
