"""Shooter arena kit (kits/arena.md, asset-tooling#593): modular clean-futuristic arena modules on one procedural atlas.

The environment-kit companion of the robot (``combat_robot.py``) and weapon (``shooter_weapons.py``) kits: their palette
and painters (taken as the declared Python input ``robot``), on the environment kits' module and collision conventions.

Every module is built in its glTF frame directly (metres, +Y up, front +Z, right-handed) and converted to Blender's
+Z-up axes once, when its mesh is made. Its **placement box** (the box Shooter's ``Block`` or ``Ramp`` describes) is the
scripts' ``MODULES`` table; no vertex leaves it, so modules placed on the grid meet face to face without gaps or
overlaps. The origin is the centre of the box's base, except for the walking surfaces laid on Shooter's floor plane
(``floor``, ``jump-pad``), whose origin is the centre of their top.

Surfaces are flat-shaded polygons on one atlas. A polygon's texture either **tiles** (its cell covers ``TILE[cell]``
metres; the polygon is clipped at the tile lines, which start at the module box's minimum corner, so neighbouring
modules continue each other) or is **fitted** (its extent fills the cell). Each primitive is a closed convex solid; a
detail (``detail=True``) is left out of ``lod1``.

``arguments`` are ``part`` (``arena.<name>``), ``variant`` (``default``, or ``broken`` for the destructible pieces) and
``level`` (0 full detail, 1 ``lod1``). No randomness: jagged break lines come from SHA-256 of fixed keys and the textures
from numpy's legacy ``RandomState`` through ``kit_common.py``.

In a live Blender: ``use_sources(runpy.run_path("combat_robot.py"), runpy.run_path("kit_common.py"))``, then
``build(part, collection, variant, level, location)``.
"""
import math

import bpy
import numpy as np
from mathutils import Vector

RECIPE = "shooter-arena-v2"
MATERIAL = "arena-metal"

PARTS = (
    "arena.floor", "arena.ceiling", "arena.wall", "arena.wall-half", "arena.wall-tall", "arena.wall-corner", "arena.wall-corner-tall",
    "arena.wall-tall-upper", "arena.wall-corner-tall-upper",
    "arena.doorway", "arena.door", "arena.cover-low", "arena.barrier", "arena.crate", "arena.platform", "arena.platform-half",
    "arena.ramp", "arena.ramp-tall", "arena.walkway", "arena.support", "arena.pillar", "arena.jump-pad", "arena.container",
    "arena.generator", "arena.pipes", "arena.hull-deck", "arena.hull-shoulder", "arena.hull-side", "arena.hull-rib", "arena.hull-mast",
    "arena.assembly-cradle", "arena.assembly-arm", "arena.conveyor", "arena.crane-head", "arena.railing",
    "arena.engine-nozzles", "arena.bridge-canopy", "arena.docking-clamp", "arena.hull-side-marked",
    "arena.station-energy", "arena.station-fuel", "arena.station-ammo",
    "arena.sign-sector-a", "arena.sign-sector-d", "arena.sign-logo", "arena.banner",
)
BROKEN = ("arena.door", "arena.cover-low", "arena.barrier", "arena.crate")

# The atlas: 2048 px in 512 px cells (4 x 4); three of them are split into four 256 px quarter cells for the flat paints.
# CELLS maps a cell to its top-left corner and edge in pixels. TILE is how many metres one cell covers on a tiling surface.
ATLAS_EDGE = 2048
CELL_PX = 512
QUARTER_PX = 256
GUTTER = 8


def _full(cx, cy):
    return (cx * CELL_PX, cy * CELL_PX, CELL_PX)


def _quarter(cx, cy, k):
    return (cx * CELL_PX + (k % 2) * QUARTER_PX, cy * CELL_PX + (k // 2) * QUARTER_PX, QUARTER_PX)


CELLS = {
    "panel": _full(0, 0), "panel-dark": _full(1, 0), "deck": _full(2, 0), "hull": _full(3, 0),
    "teal": _full(0, 1), "grate": _full(2, 1), "hull-dark": _full(3, 1),
    "gunmetal": _quarter(1, 1, 0), "steel": _quarter(1, 1, 1), "hazard": _quarter(1, 1, 2), "vent": _quarter(1, 1, 3),
    "glow": _quarter(0, 2, 0), "glow-warn": _quarter(0, 2, 1), "scorch": _quarter(0, 2, 2), "orange": _quarter(0, 2, 3),
    "pad": _full(1, 2), "container": _full(2, 2),
    "yellow": _quarter(3, 2, 0), "white": _quarter(3, 2, 1), "crate": _quarter(3, 2, 2), "glass": _quarter(3, 2, 3),
    "sign-a03": _full(0, 3), "sign-d17": _full(1, 3), "sign-logo": _full(2, 3), "banner": _full(3, 3),
}
FITTED = ("crate", "pad", "sign-a03", "sign-d17", "sign-logo", "banner")
TILE = {
    "panel": 2.0, "panel-dark": 2.0, "deck": 2.0, "hull": 4.0, "hull-dark": 4.0, "teal": 2.0, "gunmetal": 1.0, "steel": 1.0,
    "hazard": 1.0, "vent": 0.5, "grate": 1.0, "scorch": 0.5, "container": 2.0, "glow": 0.5, "glow-warn": 0.5,
    "orange": 1.0, "yellow": 1.0, "white": 1.0, "glass": 1.0,
}

# The palette (sRGB), after the owner's reference of 2026-12-13: a bright, saturated industrial look. Warm white panels
# over teal bands, deep navy frames, orange trims, yellow and navy hazard stripes, cyan light; blue-grey glossy decks.
WHITE = np.array((0.84, 0.84, 0.8))       # wall panels and hull plating: a warm white
TEAL = np.array((0.05, 0.42, 0.44))       # the lower wall bands, container sides and liveries
NAVY = np.array((0.13, 0.16, 0.22))       # frames, posts, caps' undersides: the structural colour
NAVY_DARK = np.array((0.09, 0.11, 0.15))  # plinths, sides, undersides
ORANGE = np.array((0.97, 0.42, 0.06))     # trims: wall caps, platform edges, door frames
YELLOW = np.array((0.98, 0.72, 0.06))     # hazard stripes, railings, cranes, crate corners
DECK = np.array((0.3, 0.34, 0.4))         # floors and platform tops: blue-grey, glossy
HULL = np.array((0.86, 0.86, 0.83))       # ship hull plating: white
HULL_DARK = np.array((0.16, 0.2, 0.27))   # the hull's under and inner faces: navy
CONTAINER = np.array((0.08, 0.36, 0.4))   # cargo containers: teal
GLOW = (0.2, 0.9, 1.0)                    # the robot kit's lens cyan, the arena's light strips
PAD_GLOW = (0.35, 1.0, 0.75)              # jump pads
WARN = (1.0, 0.55, 0.12)                  # status and warning lights
BEVEL = 0.018                             # the edge chamfer of every box at full detail (lod1 keeps sharp edges)
BEVEL_MIN = 0.08                          # boxes thinner than this (trims, rails, strips) keep sharp edges

R = {}  # combat_robot.py's namespace (palette and painters)
C = {}  # kit_common.py's helpers


def use_sources(robot, common):
    R.clear()
    R.update(robot)
    R["use_common"](common)
    C.clear()
    C.update({name: common[name] for name in common["NAMES"]})


# ---------------------------------------------------------------- atlas

def srgb(linear):
    c = np.clip(np.array(linear, dtype=float), 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def seams(x, y, count, width=0.006):
    """Recessed panel joints: the cell's own border and ``count`` - 1 lines between, both ways."""
    fx, fy = (x * count) % 1.0, (y * count) % 1.0
    d = np.minimum(np.minimum(fx, 1 - fx), np.minimum(fy, 1 - fy)) / count
    return 1 - R["smoothstep"](width * 0.5, width, d)


def mix(a, b, t):
    return a * (1 - t[..., None]) + b * t[..., None]


def paint_panel(base, seed, rivets=True, wear=0.35):
    """Satin-painted wall panels: recessed joints round the 2 m tile and across it at 1 m, steel corner fasteners."""
    def painter(n):
        x, y = R["grid"](n)
        c, h, r, m = R["painted"](base, n, seed, wear)
        seam = seams(x, y, 1, 0.006)
        mid = 1 - R["smoothstep"](0.003, 0.0055, np.abs(y - 0.5))  # the joint at mid height (1 m)
        dots = sum(R["disc"](x, y, px, py, 0.009) for px in (0.03, 0.97) for py in (0.03, 0.47, 0.53, 0.97)) if rivets else 0 * x
        c = c * (1 - 0.6 * seam[..., None]) * (1 - 0.5 * mid[..., None])
        c = c * (1 - dots[..., None]) + R["STEEL"][None, None] * 0.75 * dots[..., None]
        return c, h - seam * 0.9 - mid * 0.5 + dots * 0.4, r * 0.75, np.maximum(m, dots * 0.9), None, 3.0
    return painter


def paint_satin(base, seed, wear=0.3, rough=0.7):
    """A flat satin paint: the trims, railings and liveries."""
    def painter(n):
        c, h, r, m = R["painted"](base, n, seed, wear)
        return c, h, r * rough, m, None, 3.0
    return painter


def paint_deck(n):
    """Floor plate: blue-grey with a fine raised tread in alternating diagonal pairs, a joint every metre, and wet, glossier
    patches where the paint is smoother: the floors pick up the sky and the light strips."""
    x, y = R["grid"](n)
    c, h, r, m = R["painted"](DECK, n, 7101, 0.5)
    seam = seams(x, y, 2, 0.005)
    rows = 18
    gx, gy = x * rows, y * rows
    fx, fy = gx % 1.0, gy % 1.0
    flip = (np.floor(gx) + np.floor(gy)) % 2
    d = np.where(flip > 0.5, np.abs(fx - fy), np.abs(fx + fy - 1)) / np.sqrt(2)
    tread = (1 - R["smoothstep"](0.05, 0.08, d)) * R["box_mask"](fx, fy, 0.22, 0.78, 0.02)
    wet = R["smoothstep"](0.55, 0.72, R["noise"](7102, 2, 4, n))
    c = c * (1 + 0.18 * tread[..., None]) * (1 - 0.6 * seam[..., None]) * (1 - 0.18 * wet[..., None])
    rough = 0.34 - 0.24 * wet + 0.12 * tread
    return c, tread * 0.5 - seam, rough, 0.2 + 0.3 * tread, None, 3.0


def paint_hull(base, seed):
    """Hull plating: 1 m plates in rows that break joint, rivet lines along the joints, faint vertical grime streaks."""
    def painter(n):
        x, y = R["grid"](n)
        c, h, r, m = R["painted"](base, n, seed, 0.5)
        plates = 4
        row = np.floor(y * plates)
        sx = (x * plates / 2 + 0.5 * (row % 2)) % 1.0
        sy = (y * plates) % 1.0
        d = np.minimum(np.minimum(sx, 1 - sx), np.minimum(sy, 1 - sy)) / plates
        seam = 1 - R["smoothstep"](0.0012, 0.0025, d)
        line = (1 - R["smoothstep"](0.006, 0.009, d)) * (1 - seam)
        rivet = line * (1 - R["smoothstep"](0.18, 0.28, np.abs((x * plates * 8) % 1.0 - 0.5)))
        streak = R["smoothstep"](0.6, 0.9, R["noise"](seed + 5, 6, 3, n, (6, 0.4))) * 0.08
        c = c * (1 - 0.45 * seam[..., None]) * (1 - streak[..., None]) * (1 - 0.15 * rivet[..., None])
        return c, h - seam * 0.9 + rivet * 0.25, r * 0.7 + streak * 0.5, m, None, 3.0
    return painter


def paint_grate(n):
    """Ramp and walkway grip: transverse steel ribs, eight to the metre, between dark gaps."""
    x, y = R["grid"](n)
    rib = R["smoothstep"](0.25, 0.4, np.abs(((y * 8) % 1.0) - 0.5) * 2)
    c, h, r, m = R["painted"](np.array((0.3, 0.34, 0.4)), n, 7201, 0.5)
    c = c * (0.3 + 0.7 * rib[..., None])
    return c, rib * 0.8, r - 0.2 * rib, np.maximum(m, rib * 0.7), None, 5.0


def paint_glow(tint, seed):
    glow = srgb(tint)

    def painter(n):
        flicker = 0.94 + 0.06 * R["noise"](seed, 4, 2, n)
        g = glow[None, None] * flicker[..., None]
        return g * 0.6, np.zeros((n, n)), np.full((n, n), 0.25), np.zeros((n, n)), g, 0.5
    return painter


def paint_hazard(n):
    """Hazard stripes: yellow and navy at 45 degrees, four pairs to the metre."""
    x, y = R["grid"](n)
    stripe = R["smoothstep"](0.47, 0.53, ((x + y) * 4) % 1.0)
    c, h, r, m = R["painted"](YELLOW, n, 7211, 0.4)
    dark = R["painted"](NAVY_DARK, n, 7212, 0.3)[0]
    return mix(c, dark, stripe), h - stripe * 0.1, r * 0.7, m, None, 3.0


def paint_pad(n):
    """The jump pad's plate, fitted: a dark disc with two glowing rings and four inward chevrons."""
    x, y = R["grid"](n)
    c, h, r, m = R["painted"](NAVY_DARK, n, 7301, 0.6)
    rr = np.hypot(x - 0.5, y - 0.5)
    rings = (R["smoothstep"](0.37, 0.38, rr) * (1 - R["smoothstep"](0.405, 0.415, rr))
             + R["smoothstep"](0.2, 0.21, rr) * (1 - R["smoothstep"](0.225, 0.235, rr)))
    angle = np.arctan2(y - 0.5, x - 0.5)
    sector = np.abs(((angle / (np.pi / 2)) % 1.0) - 0.5)
    chevron = (np.abs(rr - 0.3 + sector * 0.12) < 0.02) * (sector < 0.22) * 1.0
    lit = np.clip(rings + chevron, 0, 1)
    hub = 1 - R["smoothstep"](0.09, 0.1, rr)
    frame = 1 - R["box_mask"](x, y, 0.04, 0.96)
    stripe = R["smoothstep"](0.48, 0.52, ((x + y) * 10) % 1.0) * frame
    glow = srgb(PAD_GLOW)
    c = c * (1 - lit[..., None]) + glow[None, None] * 0.7 * lit[..., None]
    c = c * (1 - 0.4 * hub[..., None])
    c = c * (1 - stripe[..., None]) + YELLOW[None, None] * stripe[..., None]
    g = glow[None, None] * lit[..., None]
    return c, lit * 0.3 - hub * 0.5 - frame * 0.2, r, m, g, 3.0


def paint_scorch(n):
    """A torn, blast-blackened edge: burnt metal with heat tint and a ragged dark core."""
    burn = R["noise"](7401, 8, 4, n)
    tint = R["noise"](7402, 3, 3, n)
    base = np.array((0.09, 0.085, 0.08))
    heat = np.array((0.32, 0.22, 0.28))
    c = base[None, None] * (0.7 + 0.6 * burn[..., None]) * (1 - tint[..., None] * 0.3) + heat[None, None] * 0.35 * (tint[..., None] ** 3)
    return c, burn * 1.2, 0.75 + 0.2 * burn, 0.4 * tint, None, 6.0


def paint_crate(n):
    """A crate face, fitted: a navy frame round a recessed teal-navy centre carrying a white cube mark."""
    x, y = R["grid"](n)
    c, h, r, m = R["painted"](np.array((0.16, 0.24, 0.3)), n, 7501, 0.5)
    inner = R["box_mask"](x, y, 0.1, 0.9)
    mark = cube_mark(x, y, 0.5, 0.5, 0.24, 0.035)
    c = c * (1 - 0.3 * inner[..., None])
    c = mix(c, WHITE[None, None] * np.ones_like(c), mark * 0.95)
    return c, -inner * 0.6 + mark * 0.2, r * 0.75, m, None, 4.0


def paint_container(n):
    """Corrugated container sides: vertical ribs every 25 cm (a 2 m tile), teal, a white cube mark at mid height."""
    x, y = R["grid"](n)
    c, h, r, m = R["painted"](CONTAINER, n, 7601, 0.6)
    wave = np.cos(x * 8 * 2 * np.pi)
    c = c * (0.88 + 0.12 * wave[..., None])
    return c, wave * 0.6, r * 0.75, m, None, 6.0


def paint_glass(n):
    """Dark blue window glass with a faint reflection band."""
    x, y = R["grid"](n)
    band = R["smoothstep"](0.55, 0.7, y) * (1 - R["smoothstep"](0.75, 0.9, y))
    c = mix(np.array((0.02, 0.05, 0.09))[None, None] * np.ones((n, n, 3)), np.array((0.15, 0.28, 0.38))[None, None] * np.ones((n, n, 3)), band * 0.6)
    return c, np.zeros((n, n)), np.full((n, n), 0.06), np.full((n, n), 0.1), None, 1.0


# -- stencil lettering for the signs ---------------------------------------------------------------
# Each glyph is polylines on a 4 x 6 grid (x right, y up); strokes are drawn with round ends, so the letters read as
# heavy stencil type. Only the characters the signs use.
GLYPHS = {
    "0": [[(1, 0), (3, 0), (4, 1), (4, 5), (3, 6), (1, 6), (0, 5), (0, 1), (1, 0)]],
    "1": [[(1, 5), (2, 6), (2, 0)], [(1, 0), (3, 0)]],
    "3": [[(0, 5), (1, 6), (3, 6), (4, 5), (4, 4), (3, 3), (1.5, 3)], [(3, 3), (4, 2), (4, 1), (3, 0), (1, 0), (0, 1)]],
    "7": [[(0, 6), (4, 6), (1.5, 0)]],
    "-": [[(0.6, 3), (3.4, 3)]],
    "A": [[(0, 0), (2, 6), (4, 0)], [(0.8, 2.2), (3.2, 2.2)]],
    "B": [[(0, 0), (0, 6), (3, 6), (4, 5), (4, 4), (3, 3), (0, 3)], [(3, 3), (4, 2), (4, 1), (3, 0), (0, 0)]],
    "C": [[(4, 6), (1, 6), (0, 5), (0, 1), (1, 0), (4, 0)]],
    "D": [[(0, 0), (0, 6), (3, 6), (4, 5), (4, 1), (3, 0), (0, 0)]],
    "E": [[(4, 6), (0, 6), (0, 0), (4, 0)], [(0, 3), (3, 3)]],
    "K": [[(0, 0), (0, 6)], [(4, 6), (0, 2.4)], [(1.4, 3.6), (4, 0)]],
    "L": [[(0, 6), (0, 0), (4, 0)]],
    "M": [[(0, 0), (0, 6), (2, 3), (4, 6), (4, 0)]],
    "O": [[(1, 0), (3, 0), (4, 1), (4, 5), (3, 6), (1, 6), (0, 5), (0, 1), (1, 0)]],
    "R": [[(0, 0), (0, 6), (3, 6), (4, 5), (4, 4), (3, 3), (0, 3)], [(2, 3), (4, 0)]],
    "S": [[(4, 5), (3, 6), (1, 6), (0, 5), (0, 4), (1, 3), (3, 3), (4, 2), (4, 1), (3, 0), (1, 0), (0, 1)]],
    "T": [[(0, 6), (4, 6)], [(2, 6), (2, 0)]],
    "W": [[(0, 6), (1, 0), (2, 3), (3, 0), (4, 6)]],
    "Y": [[(0, 6), (2, 3), (4, 6)], [(2, 3), (2, 0)]],
}


def segment_distance(x, y, ax, ay, bx, by):
    dx, dy = bx - ax, by - ay
    t = np.clip(((x - ax) * dx + (y - ay) * dy) / max(dx * dx + dy * dy, 1e-12), 0, 1)
    return np.hypot(x - ax - t * dx, y - ay - t * dy)


def strokes(x, y, lines, weight):
    """Coverage of polylines (cell units) drawn ``weight`` wide with round ends."""
    d = np.full(x.shape, 1e9)
    for line in lines:
        for (ax, ay), (bx, by) in zip(line, line[1:]):
            d = np.minimum(d, segment_distance(x, y, ax, ay, bx, by))
    soft = 0.0025
    return 1 - R["smoothstep"](weight / 2 - soft, weight / 2 + soft, d)


def text(x, y, string, left, base, height, weight=0.17, advance=1.5):
    """Stencil type: ``string`` with its baseline's left end at (left, base), ``height`` tall, in cell units."""
    s = height / 6
    lines = []
    for i, ch in enumerate(string):
        ox = left + i * 4 * s * advance
        lines += [[(ox + px * s, base + py * s) for px, py in line] for line in GLYPHS.get(ch, ())]
    return strokes(x, y, lines, weight * height)


def cube_mark(x, y, cx, cy, r, weight):
    """The works' mark: an isometric cube in outline, centred on (cx, cy) with corner radius ``r``."""
    corners = [(cx + r * math.cos(math.radians(90 + 60 * k)), cy + r * math.sin(math.radians(90 + 60 * k))) for k in range(7)]
    spokes = [[(cx, cy), corners[k]] for k in (0, 2, 4)]
    return strokes(x, y, [corners] + spokes, weight)


def chevrons(x, y, x0, x1, y0, y1, count):
    """``count`` slanted bars between x0 and x1, y0 and y1 (the hazard chevrons under a sector code)."""
    width = (x1 - x0) / count
    inside = (x >= x0) * (x <= x1) * (y >= y0) * (y <= y1)
    phase = ((x - x0 + (y - y0) * 0.6) / width) % 1.0
    return inside * R["smoothstep"](0.38, 0.42, phase) * (1 - R["smoothstep"](0.88, 0.92, phase))


def sign_plate(n, seed):
    """A sign's white plate: a navy border and corner bolts, the paint a little cleaner than the walls'."""
    x, y = R["grid"](n)
    c, h, r, m = R["painted"](WHITE, n, seed, 0.25)
    border = 1 - R["box_mask"](x, y, 0.025, 0.975, 0.002)
    bolts = sum(R["disc"](x, y, px, py, 0.012) for px in (0.05, 0.95) for py in (0.05, 0.95))
    c = mix(c, NAVY[None, None] * np.ones_like(c), border)
    c = mix(c, R["STEEL"][None, None] * np.ones_like(c), np.clip(bolts, 0, 1))
    return x, y, c, h - border * 0.3 + bolts * 0.4, r * 0.7, np.maximum(m, bolts * 0.9)


def paint_sector_code(code):
    """A sector sign, fitted to a 2 x 2 m plate: the code in navy stencil type over a row of orange chevrons."""
    def painter(n):
        x, y, c, h, r, m = sign_plate(n, 7701)
        height = 0.21
        width = (len(code) - 1) * 4 * (height / 6) * 1.4 + 4 * (height / 6)
        letters = text(x, y, code, 0.5 - width / 2, 0.46, height, 0.21, 1.4)
        bars = chevrons(x, y, 0.2, 0.8, 0.24, 0.33, 6)
        c = mix(c, NAVY[None, None] * np.ones_like(c), letters)
        c = mix(c, ORANGE[None, None] * np.ones_like(c), bars)
        return c, h - letters * 0.15, r, m, None, 3.0
    return painter


def paint_sign_logo(n):
    """The works' name board, fitted to a 2 x 1 m plate: the teal cube mark and two lines of navy type."""
    x, y, c, h, r, m = sign_plate(n, 7711)
    # The plate is 2 x 1 m on a square cell: x runs twice as fast as y in metres, so the type is drawn half as wide.
    sx = x * 2
    mark = cube_mark(sx, y, 0.3, 0.5, 0.2, 0.045)
    lines = text(sx, y, "ASSEMBLY WORKS", 0.6, 0.56, 0.1, 0.2, 1.45) + text(sx, y, "DRYDOCK SECTOR", 0.6, 0.34, 0.1, 0.2, 1.45)
    c = mix(c, TEAL[None, None] * np.ones_like(c), mark)
    c = mix(c, NAVY[None, None] * np.ones_like(c), np.clip(lines, 0, 1))
    return c, h - np.clip(lines, 0, 1) * 0.1, r, m, None, 3.0


def paint_banner(n):
    """A hanging banner, fitted to a 1 x 3 m cloth: teal, the white cube mark near the top and yellow bars at the foot."""
    x, y = R["grid"](n)
    c, h, r, m = R["painted"](TEAL, n, 7721, 0.2)
    sy = y * 3  # the cloth is three times as tall as wide
    mark = cube_mark(x, sy, 0.5, 2.35, 0.26, 0.06)
    hem = (np.abs(y - 0.985) < 0.015) + (y < 0.012)
    bars = chevrons(x, sy, 0.0, 1.0, 0.2, 0.7, 3)
    c = mix(c, WHITE[None, None] * np.ones_like(c), mark)
    c = mix(c, YELLOW[None, None] * np.ones_like(c), bars)
    c = mix(c, NAVY[None, None] * np.ones_like(c), np.clip(hem, 0, 1))
    return c, mark * 0.1, np.clip(r * 1.2, 0, 1), m * 0, None, 2.0


PAINTERS = {
    "panel": paint_panel(WHITE, 7001), "panel-dark": paint_panel(NAVY_DARK, 7011, rivets=False), "teal": paint_panel(TEAL, 7031),
    "deck": paint_deck, "hull": paint_hull(HULL, 7801), "hull-dark": paint_hull(HULL_DARK, 7811),
    "gunmetal": paint_satin(NAVY, 7021, 0.4, 0.8), "orange": paint_satin(ORANGE, 7041), "yellow": paint_satin(YELLOW, 7051),
    "white": paint_satin(WHITE, 7061), "hazard": paint_hazard, "grate": paint_grate, "glow": paint_glow(GLOW, 7901),
    "glow-warn": paint_glow(WARN, 7911), "pad": paint_pad, "scorch": paint_scorch, "crate": paint_crate,
    "container": paint_container, "glass": paint_glass,
    "sign-a03": paint_sector_code("A-03"), "sign-d17": paint_sector_code("D-17"), "sign-logo": paint_sign_logo, "banner": paint_banner,
    "steel": None, "vent": None,  # the robot kit's own painters (bound in painter)
}


def painter(name):
    if name == "steel":
        return R["paint_steel"]
    if name == "vent":
        return R["paint_vent"]
    return PAINTERS[name]


def paint_atlas():
    edge = ATLAS_EDGE
    colour = np.zeros((edge, edge, 3))
    normal = np.zeros((edge, edge, 3)) + np.array((0.5, 0.5, 1.0))
    orm = np.ones((edge, edge, 3))
    emissive = np.zeros((edge, edge, 3))
    for name, (x0, y0, size) in CELLS.items():
        n = size - 2 * GUTTER
        c, height, rough, metal, glow, strength = painter(name)(n)
        nm = C["normal_map"](height, strength * 0.3 * n / (CELL_PX - 2 * GUTTER))
        o = np.ones((n, n, 3))
        o[..., 1] = np.clip(rough, 0.04, 1)
        o[..., 2] = np.clip(metal, 0, 1)
        g = np.zeros((n, n, 3)) if glow is None else glow
        for target, pixels in ((colour, c), (normal, nm), (orm, o), (emissive, g)):
            target[y0:y0 + size, x0:x0 + size] = np.pad(pixels, ((GUTTER, GUTTER), (GUTTER, GUTTER), (0, 0)), mode="edge")
    return np.clip(colour, 0, 1), normal, orm, np.clip(emissive, 0, 1)


def atlas_material():
    """The kit's single opaque material; the atlas is painted once per Blender session."""
    existing = bpy.data.materials.get(MATERIAL)
    if existing is not None:
        return existing
    colour, normal, orm, emissive = paint_atlas()
    mat = bpy.data.materials.new(MATERIAL)
    mat.use_nodes = True
    tree = mat.node_tree
    bsdf = next(n for n in tree.nodes if n.type == "BSDF_PRINCIPLED")

    def texture(name, pixels, is_colour):
        node = tree.nodes.new("ShaderNodeTexImage")
        node.image = C["make_image"](name, pixels, is_colour)
        return node
    tree.links.new(texture(f"{MATERIAL}-colour", colour, True).outputs["Color"], bsdf.inputs["Base Color"])
    normal_node = tree.nodes.new("ShaderNodeNormalMap")
    tree.links.new(texture(f"{MATERIAL}-normal", normal, False).outputs["Color"], normal_node.inputs["Color"])
    tree.links.new(normal_node.outputs["Normal"], bsdf.inputs["Normal"])
    separate = tree.nodes.new("ShaderNodeSeparateColor")
    tree.links.new(texture(f"{MATERIAL}-orm", orm, False).outputs["Color"], separate.inputs["Color"])
    tree.links.new(separate.outputs["Green"], bsdf.inputs["Roughness"])
    tree.links.new(separate.outputs["Blue"], bsdf.inputs["Metallic"])
    tree.links.new(texture(f"{MATERIAL}-emissive", emissive, True).outputs["Color"], bsdf.inputs["Emission Color"])
    bsdf.inputs["Emission Strength"].default_value = 1.0
    return mat


def cell_uv(cell, u, v):
    """A cell-local (u, v) in [0, 1] (v up) as an atlas coordinate, inside the cell's gutter."""
    x0, y0, size = CELLS[cell]
    inner = size - 2 * GUTTER
    u, v = min(max(u, 0.0), 1.0), min(max(v, 0.0), 1.0)
    return ((x0 + GUTTER + u * inner) / ATLAS_EDGE, 1 - (y0 + GUTTER + (1 - v) * inner) / ATLAS_EDGE)


# ---------------------------------------------------------------- geometry

TILED, FIT = "tile", "fit"
UP = Vector((0, 1, 0))


def face_axes(normal):
    """In-plane axes (u, v) of a face in the glTF frame, u x v = normal: u horizontal (+X on a top face), v up the face."""
    if abs(normal.y) > 0.999:
        return Vector((1, 0, 0)), (Vector((0, 0, -1)) if normal.y > 0 else Vector((0, 0, 1)))
    u = UP.cross(normal).normalized()
    return u, normal.cross(u).normalized()


def clip(points, axis, c, keep_below):
    """Sutherland-Hodgman: the part of a convex polygon of (co, u, v) on one side of the line ``axis`` (1 u, 2 v) = c."""
    out = []
    for i, a in enumerate(points):
        b = points[(i + 1) % len(points)]
        ina = a[axis] <= c + 1e-9 if keep_below else a[axis] >= c - 1e-9
        inb = b[axis] <= c + 1e-9 if keep_below else b[axis] >= c - 1e-9
        if ina:
            out.append(a)
        if ina != inb:
            t = (c - a[axis]) / (b[axis] - a[axis])
            out.append((a[0].lerp(b[0], t), a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t))
    return out


def area(points):
    total = Vector((0, 0, 0))
    for i in range(1, len(points) - 1):
        total += (points[i][0] - points[0][0]).cross(points[i + 1][0] - points[0][0])
    return total.length / 2


class Module:
    """One module at one level: polygons gathered per node in the glTF frame, triangulated canonically when meshed."""

    def __init__(self, key, variant, level, box):
        self.key, self.variant, self.level = key, variant, level
        self.lo, self.hi = Vector(box[0]), Vector(box[1])
        self.tris = {}
        self.node = "body"

    def poly(self, points, cell, mode=TILED, detail=False, outward=None):
        """A convex planar polygon (glTF points); ``outward`` (a point inside the solid) fixes its winding."""
        if detail and self.level > 0:
            return
        pts = [Vector(p) for p in points]
        normal = (pts[1] - pts[0]).cross(pts[2] - pts[0])
        if outward is not None and normal.dot(pts[0] - Vector(outward)) < 0:
            pts.reverse()
            normal = -normal
        if normal.length < 1e-12:
            return
        normal.normalize()
        u_axis, v_axis = face_axes(normal)
        ring = [(p, p.dot(u_axis), p.dot(v_axis)) for p in pts]
        if mode == FIT:
            us, vs = [r[1] for r in ring], [r[2] for r in ring]
            u0, u1, v0, v1 = min(us), max(us), min(vs), max(vs)
            self.emit(ring, cell, lambda u, v: ((u - u0) / max(u1 - u0, 1e-9), (v - v0) / max(v1 - v0, 1e-9)))
            return
        tile = TILE[cell]
        ua, va = self.lo.dot(u_axis), self.lo.dot(v_axis)
        # The module's minimum corner starts the tile lines; an axis that runs backwards counts from the maximum.
        if u_axis.x + u_axis.y + u_axis.z < 0:
            ua = self.hi.dot(u_axis)
        if v_axis.x + v_axis.y + v_axis.z < 0:
            va = self.hi.dot(v_axis)
        pieces = [[(p, (u - ua) / tile, (v - va) / tile) for p, u, v in ring]]
        for axis in (1, 2):
            split = []
            for piece in pieces:
                lo_k = math.floor(min(p[axis] for p in piece) + 1e-6)
                hi_k = math.ceil(max(p[axis] for p in piece) - 1e-6)
                rest = piece
                for k in range(lo_k + 1, hi_k):
                    below = clip(rest, axis, k, True)
                    rest = clip(rest, axis, k, False)
                    if len(below) >= 3:
                        split.append(below)
                if len(rest) >= 3:
                    split.append(rest)
            pieces = split
        for piece in pieces:
            cu = math.floor(sum(p[1] for p in piece) / len(piece))
            cv = math.floor(sum(p[2] for p in piece) / len(piece))
            self.emit(piece, cell, lambda u, v, cu=cu, cv=cv: (u - cu, v - cv))

    def emit(self, ring, cell, local):
        if len(ring) < 3 or area(ring) < 1e-10:
            return
        corners = [(p, cell_uv(cell, *local(u, v))) for p, u, v in ring]
        for i in range(1, len(corners) - 1):
            tri = (corners[0], corners[i], corners[i + 1])
            if (tri[1][0] - tri[0][0]).cross(tri[2][0] - tri[0][0]).length < 1e-10:
                continue
            self.tris.setdefault(self.node, []).append(tri)

    # -- solids ---------------------------------------------------------

    def box(self, lo, hi, cell, sides=None, mode=TILED, detail=False, skip=(), bevel=None):
        """An axis-aligned box; ``sides`` maps a face (``+x``, ``-x``, ``+y``, ``-y``, ``+z``, ``-z``) to another cell.
        At full detail its edges are chamfered by ``bevel`` (default ``BEVEL``, at most a quarter of its thinnest side) where
        both faces are drawn, so hard edges catch the light; details and ``lod1`` keep sharp edges."""
        if detail and self.level > 0:
            return
        lo, hi = Vector(lo), Vector(hi)
        b = BEVEL if bevel is None else bevel
        thinnest = min(hi[k] - lo[k] for k in range(3))
        b = min(b, 0.25 * thinnest)
        if self.level == 0 and not detail and b >= 0.004 and thinnest >= BEVEL_MIN:
            self.bevelled(lo, hi, cell, sides or {}, mode, skip, b)
            return
        centre = (lo + hi) / 2
        sides = sides or {}
        for axis in range(3):
            a1, a2 = [i for i in range(3) if i != axis]
            for sign, value in (("-", lo[axis]), ("+", hi[axis])):
                face = f"{sign}{'xyz'[axis]}"
                if face in skip:
                    continue
                pts = []
                for d1, d2 in ((0, 0), (1, 0), (1, 1), (0, 1)):
                    p = [0.0, 0.0, 0.0]
                    p[axis] = value
                    p[a1] = (lo, hi)[d1][a1]
                    p[a2] = (lo, hi)[d2][a2]
                    pts.append(p)
                face_cell = sides.get(face, cell)
                self.poly(pts, face_cell, FIT if face_cell in FITTED else mode, detail, outward=centre)

    def bevelled(self, lo, hi, cell, sides, mode, skip, b):
        """A box with its edges chamfered by ``b``: the faces inset, a strip along each edge between two drawn faces and a
        triangle at each corner of three. An edge next to a skipped face stays sharp, so the box still meets its neighbour."""
        centre = (lo + hi) / 2
        name = lambda axis, sign: f"{'-' if sign < 0 else '+'}{'xyz'[axis]}"
        drawn = [(axis, sign) for axis in range(3) for sign in (-1, 1) if name(axis, sign) not in skip]
        present = set(drawn)

        def plane(axis, sign):
            return lo[axis] if sign < 0 else hi[axis]

        def limit(axis, sign):
            inset = b if (axis, sign) in present else 0.0
            return lo[axis] + inset if sign < 0 else hi[axis] - inset

        def point(values):
            return tuple(values[k] for k in range(3))

        def face_cell(axis, sign):
            c = sides.get(name(axis, sign), cell)
            return c

        for axis, sign in drawn:
            a1, a2 = [k for k in range(3) if k != axis]
            pts = []
            for s1, s2 in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
                v = {axis: plane(axis, sign), a1: limit(a1, s1), a2: limit(a2, s2)}
                pts.append(point(v))
            c = face_cell(axis, sign)
            self.poly(pts, c, FIT if c in FITTED else mode, False, outward=centre)
        for i, (ax1, s1) in enumerate(drawn):
            for ax2, s2 in drawn[i + 1:]:
                if ax1 == ax2:
                    continue
                k = 3 - ax1 - ax2
                pts = []
                for t in (-1, 1):
                    pts.append(point({ax1: plane(ax1, s1), ax2: limit(ax2, s2), k: limit(k, t)}))
                for t in (1, -1):
                    pts.append(point({ax1: limit(ax1, s1), ax2: plane(ax2, s2), k: limit(k, t)}))
                c1, c2 = face_cell(ax1, s1), face_cell(ax2, s2)
                c = c1 if c1 == cell else c2 if c2 == cell else c1
                self.poly(pts, "gunmetal" if c in FITTED else c, mode, False, outward=centre)
        for sx in (-1, 1):
            for sy in (-1, 1):
                for sz in (-1, 1):
                    signs = (sx, sy, sz)
                    if all((k, signs[k]) in present for k in range(3)):
                        pts = [point({k: plane(k, signs[k]) if k == j else limit(k, signs[k]) for k in range(3)}) for j in range(3)]
                        self.poly(pts, "gunmetal" if cell in FITTED else cell, mode, False, outward=centre)

    def prism(self, axis, profile, start, end, cell, caps=None, sides=None, detail=False):
        """A convex profile extruded along ``axis`` ('x': profile in (z, y); 'z': profile in (x, y)) from start to end.
        ``sides`` maps a profile edge index (edge i runs from point i to i + 1) to another cell."""
        def point(a, b, t):
            return (t, b, a) if axis == "x" else (a, b, t)
        sides = sides or {}
        n = len(profile)
        ca = sum(p[0] for p in profile) / n
        cb = sum(p[1] for p in profile) / n
        centre = point(ca, cb, (start + end) / 2)
        for i in range(n):
            (a0, b0), (a1, b1) = profile[i], profile[(i + 1) % n]
            self.poly([point(a0, b0, start), point(a1, b1, start), point(a1, b1, end), point(a0, b0, end)], sides.get(i, cell), TILED, detail, outward=centre)
        for t in (start, end):
            self.poly([point(a, b, t) for a, b in profile], caps or cell, TILED, detail, outward=centre)

    def cylinder(self, centre, axis, radius, length, sides, cell, cap=None, detail=False):
        """A capped cylinder along a principal ``axis`` ('x', 'y' or 'z') starting at ``centre``."""
        k = "xyz".index(axis)
        a1, a2 = [i for i in range(3) if i != k]
        ring0, ring1 = [], []
        for s in range(sides):
            t = 2 * math.pi * (s + 0.5) / sides
            p = list(centre)
            p[a1] += math.cos(t) * radius
            p[a2] += math.sin(t) * radius
            ring0.append(tuple(p))
            q = list(p)
            q[k] += length
            ring1.append(tuple(q))
        mid = list(centre)
        mid[k] += length / 2
        for s in range(sides):
            self.poly([ring0[s], ring0[(s + 1) % sides], ring1[(s + 1) % sides], ring1[s]], cell, TILED, detail, outward=mid)
        self.poly(ring0, cap or cell, TILED, detail, outward=mid)
        self.poly(ring1, cap or cell, TILED, detail, outward=mid)

    def jagged(self, x0, x1, z0, z1, y0, lo, hi, cell, seed, width=0.1, top=True, detail=False):
        """A broken edge along x: columns ``width`` wide from y0 up (top) or down to a ragged line between lo and hi."""
        count = max(1, round((x1 - x0) / width))
        step = (x1 - x0) / count
        for i in range(count):
            h = lo + (hi - lo) * C["rnd"](self.key, seed, i)
            a, b = x0 + i * step, x0 + (i + 1) * step
            if top:
                self.box((a, y0, z0), (b, h, z1), cell, {"+y": "scorch"})
            else:
                self.box((a, h, z0), (b, y0, z1), cell, {"-y": "scorch"})

    # -- output ---------------------------------------------------------

    def meshes(self, collection):
        """One flat-shaded mesh object per node, rebuilt canonically: each triangle from its smallest corner, sorted."""
        out = []
        for node in sorted(self.tris):
            tris = []
            for tri in self.tris[node]:
                corners = [(tuple(round(c, 6) + 0.0 for c in (p.x, -p.z, p.y)), tuple(round(c, 6) + 0.0 for c in uv)) for p, uv in tri]
                k = corners.index(min(corners))
                if len({co for co, _ in corners}) == 3:
                    tris.append(tuple(corners[k:] + corners[:k]))
            tris.sort()
            points, faces, uvs = {}, [], []
            for tri in tris:
                faces.append([points.setdefault(co, len(points)) for co, _ in tri])
                uvs.extend(t for _, t in tri)
            data = bpy.data.meshes.new(node)
            data.from_pydata(list(points), [], faces)
            data.uv_layers.new(name="UVMap")
            data.uv_layers[0].data.foreach_set("uv", np.array(uvs, dtype=np.float32).ravel())
            data.polygons.foreach_set("use_smooth", np.zeros(len(faces), dtype=bool))
            data.update()
            data.materials.append(atlas_material())
            obj = bpy.data.objects.new(node if len(self.tris) > 1 else self.key, data)
            collection.objects.link(obj)
            out.append(obj)
        return out


# ---------------------------------------------------------------- modules
# Each builder draws inside its placement box (MODULES), in the glTF frame.

T = 0.3     # half the wall thickness (0.6 m, Shooter's inner walls)
FIELD = 0.26  # the recessed panel field's face
PLINTH = 0.2   # the navy plinth under the teal band
BAND = 1.2     # the teal band's top, and the navy rail between it and the white panels
RAIL = 0.1
CAP = 0.3
POST = 0.08    # half an end post: two neighbours make one 16 cm post


def wall_run(m, x0, x1, y0, y1, ends=(True, True), cap=True, plinth=True, light=True):
    """A stretch of wall from x0 to x1 and y0 to y1, after the owner's reference: a navy plinth, a teal band to 1.2 m
    under a proud navy rail, warm white panels above, a chunky orange cap with short cyan lights tucked under it, and
    navy end posts (half a post at each module edge, so two neighbours make one) with orange brackets."""
    ground = plinth and y0 == 0
    yb = y0 + (PLINTH if ground else 0)
    yt = y1 - (CAP if cap else 0)
    trims = {"+x": "gunmetal", "-x": "gunmetal", "+y": "gunmetal", "-y": "gunmetal"}
    if ground and yt > BAND + RAIL:
        m.box((x0, yb, -FIELD), (x1, BAND, FIELD), "teal", trims)
        m.box((x0, BAND, -FIELD - 0.02), (x1, BAND + RAIL, FIELD + 0.02), "gunmetal")
        m.box((x0, BAND + RAIL, -FIELD), (x1, yt, FIELD), "panel", trims)
    else:
        m.box((x0, yb, -FIELD), (x1, yt, FIELD), "panel", trims)
    if yb > y0:
        m.box((x0, y0, -T), (x1, yb, T), "panel-dark", {"+y": "gunmetal"})
    if cap:
        m.box((x0, yt, -T), (x1, yt + 0.06, T), "gunmetal")
        m.box((x0, yt + 0.06, -T), (x1, y1, T), "orange")
    for x, ok in ((x0, ends[0]), (x1, ends[1])):
        if not ok:
            continue
        a, b = (x, x + POST) if x == x0 else (x - POST, x)
        for z0, z1 in ((FIELD, T), (-T, -FIELD)):
            if ground and yt > 2.8:  # an orange bracket band on the post at head height
                m.box((a, yb, z0), (b, 2.4, z1), "gunmetal", skip=("-y",))
                m.box((a, 2.4, z0), (b, 2.6, z1), "orange")
                m.box((a, 2.6, z0), (b, yt, z1), "gunmetal", skip=("+y",))
            else:
                m.box((a, yb, z0), (b, yt, z1), "gunmetal", skip=("-y", "+y"))
    if light and yt - yb > 2.5:
        inner0, inner1 = x0 + (POST if ends[0] else 0), x1 - (POST if ends[1] else 0)
        mid, half = (inner0 + inner1) / 2, min(0.6, (inner1 - inner0) / 2 - 0.1)
        for z0, z1 in ((FIELD, FIELD + 0.02), (-FIELD - 0.02, -FIELD)):
            m.box((mid - half, yt - 0.12, z0), (mid + half, yt - 0.04, z1), "glow", detail=True)


def wall(width, height, upper=False):
    """A wall module; ``upper`` builds the upper course of a stacked wall: no plinth or teal band, white to the cap."""
    def build(m):
        wall_run(m, -width / 2, width / 2, 0, height, plinth=not upper)
    return build


def corner(height, upper=False):
    """A corner, end or junction post: navy, a hazard-striped foot, the orange cap and a cyan light up each face; on an
    upper course (``upper``) no plinth or hazard foot."""
    def build(m):
        foot = 0 if upper else PLINTH
        m.box((-0.28, foot, -0.28), (0.28, height - CAP, 0.28), "panel-dark", skip=("-y",) if upper else ())
        if not upper:
            m.box((-T, 0, -T), (T, PLINTH, T), "panel-dark", {"+y": "gunmetal"})
        m.box((-T, height - CAP, -T), (T, height - CAP + 0.06, T), "gunmetal")
        m.box((-T, height - CAP + 0.06, -T), (T, height, T), "orange")
        for sx in (-1, 1):
            for sz in (-1, 1):
                m.box((min(sx * 0.3, sx * 0.22), foot, min(sz * 0.3, sz * 0.22)), (max(sx * 0.3, sx * 0.22), height - CAP, max(sz * 0.3, sz * 0.22)), "gunmetal", skip=("-y", "+y"))
        for sz in (-1, 1):
            if not upper:
                m.box((-0.22, PLINTH, min(sz * 0.28, sz * 0.3)), (0.22, 0.9, max(sz * 0.28, sz * 0.3)), "hazard", detail=True)
                m.box((min(sz * 0.28, sz * 0.3), PLINTH, -0.22), (max(sz * 0.28, sz * 0.3), 0.9, 0.22), "hazard", detail=True)
            m.box((-0.06, 0.5 if upper else 1.3, min(sz * 0.28, sz * 0.3)), (0.06, height - CAP - 0.4, max(sz * 0.28, sz * 0.3)), "glow", detail=True)
    return build


DOOR_W, DOOR_H = 2.0, 3.0


def doorway(m):
    wall_run(m, -2, -DOOR_W / 2, 0, 4, ends=(True, False))
    wall_run(m, DOOR_W / 2, 2, 0, 4, ends=(False, True))
    # The lintel over the opening: panel field and cap, no plinth.
    wall_run(m, -DOOR_W / 2, DOOR_W / 2, DOOR_H, 4, ends=(False, False), plinth=False, light=False)
    # A gunmetal frame on both faces round the opening and a light over it.
    for z0, z1 in ((FIELD, T), (-T, -FIELD)):
        m.box((-DOOR_W / 2 - 0.16, PLINTH, z0), (-DOOR_W / 2, DOOR_H, z1), "gunmetal")
        m.box((DOOR_W / 2, PLINTH, z0), (DOOR_W / 2 + 0.16, DOOR_H, z1), "gunmetal")
        m.box((-DOOR_W / 2 - 0.16, DOOR_H, z0), (DOOR_W / 2 + 0.16, DOOR_H + 0.16, z1), "orange")
        m.box((-0.5, DOOR_H + 0.22, z0), (0.5, DOOR_H + 0.28, z1), "glow", detail=True)


def door(m):
    """Two sliding leaves (nodes ``leaf-left`` and ``leaf-right``) that close the doorway's opening, each lapping 5 cm into
    its jamb and the lintel. Broken: a blast hole across the meeting seam, its torn edges scorched."""
    for name, side in (("leaf-left", -1), ("leaf-right", 1)):
        m.node = name
        outer, inner = side * 1.05, 0.0
        x0, x1 = min(outer, inner), max(outer, inner)
        if m.variant == "default":
            m.box((x0, 0, -0.05), (x1, 3.05, 0.05), "teal", {"+x": "gunmetal", "-x": "gunmetal", "+y": "gunmetal", "-y": "gunmetal"})
            seam_x = (inner + side * 0.12, inner)
            for z0, z1 in ((0.05, 0.07), (-0.07, -0.05)):
                m.box((min(seam_x), 0.35, z0), (max(seam_x), 3.05, z1), "gunmetal")
                m.box((x0, 0, z0), (x1, 0.35, z1), "hazard")
                m.box((min(outer, outer - side * 0.25), 0.35, z0), (max(outer, outer - side * 0.25), 3.05, z1), "gunmetal", detail=True)
                m.box((min(side * 0.12, side * 0.75) + inner, 1.45, z0), (max(side * 0.12, side * 0.75) + inner, 1.52, z1), "glow", detail=True)
        else:
            # The outer strip stands; below and above the hole the leaf ends in a ragged line.
            strip = (min(outer, side * 0.56), max(outer, side * 0.56))
            m.box((strip[0], 0, -0.05), (strip[1], 3.05, 0.05), "teal", {"+x": "gunmetal", "-x": "gunmetal", "+y": "gunmetal", "-y": "gunmetal"})
            hole = (min(side * 0.56, inner), max(side * 0.56, inner))
            m.jagged(hole[0], hole[1], -0.05, 0.05, 0, 0.8, 1.0, "teal", f"{name}.lower")
            m.jagged(hole[0], hole[1], -0.05, 0.05, 3.05, 2.25, 2.4, "teal", f"{name}.upper", top=False)
            for z0, z1 in ((0.05, 0.07), (-0.07, -0.05)):
                m.box((strip[0], 0, z0), (strip[1], 0.35, z1), "hazard")
                m.box((hole[0], 0, z0), (hole[1], 0.35, z1), "hazard")
                m.box((min(outer, outer - side * 0.25), 0.35, z0), (max(outer, outer - side * 0.25), 3.05, z1), "gunmetal", detail=True)
    m.node = "body"


def cover(height, broken_low, broken_high, stub, seed, body_cell="panel"):
    """A free-standing barrier with a chamfered top, a graphite base band, a hazard edge and small warning lights.
    Broken: a stub stands at one end; the rest is torn down to a ragged line."""
    chamfer = 0.25

    def body(m, x0, x1, y1, flat=False):
        top = y1 if flat else y1 - chamfer
        profile = [(-0.28, 0.15), (0.28, 0.15), (0.28, top), (0.14, y1), (-0.14, y1), (-0.28, top)] if not flat else [(-0.28, 0.15), (0.28, 0.15), (0.28, y1), (-0.28, y1)]
        m.prism("x", profile, x0, x1, body_cell, caps="gunmetal", sides={3: "orange"} if not flat else {2: "scorch"})

    def build(m):
        m.box((-1, 0, -T), (1, 0.15, T), "panel-dark", {"+y": "gunmetal"})
        if m.variant == "default":
            body(m, -0.97, 0.97, height)
            for x0, x1 in ((-1, -0.97), (0.97, 1)):
                m.prism("x", [(-T, 0.15), (T, 0.15), (T, height - chamfer), (0.15, height), (-0.15, height), (-T, height - chamfer)], x0, x1, "gunmetal")
            for z0, z1 in ((0.28, 0.295), (-0.295, -0.28)):
                m.box((-0.8, 0.15, z0), (0.8, 0.27, z1), "hazard", detail=True)
                for x in (-0.6, 0.6):
                    m.box((x - 0.08, height - chamfer - 0.12, z0), (x + 0.08, height - chamfer - 0.08, z1), "glow-warn", detail=True)
        else:
            s0, s1 = (-1, stub) if stub < 0 else (stub, 1)
            body(m, s0 + (0.03 if s0 == -1 else 0), s1 - (0.03 if s1 == 1 else 0), height)
            for x0, x1 in (((-1, -0.97),) if s0 == -1 else ((0.97, 1),)):
                m.prism("x", [(-T, 0.15), (T, 0.15), (T, height - chamfer), (0.15, height), (-0.15, height), (-T, height - chamfer)], x0, x1, "gunmetal")
            r0, r1 = (stub, 0.97) if stub < 0 else (-0.97, stub)
            m.jagged(r0, r1, -0.28, 0.28, 0.15, broken_low, broken_high, body_cell, seed)
            for z0, z1 in ((0.28, 0.295), (-0.295, -0.28)):
                m.box((-0.8, 0.15, z0), (0.8, 0.27, z1), "hazard", detail=True)
    return build


def crate(m):
    """An 80 cm cargo crate: fitted faces in a gunmetal edge frame. Broken: the lid gone, the sides torn to a ragged rim."""
    e = 0.06
    if m.variant == "default":
        m.box((-0.38, 0.02, -0.38), (0.38, 0.78, 0.38), "crate")
        for a in range(3):
            for s1 in (-1, 1):
                for s2 in (-1, 1):
                    lo, hi = [0.0] * 3, [0.0] * 3
                    o1, o2 = [i for i in range(3) if i != a]
                    lo[a], hi[a] = -0.4, 0.4
                    lo[o1], hi[o1] = sorted((s1 * 0.4, s1 * (0.4 - e)))
                    lo[o2], hi[o2] = sorted((s2 * 0.4, s2 * (0.4 - e)))
                    lo[1] += 0.4
                    hi[1] += 0.4
                    m.box(lo, hi, "yellow")
        return
    m.box((-0.38, 0.02, -0.38), (0.38, 0.06, 0.38), "crate")
    for sx in (-1, 1):
        for sz in (-1, 1):
            m.box((min(sx * 0.4, sx * (0.4 - e)), 0, min(sz * 0.4, sz * (0.4 - e))), (max(sx * 0.4, sx * (0.4 - e)), 0.46 + 0.1 * C["rnd"]("crate", sx, sz), max(sz * 0.4, sz * (0.4 - e))), "gunmetal", {"+y": "scorch"})
    m.box((-0.4, 0, -0.4), (0.4, e, 0.4), "gunmetal", skip=("+y",))
    for k, (x0, x1, z0, z1) in enumerate(((-0.34, 0.34, 0.34, 0.38), (-0.34, 0.34, -0.38, -0.34))):
        m.jagged(x0, x1, z0, z1, e, 0.46, 0.6, "crate", f"side-{k}", width=0.085)
    for k, x in enumerate((0.34, -0.38)):
        for i in range(8):
            z0 = -0.34 + i * 0.085
            h = 0.46 + 0.14 * C["rnd"]("crate", "end", k, i)
            m.box((x, e, z0), (x + 0.04, h, z0 + 0.085), "crate", {"+y": "scorch"})


def platform(height):
    def build(m):
        m.box((-0.97, 0.15, -0.97), (0.97, height, 0.97), "panel-dark", {"+y": "deck"}, skip=("-y",))
        m.box((-1, 0, -1), (1, 0.15, 1), "gunmetal", skip=("-y",))
        for x0, x1, z0, z1 in ((-1, 1, 0.97, 1), (-1, 1, -1, -0.97), (0.97, 1, -0.97, 0.97), (-1, -0.97, -0.97, 0.97)):
            m.box((x0, height - 0.12, z0), (x1, height, z1), "orange", skip=("-y",))
        for x0, x1, z0, z1 in ((-0.6, 0.6, 0.97, 0.985), (-0.6, 0.6, -0.985, -0.97), (0.97, 0.985, -0.6, 0.6), (-0.985, -0.97, -0.6, 0.6)):
            m.box((x0, height - 0.2, z0), (x1, height - 0.16, z1), "glow", detail=True)
    return build


def ramp(rise, run):
    """A 1:4 (14 degree) ramp two metres wide rising toward -Z: a grip deck, gunmetal kerbs flush with it and graphite sides."""
    def build(m):
        h = run / 2
        m.prism("x", [(h, 0), (-h, rise), (-h, 0)], -0.97, 0.97, "panel-dark", sides={0: "grate"})
        for x0, x1 in ((-1, -0.97), (0.97, 1)):
            m.prism("x", [(h, 0), (-h, rise), (-h, 0)], x0, x1, "hazard", caps="gunmetal", sides={1: "gunmetal", 2: "gunmetal"})
        # Guide lights along both sides, just under the deck line.
        slope = rise / run
        for i in range(int(run // 2)):
            z = h - 1 - 2 * i
            y = (h - z) * slope
            for x0, x1 in ((-0.997, -0.97), (0.97, 0.997)):
                m.box((x0, max(y - 0.22, 0.02), z - 0.15), (x1, max(y - 0.16, 0.06), z + 0.15), "glow", detail=True)
    return build


def walkway(m):
    m.box((-1, 0.02, -1.92), (1, 0.4, 1.92), "panel-dark", {"+y": "grate"})
    for z0, z1, zl0, zl1 in ((1.92, 1.985, 1.985, 2.0), (-1.985, -1.92, -2.0, -1.985)):
        m.box((-1, 0, z0), (1, 0.4, z1), "gunmetal")
        m.box((-1, 0.17, zl0), (1, 0.23, zl1), "glow", detail=True)
    m.box((-0.15, 0, -1.92), (0.15, 0.02, 1.92), "gunmetal", detail=True)


def support(m):
    m.box((-0.3, 0.3, -0.3), (0.3, 2.2, 0.3), "panel-dark", skip=("-y", "+y"))
    m.box((-0.5, 0, -0.5), (0.5, 0.3, 0.5), "gunmetal", skip=("-y",))
    m.prism("x", [(-0.3, 2.2), (0.3, 2.2), (0.5, 2.45), (0.5, 2.6), (-0.5, 2.6), (-0.5, 2.45)], -0.5, 0.5, "gunmetal")
    for sx in (-1, 1):
        m.box((min(sx * 0.3, sx * 0.32), 0.6, -0.06), (max(sx * 0.3, sx * 0.32), 1.9, 0.06), "glow", detail=True)


def pillar(m):
    m.box((-0.45, 0.4, -0.45), (0.45, 3.7, 0.45), "panel-dark", skip=("-y", "+y"))
    m.box((-0.6, 0, -0.6), (0.6, 0.4, 0.6), "gunmetal", skip=("-y",))
    m.box((-0.6, 3.7, -0.6), (0.6, 4.0, 0.6), "orange")
    for sx in (-1, 1):
        for sz in (-1, 1):
            m.box((min(sx * 0.45, sx * 0.6), 0.4, min(sz * 0.45, sz * 0.6)), (max(sx * 0.45, sx * 0.6), 3.7, max(sz * 0.45, sz * 0.6)), "gunmetal", skip=("-y", "+y"))
    for axis, s in (("x", -1), ("x", 1), ("z", -1), ("z", 1)):
        if axis == "x":
            m.box((min(s * 0.45, s * 0.465), 0.8, -0.05), (max(s * 0.45, s * 0.465), 3.3, 0.05), "glow", detail=True)
        else:
            m.box((-0.05, 0.8, min(s * 0.45, s * 0.465)), (0.05, 3.3, max(s * 0.45, s * 0.465)), "glow", detail=True)


def jump_pad(m):
    """A 1.6 m plate flush with the floor (its top 2 cm up, its body sunk 5 cm): a gunmetal frame round the glowing pad."""
    m.box((-0.72, -0.05, -0.72), (0.72, 0.015, 0.72), "pad", skip=("-y",))
    for x0, x1, z0, z1 in ((-0.8, 0.8, 0.72, 0.8), (-0.8, 0.8, -0.8, -0.72), (0.72, 0.8, -0.72, 0.72), (-0.8, -0.72, -0.72, 0.72)):
        m.box((x0, -0.05, z0), (x1, 0.02, z1), "gunmetal", skip=("-y",))


def container(m):
    """An 8 x 3 m cargo container, 2 m high: corrugated sides between gunmetal corner posts and rails, hazard-striped doors."""
    m.box((-3.85, 0.1, -1.4), (3.85, 1.88, 1.4), "container", {"+x": "panel-dark", "-x": "panel-dark", "+y": "deck"}, skip=("-y",))
    for sx in (-1, 1):
        for sz in (-1, 1):
            m.box((min(sx * 3.85, sx * 4), 0, min(sz * 1.35, sz * 1.5)), (max(sx * 3.85, sx * 4), 2, max(sz * 1.35, sz * 1.5)), "gunmetal", skip=("-y",))
    for sz in (-1, 1):
        m.box((-3.85, 0, min(sz * 1.4, sz * 1.5)), (3.85, 0.14, max(sz * 1.4, sz * 1.5)), "gunmetal", skip=("-y",))
        m.box((-3.85, 1.88, min(sz * 1.35, sz * 1.5)), (3.85, 2, max(sz * 1.35, sz * 1.5)), "gunmetal")
    for sx in (-1, 1):
        m.box((min(sx * 3.85, sx * 4), 1.88, -1.35), (max(sx * 3.85, sx * 4), 2, 1.35), "gunmetal")
        m.box((min(sx * 3.85, sx * 3.9), 0.1, -0.02), (max(sx * 3.85, sx * 3.9), 1.88, 0.02), "gunmetal", detail=True)
        m.box((min(sx * 3.85, sx * 3.88), 0.2, -1.3), (max(sx * 3.85, sx * 3.88), 0.45, 1.3), "hazard", detail=True)
    m.box((-1.2, 1.4, 1.4), (1.2, 1.6, 1.43), "steel", detail=True)
    m.box((-1.2, 1.4, -1.43), (1.2, 1.6, -1.4), "steel", detail=True)


def generator(m):
    """A power unit on a skid: a panelled housing with vents, a cylindrical drum on top, pipes and status lights."""
    m.box((-1, 0, -0.6), (1, 0.15, 0.6), "gunmetal", skip=("-y",))
    m.box((-0.9, 0.15, -0.5), (0.9, 1.15, 0.5), "teal", {"+y": "gunmetal"})
    m.cylinder((-0.85, 1.2, 0), "x", 0.36, 1.7, 16, "steel", cap="gunmetal")
    for x in (-0.6, 0.6):
        m.box((x - 0.12, 1.15, -0.4), (x + 0.12, 1.25, 0.4), "gunmetal")
    for z0, z1 in ((0.5, 0.52), (-0.52, -0.5)):
        m.box((-0.75, 0.3, z0), (-0.05, 0.95, z1), "vent", mode=FIT, detail=True)
        m.box((0.2, 0.75, z0), (0.6, 0.82, z1), "glow-warn", detail=True)
        m.box((0.2, 0.62, z0), (0.6, 0.69, z1), "glow", detail=True)
    for z in (-0.38, 0.38):
        m.cylinder((0.9, 0.5, z), "x", 0.06, 0.1, 8, "steel", detail=True)
    m.box((0.9, 0.3, -0.2), (1.0, 0.9, 0.2), "hazard", detail=True)


def pipes(m):
    """A 2 m run of two pipes on brackets, its back against a wall (z = -0.25)."""
    for y, r in ((0.35, 0.14), (0.85, 0.1)):
        m.cylinder((-1, y, 0), "x", r, 2, 12, "steel")
    for x in (-0.8, 0.8):
        m.box((x - 0.06, 0.1, -0.25), (x + 0.06, 1.1, -0.15), "gunmetal")
        for y, r in ((0.35, 0.16), (0.85, 0.12)):
            m.box((x - 0.05, y - r, -0.15), (x + 0.05, y + r, r), "gunmetal")
    m.cylinder((0.2, 0.85, 0.1), "z", 0.04, 0.12, 8, "hazard", detail=True)
    m.cylinder((0.2, 0.85, 0.22), "z", 0.1, 0.03, 12, "hazard", detail=True)


def hull_deck(m):
    m.box((-2, 0, -2), (2, 0.5, 2), "hull-dark", {"+y": "hull"}, skip=("-y",))


def hull_shoulder(m):
    """The 45 degree chamfer from the deck's edge down to the side plating, rising toward -Z."""
    m.prism("x", [(1, 0), (-1, 2), (-1, 0)], -2, 2, "hull-dark", sides={0: "hull"})


def hull_side(m):
    m.box((-1.94, 0, -0.25), (1.94, 2, 0.22), "hull", {"-z": "hull-dark", "+y": "hull-dark", "-y": "hull-dark"})
    for x0, x1 in ((-2, -1.94), (1.94, 2)):
        m.box((x0, 0, -0.25), (x1, 2, 0.25), "gunmetal")
    m.box((-1.94, 0.85, 0.22), (1.94, 1.1, 0.25), "gunmetal", detail=True)
    m.box((-1.94, 1.12, 0.22), (1.94, 1.16, 0.25), "glow-warn", detail=True)


def hull_rib(m):
    """A structural frame band across the deck, 80 cm: cover to crouch behind, with marker lights."""
    m.prism("x", [(-0.3, 0), (0.3, 0), (0.3, 0.6), (0.15, 0.8), (-0.15, 0.8), (-0.3, 0.6)], -2, 2, "steel", caps="gunmetal", sides={3: "hazard"})
    for x in (-1.5, 0, 1.5):
        m.box((x - 0.1, 0.45, 0.28), (x + 0.1, 0.5, 0.3), "glow-warn", detail=True)
        m.box((x - 0.1, 0.45, -0.3), (x + 0.1, 0.5, -0.28), "glow-warn", detail=True)


def hull_mast(m):
    """A sensor mast: a gunmetal foot, a steel mast and, near its top, the grapple ring with a beacon above."""
    m.box((-0.5, 0, -0.5), (0.5, 0.3, 0.5), "gunmetal", skip=("-y",))
    m.prism("x", [(-0.3, 0.3), (0.3, 0.3), (0.2, 0.55), (-0.2, 0.55)], -0.3, 0.3, "gunmetal")
    m.cylinder((0, 0.55, 0), "y", 0.12, 2.25, 12, "steel")
    m.cylinder((0, 2.6, 0), "y", 0.28, 0.12, 16, "hazard", cap="gunmetal")
    m.cylinder((0, 2.8, 0), "y", 0.06, 0.2, 8, "glow-warn")


def assembly_cradle(m):
    """A robot assembly jig on a 2 x 2 m footprint, 2 m high: a plinth with hazard bands, four corner posts under a steel
    frame with warning lights, and a half-built robot torso on a lift column, held by clamp arms, its sockets bare. It
    fills the platform block's box, so it can take its place."""
    m.box((-1, 0, -0.97), (1, 0.5, 0.97), "panel-dark", {"+y": "deck"}, skip=("-y",))
    for z0, z1 in ((0.97, 1.0), (-1.0, -0.97)):
        m.box((-0.85, 0.36, z0), (0.85, 0.46, z1), "hazard", detail=True)
    for sx in (-1, 1):
        for sz in (-1, 1):
            m.box((min(sx * 0.85, sx * 1), 0.5, min(sz * 0.85, sz * 1)), (max(sx * 0.85, sx * 1), 1.85, max(sz * 0.85, sz * 1)), "yellow")
    for sz in (-1, 1):
        m.box((-1, 1.85, min(sz * 0.85, sz * 1)), (1, 2, max(sz * 0.85, sz * 1)), "steel")
        m.box((-0.75, 1.88, min(sz * 0.83, sz * 0.85)), (0.75, 1.94, max(sz * 0.83, sz * 0.85)), "glow-warn", detail=True)
    for sx in (-1, 1):
        m.box((min(sx * 0.85, sx * 1), 1.85, -0.85), (max(sx * 0.85, sx * 1), 2, 0.85), "steel")
    m.cylinder((0, 0.5, 0), "y", 0.2, 0.45, 12, "steel")
    m.box((-0.45, 0.95, -0.35), (0.45, 1.95, 0.35), "panel", {"+y": "gunmetal"})
    for sx in (-1, 1):  # clamp arms from the posts to the torso's flanks, with hazard-striped jaws
        m.box((min(sx * 0.5, sx * 0.85), 1.35, -0.08), (max(sx * 0.5, sx * 0.85), 1.5, 0.08), "steel")
        m.box((min(sx * 0.45, sx * 0.5), 1.28, -0.14), (max(sx * 0.45, sx * 0.5), 1.57, 0.14), "hazard")
    for x in (-0.25, 0.0, 0.25):  # bare sockets on the torso's front and back
        for z0, z1 in ((0.35, 0.37), (-0.37, -0.35)):
            for y in (1.2, 1.55):
                m.box((x - 0.07, y, z0), (x + 0.07, y + 0.14, z1), "gunmetal", detail=True)


def slanted(m, a, b, width, x0, x1, cell, detail=False):
    """A straight bar in the (z, y) plane from point ``a`` to ``b`` (each (z, y)), ``width`` across, from x0 to x1."""
    dz, dy = b[0] - a[0], b[1] - a[1]
    length = math.hypot(dz, dy)
    nz, ny = -dy / length * width / 2, dz / length * width / 2
    profile = [(a[0] + nz, a[1] + ny), (a[0] - nz, a[1] - ny), (b[0] - nz, b[1] - ny), (b[0] + nz, b[1] + ny)]
    m.prism("x", profile, x0, x1, cell, detail=detail)


ARM_SHOULDER, ARM_ELBOW, ARM_WRIST = (-0.3, 0.85), (0.25, 2.05), (0.7, 1.5)  # (z, y)


def assembly_arm(m):
    """An industrial robot arm in one working pose, reaching toward +Z: a bolted base, a hazard-ringed turntable, a pale
    shoulder housing, an upper arm and forearm with steel joint drums, and a two-finger gripper at the wrist. 2.3 m
    high, it fits under a 3 m walkway deck."""
    m.box((-0.6, 0, -0.6), (0.6, 0.25, 0.6), "gunmetal", skip=("-y",))
    m.cylinder((0, 0.25, 0), "y", 0.48, 0.14, 16, "hazard", cap="gunmetal")
    m.box((-0.32, 0.39, -0.55), (0.32, 0.95, -0.05), "orange", {"+y": "gunmetal"})
    m.cylinder((-0.36, ARM_SHOULDER[1], ARM_SHOULDER[0]), "x", 0.2, 0.72, 16, "steel")
    slanted(m, ARM_SHOULDER, ARM_ELBOW, 0.26, -0.18, 0.18, "orange")
    m.cylinder((-0.24, ARM_ELBOW[1], ARM_ELBOW[0]), "x", 0.17, 0.48, 16, "steel")
    slanted(m, ARM_ELBOW, ARM_WRIST, 0.18, -0.14, 0.14, "orange")
    m.cylinder((-0.17, ARM_WRIST[1], ARM_WRIST[0]), "x", 0.11, 0.34, 12, "gunmetal")
    m.box((-0.1, 1.22, ARM_WRIST[0] - 0.09), (0.1, 1.4, ARM_WRIST[0] + 0.09), "gunmetal")
    for sx in (-1, 1):  # the gripper's fingers
        m.box((min(sx * 0.05, sx * 0.1), 1.0, ARM_WRIST[0] - 0.05), (max(sx * 0.05, sx * 0.1), 1.22, ARM_WRIST[0] + 0.05), "hazard")
    m.box((-0.06, 1.42, ARM_WRIST[0] - 0.16), (0.06, 1.46, ARM_WRIST[0] - 0.1), "glow-warn", detail=True)
    for x, z in ((-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)):  # anchor bolts
        m.cylinder((x, 0.25, z), "y", 0.04, 0.03, 6, "steel", detail=True)


def conveyor(m):
    """A 2 m straight conveyor section along x, 1 m high: a dark belt over end rollers between steel side frames with
    hazard bands, on two leg frames. Sections chain end to end along x."""
    m.box((-1, 0.86, -0.45), (1, 0.94, 0.45), "panel-dark", {"+y": "grate"})
    for x in (-0.94, 0.94):
        m.cylinder((x, 0.9, -0.48), "z", 0.06, 0.96, 10, "steel", detail=True)
    for sz in (-1, 1):
        m.box((-1, 0.72, min(sz * 0.48, sz * 0.59)), (1, 1.0, max(sz * 0.48, sz * 0.59)), "gunmetal")
        m.box((-0.9, 0.78, min(sz * 0.59, sz * 0.6)), (0.9, 0.86, max(sz * 0.59, sz * 0.6)), "hazard", detail=True)
    for x in (-0.75, 0.75):
        for sz in (-1, 1):
            m.box((x - 0.06, 0, min(sz * 0.42, sz * 0.54)), (x + 0.06, 0.72, max(sz * 0.42, sz * 0.54)), "gunmetal")
        m.box((x - 0.04, 0.25, -0.42), (x + 0.04, 0.33, 0.42), "steel")
    m.box((-0.2, 0.45, -0.56), (0.2, 0.72, -0.3), "panel", detail=True)  # the drive motor, hung under the frame


def slanted_xy(m, a, b, width, z0, z1, cell, detail=False):
    """A straight bar in the (x, y) plane from point ``a`` to ``b`` (each (x, y)), ``width`` across, from z0 to z1."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    length = math.hypot(dx, dy)
    nx, ny = -dy / length * width / 2, dx / length * width / 2
    m.prism("z", [(a[0] + nx, a[1] + ny), (a[0] - nx, a[1] - ny), (b[0] - nx, b[1] - ny), (b[0] + nx, b[1] + ny)], z0, z1, cell, detail=detail)


# The crane head's jib: its chords' heights above the mast top (the head's origin) and its reach. Anything beyond the
# mast's foot stays at least 50 cm up, above a 5 m tower's 8.5 m clearance with the mast on top.
JIB_LOW, JIB_HIGH, JIB_BACK, JIB_REACH = 1.0, 1.6, -1.5, 3.6


def crane_head(m):
    """A gantry crane head for the top of ``arena.hull-mast``: a slewing collar, an operator cab with a lit window under
    a hazard apex and beacon, a box-truss jib reaching 3.6 m toward +x with a counterweight behind, tie bars from the
    apex, and a trolley with its hook block hanging no lower than 50 cm above the mast top."""
    m.box((-0.35, 0, -0.35), (0.35, 0.5, 0.35), "gunmetal")
    m.cylinder((0, 0.38, 0), "y", 0.45, 0.12, 16, "hazard", cap="gunmetal")
    m.box((-0.3, 0.5, -0.3), (0.3, 2.0, 0.3), "yellow", {"+y": "gunmetal"})
    m.box((0.3, 1.2, -0.22), (0.32, 1.45, 0.22), "glow", detail=True)
    m.box((-0.12, 2.0, -0.12), (0.12, 2.2, 0.12), "hazard")
    m.cylinder((0, 2.2, 0), "y", 0.05, 0.1, 8, "glow-warn")
    for sz in (-1, 1):  # the jib's two side trusses: chords, end posts and a zigzag web
        z0, z1 = sorted((sz * 0.25, sz * 0.35))
        m.box((JIB_BACK, JIB_LOW, z0), (JIB_REACH, JIB_LOW + 0.1, z1), "yellow")
        m.box((JIB_BACK, JIB_HIGH - 0.1, z0), (JIB_REACH, JIB_HIGH, z1), "yellow")
        for x in (JIB_BACK, JIB_REACH - 0.08):
            m.box((x, JIB_LOW + 0.1, z0), (x + 0.08, JIB_HIGH - 0.1, z1), "yellow")
        xs = [JIB_BACK + 0.08 + i * 0.5 for i in range(11)]
        for i, (xa, xb) in enumerate(zip(xs, xs[1:])):
            a, b = ((xa, JIB_LOW + 0.1), (xb, JIB_HIGH - 0.1)) if i % 2 == 0 else ((xa, JIB_HIGH - 0.1), (xb, JIB_LOW + 0.1))
            slanted_xy(m, a, b, 0.06, z0 + 0.02, z1 - 0.02, "yellow", detail=True)
    m.box((JIB_BACK, JIB_LOW - 0.02, -0.25), (JIB_REACH, JIB_LOW, 0.25), "grate")  # the walkway grating along the jib
    m.box((JIB_BACK, 0.6, -0.35), (-0.9, JIB_LOW - 0.02, 0.35), "hull-dark", {"+x": "hazard", "-x": "hazard"})
    for sz in (-1, 1):  # tie bars from the apex to both ends
        z0, z1 = sorted((sz * 0.03, sz * 0.07))
        slanted_xy(m, (0.0, 2.1), (JIB_REACH - 0.1, JIB_HIGH), 0.05, z0, z1, "gunmetal")
        slanted_xy(m, (0.0, 2.1), (JIB_BACK + 0.1, JIB_HIGH), 0.05, z0, z1, "gunmetal")
    m.box((2.55, JIB_LOW - 0.14, -0.3), (3.05, JIB_LOW - 0.02, 0.3), "hazard")  # the trolley
    for z in (-0.08, 0.06):
        m.box((2.75, 0.64, z), (2.77, JIB_LOW - 0.14, z + 0.02), "gunmetal")
    m.box((2.65, 0.5, -0.12), (2.87, 0.64, 0.12), "hazard", {"+y": "gunmetal", "-y": "gunmetal"})


def railing(m):
    """A 2 m walkway railing along x, 1.1 m high: posts every metre (one at -x, one in the middle; the next section's
    post closes the +x end), a top rail, a mid rail and a hazard kick plate."""
    for x in (-0.97, 0.0):
        m.box((x - 0.03, 0, -0.04), (x + 0.03, 1.02, 0.04), "yellow")
    m.box((-1, 1.02, -0.05), (1, 1.1, 0.05), "yellow")
    m.box((-1, 0.55, -0.025), (1, 0.6, 0.025), "yellow")
    m.box((-1, 0, -0.015), (1, 0.15, 0.015), "hazard")


def bell(m, centre, r0, r1, length, sides, cell, cap):
    """A thruster bell along +z: a frustum from radius ``r0`` at ``centre`` to ``r1`` at its exit, capped."""
    ring0, ring1 = [], []
    for s in range(sides):
        t = 2 * math.pi * (s + 0.5) / sides
        ring0.append((centre[0] + math.cos(t) * r0, centre[1] + math.sin(t) * r0, centre[2]))
        ring1.append((centre[0] + math.cos(t) * r1, centre[1] + math.sin(t) * r1, centre[2] + length))
    mid = (centre[0], centre[1], centre[2] + length / 2)
    for s in range(sides):
        m.poly([ring0[s], ring0[(s + 1) % sides], ring1[(s + 1) % sides], ring1[s]], cell, TILED, outward=mid)
    m.poly(ring0, cell, TILED, outward=mid)
    m.poly(ring1, cap, TILED, outward=mid)


NOZZLES = ((-1.0, 1.0), (1.0, 1.0), (-1.0, 3.0), (1.0, 3.0))  # the bells' centres (x, y)


def engine_nozzles(m):
    """An engine nozzle cluster for a hull's stern, 4 x 2 m and 4 m high: four steel thruster bells pointing +Z with
    sooty exits and steel rims, on throat housings in a dark thrust frame on a skid. Its back (-z) goes against a hull's
    end plates."""
    m.box((-2, 0, -1), (2, 4, -0.8), "hull-dark", {"+z": "gunmetal"})
    m.box((-2, 0, -0.8), (2, 0.15, 1), "gunmetal", skip=("-y",))
    for x0, x1 in ((-2, -1.9), (1.9, 2)):
        m.box((x0, 0.15, -0.8), (x1, 4, -0.2), "hull")
    m.box((-1.9, 3.9, -0.8), (1.9, 4, -0.2), "hull")
    m.box((-1.9, 1.95, -0.8), (1.9, 2.05, -0.3), "gunmetal")
    for x, y in NOZZLES:
        m.cylinder((x, y, -0.8), "z", 0.48, 0.25, 16, "gunmetal")
        bell(m, (x, y, -0.55), 0.4, 0.82, 1.49, 16, "steel", "scorch")
        m.cylinder((x, y, 0.88), "z", 0.85, 0.06, 16, "gunmetal", cap="scorch", detail=True)
    for sx in (-1, 1):  # hazard strips on the frame's side posts
        m.box((min(sx * 1.9, sx * 2), 0.5, -0.2), (max(sx * 1.9, sx * 2), 3.5, -0.18), "hazard", detail=True)


def bridge_canopy(m):
    """A 4 m bridge window band for the top of a 2 m hull side plate (or a deck's edge), 90 cm high: a hull-white sill,
    dark glass sloping back from the front (+Z) under a gunmetal brow, mullions every 80 cm and a lit strip under the
    glass."""
    m.prism("x", [(-0.25, 0), (0.24, 0), (0.24, 0.3), (-0.25, 0.3)], -2, 2, "hull")
    m.prism("x", [(-0.25, 0.3), (0.22, 0.3), (0.0, 0.84), (-0.25, 0.84)], -2, 2, "glass", caps="hull")
    m.box((-2, 0.84, -0.25), (2, 0.9, 0.04), "gunmetal")
    for i in range(5):  # mullions every 80 cm, centred on the glass
        x = -1.6 + i * 0.8 - 0.025
        slanted(m, (0.22, 0.3), (0.0, 0.84), 0.05, x, x + 0.05, "gunmetal")
    m.box((-1.95, 0.2, 0.24), (1.95, 0.25, 0.25), "glow", detail=True)


def docking_clamp(m):
    """A dock-side clamp, 2 x 2 m and 4 m high, reaching toward a hull's side (+Z): a hazard-banded base, a dark tower,
    an arm over the top with a padded clamp jaw at its end, a hydraulic ram under the arm and a beacon."""
    m.box((-1, 0, -1), (1, 0.6, 1), "gunmetal", {"+y": "deck", "+z": "hazard", "-z": "hazard"}, skip=("-y",))
    m.box((-0.5, 0.6, -0.95), (0.5, 3.2, -0.15), "panel-dark", {"+z": "panel"})
    m.box((-0.35, 3.0, -0.95), (0.35, 3.6, 0.8), "steel")
    m.box((-0.6, 2.4, 0.8), (0.6, 4.0, 1.0), "hazard", {"+z": "hull-dark"})
    slanted(m, (-0.15, 1.2), (0.6, 3.0), 0.16, -0.1, 0.1, "steel")
    m.cylinder((0, 3.6, -0.55), "y", 0.08, 0.2, 8, "glow-warn")
    for sx in (-1, 1):
        m.box((min(sx * 0.5, sx * 0.53), 1.0, -0.8), (max(sx * 0.5, sx * 0.53), 2.8, -0.3), "vent", mode=FIT, detail=True)


def hull_side_marked(m):
    """The hull side plate with a livery: a steel-blue band along its upper course and a registration block, so two ships
    built from the same plates read apart."""
    hull_side(m)
    m.box((-1.94, 1.3, 0.22), (1.94, 1.62, 0.235), "orange")
    m.box((-1.94, 1.2, 0.22), (1.94, 1.28, 0.235), "teal", detail=True)
    m.box((-1.94, 1.66, 0.22), (1.94, 1.7, 0.235), "glow-warn", detail=True)
    for i, (h, w) in enumerate(((0.36, 0.06), (0.24, 0.06), (0.36, 0.14), (0.36, 0.06), (0.18, 0.06))):
        x = 0.9 + i * 0.18
        m.box((x, 0.3, 0.22), (x + w, 0.3 + h, 0.235), "hull-dark", detail=True)


# The resupply stations (#941, shooter#129): one per resource, each on a 2 x 2 m skid, front +Z toward the robot it
# serves. Their active-state lights are a node of their own, ``indicator``, so a consumer can light, dim or tint them
# while the station serves; everything else is ``body``. The skid's front edge carries a lit bay line in the indicator.

def facets(m, full):
    """A round part's sides: ``full`` at full detail, half (at least 6) at ``lod1``."""
    return full if m.level == 0 else max(6, full // 2)


SKID = 0.16  # the skid's top: its walkable proxy is 16 cm, an even number of centimetres


def station_skid(m, glow):
    """The 2 x 2 m skid every station stands on, 16 cm high, with hazard edges front and back, tie-down bolts and, in the
    indicator, a lit bay line along its front edge."""
    m.box((-1, 0, -0.97), (1, SKID, 0.97), "gunmetal", {"+y": "deck"}, skip=("-y",))
    for z0, z1 in ((0.97, 1.0), (-1.0, -0.97)):
        m.box((-0.85, 0.03, z0), (0.85, 0.12, z1), "hazard", detail=True)
    for x, z in ((-0.88, -0.85), (0.88, -0.85), (-0.88, 0.85), (0.88, 0.85)):
        m.cylinder((x, SKID, z), "y", 0.04, 0.03, 6, "steel", detail=True)
    m.node = "indicator"
    m.box((-0.7, SKID, 0.8), (0.7, SKID + 0.02, 0.86), glow)
    m.node = "body"


def station_energy(m):
    """An energy charger: a panelled housing at the back with vents, a capacitor tower of steel collars on it under a
    hazard crown and a cyan beacon, and a charge arm reaching forward to a plug head held on a strut. Indicator: three
    charge bars on the housing's front, glowing coil rings between the collars, the plug's tip and the bay line."""
    station_skid(m, "glow")
    m.box((-0.7, SKID, -0.95), (0.7, 1.55, -0.3), "panel", {"+y": "gunmetal", "-z": "panel-dark"})
    for sx in (-1, 1):
        m.box((min(sx * 0.7, sx * 0.72), 0.35, -0.85), (max(sx * 0.7, sx * 0.72), 1.2, -0.4), "vent", mode=FIT, detail=True)
        m.box((min(sx * 0.62, sx * 0.7), SKID, -0.3), (max(sx * 0.62, sx * 0.7), 1.55, -0.26), "gunmetal", detail=True)
    cz, n = -0.62, facets(m, 16)
    if m.level == 0:  # a steel core between three collars, the coil rings glowing between them (indicator, below)
        m.cylinder((0, 1.55, cz), "y", 0.2, 0.8, n, "steel")
        for y in (1.62, 1.88, 2.14):
            m.cylinder((0, y, cz), "y", 0.32, 0.08, n, "gunmetal")
    else:  # lod1: one steel drum as wide as the collars, the rings just proud of it
        m.cylinder((0, 1.55, cz), "y", 0.3, 0.8, n, "steel")
    m.cylinder((0, 2.35, cz), "y", 0.34, 0.1, n, "hazard", cap="gunmetal")
    m.cylinder((0, 2.45, cz), "y", 0.07, 0.15, facets(m, 8), "glow")
    m.box((-0.1, 1.22, -0.3), (0.1, 1.36, 0.5), "steel")
    m.box((-0.15, 0.98, 0.38), (0.15, 1.22, 0.68), "gunmetal", {"+z": "hazard"})
    slanted(m, (-0.3, 0.62), (0.2, 1.22), 0.08, -0.04, 0.04, "gunmetal", detail=True)
    for y in (0.5, 1.1):  # bolted brackets where the strut and the arm meet the housing
        m.box((-0.12, y, -0.3), (0.12, y + 0.16, -0.27), "steel", detail=True)
    m.node = "indicator"
    for y0, y1 in (((0.55, 0.65), (0.72, 0.82), (0.89, 0.99)) if m.level == 0 else ((0.55, 0.99),)):
        m.box((-0.42, y0, -0.3), (-0.16, y1, -0.28), "glow")
        m.box((0.16, y0, -0.3), (0.42, y1, -0.28), "glow")
    for y in (1.72, 1.98, 2.24):
        m.cylinder((0, y, cz), "y", 0.25 if m.level == 0 else 0.31, 0.1, n, "glow")
    m.box((-0.08, 0.94, 0.45), (0.08, 0.98, 0.61), "glow")
    m.node = "body"


def station_fuel(m):
    """A fuel pump: a hull-white upright tank with gunmetal hoops and a hazard band, piped to a pump cabinet beside it,
    whose gooseneck boom carries the hose down to a hazard-striped nozzle, and an amber beacon on the tank's dome.
    Indicator: the tank's level gauge, the pump's display, the nozzle's tip and the bay line."""
    station_skid(m, "glow-warn")
    tx, tz, n = -0.35, -0.45, facets(m, 16)
    m.cylinder((tx, SKID, tz), "y", 0.52, 1.95 - SKID, n, "hull", cap="gunmetal")
    for y, h, cell, detail in ((0.4, 0.06, "gunmetal", True), (1.0, 0.14, "hazard", False), (1.6, 0.06, "gunmetal", True)):
        m.cylinder((tx, y, tz), "y", 0.545, h, n, cell, detail=detail)
    m.cylinder((tx, 1.95, tz), "y", 0.38, 0.1, n, "gunmetal")
    m.cylinder((tx, 2.05, tz), "y", 0.07, 0.2, facets(m, 8), "glow-warn")
    m.box((0.3, SKID, -0.6), (0.9, 1.55, 0.45), "panel", {"+y": "gunmetal", "-x": "panel-dark"})
    m.box((0.42, 0.72, 0.45), (0.62, 0.95, 0.47), "gunmetal", detail=True)  # the keypad
    m.cylinder((0.1, 0.45, -0.3), "x", 0.08, 0.2, facets(m, 10), "steel")  # the feed pipe from the tank
    m.cylinder((0.2, 0.45, -0.3), "x", 0.12, 0.03, 10, "hazard", detail=True)  # its valve wheel
    m.cylinder((0.82, 1.55, -0.1), "y", 0.07, 0.75, facets(m, 10), "steel")
    m.cylinder((0.82, 2.22, -0.1), "z", 0.07, 0.78, facets(m, 10), "steel")
    m.box((0.74, 2.12, 0.66), (0.9, 2.32, 0.84), "gunmetal")
    m.cylinder((0.82, 1.15, 0.75), "y", 0.045, 0.97, facets(m, 8), "hull-dark")
    m.box((0.74, 0.88, 0.64), (0.9, 1.15, 0.88), "hazard", {"+y": "gunmetal", "-y": "gunmetal"})
    m.node = "indicator"
    m.box((tx - 0.04, 0.5, 0.03), (tx + 0.04, 0.95, 0.09), "glow-warn")
    m.box((tx - 0.04, 1.18, 0.03), (tx + 0.04, 1.55, 0.09), "glow-warn")
    m.box((0.36, 1.05, 0.45), (0.68, 1.35, 0.47), "glow-warn")
    m.box((0.78, 0.84, 0.72), (0.86, 0.88, 0.8), "glow-warn")
    m.node = "body"


def station_ammo(m):
    """An ammunition dispenser: an armoured cabinet under a hopper with a hazard-striped front slope, a feed chute over a
    tray in the middle, and racks of ammunition cases and shells either side; an amber beacon on a short mast. Indicator:
    the round counter over the chute, the lit frame of its mouth and the bay line."""
    station_skid(m, "glow-warn")
    m.box((-0.9, SKID, -0.95), (0.9, 1.9, -0.25), "panel-dark", {"+y": "gunmetal"})
    for sx in (-1, 1):
        m.box((min(sx * 0.9, sx * 0.97), SKID, -0.95), (max(sx * 0.9, sx * 0.97), 1.9, -0.25), "gunmetal")
    m.prism("x", [(-0.85, 1.9), (-0.35, 1.9), (-0.2, 2.35), (-0.95, 2.35)], -0.6, 0.6, "gunmetal", sides={1: "hazard"})
    m.box((-0.65, 2.35, -0.97), (0.65, 2.42, -0.18), "steel")
    m.cylinder((0.78, 1.9, -0.6), "y", 0.03, 0.4, 6, "steel")
    m.cylinder((0.78, 2.3, -0.6), "y", 0.07, 0.2, facets(m, 8), "glow-warn")
    m.box((-0.28, 0.9, -0.25), (0.28, 1.6, 0.15), "gunmetal", {"+z": "steel"})
    m.box((-0.18, 0.95, 0.15), (0.18, 1.12, 0.17), "hull-dark")  # the chute's mouth
    m.box((-0.32, 0.82, -0.25), (0.32, 0.9, 0.42), "steel")
    m.box((-0.32, 0.9, 0.36), (0.32, 0.98, 0.42), "hazard")
    for sx in (-1, 1):  # a rack either side: posts, two shelves and cases on the skid and on each shelf
        x_in, x_out = sorted((sx * 0.36, sx * 0.9), key=abs)
        lo_x, hi_x = min(x_in, x_out), max(x_in, x_out)
        for x in (x_in, x_out):
            m.box((x - 0.025, SKID, 0.48), (x + 0.025, 1.5, 0.53), "gunmetal", detail=True)
        for y in (0.58, 1.12):
            m.box((lo_x, y, -0.25), (hi_x, y + 0.04, 0.53), "steel")
        for y0 in (SKID, 0.62):
            m.box((lo_x + 0.04, y0, -0.2), (hi_x - 0.04, y0 + 0.34, 0.44), "crate")
        for i in range(4):  # shells standing on the top shelf, hazard-banded at the base
            x = (lo_x + 0.1) + i * (hi_x - lo_x - 0.2) / 3
            m.cylinder((x, 1.16, 0.12), "y", 0.05, 0.28, facets(m, 8), "steel", detail=True)
            m.cylinder((x, 1.16, 0.12), "y", 0.055, 0.06, facets(m, 8), "hazard", detail=True)
    m.node = "indicator"
    if m.level == 0:
        for i in range(5):
            x = -0.4 + i * 0.2
            m.box((x - 0.05, 1.68, -0.25), (x + 0.05, 1.76, -0.23), "glow-warn")
    else:  # lod1: the counter as one strip
        m.box((-0.45, 1.68, -0.25), (0.45, 1.76, -0.23), "glow-warn")
    for x0, x1 in ((-0.22, -0.18), (0.18, 0.22)):
        m.box((x0, 0.95, 0.15), (x1, 1.16, 0.18), "glow-warn")
    m.box((-0.22, 1.12, 0.15), (0.22, 1.16, 0.18), "glow-warn")
    m.node = "body"


def sign(cell, width, height):
    """A sign plate, 4 cm thick, its back (-z) against a wall face: its front fitted with ``cell``, its edges navy."""
    def build(m):
        m.box((-width / 2, 0, -0.02), (width / 2, height, 0.02), "gunmetal", {"+z": cell}, bevel=0.008)
    return build


def banner(m):
    """A 1 x 3 m teal banner hung from a navy rod, printed on both faces: the works' mark and yellow bars at the foot."""
    m.box((-0.5, 0, -0.008), (0.5, 2.92, 0.008), "teal", {"+z": "banner", "-z": "banner"}, bevel=0)
    m.box((-0.5, 2.92, -0.03), (0.5, 3, 0.03), "gunmetal")


def floor(m):
    m.box((-1, -0.1, -1), (1, 0, 1), "panel-dark", {"+y": "deck"}, skip=("-y",))


def ceiling(m):
    m.box((-1, 0.04, -1), (1, 0.2, 1), "panel-dark", {"+y": "gunmetal"})
    for x0, x1 in ((-0.55, -0.45), (0.45, 0.55)):
        m.box((x0, 0.0, -0.9), (x1, 0.04, 0.9), "glow", detail=True)
    for x0, x1, z0, z1 in ((-1, 1, 0.94, 1), (-1, 1, -1, -0.94)):
        m.box((x0, 0, z0), (x1, 0.04, z1), "gunmetal", detail=True)


BUILDERS = {
    "arena.floor": floor, "arena.ceiling": ceiling,
    "arena.wall": wall(2, 4), "arena.wall-half": wall(1, 4), "arena.wall-tall": wall(2, 5),
    "arena.wall-corner": corner(4), "arena.wall-corner-tall": corner(5),
    "arena.wall-tall-upper": wall(2, 5, upper=True), "arena.wall-corner-tall-upper": corner(5, upper=True),
    "arena.doorway": doorway, "arena.door": door,
    "arena.cover-low": cover(1.2, 0.56, 0.76, -0.4, "cover-low", "teal"), "arena.barrier": cover(2.0, 1.0, 1.25, 0.5, "barrier"),
    "arena.crate": crate, "arena.platform": platform(2), "arena.platform-half": platform(1),
    "arena.ramp": ramp(2, 8), "arena.ramp-tall": ramp(3, 12), "arena.walkway": walkway, "arena.support": support, "arena.pillar": pillar,
    "arena.jump-pad": jump_pad, "arena.container": container, "arena.generator": generator, "arena.pipes": pipes,
    "arena.hull-deck": hull_deck, "arena.hull-shoulder": hull_shoulder, "arena.hull-side": hull_side, "arena.hull-rib": hull_rib, "arena.hull-mast": hull_mast,
    "arena.assembly-cradle": assembly_cradle, "arena.assembly-arm": assembly_arm, "arena.conveyor": conveyor, "arena.crane-head": crane_head,
    "arena.railing": railing,
    "arena.engine-nozzles": engine_nozzles, "arena.bridge-canopy": bridge_canopy, "arena.docking-clamp": docking_clamp,
    "arena.hull-side-marked": hull_side_marked,
    "arena.station-energy": station_energy, "arena.station-fuel": station_fuel, "arena.station-ammo": station_ammo,
    "arena.sign-sector-a": sign("sign-a03", 2, 2), "arena.sign-sector-d": sign("sign-d17", 2, 2), "arena.sign-logo": sign("sign-logo", 2, 1),
    "arena.banner": banner,
}

# Each module's placement box (glTF min, max), as the build script's MODULES declares it.
BOXES = {
    "arena.floor": ((-1, -0.1, -1), (1, 0, 1)), "arena.ceiling": ((-1, 0, -1), (1, 0.2, 1)),
    "arena.wall": ((-1, 0, -T), (1, 4, T)), "arena.wall-half": ((-0.5, 0, -T), (0.5, 4, T)), "arena.wall-tall": ((-1, 0, -T), (1, 5, T)),
    "arena.wall-corner": ((-T, 0, -T), (T, 4, T)), "arena.wall-corner-tall": ((-T, 0, -T), (T, 5, T)),
    "arena.wall-tall-upper": ((-1, 0, -T), (1, 5, T)), "arena.wall-corner-tall-upper": ((-T, 0, -T), (T, 5, T)),
    "arena.doorway": ((-2, 0, -T), (2, 4, T)), "arena.door": ((-1.05, 0, -0.07), (1.05, 3.05, 0.07)),
    "arena.cover-low": ((-1, 0, -T), (1, 1.2, T)), "arena.barrier": ((-1, 0, -T), (1, 2, T)), "arena.crate": ((-0.4, 0, -0.4), (0.4, 0.8, 0.4)),
    "arena.platform": ((-1, 0, -1), (1, 2, 1)), "arena.platform-half": ((-1, 0, -1), (1, 1, 1)),
    "arena.ramp": ((-1, 0, -4), (1, 2, 4)), "arena.ramp-tall": ((-1, 0, -6), (1, 3, 6)), "arena.walkway": ((-1, 0, -2), (1, 0.4, 2)),
    "arena.support": ((-0.5, 0, -0.5), (0.5, 2.6, 0.5)), "arena.pillar": ((-0.6, 0, -0.6), (0.6, 4, 0.6)),
    "arena.jump-pad": ((-0.8, -0.05, -0.8), (0.8, 0.02, 0.8)), "arena.container": ((-4, 0, -1.5), (4, 2, 1.5)),
    "arena.generator": ((-1, 0, -0.6), (1, 1.6, 0.6)), "arena.pipes": ((-1, 0, -0.25), (1, 1.2, 0.25)),
    "arena.hull-deck": ((-2, 0, -2), (2, 0.5, 2)), "arena.hull-shoulder": ((-2, 0, -1), (2, 2, 1)), "arena.hull-side": ((-2, 0, -0.25), (2, 2, 0.25)),
    "arena.hull-rib": ((-2, 0, -T), (2, 0.8, T)), "arena.hull-mast": ((-0.5, 0, -0.5), (0.5, 3, 0.5)),
    "arena.assembly-cradle": ((-1, 0, -1), (1, 2, 1)), "arena.assembly-arm": ((-1, 0, -1), (1, 2.3, 1)), "arena.conveyor": ((-1, 0, -0.6), (1, 1, 0.6)),
    "arena.crane-head": ((-1.5, 0, -0.45), (3.6, 2.3, 0.45)), "arena.railing": ((-1, 0, -0.05), (1, 1.1, 0.05)),
    "arena.engine-nozzles": ((-2, 0, -1), (2, 4, 1)), "arena.bridge-canopy": ((-2, 0, -0.25), (2, 0.9, 0.25)),
    "arena.docking-clamp": ((-1, 0, -1), (1, 4, 1)), "arena.hull-side-marked": ((-2, 0, -0.25), (2, 2, 0.25)),
    "arena.station-energy": ((-1, 0, -1), (1, 2.6, 1)), "arena.station-fuel": ((-1, 0, -1), (1, 2.4, 1)), "arena.station-ammo": ((-1, 0, -1), (1, 2.5, 1)),
    "arena.sign-sector-a": ((-1, 0, -0.02), (1, 2, 0.02)), "arena.sign-sector-d": ((-1, 0, -0.02), (1, 2, 0.02)),
    "arena.sign-logo": ((-1, 0, -0.02), (1, 1, 0.02)), "arena.banner": ((-0.5, 0, -0.03), (0.5, 3, 0.03)),
}


def build(key, collection, variant="default", level=0, location=(0, 0, 0)):
    """One module as one mesh object (or, for the door, one per leaf), its origin the module's origin."""
    m = Module(key, variant, level, BOXES[key])
    BUILDERS[key](m)
    objects = m.meshes(collection)
    for obj in objects:
        obj.location = location
    return objects


def validate(arguments, inputs):
    if not isinstance(arguments, dict) or arguments.get("schemaVersion") != 1 or set(arguments) != {"schemaVersion", "part", "variant", "level"}:
        raise ValueError("shooter-arena arguments must be {schemaVersion: 1, part, variant, level}")
    if arguments["part"] not in PARTS:
        raise ValueError(f"shooter-arena part must be one of {', '.join(PARTS)}")
    if arguments["variant"] not in ("default", "broken") or (arguments["variant"] == "broken" and arguments["part"] not in BROKEN):
        raise ValueError(f"{arguments['part']} has no variant {arguments['variant']}")
    if arguments["level"] not in (0, 1):
        raise ValueError("shooter-arena level must be 0 or 1")
    if set(inputs) != {"common", "robot"}:
        raise ValueError("shooter-arena takes exactly the inputs 'common' (kit_common.py) and 'robot' (combat_robot.py)")


def generate(output_path, arguments, inputs):
    validate(arguments, inputs)
    use_sources(inputs.load_source("robot"), inputs.load_source("common"))
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)
    key, variant, level = arguments["part"], arguments["variant"], arguments["level"]
    objects = build(key, bpy.context.scene.collection, variant, level)
    bpy.ops.object.select_all(action="DESELECT")
    for obj in objects:
        obj.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=output_path, export_format="GLB", use_selection=True, export_yup=True,
        export_texcoords=True, export_normals=True, export_tangents=False, export_vertex_color="NONE", export_image_format="AUTO",
        export_animations=False, export_skins=False, export_morph=False, export_cameras=False, export_lights=False, export_extras=False)
    triangles = sum(len(polygon.vertices) - 2 for obj in objects for polygon in obj.data.polygons)
    return {"recipe": RECIPE, "part": key, "variant": variant, "level": level, "unit": "meter", "axes": "right-handed-y-up",
            "origin": "module-anchor", "triangleCount": triangles, "nodes": sorted(obj.name for obj in objects)}
