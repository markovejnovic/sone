#!/bin/bash
# sheet.sh SRC_DIR STYLE OUT_PREFIX  -> OUT_PREFIX-light.png, OUT_PREFIX-dark.png
set -euo pipefail
src=$1; style=$2; outp=$3
tmp=$(mktemp -d)
names="five one-sl play1 playbar sub group five-pair generic"
for theme in light dark; do
  if [ $theme = light ]; then bg='#F5F5F2'; fg='#8A8A86'; else bg='#151517'; fg='#77777C'; fi
  big=(); small=()
  for n in $names; do
    rsvg-convert -w 320 -h 320 "$src/$style/$n.svg" -o "$tmp/$n-320.png"
    rsvg-convert -w 192 -h 192 "$src/$style/$n.svg" -o "$tmp/$n-192.png"
    magick -size 320x350 "xc:$bg" "$tmp/$n-320.png" -geometry +0+0 -composite \
      -font /System/Library/Fonts/Avenir.ttc -pointsize 17 -fill "$fg" -gravity south -annotate +0+8 "$n" "$tmp/t-$n.png"
    magick -size 200x200 "xc:$bg" "$tmp/$n-192.png" -gravity center -composite "$tmp/s-$n.png"
    big+=("$tmp/t-$n.png"); small+=("$tmp/s-$n.png")
  done
  magick "${big[@]:0:4}" +append "$tmp/r1.png"
  magick "${big[@]:4:4}" +append "$tmp/r2.png"
  magick "${small[@]}" +append -background "$bg" -gravity center -extent 1600x210 "$tmp/r3.png"
  # top: 160 pt @2x; bottom row: 96 pt @2x, both unscaled
  magick "$tmp/r1.png" "$tmp/r2.png" -background "$bg" -append -gravity center -extent 1600x700 \
     "$tmp/r3.png" -append -bordercolor "$bg" -border 24 +repage -depth 8 "$outp-$theme.png"
done
rm -rf "$tmp"
