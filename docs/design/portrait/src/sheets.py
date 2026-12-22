#!/usr/bin/env python3
"""Overview sheets: the 2x PNGs from build.py, shown at 1x as macOS windows (12 pt corners, shadow), labelled."""
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
PNG = ROOT / "png"
FONT = "/Library/Fonts/SF-Pro-Rounded-Medium.otf"

SHEETS = {
    "overview-front": [
        [("a-main-playing-light", "Playing, light"), ("a-main-playing-dark", "Playing, dark"), ("e-livingroom-tv-light", "Home theatre on TV"),
         ("f-bedroom-paused-light", "Paused"), ("g-grouped-light", "Grouped")],
        [("g-grouped-dark", "Grouped, dark"), ("h-offline-light", "Room not responding"), ("i-looking-light", "Discovering"),
         ("j-none-dark", "No speakers found"), ("n-front-toast-dark", "Toast after a key")],
    ],
    "overview-back": [
        [("b-back-together-light", "Settings: Together"), ("c-back-sound-light", "Settings, scrolled"), ("c-back-sound-dark", "Settings, dark"),
         ("k-back-bedroom-light", "Bedroom: Sub, balance"), ("l-keys-light", "Keys (press ?)")],
    ],
    "overview-sizes": [
        [("d-main-min-light", "Minimum 300 x 480"), ("a-main-playing-light", "Default 320 x 560"), ("d-main-max-light", "Maximum 380 x 680"),
         ("x-corner-wide-short", "380 x 480"), ("x-corner-narrow-tall", "300 x 680")],
    ],
}


def run(*a):
    subprocess.run(["magick", *map(str, a)], check=True)


def window(src, dst, label):
    w, h = (int(x) for x in subprocess.run(["magick", "identify", "-format", "%w %h", str(src)], capture_output=True, text=True).stdout.split())
    w2, h2 = w // 2, h // 2
    with tempfile.TemporaryDirectory() as t:
        t = pathlib.Path(t)
        run(src, "-resize", "50%", t / "s.png")
        run("-size", f"{w2}x{h2}", "xc:none", "-fill", "white", "-draw", f"roundrectangle 0,0,{w2-1},{h2-1},12,12", t / "m.png")
        run(t / "s.png", t / "m.png", "-compose", "CopyOpacity", "-composite", t / "r.png")
        run(t / "r.png", "(", "+clone", "-background", "black", "-shadow", "35x14+0+10", ")", "+swap", "-background", "none",
            "-layers", "merge", "+repage", t / "sh.png")
        run(t / "sh.png", "-gravity", "south", "-background", "none", "-splice", "0x34", "-font", FONT, "-pointsize", "14",
            "-fill", "#3a3a3a", "-annotate", "+0+8", label, dst)


def size(f):
    return tuple(int(x) for x in subprocess.run(["magick", "identify", "-format", "%w %h", str(f)], capture_output=True, text=True).stdout.split())


def main():
    gap, pad = 18, 30
    for name, rows in SHEETS.items():
        with tempfile.TemporaryDirectory() as t:
            t = pathlib.Path(t)
            grid = []
            for i, row in enumerate(rows):
                tiles = []
                for j, (src, label) in enumerate(row):
                    out = t / f"{i}-{j}.png"
                    window(PNG / f"{src}.png", out, label)
                    tiles.append((out, *size(out)))
                grid.append(tiles)
            W = max(sum(w for _, w, _ in r) + gap * (len(r) - 1) for r in grid) + 2 * pad
            H = sum(max(h for _, _, h in r) for r in grid) + gap * (len(grid) - 1) + 2 * pad
            args = ["-size", f"{W}x{H}", "xc:#E9E9E6"]
            y = pad
            for r in grid:
                rh = max(h for _, _, h in r)
                x = pad
                for f, w, h in r:
                    args += [str(f), "-geometry", f"+{x}+{y + rh - h}", "-composite"]
                    x += w + gap
                y += rh + gap
            run(*args, PNG / f"{name}.png")
        print(name)


if __name__ == "__main__":
    main()
