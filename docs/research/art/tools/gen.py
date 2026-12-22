#!/usr/bin/env python3
"""Speaker illustrations for dial.

Every product is a few rounded-rectangle prisms (a rounded profile extruded
along one axis), projected orthographically. Three renderers paint the same
geometry: "render" (soft-lit 3/4), "flat" (front-on, faceted planes) and
"line" (3/4 single-ink duotone). Output is plain SVG 1.1 that resvg and
librsvg both draw identically: paths, linear/radial gradients, opacity,
clipPath and feGaussianBlur only.

usage: gen.py OUTDIR
"""
import math
import os
import sys

# --------------------------------------------------------------------------
# small vector helpers


def vadd(a, b):
    return tuple(x + y for x, y in zip(a, b))


def vsub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def vmul(a, s):
    return tuple(x * s for x in a)


def vdot(a, b):
    return sum(x * y for x, y in zip(a, b))


def vnorm(a):
    return vmul(a, 1.0 / math.sqrt(vdot(a, a)))


def lerp(a, b, t):
    return a + (b - a) * t


def clamp(x, lo=0.0, hi=1.0):
    return max(lo, min(hi, x))


def fnum(x):
    s = f"{x:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


# --------------------------------------------------------------------------
# colour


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


def mix(c1, c2, t):
    return tuple(lerp(a, b, t) for a, b in zip(c1, c2))


# --------------------------------------------------------------------------
# camera: orthographic, object turned by theta (right side shows), viewed
# from phi above the horizon. World: x right, y up, z away from viewer.


class Camera:
    def __init__(self, theta, phi):
        t, p = math.radians(theta), math.radians(phi)
        self.cT, self.sT, self.cP, self.sP = math.cos(t), math.sin(t), math.cos(p), math.sin(p)
        # unit vector from the object towards the camera
        self.V = (self.sT * self.cP, self.sP, -self.cT * self.cP)

    def raw(self, q):
        x, y, z = q
        return (x * self.cT + z * self.sT, -(y * self.cP + (z * self.cT - x * self.sT) * self.sP))


class Ctx:
    """Projection plus the per-drawing fit (scale + offset)."""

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

    def matrix(self, ctx, shift=(0, 0, 0)):
        a, b = ctx.D(self.E1)
        c, d = ctx.D(self.E2)
        e, f = ctx.P(vadd(self.O, shift))
        return f"matrix({fnum(a)} {fnum(b)} {fnum(c)} {fnum(d)} {fnum(e)} {fnum(f)})"


# --------------------------------------------------------------------------
# rounded rectangle outlines, walked by outward-normal angle psi (degrees)
# rr = (u0, v0, u1, v1, r). Corner k spans normals [90k, 90k+90].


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
    """Outline from psi0 to psi1 (psi1 > psi0). A flat edge at angle q is
    included iff psi0 < q < psi1. Returns (start, segs) where segs are
    ('L', p) / ('C', p1, p2, p3); with samples=True returns [(psi, p)]."""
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


# --------------------------------------------------------------------------
# scene description


class Region:
    def __init__(self, psi0, psi1, t0, t1, mat):
        self.psi0, self.psi1, self.t0, self.t1, self.mat = psi0, psi1, t0, t1, mat


class Decal:
    """A flat mark on a prism cap: kind in rr/circle, role decides paint."""

    def __init__(self, shape, role, end=None):
        self.shape, self.role, self.end = shape, role, end


class Prism:
    def __init__(self, plane, rr, A, regions, caps=None, hole=None, decals=(), rim=True, sheen=None, ao=False):
        self.plane, self.rr, self.A = plane, rr, A
        self.regions = regions
        self.caps = caps or {}
        self.hole = hole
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
        # cap at t=1 faces +A
        return 1 if vdot(self.A, V) > 0 else 0

    def center(self):
        u0, v0, u1, v1, _ = self.rr
        return self.at((u0 + u1) / 2, (v0 + v1) / 2, 0.5)


class Product:
    def __init__(self, name, prisms, footprint, order_by_depth=False):
        self.name, self.prisms, self.footprint = name, prisms, footprint
        self.order_by_depth = order_by_depth


def clip_range(r0, r1, a, b):
    out = []
    for k in (-1, 0, 1):
        lo, hi = max(r0 + 360 * k, a), min(r1 + 360 * k, b)
        if hi > lo + 1e-6:
            out.append((lo, hi))
    return out


# --------------------------------------------------------------------------
# products. Units are millimetres, sizes from the published dimensions.

FLOOR = Plane((0, 0, 0), (1, 0, 0), (0, 0, 1))


def yprism(x0, z0, w, d, r, y0, h, regions, caps=None, decals=(), **kw):
    """Upright prism: profile in the floor plane (u=x, v=z), extruded up."""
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
                  decals=[Decal(("rr", (W / 2 - 46, 16, W / 2 + 46, 34, 9)), "control", 1),
                          Decal(("circle", (W / 2, 46, 2.6)), "led", 1)])
    foot = (x + R, z + R, W - 2 * R, D - 2 * R)
    return [body], foot


def one_sl(x=0.0, z=0.0):
    W, H, D, R = 119.7, 161.5, 119.7, 30.0
    body = yprism(x, z, W, D, R, 0, H,
                  [Region(-215, 35, 0.0, 0.955, "grille"),
                   Region(35, 145, 0, 1, "shell"),
                   Region(-215, 35, 0.955, 1, "shell")],
                  caps={1: "shell"},
                  decals=[Decal(("rr", (W / 2 - 26, 22, W / 2 + 26, 52, 12)), "control", 1),
                          Decal(("circle", (W / 2, 64, 2.4)), "led", 1)])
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
                  decals=[Decal(("rr", (W / 2 - 23, 30, W / 2 - 5, 40, 5)), "button", 1),
                          Decal(("rr", (W / 2 + 5, 30, W / 2 + 23, 40, 5)), "button", 1),
                          Decal(("circle", (W / 2, 56, 2.4)), "led", 1)])
    return [foot, body], (x + 10, z + 10, W - 20, D - 20)


def playbar(x=0.0, z=0.0):
    W, H, D = 900.0, 85.0, 140.0
    E = 16.0  # end cap thickness
    prof = (0, 0, D, H, 24)
    # profile plane: u = depth (z), v = height (y); extruded along +x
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
    sw, sh = 262.0, 92.0
    hole = (W / 2 - sw / 2, H / 2 - sh / 2, W / 2 + sw / 2, H / 2 + sh / 2, 30)
    pl = Plane((x, 0, z), (1, 0, 0), (0, 1, 0))
    body = Prism(pl, (0, 0, W, H, R), (0, 0, D),
                 [Region(-180, 180, 0, 1, "gloss")],
                 caps={0: "gloss"}, hole=hole, sheen=True)
    return [body], (x + 14, z + 10, W - 28, D - 20)


def generic(x=0.0, z=0.0):
    W, H, D, R = 150.0, 230.0, 150.0, 20.0
    pl = Plane((x, 0, z), (1, 0, 0), (0, 1, 0))
    body = Prism(pl, (0, 0, W, H, R), (0, 0, D),
                 [Region(-180, 180, 0, 1, "shell")],
                 caps={0: "shell"},
                 decals=[Decal(("circle", (W / 2, 82, 50)), "cone", 0),
                         Decal(("circle", (W / 2, 82, 16)), "dustcap", 0),
                         Decal(("circle", (W / 2, 176, 19)), "cone", 0),
                         Decal(("circle", (W / 2, 176, 6.5)), "dustcap", 0)])
    return [body], (x + 10, z + 10, W - 20, D - 20)


COMPOSITES = {
    # three rooms playing together: big speaker behind, small ones in front
    "group": ((five, 0.0, 200.0), (one_sl, -95.0, -10.0), (play1, 330.0, -60.0)),
    # a stereo pair (the Bedroom): two Fives, a little apart
    "five-pair": ((five, 0.0, 0.0), (five, 470.0, 0.0)),
}


PRODUCTS = {
    "five": five,
    "one-sl": one_sl,
    "play1": play1,
    "playbar": playbar,
    "sub": sub,
    "group": None,
    "generic": generic,
    "five-pair": None,
}


# --------------------------------------------------------------------------
# SVG writer


def _stop_vec(st):
    c = hex2rgb(st[1]) if st[1].startswith("#") else (0, 0, 0)
    return c + ((st[2] if len(st) > 2 else 1.0),)


def prune_stops(stops, tol=1.2 / 255):
    """Drop stops that their neighbours already interpolate to within tol."""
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
    def __init__(self, size, color=None):
        self.size = size
        self.color = color
        self.defs, self.body = [], []
        self.n = 0

    def uid(self, p):
        self.n += 1
        return f"{p}{self.n}"

    def add(self, s):
        self.body.append(s)

    def lingrad(self, p0, p1, stops, opacity_stops=None):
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
        col = f' color="{self.color}"' if self.color else ""
        head = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{s}" height="{s}" viewBox="0 0 {s} {s}"{col}>')
        defs = "<defs>" + "".join(self.defs) + "</defs>" if self.defs else ""
        return head + "\n" + defs + "\n" + "\n".join(self.body) + "\n</svg>\n"


# --------------------------------------------------------------------------
# geometry -> screen paths


def lateral_d(ctx, pr, lo, hi, t0, t1):
    pl = pr.plane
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


def footprint_d(ctx, ft, grow=0.0):
    x, z, w, d = ft
    rr = (x - grow, z - grow, x + w + grow, z + d + grow, min(w, d) * 0.5 + grow)
    f = lambda p: ctx.P(FLOOR.w(p[0], p[1]))
    s, segs = rr_full(rr)
    s, segs = mapsegs(s, segs, f)
    return d_of(s, segs, close=True)


def axis_perp(ctx, pr):
    ax, ay = ctx.D(pr.A)
    l = math.hypot(ax, ay)
    return (-ay / l, ax / l)


def build_parts(name):
    if name in COMPOSITES:
        parts, feet = [], []
        for fn, x, z in COMPOSITES[name]:
            ps, ft = fn(x, z)
            parts.append(ps)
            feet.append(ft)
        return parts, feet
    ps, ft = PRODUCTS[name]()
    return [ps], [ft]


def fit(name, cam, box):
    """Scale and offset so the drawing fills box=(x0,y0,x1,y1), centred."""
    parts, feet = build_parts(name)
    ctx = Ctx(cam)
    for ps in parts:
        for pr in ps:
            silhouette_d(ctx, pr)
    xs = [p[0] for p in ctx.pts]
    ys = [p[1] for p in ctx.pts]
    w, h = max(xs) - min(xs), max(ys) - min(ys)
    x0, y0, x1, y1 = box
    s = min((x1 - x0) / w, (y1 - y0) / h)
    ox = (x0 + x1) / 2 - (min(xs) + max(xs)) / 2 * s
    oy = (y0 + y1) / 2 - (min(ys) + max(ys)) / 2 * s
    return Ctx(cam, s, (ox, oy)), parts, feet


def depth_sorted(ctx, parts):
    V = ctx.cam.V
    return sorted(parts, key=lambda ps: vdot(ps[0].center(), V))


# --------------------------------------------------------------------------
# framing: every drawing sits in a 160x160 canvas, centred a little above
# the middle so the contact shadow has room. Boxes balance visual weight.

FRAMES = {
    "five": (128, 100),
    "one-sl": (110, 104),
    "play1": (110, 104),
    "playbar": (142, 100),
    "sub": (108, 100),
    "group": (140, 100),
    "generic": (110, 100),
    "five-pair": (144, 100),
}

CAMS = {"render": (26, 15), "line": (26, 15), "flat": (0, 11)}
CAM_OVERRIDE = {("render", "playbar"): (36, 24), ("line", "playbar"): (36, 24)}


def frame_box(name, cy=78):
    w, h = FRAMES[name]
    return (80 - w / 2, cy - h / 2, 80 + w / 2, cy + h / 2)


def camera_for(style, name):
    return Camera(*CAM_OVERRIDE.get((style, name), CAMS[style]))


def cap_normal(pr, tv):
    a = vnorm(pr.A)
    return a if tv == 1 else vmul(a, -1)


def cap_visible(pr, V):
    return abs(vdot(vnorm(pr.A), V)) > 1e-3


def seam_paths(ctx, pr):
    """Lines where the finish changes: generator lines and outline rings."""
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


# --------------------------------------------------------------------------
# renderer (a): soft-lit three-quarter view

KEY = vnorm((-0.55, 0.85, -0.55))
FILL = vnorm((0.85, 0.2, -0.45))

MATS_A = {
    "shell": dict(alb="#F2F0EB", amb=0.50, key=0.46, fill=0.16, sky=0.04, ks=0.10, sh=12),
    "grille": dict(alb="#3A3C42", amb=0.55, key=0.40, fill=0.15, sky=0.04, ks=0.07, sh=8),
    "alu": dict(alb="#C4C6CA", amb=0.48, key=0.42, fill=0.18, sky=0.04, ks=0.40, sh=26),
    "gloss": dict(alb="#F1F0EC", amb=0.50, key=0.44, fill=0.16, sky=0.04, ks=0.55, sh=60),
    "dark": dict(alb="#232427", amb=0.60, key=0.30, fill=0.10, sky=0.0, ks=0.05, sh=8),
    "interior": dict(alb="#2A2B2F", amb=0.38, key=0.22, fill=0.10, sky=0.0, ks=0.10, sh=10),
}

PERF = True


def shade_lin(mat, n, V):
    m = MATS_A[mat]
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


def render_a(name):
    cam = camera_for("render", name)
    ctx, parts, feet = fit(name, cam, frame_box(name))
    svg = Svg(160)
    svg.perf = perf_pattern(svg) if PERF else None
    soft, tight = svg.blur(3.2), svg.blur(1.1)
    sh = []
    for ft in feet:
        sh.append(f'<path d="{footprint_d(ctx, ft, grow=ft[2] * 0.03 + 6)}" fill="#000" opacity="0.2" filter="url(#{soft})"/>')
        sh.append(f'<path d="{footprint_d(ctx, ft, grow=2)}" fill="#000" opacity="0.34" filter="url(#{tight})"/>')
    svg.add("<g>" + "".join(sh) + "</g>")
    for ps in depth_sorted(ctx, parts):
        for pr in ps:
            draw_prism_a(svg, ctx, pr)
    return svg.text()


def draw_prism_a(svg, ctx, pr):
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
            if rg.mat == "grille" and svg.perf:
                g.append(f'<path d="{d}" fill="url(#{svg.perf})" opacity="0.08"/>')
            if pr.ao:
                gid = grad_along(svg, ctx, pr, [(0, "#000000", 0.16), (0.35, "#000000", 0.0),
                                                (0.8, "#FFFFFF", 0.0), (1, "#FFFFFF", 0.06)])
                g.append(f'<path d="{d}" fill="url(#{gid})"/>')
    seams = seam_paths(ctx, pr)
    if seams:
        g.append(f'<path d="{"".join(seams)}" fill="none" stroke="#000" stroke-opacity="0.22" stroke-width="0.45"/>')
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
            g.append(sheen_a(svg, ctx, pr, tv, cap_d + hole_front))
    if pr.hole:
        g.append(hole_a(svg, ctx, pr, tv))
    for dc in pr.decals:
        g.append(decal_a(svg, ctx, pr, dc, tv))
    if pr.rim and cap_mat:
        nc = cap_normal(pr, tv)

        def rim_col(psi):
            rn = vnorm(vadd(nc, pr.plane.n(psi)))
            return ("#FFFFFF", 0.12 + 0.85 * max(0.0, vdot(rn, KEY)) ** 1.5)

        gid = grad_across(svg, ctx, pr, a + 1, b - 1, rim_col, t=tv)
        rim = outline_d(ctx, pr, pr.rr, tv, a + 1, b - 1, close=False)
        g.append(f'<path d="{rim}" fill="none" stroke="url(#{gid})" stroke-width="0.85" stroke-linecap="round"/>')
    svg.add("<g>" + "".join(g) + "</g>")
    svg.add(rim_light(svg, sil, 0.13))
    # faint outline: defines light shells against a light window, vanishes on dark
    svg.add(f'<path d="{sil}" fill="none" stroke="#000" stroke-opacity="0.08" stroke-width="0.5"/>')


def rim_light(svg, sil, op):
    """A hairline of light just inside the silhouette: separates dark
    finishes from a dark window, and is invisible on light finishes."""
    cid = svg.clip(sil)
    gid = svg.uid("g")
    svg.defs.append(f'<linearGradient id="{gid}" x1="0" y1="0" x2="0.25" y2="1">'
                    f'<stop offset="0" stop-color="#FFFFFF" stop-opacity="{fnum(op)}"/>'
                    f'<stop offset="1" stop-color="#FFFFFF" stop-opacity="0"/></linearGradient>')
    return (f'<g clip-path="url(#{cid})"><path d="{sil}" fill="none" stroke="url(#{gid})" '
            f'stroke-width="1.3" stroke-linejoin="round"/></g>')


def sheen_a(svg, ctx, pr, tv, cap_d):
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


def hole_a(svg, ctx, pr, tv):
    V = ctx.cam.V
    th = 1 - tv
    front = outline_d(ctx, pr, pr.hole, tv)
    back = outline_d(ctx, pr, pr.hole, th)
    cid = svg.clip(front)
    a, b = pr.vis_range(V)
    col = lambda psi: (lin_hex(shade_lin("interior", vmul(pr.plane.n(psi), -1), V)),)
    gid = grad_across(svg, ctx, pr, b, a + 360, col, rr=pr.hole)
    return (f'<g clip-path="url(#{cid})"><path d="{front}{back}" fill="url(#{gid})" fill-rule="evenodd"/>'
            f'<path d="{back}" fill="none" stroke="#000" stroke-opacity="0.3" stroke-width="0.5"/></g>'
            f'<path d="{front}" fill="none" stroke="#FFFFFF" stroke-opacity="0.6" stroke-width="0.5"/>')


def decal_path(ctx, pr, dc, tv):
    kind, geo = dc.shape
    rr = geo if kind == "rr" else circle_rr(*geo)
    return outline_d(ctx, pr, rr, tv)


def decal_a(svg, ctx, pr, dc, tv):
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
    if dc.role in ("cone", "dustcap"):
        _, (cu, cv, r) = dc.shape
        m = pr.plane.matrix(ctx, vmul(pr.A, tv))
        if dc.role == "cone":
            gid = svg.radgrad([(0, "#55585F"), (0.55, "#2E3034"), (0.84, "#1E1F22"), (0.88, "#6A6D73"), (1, "#3A3C41")],
                              m, cu, cv, r, cu - r * 0.2, cv + r * 0.25)
        else:
            gid = svg.radgrad([(0, "#7A7D84"), (0.7, "#3C3E43"), (1, "#26272B")], m, cu, cv, r, cu - r * 0.3, cv + r * 0.35)
        return f'<path d="{d}" fill="url(#{gid})"/>'
    return ""


# --------------------------------------------------------------------------
# renderers (b) and (c): flat faceted planes; (c) adds a single-ink line


def k_light(n):
    return 0.5 + 0.46 * max(0.0, vdot(n, KEY)) + 0.16 * max(0.0, vdot(n, FILL)) + 0.04 * n[1]


# role -> (lit, base, shade, cap) as (colour, opacity)
PAL_B = {
    "shell": [("#F1EFEA", 1), ("#DFDCD5", 1), ("#CAC6BE", 1), ("#E3E0DA", 1)],
    "gloss": [("#F4F3EF", 1), ("#E0DDD7", 1), ("#CAC6BE", 1), ("#E3E0DA", 1)],
    "grille": [("#3C3E44", 1), ("#323439", 1), ("#27292D", 1), ("#3C3E44", 1)],
    "alu": [("#D5D7DA", 1), ("#C0C3C7", 1), ("#A7AAAF", 1), ("#CBCDD0", 1)],
    "dark": [("#242528", 1), ("#1D1E21", 1), ("#17181A", 1), ("#242528", 1)],
    "interior": [("#2D2E32", 1), ("#25262A", 1), ("#1C1D20", 1), ("#34353A", 1)],
}

INK = "#5B7CFA"


def pal_c(ink):
    return {
        "shell": [(ink, 0.05), (ink, 0.12), (ink, 0.22), (ink, 0.05)],
        "gloss": [(ink, 0.05), (ink, 0.12), (ink, 0.22), (ink, 0.05)],
        "grille": [(ink, 0.42), (ink, 0.50), (ink, 0.62), (ink, 0.50)],
        "alu": [(ink, 0.18), (ink, 0.26), (ink, 0.34), (ink, 0.22)],
        "dark": [(ink, 0.45), (ink, 0.5), (ink, 0.55), (ink, 0.5)],
        "interior": [(ink, 0.45), (ink, 0.55), (ink, 0.65), (ink, 0.55)],
    }


def level_facing(n, V):
    """Flat style: tones by how squarely a surface faces the viewer."""
    if n[1] > 0.25:
        return 3
    f = vdot(n, V)
    if f > 0.9:
        return 0
    return 1 if f > 0.45 else 2


def level_of(n, ref, delta=0.045):
    k = k_light(n)
    if k > ref + delta:
        return 0
    if k < ref - delta:
        return 2
    return 1


def flat_grad(svg, ctx, pr, lo, hi, pal, ref, inward=False, rr=None, facing=False):
    rr = rr or pr.rr
    ax = axis_perp(ctx, pr)
    smp = rr_walk(rr, lo, hi, samples=True, step=1.0)
    pts = [(psi, ctx.P(pr.at(p[0], p[1], 0.5))) for psi, p in smp]
    pos = [vdot(s, ax) for _, s in pts]
    p0, p1 = pos[0], pos[-1]
    lv = []
    for psi, _ in pts:
        n = pr.plane.n(psi)
        n = vmul(n, -1) if inward else n
        lv.append(level_facing(n, ctx.cam.V) if facing else level_of(n, ref))
    if abs(p1 - p0) < 1e-6 or len(set(lv)) == 1:
        c, o = pal[lv[0]]
        return None, (c, o)
    stops = [(0.0, pal[lv[0]][0], pal[lv[0]][1])]
    for i in range(1, len(lv)):
        if lv[i] != lv[i - 1]:
            off = ((pos[i] + pos[i - 1]) / 2 - p0) / (p1 - p0)
            stops.append((off, pal[lv[i - 1]][0], pal[lv[i - 1]][1]))
            stops.append((off, pal[lv[i]][0], pal[lv[i]][1]))
    stops.append((1.0, pal[lv[-1]][0], pal[lv[-1]][1]))
    G0 = pts[0][1]
    G1 = (G0[0] + ax[0] * (p1 - p0), G0[1] + ax[1] * (p1 - p0))
    return svg.lingrad(G0, G1, stops), None


def paint(fill):
    gid, solid = fill
    if gid:
        return f'fill="url(#{gid})"'
    c, o = solid
    return f'fill="{c}"' + (f' fill-opacity="{fnum(o)}"' if o < 0.999 else "")


def render_flat(name, style="flat", ink=INK):
    cam = camera_for(style, name)
    ctx, parts, feet = fit(name, cam, frame_box(name))
    line = style == "line"
    svg = Svg(160, ink if line else None)
    if line:
        ink = "currentColor"
    pal = pal_c(ink) if line else PAL_B
    # reference brightness: a face turned straight at the viewer
    ref = k_light(vnorm((cam.V[0], 0.0, cam.V[2])))
    order = [pr for ps in depth_sorted(ctx, parts) for pr in ps]
    sils = [silhouette_d(ctx, pr) for pr in order]
    shadow = "".join(f'<path d="{footprint_d(ctx, ft, grow=ft[2] * 0.04 + 6)}"/>' for ft in feet)
    if line:
        shadow = f'<g fill="{ink}" fill-opacity="0.10">{shadow}</g>'
        for sd in sils:
            cid = svg.clip("M-10 -10H170V170H-10Z" + sd, evenodd=True)
            shadow = f'<g clip-path="url(#{cid})">{shadow}</g>'
    else:
        shadow = f'<g fill="#000" fill-opacity="0.08">{shadow}</g>'
    svg.add(shadow)
    for i, pr in enumerate(order):
        body = draw_prism_flat(svg, ctx, pr, pal, ref, line, ink)
        if line:
            # single-ink art has no opaque paint, so nearer parts must knock out
            # whatever they cover
            for j in range(i + 1, len(order)):
                cid = svg.clip("M-10 -10H170V170H-10Z" + sils[j], evenodd=True)
                body = f'<g clip-path="url(#{cid})">{body}</g>'
        svg.add(body)
    return svg.text()


def draw_prism_flat(svg, ctx, pr, pal, ref, line, ink):
    V = ctx.cam.V
    a, b = pr.vis_range(V)
    tv = pr.vis_end(V)
    sil = silhouette_d(ctx, pr)
    hole_front = outline_d(ctx, pr, pr.hole, tv) if pr.hole else ""
    g = []
    if not line:
        c = pal[pr.regions[0].mat][2][0]
        g.append(f'<path d="{sil}{hole_front}" fill="{c}" fill-rule="evenodd"/>')
    for rg in pr.regions:
        for lo, hi in clip_range(rg.psi0, rg.psi1, a, b):
            f = flat_grad(svg, ctx, pr, lo, hi, pal[rg.mat], ref, facing=not line)
            g.append(f'<path d="{lateral_d(ctx, pr, lo, hi, rg.t0, rg.t1)}" {paint(f)}/>')
    cap_mat = pr.caps.get(tv) if cap_visible(pr, V) else None
    if cap_mat:
        cap_d = outline_d(ctx, pr, pr.rr, tv)
        c, o = pal[cap_mat][level_facing(cap_normal(pr, tv), V) if not line else 3]
        g.append(f'<path d="{cap_d}{hole_front}" {paint((None, (c, o)))} fill-rule="evenodd"/>')
    if pr.hole:
        back = outline_d(ctx, pr, pr.hole, 1 - tv)
        cid = svg.clip(hole_front)
        f = flat_grad(svg, ctx, pr, b, a + 360, pal["interior"], ref, inward=True, rr=pr.hole, facing=not line)
        inner = f'<path d="{hole_front}{back}" {paint(f)} fill-rule="evenodd"/>'
        if not line:
            # a flat drawing reads better with a dark opening than a see-through one
            inner = f'<path d="{hole_front}" fill="{pal["interior"][2][0]}"/>' + inner
        if line:
            inner += f'<path d="{back}" fill="none" stroke="{ink}" stroke-width="1"/>'
        g.append(f'<g clip-path="url(#{cid})">{inner}</g>')
    for dc in pr.decals:
        if dc.end is not None and dc.end != tv:
            continue
        if not cap_mat:
            continue
        g.append(decal_flat(svg, ctx, pr, dc, tv, line, ink))
    if line:
        sw = 1.4
        seams = seam_paths(ctx, pr)
        strokes = [f'<path d="{sil}" fill="none" stroke="{ink}" stroke-width="{sw}" stroke-linejoin="round"/>']
        inner = list(seams)
        if cap_mat:
            inner.append(outline_d(ctx, pr, pr.rr, tv, a, b, close=False))
        if pr.hole:
            inner.append(hole_front)
        if inner:
            strokes.append(f'<path d="{"".join(inner)}" fill="none" stroke="{ink}" stroke-width="1" '
                           f'stroke-linecap="round" stroke-linejoin="round"/>')
        g += strokes
    else:
        g.append(rim_light(svg, sil, 0.16))
        g.append(f'<path d="{sil}" fill="none" stroke="#000" stroke-opacity="0.12" stroke-width="0.8" stroke-linejoin="round"/>')
    return "<g>" + "".join(g) + "</g>"


def decal_flat(svg, ctx, pr, dc, tv, line, ink):
    d = decal_path(ctx, pr, dc, tv)
    if line:
        if dc.role == "led":
            return f'<path d="{d}" fill="{ink}"/>'
        if dc.role in ("cone",):
            return f'<path d="{d}" fill="{ink}" fill-opacity="0.35" stroke="{ink}" stroke-width="1"/>'
        if dc.role == "dustcap":
            return f'<path d="{d}" fill="{ink}" fill-opacity="0.5" stroke="{ink}" stroke-width="0.8"/>'
        return f'<path d="{d}" fill="none" stroke="{ink}" stroke-width="0.8"/>'
    if dc.role == "control":
        return f'<path d="{d}" fill="#000" fill-opacity="0.07"/>'
    if dc.role == "button":
        return f'<path d="{d}" fill="#000" fill-opacity="0.12"/>'
    if dc.role == "led":
        return f'<path d="{d}" fill="#FFFFFF"/>'
    if dc.role == "cone":
        return f'<path d="{d}" fill="#2A2C30"/>' + \
            f'<path d="{d}" fill="none" stroke="#55585E" stroke-width="1.1"/>'
    if dc.role == "dustcap":
        return f'<path d="{d}" fill="#45484E"/>'
    return ""


def layout_meta(style, name):
    """Where the app can anchor state decorations, in viewBox units:
    the drawing's bounds and the floor ellipse under it."""
    cam = camera_for(style, name)
    ctx, parts, feet = fit(name, cam, frame_box(name))
    ctx.pts = []
    for ps in parts:
        for pr in ps:
            silhouette_d(ctx, pr)
    xs, ys = [p[0] for p in ctx.pts], [p[1] for p in ctx.pts]
    box = [round(min(xs), 1), round(min(ys), 1), round(max(xs), 1), round(max(ys), 1)]
    ctx.pts = []
    for ft in feet:
        footprint_d(ctx, ft)
    fx, fy = [p[0] for p in ctx.pts], [p[1] for p in ctx.pts]
    floor = [round((min(fx) + max(fx)) / 2, 1), round((min(fy) + max(fy)) / 2, 1),
             round((max(fx) - min(fx)) / 2, 1), round((max(fy) - min(fy)) / 2, 1)]
    return {"bounds": box, "floor": floor}


def main():
    import json
    out = sys.argv[1]
    styles = {"render": render_a, "flat": lambda n: render_flat(n, "flat"),
              "line": lambda n: render_flat(n, "line")}
    for st, fn in styles.items():
        os.makedirs(os.path.join(out, st), exist_ok=True)
        meta = {}
        for name in PRODUCTS:
            with open(os.path.join(out, st, name + ".svg"), "w") as f:
                f.write(fn(name))
            meta[name] = layout_meta(st, name)
        with open(os.path.join(out, st, "layout.json"), "w") as f:
            rows = [f'  "{k}": {json.dumps(v)}' for k, v in meta.items()]
            f.write("{\n" + ",\n".join(rows) + "\n}\n")


if __name__ == "__main__":
    main()
