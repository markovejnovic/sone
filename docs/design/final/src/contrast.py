#!/usr/bin/env python3
"""WCAG contrast of the design tokens that carry information (design.md section 4).

usage: python3 contrast.py      exits 1 if any pair is under its threshold
"""
import sys


def lin(c):
    c /= 255
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def rgb(h):
    h = h.lstrip("#")
    return [int(h[i:i + 2], 16) for i in (0, 2, 4)]


def lum(c):
    r, g, b = (lin(x) for x in c)
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def ratio(fg, bg):
    a, b = lum(rgb(fg)), lum(rgb(bg))
    return (max(a, b) + 0.05) / (min(a, b) + 0.05)


SURFACES = {
    "light": dict(display="#F9F8F4", shell_bot="#E3E1DB", shell_top="#EEECE7", key_top="#FFFFFF",
                  key_bot="#F4F2EE", down_top="#EFEDE8", fn_bot="#DCD9D2", fn_down_top="#DAD7D0"),
    "dark": dict(display="#0D0D0C", shell_bot="#1A1A19", shell_top="#232322", key_top="#3A3936",
                 key_bot="#302F2D", down_top="#252423", fn_bot="#262523", fn_down_top="#1B1B1A"),
}
# (token, light, dark, threshold, surfaces it sits on)
PAIRS = [
    ("ink-2 text", "#625E57", "#ADA9A1", 4.5, ["display", "shell_bot", "shell_top", "key_top", "key_bot", "down_top", "fn_bot"]),
    ("print text", "#625E57", "#ADA9A1", 4.5, ["shell_bot", "shell_top"]),
    ("fn-ink legend", "#57534D", "#B3AFA7", 4.5, ["fn_bot", "fn_down_top"]),
    ("ink legend", "#1C1B19", "#F3F1EC", 4.5, ["key_top", "down_top", "fn_down_top", "display"]),
    ("led ring (lit LED edge)", "#A85A00", "#FFB224", 3.0, ["key_top", "key_bot", "down_top", "fn_bot", "fn_down_top"]),
    ("ink-3 ticks", "#8F8A82", "#66625C", 3.0, ["display"]),
]

failed = False
for name, light, dark, need, on in PAIRS:
    for mode, fg in (("light", light), ("dark", dark)):
        for s in on:
            r = ratio(fg, SURFACES[mode][s])
            bad = r < need
            failed |= bad
            print(f"{'FAIL' if bad else 'ok  '} {r:5.2f} >= {need}  {name} on {s} ({mode})")
sys.exit(1 if failed else 0)
