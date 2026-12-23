#!/usr/bin/env python3
from __future__ import annotations

import argparse
import json
import math
import sys
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path


def vadd(a, b):
    return tuple(x + y for x, y in zip(a, b))


def vmul(a, s):
    return tuple(x * s for x in a)


def vdot(a, b):
    return sum(x * y for x, y in zip(a, b))


def vnorm(a):
    return vmul(a, 1.0 / math.sqrt(vdot(a, a)))


def clamp(x, lo=0.0, hi=1.0):
    return max(lo, min(hi, x))


def fnum(x):
    s = f"{x:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def hex2rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) / 255.0 for i in (0, 2, 4))


def rgb2hex(c):
    return "#" + "".join(f"{int(round(clamp(x) * 255)):02X}" for x in c)


def s2l(x):
    return x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4


def l2s(x):
    x = clamp(x)
    return x * 12.92 if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055


class Camera:
    def __init__(self, theta, phi):
        t, p = math.radians(theta), math.radians(phi)
        self.cT, self.sT, self.cP, self.sP = math.cos(t), math.sin(t), math.cos(p), math.sin(p)
        self.V = (self.sT * self.cP, self.sP, -self.cT * self.cP)

    def raw(self, q):
        x, y, z = q
        return (x * self.cT + z * self.sT, -(y * self.cP + (z * self.cT - x * self.sT) * self.sP))


class Ctx:
    def __init__(self, cam, scale=1.0, off=(0.0, 0.0)):
        self.cam, self.scale, self.off = cam, scale, off
        self.pts = []

    def P(self, q):
        x, y = self.cam.raw(q)
        s = (x * self.scale + self.off[0], y * self.scale + self.off[1])
        self.pts.append(s)
        return s

    def D(self, d):
        x, y = self.cam.raw(d)
        return (x * self.scale, y * self.scale)


class Plane:
    def __init__(self, O, E1, E2):
        self.O, self.E1, self.E2 = O, vnorm(E1), vnorm(E2)

    def w(self, u, v, shift=(0, 0, 0)):
        return vadd(vadd(vadd(self.O, vmul(self.E1, u)), vmul(self.E2, v)), shift)

    def n(self, psi):
        a = math.radians(psi)
        return vadd(vmul(self.E1, math.cos(a)), vmul(self.E2, math.sin(a)))

    def affine(self, ctx, shift=(0, 0, 0)):
        a, b = ctx.D(self.E1)
        c, d = ctx.D(self.E2)
        e, f = ctx.P(vadd(self.O, shift))
        return a, b, c, d, e, f

    def matrix(self, ctx, shift=(0, 0, 0)):
        return "matrix(" + " ".join(fnum(x) for x in self.affine(ctx, shift)) + ")"


def rr_corner(rr, k):
    u0, v0, u1, v1, r = rr
    return [(u1 - r, v1 - r), (u0 + r, v1 - r), (u0 + r, v0 + r), (u1 - r, v0 + r)][k % 4]


def rr_cpt(rr, k, psi):
    c = rr_corner(rr, k)
    a = math.radians(psi)
    return (c[0] + rr[4] * math.cos(a), c[1] + rr[4] * math.sin(a))


def arc_cubic(c, r, a0, a1):
    t0, t1 = math.radians(a0), math.radians(a1)
    k = 4.0 / 3.0 * math.tan((t1 - t0) / 4.0)
    p0 = (c[0] + r * math.cos(t0), c[1] + r * math.sin(t0))
    p3 = (c[0] + r * math.cos(t1), c[1] + r * math.sin(t1))
    p1 = (p0[0] - k * r * math.sin(t0), p0[1] + k * r * math.cos(t0))
    p2 = (p3[0] + k * r * math.sin(t1), p3[1] - k * r * math.cos(t1))
    return p1, p2, p3


def rr_walk(rr, psi0, psi1, samples=False, step=6.0):
    eps = 1e-7
    k = math.floor(psi0 / 90.0 + eps)
    cur = psi0
    start = rr_cpt(rr, k, cur)
    segs, smp = [], [(cur, start)]
    while True:
        qend = 90.0 * (k + 1)
        a_end = min(psi1, qend)
        if a_end > cur + eps and rr[4] > 1e-6:
            segs.append(("C",) + arc_cubic(rr_corner(rr, k), rr[4], cur, a_end))
            n = max(1, int(math.ceil((a_end - cur) / step)))
            for i in range(1, n + 1):
                a = cur + (a_end - cur) * i / n
                smp.append((a, rr_cpt(rr, k, a)))
        if psi1 <= qend + eps:
            break
        p = rr_cpt(rr, k + 1, qend)
        segs.append(("L", p))
        smp.append((qend, p))
        k += 1
        cur = qend
    return smp if samples else (start, segs)


def rr_full(rr):
    return rr_walk(rr, -45.0, 315.0)


def circle_rr(cu, cv, r):
    return (cu - r, cv - r, cu + r, cv + r, r)


def seg_points(start, segs):
    pts = [start]
    for s in segs:
        pts.append(s[-1])
    return pts


def seg_reverse(start, segs):
    pts = seg_points(start, segs)
    out = []
    for i in range(len(segs) - 1, -1, -1):
        s = segs[i]
        if s[0] == "L":
            out.append(("L", pts[i]))
        else:
            out.append(("C", s[2], s[1], pts[i]))
    return pts[-1], out


def mapsegs(start, segs, f):
    return f(start), [(s[0],) + tuple(f(p) for p in s[1:]) for s in segs]


def d_of(start, segs, move=True, close=False):
    out = [f"M{fnum(start[0])} {fnum(start[1])}" if move else f"L{fnum(start[0])} {fnum(start[1])}"]
    for s in segs:
        if s[0] == "L":
            out.append(f"L{fnum(s[1][0])} {fnum(s[1][1])}")
        else:
            out.append("C" + " ".join(f"{fnum(p[0])} {fnum(p[1])}" for p in s[1:]))
    if close:
        out.append("Z")
    return "".join(out)


class Region:
    def __init__(self, psi0, psi1, t0, t1, mat):
        self.psi0, self.psi1, self.t0, self.t1, self.mat = psi0, psi1, t0, t1, mat


class Decal:
    def __init__(self, shape, role):
        self.shape, self.role = shape, role


class Prism:
    def __init__(self, plane, rr, A, regions, caps=None, hole=None, decals=(), rim=True, sheen=None, ao=False,
                 interior="interior"):
        self.plane, self.rr, self.A = plane, rr, A
        self.regions = regions
        self.caps = caps or {}
        self.hole = hole
        self.interior = interior
        self.decals = list(decals)
        self.rim = rim
        self.sheen = sheen
        self.ao = ao

    def at(self, u, v, t):
        return self.plane.w(u, v, vmul(self.A, t))

    def vis_range(self, V):
        pc = math.degrees(math.atan2(vdot(self.plane.E2, V), vdot(self.plane.E1, V)))
        return pc - 90.0, pc + 90.0

    def vis_end(self, V):
        return 1 if vdot(self.A, V) > 0 else 0


def clip_range(r0, r1, a, b):
    out = []
    for k in (-1, 0, 1):
        lo, hi = max(r0 + 360 * k, a), min(r1 + 360 * k, b)
        if hi > lo + 1e-6:
            out.append((lo, hi))
    return out


FLOOR = Plane((0, 0, 0), (1, 0, 0), (0, 0, 1))


def yprism(x0, z0, w, d, r, y0, h, regions, caps=None, decals=(), **kw):
    pl = Plane((x0, y0, z0), (1, 0, 0), (0, 0, 1))
    kw.setdefault("ao", True)
    return Prism(pl, (0, 0, w, d, r), (0, h, 0), regions, caps, decals=decals, **kw)


def five(x=0.0, z=0.0):
    W, H, D, R = 388.0, 203.0, 154.0, 26.0
    body = yprism(x, z, W, D, R, 0, H,
                  [Region(-180, -0.001, 0.035, 0.965, "grille"),
                   Region(-0.001, 180, 0, 1, "shell"),
                   Region(-180, -0.001, 0, 0.035, "shell"),
                   Region(-180, -0.001, 0.965, 1, "shell")],
                  caps={1: "shell"},
                  decals=[Decal(("rr", (W / 2 - 46, 16, W / 2 + 46, 34, 9)), "control"),
                          Decal(("circle", (W / 2, 46, 2.6)), "led")])
    foot = (x + R, z + R, W - 2 * R, D - 2 * R)
    return [body], foot


def one_sl(x=0.0, z=0.0):
    W, H, D, R = 119.7, 161.5, 119.7, 30.0
    body = yprism(x, z, W, D, R, 0, H,
                  [Region(-215, 35, 0.0, 0.955, "grille"),
                   Region(35, 145, 0, 1, "shell"),
                   Region(-215, 35, 0.955, 1, "shell")],
                  caps={1: "shell"},
                  decals=[Decal(("rr", (W / 2 - 26, 22, W / 2 + 26, 52, 12)), "control"),
                          Decal(("circle", (W / 2, 64, 2.4)), "led")])
    return [body], (x + 8, z + 8, W - 16, D - 16)


def play1(x=0.0, z=0.0):
    W, H, D, R = 119.7, 161.5, 119.7, 44.0
    foot_h = 7.0
    foot = yprism(x + 6, z + 6, W - 12, D - 12, R - 6, 0, foot_h,
                  [Region(-180, 180, 0, 1, "dark")], rim=False)
    body = yprism(x, z, W, D, R, foot_h, H - foot_h,
                  [Region(-200, 12, 0, 0.80, "grille"),
                   Region(12, 160, 0, 0.80, "shell"),
                   Region(-200, 160, 0.80, 1, "shell")],
                  caps={1: "shell"},
                  decals=[Decal(("rr", (W / 2 - 23, 30, W / 2 - 5, 40, 5)), "button"),
                          Decal(("rr", (W / 2 + 5, 30, W / 2 + 23, 40, 5)), "button"),
                          Decal(("circle", (W / 2, 56, 2.4)), "led")])
    return [foot, body], (x + 10, z + 10, W - 20, D - 20)


def playbar(x=0.0, z=0.0):
    W, H, D = 900.0, 85.0, 140.0
    E = 16.0
    prof = (0, 0, D, H, 24)

    def bar(x0, w, regions, caps=None, decals=(), rim=True):
        pl = Plane((x + x0, 0, z), (0, 0, 1), (0, 1, 0))
        return Prism(pl, prof, (w, 0, 0), regions, caps, decals=decals, rim=rim)
    left = bar(0, E, [Region(-180, 180, 0, 1, "alu")], caps={1: "alu"}, rim=False)
    body = bar(E, W - 2 * E, [Region(95, 265, 0, 1, "grille"),
                              Region(-95, 95, 0, 1, "shell")], rim=False)
    right = bar(W - E, E, [Region(-180, 180, 0, 1, "alu")], caps={1: "alu"})
    return [left, body, right], (x + 10, z + 10, W - 20, D - 20)


def sub(x=0.0, z=0.0):
    W, H, D, R = 402.0, 389.0, 158.0, 52.0
    sw, sh, sr = 284.0, 112.0, 40.0
    hole = (W / 2 - sw / 2, H / 2 - sh / 2, W / 2 + sw / 2, H / 2 + sh / 2, sr)
    pl = Plane((x, 0, z), (1, 0, 0), (0, 1, 0))
    body = Prism(pl, (0, 0, W, H, R), (0, 0, D),
                 [Region(-180, 180, 0, 1, "gloss_dark")],
                 caps={0: "gloss_dark"}, hole=hole, sheen=True, interior="cavity")
    return [body], (x + 14, z + 10, W - 28, D - 20)


def generic(x=0.0, z=0.0):
    W, H, D, R = 124.0, 176.0, 124.0, 54.0
    body = yprism(x, z, W, D, R, 0, H,
                  [Region(-180, 180, 0.0, 0.90, "grille"),
                   Region(-180, 180, 0.90, 1, "shell")],
                  caps={1: "shell"},
                  decals=[Decal(("circle", (W / 2, D / 2, 2.4)), "led")])
    return [body], (x + 8, z + 8, W - 16, D - 16)


@dataclass(frozen=True)
class Drawing:
    product: Callable
    xs: tuple[float, ...] = (0.0,)

    def copies(self):
        return [self.product(x, 0.0) for x in self.xs]


def single(product):
    return Drawing(product)


def pair(product, pitch):
    return Drawing(product, (0.0, pitch))


PRODUCTS = {
    "five": single(five),
    "five-pair": pair(five, 470.0),
    "one-sl": single(one_sl),
    "play1": single(play1),
    "playbar": single(playbar),
    "sub": single(sub),
    "generic": single(generic),
    "one-sl-pair": pair(one_sl, 180.0),
    "play1-pair": pair(play1, 170.0),
    "generic-pair": pair(generic, 170.0),
}


def _stop_vec(st):
    c = hex2rgb(st[1]) if st[1].startswith("#") else (0, 0, 0)
    return c + ((st[2] if len(st) > 2 else 1.0),)


def prune_stops(stops, tol=1.2 / 255):
    out = list(stops)
    changed = True
    while changed and len(out) > 2:
        changed = False
        for i in range(1, len(out) - 1):
            a, b, c = out[i - 1], out[i], out[i + 1]
            if a[1] != b[1] and not (a[1].startswith("#") and b[1].startswith("#")):
                continue
            span = c[0] - a[0]
            if span <= 1e-9:
                continue
            t = (b[0] - a[0]) / span
            va, vb, vc = _stop_vec(a), _stop_vec(b), _stop_vec(c)
            if all(abs(x + (z - x) * t - y) <= tol for x, y, z in zip(va, vb, vc)):
                del out[i]
                changed = True
                break
    return out


class Svg:
    def __init__(self, size):
        self.size = size
        self.defs, self.body = [], []
        self.n = 0

    def uid(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def add(self, s):
        self.body.append(s)

    def lingrad(self, p0, p1, stops):
        stops = prune_stops(stops)
        gid = self.uid("g")
        out = [f'<linearGradient id="{gid}" gradientUnits="userSpaceOnUse" '
               f'x1="{fnum(p0[0])}" y1="{fnum(p0[1])}" x2="{fnum(p1[0])}" y2="{fnum(p1[1])}">']
        for st in stops:
            off, col = st[0], st[1]
            op = st[2] if len(st) > 2 else 1.0
            o = f' stop-opacity="{fnum(op)}"' if op < 0.999 else ""
            out.append(f'<stop offset="{fnum(clamp(off))}" stop-color="{col}"{o}/>')
        out.append("</linearGradient>")
        self.defs.append("".join(out))
        return gid

    def radgrad(self, stops, transform, cx=0, cy=0, r=1, fx=None, fy=None):
        gid = self.uid("g")
        f = ""
        if fx is not None:
            f = f' fx="{fnum(fx)}" fy="{fnum(fy)}"'
        out = [f'<radialGradient id="{gid}" gradientUnits="userSpaceOnUse" cx="{fnum(cx)}" cy="{fnum(cy)}" '
               f'r="{fnum(r)}"{f} gradientTransform="{transform}">']
        for st in stops:
            op = st[2] if len(st) > 2 else 1.0
            o = f' stop-opacity="{fnum(op)}"' if op < 0.999 else ""
            out.append(f'<stop offset="{fnum(st[0])}" stop-color="{st[1]}"{o}/>')
        out.append("</radialGradient>")
        self.defs.append("".join(out))
        return gid

    def blur(self, sd):
        fid = self.uid("f")
        self.defs.append(f'<filter id="{fid}" x="-50%" y="-50%" width="200%" height="200%">'
                         f'<feGaussianBlur stdDeviation="{fnum(sd)}"/></filter>')
        return fid

    def clip(self, d, evenodd=False):
        cid = self.uid("c")
        rule = ' clip-rule="evenodd"' if evenodd else ""
        self.defs.append(f'<clipPath id="{cid}"><path d="{d}"{rule}/></clipPath>')
        return cid

    def text(self):
        s = self.size
        head = f'<svg xmlns="http://www.w3.org/2000/svg" width="{s}" height="{s}" viewBox="0 0 {s} {s}">'
        defs = "<defs>" + "".join(self.defs) + "</defs>" if self.defs else ""
        return head + "\n" + defs + "\n" + "\n".join(self.body) + "\n</svg>\n"


def lateral_d(ctx, pr, lo, hi, t0, t1):
    f1 = lambda p: ctx.P(pr.at(p[0], p[1], t1))
    f0 = lambda p: ctx.P(pr.at(p[0], p[1], t0))
    s, segs = rr_walk(pr.rr, lo, hi)
    s1, g1 = mapsegs(s, segs, f1)
    rs, rsegs = seg_reverse(s, segs)
    s0, g0 = mapsegs(rs, rsegs, f0)
    return d_of(s1, g1) + d_of(s0, g0, move=False, close=True)


def outline_d(ctx, pr, rr, t, lo=None, hi=None, close=True):
    f = lambda p: ctx.P(pr.at(p[0], p[1], t))
    if lo is None:
        s, segs = rr_full(rr)
    else:
        s, segs = rr_walk(rr, lo, hi)
    s, segs = mapsegs(s, segs, f)
    return d_of(s, segs, close=close)


def silhouette_d(ctx, pr):
    a, b = pr.vis_range(ctx.cam.V)
    tv = pr.vis_end(ctx.cam.V)
    th = 1 - tv
    f_h = lambda p: ctx.P(pr.at(p[0], p[1], th))
    f_v = lambda p: ctx.P(pr.at(p[0], p[1], tv))
    s, segs = rr_walk(pr.rr, a, b)
    s1, g1 = mapsegs(s, segs, f_h)
    s, segs = rr_walk(pr.rr, b, a + 360)
    s2, g2 = mapsegs(s, segs, f_v)
    return d_of(s1, g1) + d_of(s2, g2, move=False, close=True)


def footprint_rr(ft, grow):
    x, z, w, d = ft
    return (x - grow, z - grow, x + w + grow, z + d + grow, min(w, d) * 0.5 + grow)


def footprint_d(ctx, ft, grow=0.0):
    f = lambda p: ctx.P(FLOOR.w(p[0], p[1]))
    s, segs = rr_full(footprint_rr(ft, grow))
    s, segs = mapsegs(s, segs, f)
    return d_of(s, segs, close=True)


def axis_perp(ctx, pr):
    ax, ay = ctx.D(pr.A)
    l = math.hypot(ax, ay)
    return (-ay / l, ax / l)


def fit(name, cam, box):
    copies = PRODUCTS[name].copies()
    ctx = Ctx(cam)
    for prisms, _ in copies:
        for pr in prisms:
            silhouette_d(ctx, pr)
    xs = [p[0] for p in ctx.pts]
    ys = [p[1] for p in ctx.pts]
    w, h = max(xs) - min(xs), max(ys) - min(ys)
    x0, y0, x1, y1 = box
    s = min((x1 - x0) / w, (y1 - y0) / h)
    ox = (x0 + x1) / 2 - (min(xs) + max(xs)) / 2 * s
    oy = (y0 + y1) / 2 - (min(ys) + max(ys)) / 2 * s
    return Ctx(cam, s, (ox, oy)), copies


def copy_shifts(ctx, name):
    xs = PRODUCTS[name].xs
    return [ctx.D((x - xs[0], 0, 0)) for x in xs[1:]]


def back_to_front(ctx, name):
    return sorted(PRODUCTS[name].xs, key=lambda x: vdot((x, 0, 0), ctx.cam.V))


def translated(markup, shift):
    return f'<g transform="translate({fnum(shift[0])} {fnum(shift[1])})">{"".join(markup)}</g>'


FRAMES = {
    "five": (128, 100),
    "five-pair": (144, 100),
    "one-sl": (110, 104),
    "play1": (110, 104),
    "playbar": (142, 100),
    "sub": (108, 100),
    "generic": (110, 100),
    "one-sl-pair": (144, 100),
    "play1-pair": (144, 100),
    "generic-pair": (144, 100),
}

CAMERA = (26, 15)
CAMERA_OVERRIDE = {"playbar": (36, 24), "sub": (24, 20)}


def frame_box(name, cy=78):
    w, h = FRAMES[name]
    return (80 - w / 2, cy - h / 2, 80 + w / 2, cy + h / 2)


def camera_for(name):
    return Camera(*CAMERA_OVERRIDE.get(name, CAMERA))


def cap_normal(pr, tv):
    a = vnorm(pr.A)
    return a if tv == 1 else vmul(a, -1)


def cap_visible(pr, V):
    return abs(vdot(vnorm(pr.A), V)) > 1e-3


def seam_paths(ctx, pr):
    V = ctx.cam.V
    a, b = pr.vis_range(V)
    out = set()
    for rg in pr.regions:
        for edge in (rg.psi0, rg.psi1):
            for lo, hi in clip_range(edge - 0.01, edge + 0.01, a, b):
                psi = (lo + hi) / 2
                if not (a + 0.5 < psi < b - 0.5):
                    continue
                p = rr_walk(pr.rr, psi - 0.001, psi + 0.001, samples=True)[0][1]
                q0 = ctx.P(pr.at(p[0], p[1], rg.t0))
                q1 = ctx.P(pr.at(p[0], p[1], rg.t1))
                out.add(f"M{fnum(q0[0])} {fnum(q0[1])}L{fnum(q1[0])} {fnum(q1[1])}")
        for t in (rg.t0, rg.t1):
            if 0.001 < t < 0.999:
                for lo, hi in clip_range(rg.psi0, rg.psi1, a, b):
                    out.add(outline_d(ctx, pr, pr.rr, t, lo, hi, close=False))
    return sorted(out)


@dataclass(frozen=True)
class Finish:
    suffix: str
    perforation: bool
    soft_shadow_blur: float | None
    tight_shadow_blur: float
    outline_width: float
    outline_opacity: float
    rim_light_width: float
    seam_width: float
    cap_rim_width: float
    hole_edge_width: float


REGULAR = Finish(
    suffix="",
    perforation=True,
    soft_shadow_blur=3.2,
    tight_shadow_blur=1.1,
    outline_width=0.5,
    outline_opacity=0.08,
    rim_light_width=1.3,
    seam_width=0.45,
    cap_rim_width=0.85,
    hole_edge_width=0.5,
)

SMALL = Finish(
    suffix="-small",
    perforation=False,
    soft_shadow_blur=None,
    tight_shadow_blur=1.0,
    outline_width=1.1,
    outline_opacity=0.12,
    rim_light_width=2.8,
    seam_width=0.8,
    cap_rim_width=1.5,
    hole_edge_width=1.0,
)

FINISHES = (REGULAR, SMALL)


KEY = vnorm((-0.55, 0.85, -0.55))
FILL = vnorm((0.85, 0.2, -0.45))

MATS = {
    "shell": dict(alb="#F2F0EB", amb=0.50, key=0.46, fill=0.16, sky=0.04, ks=0.10, sh=12),
    "grille": dict(alb="#4A4C52", amb=0.55, key=0.40, fill=0.15, sky=0.04, ks=0.07, sh=8),
    "alu": dict(alb="#C4C6CA", amb=0.48, key=0.42, fill=0.18, sky=0.04, ks=0.40, sh=26),
    "gloss_dark": dict(alb="#2C2D31", amb=0.62, key=0.42, fill=0.16, sky=0.05, ks=0.65, sh=40),
    "dark": dict(alb="#232427", amb=0.60, key=0.30, fill=0.10, sky=0.0, ks=0.05, sh=8),
    "interior": dict(alb="#2A2B2F", amb=0.38, key=0.22, fill=0.10, sky=0.0, ks=0.10, sh=10),
    "cavity": dict(alb="#2A2B2F", amb=0.16, key=0.95, fill=0.04, sky=0.10, ks=0.25, sh=12),
}


def shade_lin(mat, n, V):
    m = MATS[mat]
    alb = [s2l(c) for c in hex2rgb(m["alb"])]
    k = m["amb"] + m["key"] * max(0.0, vdot(n, KEY)) + m["fill"] * max(0.0, vdot(n, FILL)) + m["sky"] * n[1]
    H = vnorm(vadd(KEY, V))
    sp = m["ks"] * max(0.0, vdot(n, H)) ** m["sh"]
    return tuple(a * k + sp for a in alb)


def lin_hex(c, f=1.0):
    return rgb2hex(tuple(l2s(x * f) for x in c))


def grad_across(svg, ctx, pr, lo, hi, color_of, t=0.5, rr=None):
    rr = rr or pr.rr
    ax = axis_perp(ctx, pr)
    smp = rr_walk(rr, lo, hi, samples=True)
    pts = [(psi, ctx.P(pr.at(p[0], p[1], t))) for psi, p in smp]
    pos = [vdot(s, ax) for _, s in pts]
    p0, p1 = pos[0], pos[-1]
    if abs(p1 - p0) < 1e-6:
        return None
    stops, last = [], 0.0
    for (psi, _), q in zip(pts, pos):
        off = max((q - p0) / (p1 - p0), last)
        last = off
        stops.append((off,) + tuple(color_of(psi)))
    G0 = pts[0][1]
    G1 = (G0[0] + ax[0] * (p1 - p0), G0[1] + ax[1] * (p1 - p0))
    return svg.lingrad(G0, G1, stops)


def grad_along(svg, ctx, pr, stops):
    G0 = ctx.P(pr.at(pr.rr[0], pr.rr[1], 0))
    G1 = ctx.P(pr.at(pr.rr[0], pr.rr[1], 1))
    return svg.lingrad(G0, G1, stops)


def perf_pattern(svg):
    pid = svg.uid("p")
    svg.defs.append(f'<pattern id="{pid}" patternUnits="userSpaceOnUse" width="1.5" height="2.6">'
                    f'<circle cx="0.375" cy="0.65" r="0.3" fill="#FFFFFF"/>'
                    f'<circle cx="1.125" cy="1.95" r="0.3" fill="#FFFFFF"/></pattern>')
    return pid


SOFT_SHADOW_OPACITY = 0.2
TIGHT_SHADOW_OPACITY = 0.34


def soft_shadow(svg, ctx, ft, blur):
    grow = ft[2] * 0.03 + 6
    if blur is not None:
        return (f'<path d="{footprint_d(ctx, ft, grow=grow)}" fill="#000" opacity="{fnum(SOFT_SHADOW_OPACITY)}" '
                f'filter="url(#{blur})"/>')
    reach = grow + 6
    x, z, w, d = ft
    a, b, c, dd, e, f = FLOOR.affine(ctx)
    cu, cv, ru, rv = x + w / 2, z + d / 2, w / 2 + reach, d / 2 + reach
    m = (a * ru, b * ru, c * rv, dd * rv, a * cu + c * cv + e, b * cu + dd * cv + f)
    op = SOFT_SHADOW_OPACITY
    gid = svg.radgrad([(0, "#000000", op), (0.5, "#000000", op * 0.8), (0.75, "#000000", op * 0.42),
                       (0.9, "#000000", op * 0.12), (1, "#000000", 0)], svg_matrix(m))
    return f'<path d="{footprint_d(ctx, ft, grow=reach)}" fill="url(#{gid})"/>'


def svg_matrix(m):
    return "matrix(" + " ".join(f"{x:.4f}".rstrip("0").rstrip(".") for x in m) + ")"


def render(name, fin):
    cam = camera_for(name)
    ctx, copies = fit(name, cam, frame_box(name))
    prisms, ft = copies[0]
    shifts = copy_shifts(ctx, name)
    svg = Svg(160)
    has_grille = any(rg.mat == "grille" for pr in prisms for rg in pr.regions)
    perf = perf_pattern(svg) if fin.perforation and has_grille else None
    soft = svg.blur(fin.soft_shadow_blur) if fin.soft_shadow_blur is not None else None
    tight = svg.blur(fin.tight_shadow_blur)
    tight_shadow = (f'<path d="{footprint_d(ctx, ft, grow=2)}" fill="#000" opacity="{fnum(TIGHT_SHADOW_OPACITY)}" '
                    f'filter="url(#{tight})"/>')
    sh = [soft_shadow(svg, ctx, ft, soft), tight_shadow]
    svg.add("<g>" + "".join(sh) + "".join(translated(sh, d) for d in shifts) + "</g>")
    first = len(svg.body)
    for pr in prisms:
        draw_prism(svg, ctx, pr, fin, perf)
    speaker = svg.body[first:]
    del svg.body[first:]
    x_first = PRODUCTS[name].xs[0]
    for x in back_to_front(ctx, name):
        if x == x_first:
            svg.body.extend(speaker)
        else:
            svg.add(translated(speaker, ctx.D((x - x_first, 0, 0))))
    return svg.text()


def draw_prism(svg, ctx, pr, fin, perf):
    V = ctx.cam.V
    a, b = pr.vis_range(V)
    tv = pr.vis_end(V)
    sil = silhouette_d(ctx, pr)
    hole_front = outline_d(ctx, pr, pr.hole, tv) if pr.hole else ""
    under = lin_hex(shade_lin(pr.regions[0].mat, pr.plane.n((a + b) / 2), V), 0.9)
    g = [f'<path d="{sil}{hole_front}" fill="{under}" fill-rule="evenodd"/>']
    for rg in pr.regions:
        for lo, hi in clip_range(rg.psi0, rg.psi1, a, b):
            col = lambda psi, m=rg.mat: (lin_hex(shade_lin(m, pr.plane.n(psi), V)),)
            gid = grad_across(svg, ctx, pr, lo, hi, col)
            fill = f"url(#{gid})" if gid else lin_hex(shade_lin(rg.mat, pr.plane.n(lo), V))
            d = lateral_d(ctx, pr, lo, hi, rg.t0, rg.t1)
            g.append(f'<path d="{d}" fill="{fill}"/>')
            if rg.mat == "grille" and perf:
                g.append(f'<path d="{d}" fill="url(#{perf})" opacity="0.08"/>')
            if pr.ao:
                gid = grad_along(svg, ctx, pr, [(0, "#000000", 0.16), (0.35, "#000000", 0.0),
                                                (0.8, "#FFFFFF", 0.0), (1, "#FFFFFF", 0.06)])
                g.append(f'<path d="{d}" fill="url(#{gid})"/>')
    seams = seam_paths(ctx, pr)
    if seams:
        g.append(f'<path d="{"".join(seams)}" fill="none" stroke="#000" stroke-opacity="0.22" '
                 f'stroke-width="{fnum(fin.seam_width)}"/>')
    cap_mat = pr.caps.get(tv) if cap_visible(pr, V) else None
    if cap_mat:
        c = shade_lin(cap_mat, cap_normal(pr, tv), V)
        cap_d = outline_d(ctx, pr, pr.rr, tv)
        u0, v0, u1, v1, _ = pr.rr
        pA = ctx.P(pr.at(u0, v1, tv))
        pB = ctx.P(pr.at(u1, v0, tv))
        gid = svg.lingrad(pA, pB, [(0, lin_hex(c, 1.07)), (1, lin_hex(c, 0.93))])
        g.append(f'<path d="{cap_d}{hole_front}" fill="url(#{gid})" fill-rule="evenodd"/>')
        if pr.sheen:
            g.append(sheen(svg, ctx, pr, tv, cap_d + hole_front))
    if pr.hole:
        g.append(hole(svg, ctx, pr, tv, fin))
    for dc in pr.decals:
        g.append(decal(svg, ctx, pr, dc, tv))
    if pr.rim and cap_mat:
        nc = cap_normal(pr, tv)

        def rim_col(psi):
            rn = vnorm(vadd(nc, pr.plane.n(psi)))
            return ("#FFFFFF", 0.12 + 0.85 * max(0.0, vdot(rn, KEY)) ** 1.5)

        gid = grad_across(svg, ctx, pr, a + 1, b - 1, rim_col, t=tv)
        rim = outline_d(ctx, pr, pr.rr, tv, a + 1, b - 1, close=False)
        g.append(f'<path d="{rim}" fill="none" stroke="url(#{gid})" stroke-width="{fnum(fin.cap_rim_width)}" '
                 f'stroke-linecap="round"/>')
    svg.add("<g>" + "".join(g) + "</g>")
    svg.add(rim_light(svg, sil, 0.34, fin.rim_light_width))
    svg.add(f'<path d="{sil}" fill="none" stroke="#000" stroke-opacity="{fnum(fin.outline_opacity)}" '
            f'stroke-width="{fnum(fin.outline_width)}"/>')


def rim_light(svg, sil, op, width):
    cid = svg.clip(sil)
    gid = svg.uid("g")
    svg.defs.append(f'<linearGradient id="{gid}" x1="0" y1="0" x2="0.25" y2="1">'
                    f'<stop offset="0" stop-color="#FFFFFF" stop-opacity="{fnum(op)}"/>'
                    f'<stop offset="1" stop-color="#FFFFFF" stop-opacity="{fnum(op * 0.4)}"/></linearGradient>')
    return (f'<g clip-path="url(#{cid})"><path d="{sil}" fill="none" stroke="url(#{gid})" '
            f'stroke-width="{fnum(width)}" stroke-linejoin="round"/></g>')


def sheen(svg, ctx, pr, tv, cap_d):
    u0, v0, u1, v1, _ = pr.rr
    W, H = u1 - u0, v1 - v0
    cid = svg.clip(cap_d, evenodd=True)
    band = [(u0 + 0.10 * W, v1), (u0 + 0.36 * W, v1), (u0, v0 + 0.30 * H), (u0, v0 + 0.62 * H)]
    pts = [ctx.P(pr.at(u, v, tv)) for u, v in band]
    d = "M" + "L".join(f"{fnum(x)} {fnum(y)}" for x, y in pts) + "Z"
    gA = ctx.P(pr.at(u0, v1, tv))
    gB = ctx.P(pr.at(u0 + 0.28 * W, v0 + 0.45 * H, tv))
    gid = svg.lingrad(gA, gB, [(0, "#FFFFFF", 0.65), (1, "#FFFFFF", 0.0)])
    return f'<g clip-path="url(#{cid})"><path d="{d}" fill="url(#{gid})"/></g>'


def hole(svg, ctx, pr, tv, fin):
    V = ctx.cam.V
    th = 1 - tv
    front = outline_d(ctx, pr, pr.hole, tv)
    back = outline_d(ctx, pr, pr.hole, th)
    walls = f'{front}{back}" fill-rule="evenodd'
    cid = svg.clip(front)
    a, b = pr.vis_range(V)
    col = lambda psi: (lin_hex(shade_lin(pr.interior, vmul(pr.plane.n(psi), -1), V)),)
    gid = grad_across(svg, ctx, pr, b, a + 360, col, rr=pr.hole)
    u0, v0, u1, v1, _ = pr.hole
    mouth = ctx.P(pr.at((u0 + u1) / 2, v0, tv))
    depth = svg.lingrad(mouth, ctx.P(pr.at((u0 + u1) / 2, v0, th)),
                        [(0, "#FFFFFF", 0.08), (0.3, "#FFFFFF", 0), (0.55, "#000000", 0), (1, "#000000", 0.45)])
    ceiling = ctx.P(pr.at((u0 + u1) / 2, v1, tv))
    lip = svg.lingrad(ceiling, mouth, [(0, "#FFFFFF", 0.12), (0.5, "#FFFFFF", 0.35), (1, "#FFFFFF", 0.85)])
    w = fnum(fin.hole_edge_width)
    return (f'<g clip-path="url(#{cid})"><path d="{walls}" fill="url(#{gid})"/><path d="{walls}" fill="url(#{depth})"/>'
            f'<path d="{back}" fill="none" stroke="#FFFFFF" stroke-opacity="0.22" stroke-width="{w}"/></g>'
            f'<path d="{front}" fill="none" stroke="url(#{lip})" stroke-width="{w}"/>')


def decal_path(ctx, pr, dc, tv):
    kind, geo = dc.shape
    rr = geo if kind == "rr" else circle_rr(*geo)
    return outline_d(ctx, pr, rr, tv)


def decal(svg, ctx, pr, dc, tv):
    V = ctx.cam.V
    d = decal_path(ctx, pr, dc, tv)
    c = shade_lin("shell", cap_normal(pr, tv), V)
    if dc.role == "control":
        return (f'<path d="{d}" fill="{lin_hex(c, 0.90)}"/>'
                f'<path d="{d}" fill="none" stroke="#FFFFFF" stroke-opacity="0.7" stroke-width="0.4"/>')
    if dc.role == "button":
        return f'<path d="{d}" fill="{lin_hex(c, 0.80)}"/>'
    if dc.role == "led":
        return f'<path d="{d}" fill="#FFFFFF" stroke="#000" stroke-opacity="0.18" stroke-width="0.3"/>'
    msg = f"decal role {dc.role!r} has no paint"
    raise ValueError(msg)


@dataclass(frozen=True)
class Layout:
    bounds: tuple[float, float, float, float]
    floor: tuple[float, float, float, float]


def layout_of(name):
    cam = camera_for(name)
    ctx, copies = fit(name, cam, frame_box(name))
    ctx.pts = []
    for prisms, _ in copies:
        for pr in prisms:
            silhouette_d(ctx, pr)
    xs, ys = [p[0] for p in ctx.pts], [p[1] for p in ctx.pts]
    bounds = (round(min(xs), 1), round(min(ys), 1), round(max(xs), 1), round(max(ys), 1))
    ctx.pts = []
    for _, ft in copies:
        footprint_d(ctx, ft)
    fx, fy = [p[0] for p in ctx.pts], [p[1] for p in ctx.pts]
    floor = (round((min(fx) + max(fx)) / 2, 1), round((min(fy) + max(fy)) / 2, 1),
             round((max(fx) - min(fx)) / 2, 1), round((max(fy) - min(fy)) / 2, 1))
    return Layout(bounds, floor)


def rust_f32s(xs):
    return "[" + ", ".join(f"{float(x)!r}" for x in xs) + "]"


def rust_table(layouts):
    rows = []
    for stem, lay in layouts.items():
        rows.append(
            "    ArtFile {\n"
            f'        stem: "{stem}",\n'
            f'        svg: include_bytes!("../assets/{stem}.svg"),\n'
            f'        small_svg: include_bytes!("../assets/{stem}-small.svg"),\n'
            f"        bounds: {rust_f32s(lay.bounds)},\n"
            f"        floor: {rust_f32s(lay.floor)},\n"
            "    },\n")
    return ("use crate::ArtFile;\n\n"
            "pub static ART: &[ArtFile] = &[\n"
            + "".join(rows)
            + "];\n")


def js_layout(layouts):
    rows = [f'  "{stem}": {{"bounds": {json.dumps(list(lay.bounds))}, "floor": {json.dumps(list(lay.floor))}}}'
            for stem, lay in layouts.items()]
    return "const LAYOUT = {\n" + ",\n".join(rows) + "\n};\n"


def with_layout(source, layouts):
    start = source.index("const LAYOUT = {")
    end = source.index("};\n", start) + len("};\n")
    return source[:start] + js_layout(layouts) + source[end:]


def main(argv=None):
    parser = argparse.ArgumentParser()
    parser.add_argument("root", nargs="?", type=Path, default=Path(__file__).resolve().parents[2],
                        help="repository root (default: the one holding this script)")
    args = parser.parse_args(argv)
    crate = args.root / "crates" / "art"
    for sub in ("assets", "src"):
        (crate / sub).mkdir(parents=True, exist_ok=True)
    layouts = {}
    for stem in PRODUCTS:
        for fin in FINISHES:
            (crate / "assets" / f"{stem}{fin.suffix}.svg").write_text(render(stem, fin))
        layouts[stem] = layout_of(stem)
    (crate / "src" / "generated.rs").write_text(rust_table(layouts))
    dial_js = args.root / "tools" / "mock" / "dial.js"
    dial_js.write_text(with_layout(dial_js.read_text(), layouts))
    return 0


if __name__ == "__main__":
    sys.exit(main())
