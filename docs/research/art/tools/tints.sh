#!/bin/bash
# tints.sh ART_DIR OUT_PNG : the line set used the way GPUI's svg() element
# uses an SVG, as an alpha mask filled with one colour (the theme accent)
set -euo pipefail
art=$1; out=$2
tmp=$(mktemp -d)
rows=()
for theme in light dark; do
  if [ $theme = light ]; then bg='#F5F5F2'; accents='#3E63DD #D9572B #2F9E6E #6E6E73'; else bg='#151517'; accents='#7B96FF #FF8A5C #4CC38A #A1A1A6'; fi
  tiles=()
  for a in $accents; do
    for n in one-sl sub group; do
      rsvg-convert -w 240 -h 240 "$art/line/$n.svg" | magick - -alpha extract "$tmp/m.png"
      magick -size 240x240 "xc:$a" "$tmp/m.png" -alpha off -compose CopyOpacity -composite \
        \( -size 240x240 "xc:$bg" \) +swap -compose over -composite "$tmp/$theme-$a-$n.png"
      tiles+=("$tmp/$theme-$a-$n.png")
    done
  done
  magick "${tiles[@]}" +append "$tmp/row-$theme.png"
  rows+=("$tmp/row-$theme.png")
done
magick "${rows[@]}" -append -resize 50% "$out"
rm -rf "$tmp"
