#!/usr/bin/env python3
"""Check the speaker drawings against the art spec (design.md section 13).

Every stem has both variants and one table row; every SVG is a plain 160-unit SVG 1.1 canvas
built only from the allowed elements; small variants carry no perforation and no blur over
1 unit; the set fits its byte budget; each drawing, rasterised with rsvg-convert, covers
exactly the bounds its layout record claims; every stereo pair still shows two speakers,
with floor between them, at the smallest size it is drawn; and the HTML mockup draws the same
regular SVGs with the same layout records (docs/design/final), so its pictures sit where the
app's do.

usage: check.py [CRATE_DIR]   (default: crates/art beside this script)
Exits 1 and names every failure when any check fails.
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from pathlib import Path

STEMS = ("five", "five-pair", "one-sl", "one-sl-pair", "play1", "play1-pair", "playbar", "sub", "generic",
         "generic-pair")
PAIR_SUFFIX = "-pair"
VARIANTS = ("", "-small")
SVG_NS = "http://www.w3.org/2000/svg"
# Containers and gradient stops are structure, not drawing; everything else is in the spec's list.
ALLOWED = {"svg", "defs", "g", "path", "circle", "linearGradient", "radialGradient", "stop", "pattern",
           "clipPath", "filter", "feGaussianBlur"}
FORBIDDEN_ATTRS = {"style", "class", "href", "{http://www.w3.org/1999/xlink}href"}
SMALL_MAX_BLUR = 1.0
BUDGET_BYTES = 250_000
# bounds [x0, y0, x1, y1] and floor [cx, cy, rx, ry]
RECORD_LEN = 4
# Rasterised at 2 px per unit; the silhouette's anti-aliased edge and the small variant's thicker
# outline may move the 50 % alpha edge by up to this much.
BOUNDS_TOLERANCE = 1.0
RASTER_PX = 320
# design.md 13: a pair is drawn 30 to 200 pt wide. At 30 pt on a 1x screen the speakers must not touch.
PAIR_MIN_WIDTH_PT = 30
PAIR_MIN_GAP_PX = 1


@dataclass(frozen=True)
class Row:
    """One ArtFile row of generated.rs."""

    stem: str
    svg: str
    small_svg: str
    bounds: tuple[float, ...]
    floor: tuple[float, ...]


def _local(tag: str) -> str:
    return tag.split("}", 1)[1] if tag.startswith("{") else tag


def _parents(root: ET.Element) -> dict[ET.Element, ET.Element]:
    return {child: parent for parent in root.iter() for child in parent}


def svg_failures(path: Path, *, small: bool) -> list[str]:
    """Return what is wrong with one SVG file, if anything."""
    text = path.read_text()
    try:
        root = ET.fromstring(text)
    except ET.ParseError as err:
        return [f"{path.name}: not well-formed XML ({err})"]
    out = []
    if not text.startswith("<svg"):
        out.append(f"{path.name}: starts {text[:12]!r}, not '<svg'")
    if root.tag != f"{{{SVG_NS}}}svg":
        out.append(f"{path.name}: root is {root.tag}, not an SVG-namespaced <svg>")
    for attr, want in (("viewBox", "0 0 160 160"), ("width", "160"), ("height", "160")):
        if root.get(attr) != want:
            out.append(f"{path.name}: {attr}={root.get(attr)!r}, want {want!r}")
    if "<text" in text or "<style" in text:
        out.append(f"{path.name}: has <text> or <style>")
    parents = _parents(root)
    for el in root.iter():
        name = _local(el.tag)
        if name not in ALLOWED:
            out.append(f"{path.name}: <{name}> is not an allowed element")
        if name == "circle" and _local(parents[el].tag) != "pattern":
            out.append(f"{path.name}: <circle> outside a <pattern>")
        if bad := FORBIDDEN_ATTRS & set(el.attrib):
            out.append(f"{path.name}: <{name}> has {sorted(bad)}")
        if small and name == "pattern":
            out.append(f"{path.name}: the small variant has a <pattern>")
        if small and name == "feGaussianBlur" and float(el.get("stdDeviation", "0")) > SMALL_MAX_BLUR:
            out.append(f"{path.name}: blur {el.get('stdDeviation')} is over {SMALL_MAX_BLUR}")
    return out


def table_rows(generated: Path) -> list[Row]:
    pattern = re.compile(
        r'ArtFile \{\s*stem: "(?P<stem>[^"]+)",\s*'
        r'svg: include_bytes!\("\.\./assets/(?P<svg>[^"]+)"\),\s*'
        r'small_svg: include_bytes!\("\.\./assets/(?P<small>[^"]+)"\),\s*'
        r"bounds: \[(?P<bounds>[^\]]+)\],\s*"
        r"floor: \[(?P<floor>[^\]]+)\],\s*\}")
    return [Row(m["stem"], m["svg"], m["small"], _floats(m["bounds"]), _floats(m["floor"]))
            for m in pattern.finditer(generated.read_text())]


def _floats(text: str) -> tuple[float, ...]:
    return tuple(float(x) for x in text.split(","))


def table_failures(rows: list[Row]) -> list[str]:
    stems = [row.stem for row in rows]
    out = []
    if sorted(stems) != sorted(STEMS):
        out.append(f"generated.rs: stems {stems}, want each of {list(STEMS)} once")
    for row in rows:
        if (row.svg, row.small_svg) != (f"{row.stem}.svg", f"{row.stem}-small.svg"):
            out.append(f"generated.rs: {row.stem} embeds {row.svg} and {row.small_svg}")
        if {len(row.bounds), len(row.floor)} != {RECORD_LEN}:
            out.append(f"generated.rs: {row.stem} bounds {row.bounds} or floor {row.floor} is not {RECORD_LEN} numbers")
    return out


def drawn_bounds(svg: Path, scratch: Path) -> tuple[float, float, float, float]:
    """The box, in viewBox units, of everything rsvg-convert draws at least half opaque."""
    png = scratch / f"{svg.stem}.png"
    subprocess.run(["rsvg-convert", "-w", str(RASTER_PX), "-h", str(RASTER_PX), str(svg), "-o", str(png)],
                   check=True)
    box = subprocess.run(["magick", str(png), "-alpha", "extract", "-threshold", "50%", "-format", "%@", "info:"],
                         check=True, capture_output=True, text=True).stdout
    w, h, x, y = (int(v) for v in re.fullmatch(r"(\d+)x(\d+)\+(\d+)\+(\d+)", box.strip()).groups())
    k = 160 / RASTER_PX
    return (x * k, y * k, (x + w) * k, (y + h) * k)


def bounds_failures(crate: Path, rows: list[Row]) -> list[str]:
    out = []
    with tempfile.TemporaryDirectory() as tmp:
        for row in rows:
            for name in (row.svg, row.small_svg):
                drawn = drawn_bounds(crate / "assets" / name, Path(tmp))
                if any(abs(a - b) > BOUNDS_TOLERANCE for a, b in zip(drawn, row.bounds, strict=True)):
                    shown = [round(v, 1) for v in drawn]
                    out.append(f"{name}: draws {shown}, its layout record says {list(row.bounds)}")
    return out


def clear_gap_px(svg: Path, canvas_px: int, scratch: Path) -> int:
    """The widest run of columns with nothing at least half opaque, inside what the SVG draws at canvas_px."""
    png = scratch / f"{svg.stem}-{canvas_px}.png"
    subprocess.run(["rsvg-convert", "-w", str(canvas_px), "-h", str(canvas_px), str(svg), "-o", str(png)],
                   check=True)
    alpha = subprocess.run(["magick", str(png), "-alpha", "extract", "-threshold", "50%", "-depth", "8", "gray:-"],
                           check=True, capture_output=True).stdout
    inked = [any(alpha[y * canvas_px + x] for y in range(canvas_px)) for x in range(canvas_px)]
    if not any(inked):
        return 0
    first, last = inked.index(True), canvas_px - 1 - inked[::-1].index(True)
    widest = run = 0
    for ink in inked[first:last + 1]:
        run = 0 if ink else run + 1
        widest = max(widest, run)
    return widest


def pair_failures(crate: Path, rows: list[Row]) -> list[str]:
    out = []
    with tempfile.TemporaryDirectory() as tmp:
        for row in rows:
            if not row.stem.endswith(PAIR_SUFFIX):
                continue
            x0, _, x1, _ = row.bounds
            canvas_px = round(PAIR_MIN_WIDTH_PT * 160 / (x1 - x0))
            for name in (row.svg, row.small_svg):
                gap = clear_gap_px(crate / "assets" / name, canvas_px, Path(tmp))
                if gap < PAIR_MIN_GAP_PX:
                    out.append(f"{name}: drawn {PAIR_MIN_WIDTH_PT} pt wide at 1x, its speakers are {gap} px apart, "
                               f"want {PAIR_MIN_GAP_PX}; widen the pitch in gen.py")
    return out


def mock_failures(crate: Path, rows: list[Row]) -> list[str]:
    """Where the mockup's art or LAYOUT block differs from the crate's."""
    mock = crate.parents[1] / "docs" / "design" / "final"
    out = []
    for row in rows:
        drawn = mock / "art" / row.svg
        if not drawn.is_file() or drawn.read_bytes() != (crate / "assets" / row.svg).read_bytes():
            out.append(f"mock: {drawn} is not {row.svg}; run tools/art/gen.py")
    pattern = re.compile(r'"(?P<stem>[^"]+)": \{"bounds": \[(?P<bounds>[^\]]+)\], "floor": \[(?P<floor>[^\]]+)\]\}')
    source = (mock / "src" / "dial.js").read_text()
    block = source[source.index("const LAYOUT = {"):]
    block = block[:block.index("};")]
    layout = {m["stem"]: (_floats(m["bounds"]), _floats(m["floor"])) for m in pattern.finditer(block)}
    want = {row.stem: (row.bounds, row.floor) for row in rows}
    if layout != want:
        out.append("mock: dial.js's LAYOUT is not generated.rs's records; run tools/art/gen.py")
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("crate", nargs="?", type=Path, default=Path(__file__).resolve().parents[2] / "crates" / "art",
                        help="the dial-art crate directory")
    crate = parser.parse_args(argv).crate
    assets = crate / "assets"
    want = {f"{stem}{v}.svg" for stem in STEMS for v in VARIANTS}
    have = {p.name for p in assets.glob("*.svg")}
    failures = [f"assets: missing {name}" for name in sorted(want - have)]
    failures += [f"assets: {name} is not a drawing in the spec" for name in sorted(have - want)]
    for name in sorted(want & have):
        failures += svg_failures(assets / name, small=name.endswith("-small.svg"))
    total = sum((assets / name).stat().st_size for name in have)
    if total > BUDGET_BYTES:
        failures.append(f"assets: {total} bytes of SVG, budget {BUDGET_BYTES}")
    rows = table_rows(crate / "src" / "generated.rs")
    failures += table_failures(rows)
    if not failures:
        failures += bounds_failures(crate, rows)
        failures += pair_failures(crate, rows)
        failures += mock_failures(crate, rows)
    for failure in failures:
        print(f"FAIL {failure}", file=sys.stderr)
    if failures:
        return 1
    pairs = sum(row.stem.endswith(PAIR_SUFFIX) for row in rows)
    print(f"ok: {len(want)} SVGs, {total} bytes, {len(rows)} layout records match what they draw, "
          f"{pairs} pairs show two speakers at {PAIR_MIN_WIDTH_PT} pt wide, the mockup draws the same")
    return 0


if __name__ == "__main__":
    sys.exit(main())
