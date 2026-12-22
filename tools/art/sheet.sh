#!/bin/bash
# Contact sheets of the speaker drawings, rasterised the way the app draws them (at 2x).
#
# usage: tools/art/sheet.sh [CRATE_DIR]
#
# Reads CRATE_DIR/assets/*.svg and the layout records in CRATE_DIR/src/generated.rs
# (CRATE_DIR defaults to crates/art) and writes into CRATE_DIR/sheets:
#   art-<ground>.png  every drawing at 160 and 96 pt (regular) and 64 and 40 pt (small),
#                     one sheet per ground the art must read on;
#   tray-<theme>.png  room keys at the three window sizes, small variant when the square is
#                     under 96 pt (design.md 5.2, 5.4): household A's three rooms, household
#                     B's one (a One SL pair), and every pair in the narrowest key, four rooms.
set -euo pipefail

crate=${1:-"$(cd "$(dirname "$0")/../.." && pwd)/crates/art"}
assets="$crate/assets"
out="$crate/sheets"
table="$crate/src/generated.rs"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"

font=/System/Library/Fonts/SFNS.ttf
stems="five five-pair one-sl one-sl-pair play1 play1-pair playbar sub generic generic-pair"
small_below_pt=96
# design.md 2.1: outer margin P and gutter G, in pt.
margin_pt=12
gutter_pt=8

# stem x0 y0 x1 y1, one line per drawing
awk '
  /stem:/ { gsub(/[",]/, "", $2); stem = $2 }
  /bounds:/ { gsub(/[\[\],]/, " "); print stem, $2, $3, $4, $5 }
' "$table" > "$tmp/bounds"

bounds_of() { awk -v s="$1" '$1 == s { print $2, $3, $4, $5 }' "$tmp/bounds"; }
calc() { awk "BEGIN { printf \"%.0f\", $1 }"; }

# raster STEM VARIANT PX -> path of a PX x PX rendering, cached
raster() {
  local f="$tmp/$1$2-$3.png"
  [ -f "$f" ] || rsvg-convert -w "$3" -h "$3" "$assets/$1$2.svg" -o "$f"
  echo "$f"
}

# key_tile W H TOP BOT RADIUS OUT: a rounded rectangle filled top to bottom
key_tile() {
  magick -size "$1x$2" "gradient:$3-$4" \
    \( -size "$1x$2" xc:black -fill white -draw "roundrectangle 0,0,$(($1 - 1)),$(($2 - 1)),$5,$5" \) \
    -alpha off -compose CopyOpacity -composite "$6"
}

art_sheet() {
  local name=$1 surround=$2 top=$3 bot=$4 ink=$5
  local cw=360 label_w=150 rows=()
  local header=("$tmp/corner.png")
  magick -size "${label_w}x56" "xc:$surround" "$tmp/corner.png"
  for s in $stems; do
    magick -size "${cw}x56" "xc:$surround" -font "$font" -pointsize 22 -fill "$ink" \
      -gravity center -annotate +0+4 "$s" "$tmp/h-$s.png"
    header+=("$tmp/h-$s.png")
  done
  magick "${header[@]}" +append "$tmp/header.png"
  for spec in 160: 96: 64:-small 40:-small; do
    local pt=${spec%%:*} variant=${spec#*:}
    local px=$((pt * 2)) rh=$((pt * 2 + 40))
    local cells=("$tmp/l-$pt.png")
    magick -size "${label_w}x${rh}" "xc:$surround" -font "$font" -pointsize 20 -fill "$ink" \
      -gravity west -annotate +20+0 "$pt pt${variant:+ small}" "$tmp/l-$pt.png"
    for s in $stems; do
      local cell="$tmp/c-$name-$s-$pt.png" pic
      pic=$(raster "$s" "$variant" "$px")
      if [ "$top" = "$bot" ]; then
        magick -size "${cw}x${rh}" "xc:$top" "$cell"
      else
        key_tile "$((px + 24))" "$((px + 24))" "$top" "$bot" 24 "$tmp/tile.png"
        magick -size "${cw}x${rh}" "xc:$surround" "$tmp/tile.png" -gravity center -composite "$cell"
      fi
      magick "$cell" "$pic" -gravity center -composite "$cell"
      cells+=("$cell")
    done
    magick "${cells[@]}" +append "$tmp/row-$pt.png"
    rows+=("$tmp/row-$pt.png")
  done
  magick "$tmp/header.png" "${rows[@]}" -append -bordercolor "$surround" -border 24 +repage \
    -depth 8 "$out/art-$name.png"
}

# One room key: art fitted to (w - 18) x (h - 32) at (9, 9), centred, square capped at 128 pt,
# name 11 pt at bottom 8.
tray_key() {
  local stem=$1 label=$2 w=$3 h=$4 top=$5 bot=$6 ink=$7 cell=$8
  read -r x0 y0 x1 y1 <<< "$(bounds_of "$stem")"
  local bw bh s variant px left topy
  bw=$(awk "BEGIN { print $w - 18 }")
  bh=$(awk "BEGIN { print $h - 32 }")
  s=$(awk "BEGIN { a = $bw * 160 / ($x1 - $x0); b = $bh * 160 / ($y1 - $y0);
                   s = a < b ? a : b; print (s < 128 ? s : 128) }")
  variant=$(awk "BEGIN { print ($s < $small_below_pt) ? \"-small\" : \"\" }")
  px=$(calc "2 * $s")
  left=$(calc "2 * (9 + ($bw - ($x1 - $x0) * $s / 160) / 2 - $x0 * $s / 160)")
  topy=$(calc "2 * (9 + ($bh - ($y1 - $y0) * $s / 160) / 2 - $y0 * $s / 160)")
  local kw kh
  kw=$(calc "2 * $w")
  kh=$(calc "2 * $h")
  key_tile "$kw" "$kh" "$top" "$bot" 24 "$cell"
  magick "$cell" "$(raster "$stem" "$variant" "$px")" -geometry "+$left+$topy" -composite \
    -font "$font" -pointsize 22 -fill "$ink" -gravity south -annotate +0+18 "$label" "$cell"
  printf '%s in a %s x %s key: S %.1f pt%s\n' "$stem" "$w" "$h" "$s" "${variant:+, small}" >&2
}

# key_width WINDOW_W N: the width of each of N room keys (design.md 5.4), at least 64
key_width() {
  awk "BEGIN { w = ($1 - 2 * $margin_pt - ($2 - 1) * $gutter_pt) / $2; printf \"%.1f\", (w < 64 ? 64 : w) }"
}

# tray_row OUT THEME SURROUND TOP BOT INK WINDOW H LABEL STEM:NAME...: one tray's keys, labelled
tray_row() {
  local row=$1 theme=$2 surround=$3 top=$4 bot=$5 ink=$6 window=$7 h=$8 label=$9
  shift 9
  local w id cells=()
  w=$(key_width "${window%%x*}" "$#")
  id=$(basename "$row" .png)
  cells+=("$tmp/tl-$id.png")
  magick -size "360x$(calc "2 * $h + 24")" "xc:$surround" -font "$font" -pointsize 20 -fill "$ink" \
    -gravity west -annotate +8+0 "$window, $label\n$# x key $w x $h" "$tmp/tl-$id.png"
  for room in "$@"; do
    local stem=${room%%:*} name=${room#*:}
    local cell="$tmp/k-$id-$stem.png"
    tray_key "$stem" "$name" "$w" "$h" "$top" "$bot" "$ink" "$cell"
    magick "$cell" -bordercolor "$surround" -border 12 "$cell"
    cells+=("$cell")
  done
  magick -background "$surround" "${cells[@]}" -gravity center +append "$row"
}

tray_sheet() {
  local theme=$1 rows=()
  local surround=$2
  for size in "300x480 67" "320x540 72" "380x660 96"; do
    read -r window h <<< "$size"
    local a="$tmp/tr-$theme-$window-a.png" b="$tmp/tr-$theme-$window-b.png" pairs="$tmp/tr-$theme-$window-pairs.png"
    tray_row "$a" "$@" "$window" "$h" "household A" "five-pair:Bedroom" "one-sl:Kitchen" "playbar:Living Room"
    tray_row "$b" "$@" "$window" "$h" "household B" "one-sl-pair:Living Room"
    tray_row "$pairs" "$@" "$window" "$h" "every pair" "five-pair:five-pair" "one-sl-pair:one-sl-pair" \
      "play1-pair:play1-pair" "generic-pair:generic-pair"
    magick -background "$surround" "$a" "$b" -gravity center +append "$tmp/tr-$theme-$window-ab.png"
    rows+=("$tmp/tr-$theme-$window-ab.png" "$pairs")
  done
  magick -background "$surround" "${rows[@]}" -gravity west -append -bordercolor "$surround" -border 24 \
    +repage -depth 8 "$out/tray-$theme.png"
}

art_sheet light-display '#F9F8F4' '#F9F8F4' '#F9F8F4' '#625E57'
art_sheet light-key '#E3E1DB' '#FFFFFF' '#F4F2EE' '#625E57'
art_sheet dark-display '#0D0D0C' '#0D0D0C' '#0D0D0C' '#ADA9A1'
art_sheet dark-key '#1A1A19' '#3A3936' '#302F2D' '#ADA9A1'
tray_sheet light '#E3E1DB' '#FFFFFF' '#F4F2EE' '#625E57'
tray_sheet dark '#1A1A19' '#3A3936' '#302F2D' '#ADA9A1'
