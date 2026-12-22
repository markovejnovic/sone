#!/bin/bash
# states.sh ART_DIR OUT_PREFIX : how one picture can carry room state
set -euo pipefail
art=$1; outp=$2
tmp=$(mktemp -d)
font=/System/Library/Fonts/Avenir.ttc
accent='#5B7CFA'
for theme in light dark; do
  if [ $theme = light ]; then bg='#F5F5F2'; fg='#8A8A86'; else bg='#151517'; fg='#77777C'; fi
  tiles=()
  for n in one-sl five-pair; do
    rsvg-convert -w 320 -h 320 "$art/render/$n.svg" -o "$tmp/$n.png"
    read -r bx0 by0 bx1 by1 fcx fcy frx fry < <(python3 -I -c "import json,sys; m=json.load(open(sys.argv[1]))[sys.argv[2]]; print(*[round(v*2) for v in m['bounds']+m['floor']])" "$art/render/layout.json" "$n")
    # playing: soft accent light pooled under the speaker
    magick -size 320x320 xc:none -fill "$accent" -draw "ellipse $fcx,$((fcy+6)) $((frx+10)),$((fry+8)) 0,360" -blur 0x14 \
      -channel A -evaluate multiply 0.55 +channel "$tmp/glow.png"
    magick -size 320x320 "xc:$bg" "$tmp/glow.png" -composite "$tmp/$n.png" -composite "$tmp/$n-playing.png"
    # paused: the picture steps back
    magick "$tmp/$n.png" -channel A -evaluate multiply 0.5 +channel "$tmp/a50.png"
    magick -size 320x320 "xc:$bg" "$tmp/a50.png" -composite "$tmp/$n-paused.png"
    # grouped: badge with the member count
    magick -size 320x320 "xc:$bg" "$tmp/$n.png" -composite \
      -fill "$accent" -stroke "$bg" -strokewidth 5 -draw "circle $((bx1-6)),$((by0+10)) $((bx1-6)),$((by0-10))" \
      -stroke none -fill white -font "$font" -pointsize 25 -gravity northwest -annotate +$((bx1-14))+$((by0-5)) "3" "$tmp/$n-grouped.png"
    # unreachable: ghosted
    magick "$tmp/$n.png" -colorspace gray -channel A -evaluate multiply 0.28 +channel "$tmp/a25.png"
    magick -size 320x320 "xc:$bg" "$tmp/a25.png" -composite "$tmp/$n-offline.png"
    for s in playing paused grouped offline; do
      magick "$tmp/$n-$s.png" -background "$bg" -gravity south -splice 0x34 \
        -font "$font" -pointsize 17 -fill "$fg" -annotate +0+8 "$s" "$tmp/t-$n-$s.png"
      tiles+=("$tmp/t-$n-$s.png")
    done
  done
  magick "${tiles[@]:0:4}" +append "$tmp/r1.png"
  magick "${tiles[@]:4:4}" +append "$tmp/r2.png"
  magick "$tmp/r1.png" "$tmp/r2.png" -append -bordercolor "$bg" -border 24 "$outp-$theme.png"
done
rm -rf "$tmp"
