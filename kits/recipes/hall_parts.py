"""Additional arena modules. Coordinates in metres, Y up. Root at bottom centre."""

import math

import arena_bays as bays
import shooter_arena as kit
from hall_architecture import ARCHITECTURE


def span(m):
    kit.walkway(m)
    m.ports(2, 4, 0.4)
    m.solid((-1, 0, -2), (1, 0.4, 2), "walkable")
    for s in (-1, 1):
        x = s * 0.94
        for y in (0.78, 1.42):
            m.block((x, y, 0), (0.09, 0.08, 4), "yellow")
        for z in (-1.9, 0, 1.9):
            m.block((x, 0.91, z), (0.11, 1.04, 0.11), "steel")
        m.solid((x - 0.06, 0.4, -2), (x + 0.06, 1.46, 2))
        m.block((s * 0.78, 0.235, 0), (0.28, 0.29, 3.8), "orange", detail=True)


def junction(m):
    """Three-way tunnel with a clear side branch at +X."""
    m.ports(2, 4)
    m.sockets["side"] = [2, 0, 0]
    m.sockets["roof"] = [0, 3, 0]
    m.box((-2, 2.55, -2), (2, 3, 2), "panel-dark", {"+y": "deck"})
    m.solid((-2, 2.55, -2), (2, 3, 2), "walkable")
    m.block((-1.76, 1.275, 0), (0.48, 2.55, 4), "teal")
    m.solid((-2, 0, -2), (-1.5, 2.55, 2))
    for s in (-1, 1):
        z = s * 1.76
        m.block((1.76, 1.275, z), (0.48, 2.55, 0.48), "gunmetal")
        m.solid((1.52, 0, z - 0.24), (2, 2.55, z + 0.24))
        m.block((1.75, 0.42, z * 0.996), (0.49, 0.53, 0.49), "hazard", detail=True)
        m.block((0, 2.52, s * 1.3), (2.65, 0.06, 0.12), "glow")
        m.block((-1.5, 1.5, s * 0.9), (0.04, 0.67, 1.15), "vent", detail=True)


def rack(m):
    m.ports(2, 4, 1.4)
    m.solid((-0.57, 0, -2), (0.57, 2.74, 2))
    for y, r, c in [
        (0.48, 0.35, "gunmetal"),
        (1.37, 0.41, "teal"),
        (2.23, 0.29, "orange"),
    ]:
        m.cylinder((0, y, -2), "z", r, 4, 10 if m.level else 20, c)
        for z in (-1.8, 1.8):
            m.cylinder((0, y, z - 0.09), "z", r + 0.065, 0.18, 16, "steel", detail=True)
    for z in (-1.62, 1.62):
        for s in (-1, 1):
            m.block((s * 0.51, 1.35, z), (0.12, 2.7, 0.15), "gunmetal")
        m.block((0, 2.66, z), (1, 0.15, 0.15), "yellow")


def tower(m):
    """Blast vessel, refractory rings, tap mouth and flue."""
    m.solid((-2, 0, -2), (2, 9.8, 2))
    m.solid((-1.45, 0, 2), (1.45, 3.4, 3))
    m.sockets["tap"] = [0, 0.958, 3]
    n = 16 if m.level else 32
    for y, h, r, c in [
        (0, 2.8, 2, "hull-dark"),
        (2.79, 4.18, 1.8, "hull"),
        (6.96, 0.85, 1.52, "gunmetal"),
        (7.8, 2, 0.95, "steel"),
    ]:
        m.cylinder((0, y, 0), "y", r, h, n, c)
    for y in (1, 2.75, 3.42, 5.75, 6.91, 7.8, 9.45):
        r = 2.07 if y < 3 else 1.94 if y < 7 else 1.56 if y < 8 else 1.03
        m.cylinder((0, y, 0), "y", r, 0.19, n, "gunmetal")
        m.cylinder((0, y + 0.045, 0), "y", r + 0.02, 0.08, n, "glow-warn", detail=True)
    for i in range(12):
        a = i * math.pi / 6
        x, z = 2.18 * math.cos(a), 2.18 * math.sin(a)
        m.cylinder((x, 3, z), "y", 0.14, 4.3, 10, "orange" if i % 3 == 0 else "steel")
        for y in (3.3, 6.5):
            m.cylinder((x, y, z), "y", 0.17, 0.23, 12, "gunmetal", detail=True)
    m.block((0, 1.7, 2.08), (2.9, 3.4, 1.5), "gunmetal")
    m.block((0, 1.87, 2.84), (2, 1.82, 0.07), "glow-warn")
    for s in (-1, 1):
        m.block((s * 1.23, 1.7, 2.84), (0.36, 3.25, 0.12), "hazard")
    for i in range(6):
        m.block((0, 1.18 + 0.28 * i, 2.89), (2.1, 0.07, 0.07), "scorch", detail=True)


def gantry(m):
    m.ports(0, 4, 0.35)
    for s in (-1, 1):
        m.block((0, 0.43, s * 0.49), (4, 0.78, 0.28), "orange")
        for y in (0.08, 0.82):
            m.block((0, y, s * 0.49), (4, 0.13, 0.43), "gunmetal")
        for i in range(4):
            kit.slanted_xy(
                m,
                (i - 1.94, 0.17 if i % 2 else 0.72),
                (i - 1.06, 0.72 if i % 2 else 0.17),
                0.09,
                s * 0.64 - 0.045,
                s * 0.64 + 0.045,
                "yellow",
                detail=True,
            )
    m.solid((-2, 0, -0.71), (2, 0.9, 0.71))


def hoist(m):
    m.block((0, 3.25, 0), (2, 0.5, 1.55), "yellow")
    m.block((0, 3.24, 0.79), (1.6, 0.29, 0.04), "hazard")
    for x in (-0.41, 0.41):
        m.cylinder((x, 0.57, 0), "y", 0.035, 2.48, 8, "steel")
    m.block((0, 0.43, 0), (1.34, 0.66, 0.68), "orange")
    m.cylinder((0, 0.43, -0.38), "z", 0.27, 0.76, 16, "gunmetal", cap="hazard")
    m.solid((-0.68, 0.1, -0.38), (0.68, 0.76, 0.38))
    m.solid((-1, 3, -0.82), (1, 3.5, 0.82))


def portal(m):
    """Twin glazed laboratory airlock with a central through aisle."""
    m.ports(2, 4)
    for s in (-1, 1):
        x = s * 2.08
        m.block((x, 1.85, 0), (1.6, 3.7, 3.86), "glass")
        m.solid((x - 0.92, 0, -2), (x + 0.92, 4, 2))
        for z in (-1.9, 0, 1.9):
            m.block((x, 1.9, z), (1.84, 3.8, 0.18), "panel")
            m.block((s * 1.15, 1.7, z), (0.035, 2.6, 0.075), "glow")
        for y in (0.46, 3.37):
            m.block((x, y, 0), (1.77, 0.86, 3.78), "panel")
    m.box((-3, 3.76, -2), (3, 4, 2), "teal")
    m.solid((-3, 3.76, -2), (3, 4, 2))
    m.block((0, 3.72, 0), (0.57, 0.08, 3.9), "glow")


def truss(m):
    m.ports(0, 4, 0.5)
    for y in (0.08, 1.08):
        m.block((0, y, 0), (4, 0.16, 0.29), "steel")
    for i in range(4):
        kit.slanted_xy(
            m,
            (i - 1.94, 0.13 if i % 2 else 1),
            (i - 1.06, 1 if i % 2 else 0.13),
            0.125,
            -0.09,
            0.09,
            "gunmetal",
        )
    m.block((0, 0.075, 0.16), (2.6, 0.07, 0.045), "glow", detail=True)
    m.solid((-2, 0, -0.19), (2, 1.16, 0.19))


def pier(m):
    m.solid((-0.46, 0, -0.46), (0.46, 10, 0.46))
    m.block((0, 5, 0), (0.68, 10, 0.66), "hull-dark")
    for s in (-1, 1):
        m.block((s * 0.36, 4.98, 0), (0.09, 9.96, 0.89), "gunmetal")
        m.block((s * 0.411, 4.63, 0), (0.012, 1.22, 0.16), "glow", detail=True)
    for y in (0.78, 3.8, 7.8):
        m.block((0, y, 0), (0.92, 0.22, 0.92), "orange")
    m.block((0, 0.41, 0), (0.89, 0.82, 0.89), "hazard")


def stripe(m):
    for x, w, c in [(-0.08, 0.12, "yellow"), (0.08, 0.04, "white")]:
        m.block((x, 0.003, 0), (w, 0.006, 3.93), c, bevel=0)


def conduit(m):
    """Two hanging service cables and a light on each four metre bay."""
    m.ports(0, 4, 1.27)
    for i in range(2):

        def height(t, i=i):
            return 1.27 - (0.63 + 0.32 * i) * 4 * t * (1 - t)

        count = 6 if m.level else 14
        for j in range(count):
            a, b = j / count, (j + 1) / count
            kit.slanted_xy(
                m,
                (-1.98 + 3.96 * a, height(a)),
                (-1.98 + 3.96 * b, height(b)),
                0.052,
                i * 0.13 - 0.03,
                i * 0.13 + 0.03,
                "gunmetal" if i else "orange",
            )
    for x in (-1.9, 1.9):
        m.block((x, 1.235, 0.06), (0.17, 0.3, 0.38), "steel")
    m.block((0, 1.35, 0), (2.65, 0.13, 0.28), "gunmetal")
    m.block((0, 1.276, 0), (2.41, 0.03, 0.17), "glow")


def turbine(m):
    m.solid((-1.5, 0, -1.5), (1.5, 2.85, 1.5))
    for base, radius, h, c in [
        (0, 1.5, 0.4, "gunmetal"),
        (0.39, 1.34, 1.68, "teal"),
        (2.06, 1.47, 0.31, "steel"),
        (2.36, 1.26, 0.28, "vent"),
        (2.63, 0.69, 0.22, "yellow"),
    ]:
        m.cylinder((0, base, 0), "y", radius, h, 14 if m.level else 32, c)
    for i in range(12):
        a = i * math.pi / 6
        m.cylinder(
            (1.36 * math.cos(a), 0.38, 1.36 * math.sin(a)),
            "y",
            0.07,
            2.04,
            8,
            "steel",
            detail=True,
        )
    m.block((0, 1.37, 1.34), (1.19, 0.67, 0.27), "gunmetal")
    m.block((0, 1.35, 1.48), (0.82, 0.34, 0.03), "glow")


def core(m):
    """Shielded reaction column with segmented coolant annulus."""
    m.solid((-2.4, 0, -2.4), (2.4, 9, 2.4))
    n = 16 if m.level else 40
    m.cylinder((0, 0, 0), "y", 1.3, 9, n, "teal")
    for y in (0.1, 2.4, 5.9, 8.2):
        m.cylinder((0, y, 0), "y", 2.4, 0.65, n, "hull-dark")
        m.cylinder((0, y + 0.23, 0), "y", 2.42, 0.15, n, "glow")
    for i in range(10):
        a = i * math.pi / 5
        for r, rad, c in [(1.57, 0.2, "glow"), (2.14, 0.12, "steel")]:
            m.cylinder(
                (r * math.cos(a), 0.53, r * math.sin(a)),
                "y",
                rad,
                8,
                8 if m.level else 14,
                c,
            )


def louvre(m):
    m.block((0, 1.5, 0), (3.96, 2.98, 0.2), "hull-dark")
    for y in (0.29, 1.51, 2.74):
        m.block((0, y, 0.12), (3.76, 0.12, 0.19), "steel")
    for x in (-1.83, -0.63, 0.63, 1.83):
        m.block((x, 1.51, 0.11), (0.086, 2.87, 0.14), "gunmetal")
    for x in (-1.21, 0, 1.21):
        m.block((x, 0.91, 0.12), (1.06, 0.9, 0.09), "vent")
        m.block((x, 2.13, 0.12), (1.06, 0.89, 0.09), "glass")
        m.block((x, 2.55, 0.18), (0.94, 0.06, 0.05), "glow", detail=True)
    m.solid((-2, 0, -0.1), (2, 3, 0.22))


def incline(run):
    def make(m):
        kit.ramp(3, run)(m)
        m.sockets = {"foot": [0, 0, run / 2], "top": [0, 3, -run / 2]}
        m.slope = {"node": "body", "width": 2, "from": "foot", "to": "top"}

    return make


PARTS = {
    **ARCHITECTURE,
    "ramp-short": ((2, 3, 10), incline(10)),
    "ramp-tall": ((2, 3, 12), incline(12)),
    "bridge": ((2, 1.46, 4), span),
    "junction": ((4, 3, 4), junction),
    "rack": ((1.14, 2.74, 4), rack),
    "furnace": ((4.8, 9.8, 6), tower),
    "gantry": ((4, 0.9, 1.45), gantry),
    "hoist": ((2, 3.5, 1.64), hoist),
    "airlock": ((6, 4, 4), portal),
    "truss": ((4, 1.16, 0.38), truss),
    "pier": ((0.92, 10, 0.92), pier),
    "stripe": ((0.3, 0.006, 4), stripe),
    "cables": ((4, 1.47, 0.5), conduit),
    "turbine": ((3, 2.85, 3.04), turbine),
    "core": ((4.9, 9, 4.9), core),
    "louvre": ((4, 3, 0.45), louvre),
}
STOCK = (
    "container",
    "assembly-arm",
    "generator",
    "crate",
    "pillar",
    "sign-sector-a",
    "sign-sector-d",
)


def model(key, level):
    if key in bays.BUILDERS:
        return bays.model(key, level)
    if key in PARTS:
        size, builder = PARTS[key]
        m = bays.Bay(key, level, size)
        builder(m)
    else:
        if key not in STOCK:
            raise ValueError(key)
        name = "arena." + key
        lo, hi = kit.BOXES[name]
        m = bays.Bay(key, level, tuple(b - a for a, b in zip(lo, hi)))
        kit.BUILDERS[name](m)
        if not key.startswith("sign-"):
            m.solid(lo, hi)
    return bays.validate_bounds(m)
