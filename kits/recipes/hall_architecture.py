"""Structural bays using the arena atlas. Y up, local front +Z, distances in metres."""

import math

import shooter_arena as kit


def column(m, x, z, w, h, d, cell):
    m.block((x, h / 2, z), (w, h, d), cell)
    m.solid((x - w / 2, 0, z - d / 2), (x + w / 2, h, z + d / 2))


def arcade(m):
    """Open-sided upper route with splayed supports."""
    m.ports(2, 4)
    m.ports(2, 4, 3, "roof-")
    m.box((-2, 2.65, -2), (2, 3, 2), "steel", {"+y": "deck"})
    m.solid((-2, 2.65, -2), (2, 3, 2), "walkable")
    for s in (-1, 1):
        for z in (-1.76, 1.76):
            column(m, s * 1.78, z, 0.38, 2.65, 0.43, "gunmetal")
            kit.slanted_xy(
                m, (s * 1.77, 1.83), (s * 0.9, 2.72), 0.2, z - 0.16, z + 0.16, "steel"
            )
            m.block((s * 1.78, 0.41, z), (0.43, 0.58, 0.45), "yellow", detail=True)
        m.block((s * 1.91, 2.51, 0), (0.16, 0.27, 3.98), "gunmetal")
        m.block((s * 1.96, 2.55, 0), (0.07, 0.08, 3.45), "glow", detail=True)


def flue(m):
    """Exhaust manifold with stepped reduction and striped crown."""
    n = 12 if m.level else 24
    for y, h, r, c in [
        (0, 0.75, 1.38, "gunmetal"),
        (0.74, 4.7, 1.17, "hull-dark"),
        (5.43, 2.2, 0.96, "steel"),
        (7.62, 3.48, 0.76, "orange"),
    ]:
        m.cylinder((0, y, 0), "y", r, h, n, c)
    for y, r in [
        (1.2, 1.25),
        (4.9, 1.25),
        (6.1, 1.06),
        (8.2, 0.84),
        (9.4, 0.84),
        (10.6, 0.84),
    ]:
        m.cylinder((0, y, 0), "y", r, 0.32, n, "white" if y > 8 else "gunmetal")
    for s in (-1, 1):
        m.cylinder((s * 1.2, 0.4, 0.57), "y", 0.13, 6.6, 8, "orange", detail=True)
    m.solid((-1.2, 0, -1.2), (1.2, 11.1, 1.2))


def ladle(m):
    n = 12 if m.level else 28
    m.cylinder((0, 0.17, 0), "y", 1.14, 1.54, n, "gunmetal", cap="glow-warn")
    for y in (0.22, 1.38):
        m.cylinder((0, y, 0), "y", 1.22, 0.19, n, "orange", cap="gunmetal")
    for s in (-1, 1):
        column(m, s * 1.32, 0, 0.32, 1.28, 0.88, "steel")
    m.cylinder((-1.53, 0.91, 0), "x", 0.22, 3.06, n, "gunmetal", cap="yellow")
    m.solid((-1.14, 0, -1.14), (1.14, 1.71, 1.14))


def vault(m):
    """Curved cleanroom rib with a recessed luminous inner arch."""
    m.ports(2, 0.84)
    for s in (-1, 1):
        column(m, 5.25 * s, 0, 0.58, 2.7, 0.76, "panel")
        m.block((4.946 * s, 1.36, 0), (0.04, 2.46, 0.21), "glow")
    n = 10 if m.level else 20
    # Cut both ends on radial planes. Straight mitres leave wedges of daylight.
    for i in range(n):
        for inner, outer, depth, c in [
            (4.97, 5.53, 0.72, "panel"),
            (4.89, 4.97, 0.23, "glow"),
        ]:
            profile = [
                (r * math.cos(j * math.pi / n), 2.68 + r * math.sin(j * math.pi / n))
                for j, r in [(i, inner), (i, outer), (i + 1, outer), (i + 1, inner)]
            ]
            m.prism("z", profile, -depth / 2, depth / 2, c)
    m.solid((-4, 5.35, -0.36), (4, 8.25, 0.36))


def observation(m):
    """Glazed bay with a projecting instrument sill."""
    column(m, 0, 0, 3.93, 4.26, 0.66, "panel")
    m.block((0, 2.2, 0.34), (3.75, 2.32, 0.19), "glass")
    for x in (-1.83, 0, 1.83):
        m.block((x, 2.22, 0.45), (0.08, 2.45, 0.09), "white")
    m.block((0, 1, 0.54), (3.86, 0.19, 0.52), "teal")
    m.block((0, 3.59, 0.41), (3.52, 0.083, 0.21), "glow")
    for x in (-1.22, 1.22):
        m.block((x, 0.45, 0.352), (0.84, 0.45, 0.08), "vent", detail=True)
    m.solid((-1.93, 0.89, 0.33), (1.93, 1.1, 0.8))


def bench(m):
    for x in (-0.81, 0.81):
        column(m, x, 0, 0.55, 1, 0.87, "panel")
    m.block((0, 1.01, 0), (2.65, 0.14, 1.14), "white")
    m.block((0, 1.37, -0.31), (1.05, 0.64, 0.14), "gunmetal")
    m.block((0, 1.39, -0.23), (0.93, 0.49, 0.032), "glow")
    for x in (-1, 1):
        m.cylinder((x, 1.08, 0), "y", 0.17, 0.48, 10, "teal", cap="steel", detail=True)
    m.solid((-1.325, 0.94, -0.57), (1.325, 1.72, 0.57))


def crane_leg(m):
    """A-frame straddle crane tower with twin bogies."""
    for s in (-1, 1):
        column(m, 0, 2.28 * s, 1.18, 1.12, 1.32, "gunmetal")
        kit.slanted(m, (s * 2.33, 0.84), (s * 0.38, 8.62), 0.65, -0.48, 0.48, "orange")
        for a, b, y in [(2.32, 1.3, 1.05), (1.26, 0.32, 5)]:
            m.solid(
                (-0.48, y, min(s * a, s * b) - 0.33),
                (0.48, y + 3.66, max(s * a, s * b) + 0.33),
            )
        for z in (2, 2.6):
            m.cylinder(
                (-0.63, 0.44, s * z),
                "x",
                0.32,
                1.26,
                12,
                "steel",
                cap="yellow",
                detail=True,
            )
    m.block((0, 8.3, 0), (1.47, 0.44, 2.35), "yellow")
    m.block((0, 4.4, 0), (0.62, 0.27, 3.05), "orange")
    for s in (-1, 1):
        kit.slanted(
            m,
            (s * 1.37, 4.45),
            (-s * 0.55, 7.77),
            0.16,
            -0.19,
            0.19,
            "steel",
            detail=True,
        )


def mast(m):
    column(m, 0, 0, 0.26, 9, 0.26, "steel")
    m.block((0, 0.61, 0), (0.67, 1.22, 0.67), "hazard")
    m.block((0, 8.48, 0), (2.65, 1.38, 0.29), "gunmetal")
    for row in (-1, 1):
        for col in range(-2, 3):
            m.block(
                (col * 0.49, 8.48 + 0.32 * row, 0.16),
                (0.41, 0.5, 0.092),
                "white" if m.level else "glow",
            )
    m.solid((-1.33, 7.79, -0.16), (1.33, 9.17, 0.21))


def reefer(m):
    """Long insulated cargo with compressor end and locking rails."""
    column(m, 0, 0, 7.9, 1.97, 2.88, "panel")
    for s in (-1, 1):
        m.block((s * 3.958, 1, 0), (0.08, 1.74, 2.52), "vent")
        for y in (0.08, 1.91):
            m.block((0, y, s * 1.426), (8, 0.16, 0.148), "gunmetal")
        m.block((0, 0.72, s * 1.45), (7.81, 0.27, 0.055), "orange")
        for x in (-3.82, -2, 0, 2, 3.82):
            m.block((x, 1, s * 1.467), (0.105, 1.74, 0.06), "steel", detail=True)


def annulus(m):
    """Segmented containment torus, open through the centre for a reactor."""
    n = 12 if m.level else 24
    for i in range(n):
        a, b = i * math.tau / n, (i + 1) * math.tau / n
        corners = [
            (r * math.cos(t), r * math.sin(t))
            for r, t in [(3.1, a), (4.6, a), (4.6, b), (3.1, b)]
        ]
        for lo, hi, c in [
            (0, 0.82, "hull-dark"),
            (0.83, 1, "glow"),
            (1.01, 1.33, "steel"),
        ]:
            low = [(x, lo, z) for x, z in corners]
            high = [(x, hi, z) for x, z in corners]
            mid = tuple(sum(v) / 8 for v in zip(*(low + high)))
            for face in [
                low,
                high,
                [low[1], low[2], high[2], high[1]],
                [low[3], low[0], high[0], high[3]],
            ]:
                m.poly(face, c, kit.TILED, outward=mid)
    for s in (-1, 1):
        x = s * 3.68
        m.solid((x - 0.92, 0, -2.76), (x + 0.92, 1.33, 2.76))
        m.solid((-2.76, 0, x - 0.92), (2.76, 1.33, x + 0.92))


def shield(m):
    column(m, 0, 0, 3.86, 8.8, 0.74, "hull-dark")
    for s in (-1, 1):
        x = s * 1.62
        m.block((x, 4.42, 0.48), (0.34, 8.8, 0.55), "steel")
        m.block((s * 1.33, 4.45, 0.4), (0.094, 7.95, 0.11), "glow")
    for y in (1, 4, 7):
        m.block((0, y, 0.395), (2.17, 1.56, 0.14), "grate")
        m.block((0, y + 0.61, 0.48), (1.92, 0.09, 0.07), "teal", detail=True)


def buttress(m):
    m.prism("z", [(-1.85, 0), (1.85, 0), (1.85, 14), (0.91, 14)], -0.72, 0.72, "hull")
    for x, y, w, h in [
        (0, 0, 3.7, 4.9),
        (0.59, 4.9, 2.52, 4.6),
        (1.04, 9.5, 1.62, 4.5),
    ]:
        m.solid((x - w / 2, y, -0.72), (x + w / 2, y + h, 0.72))
    m.block((1.36, 12.88, 0), (1.15, 0.84, 1.56), "steel")
    m.block((0, 0.6, 0), (3.76, 1.2, 1.6), "gunmetal")


def penstock(m):
    m.ports(2, 4, 1.58)
    n = 12 if m.level else 24
    m.cylinder((0, 1.58, -2), "z", 1.29, 4, n, "teal")
    for z in (-1.58, 1.58):
        m.cylinder((0, 1.58, z - 0.12), "z", 1.41, 0.24, n, "steel")
        m.block((0, 0.38, z), (2.68, 0.76, 0.63), "gunmetal")
    m.solid((-1.41, 0, -2), (1.41, 2.99, 2))


def clerestory(m):
    column(m, 0, 0, 3.98, 7, 0.22, "glass")
    for x in (-1.91, -0.64, 0.64, 1.91):
        m.block((x, 3.5, 0.14), (0.13, 7, 0.25), "steel")
    for y in (0.19, 3.47, 6.78):
        m.block((0, y, 0.19), (3.98, 0.17, 0.27), "gunmetal")
    for x in (-1.26, 0, 1.26):
        m.block((x, 5.21, 0.13), (1.04, 3.01, 0.04), "glow", detail=True)


def headgate(m):
    """Sliding flood gate with twin screw jacks and a ribbed steel shutter."""
    column(m, 0, 0, 5.45, 5.65, 0.34, "teal")
    for s in (-1, 1):
        column(m, s * 2.7, 0.16, 0.51, 6.32, 0.82, "steel")
        m.cylinder((s * 2.26, 0.34, 0.43), "y", 0.103, 5.68, 10, "gunmetal")
        m.block((s * 2.26, 5.81, 0.36), (0.65, 0.58, 0.72), "yellow")
    for y in range(5):
        m.block((0, y + 0.53, 0.28), (4.31, 0.27, 0.39), "gunmetal")
        for side in (-1, 1):
            kit.slanted_xy(
                m,
                (0, y + 0.47),
                (side * 2.04, y + 1.41),
                0.12,
                0.23,
                0.36,
                "steel",
                detail=True,
            )
    m.block((0, 5.42, 0.25), (4.31, 0.24, 0.21), "hazard")
    m.block((0, 6.18, 0.21), (5.4, 0.28, 0.54), "steel")


def booth(m):
    """Raised dispatch cabin with a continuous wraparound window band."""
    for x in (-1.68, 1.68):
        for z in (-0.98, 0.98):
            column(m, x, z, 0.27, 2.38, 0.27, "gunmetal")
    m.block((0, 2.5, 0), (3.96, 0.68, 2.58), "orange")
    m.block((0, 3.54, 0), (3.86, 1.45, 2.48), "glass")
    for x in (-1.87, 0, 1.87):
        for z in (-1.22, 1.22):
            m.block((x, 3.54, z), (0.11, 1.55, 0.12), "steel")
    m.block((0, 4.35, 0), (4.38, 0.24, 2.94), "panel")
    m.block((0, 4.2, 1.36), (3.58, 0.08, 0.08), "glow", detail=True)
    m.solid((-2.19, 2.16, -1.47), (2.19, 4.47, 1.47))


ARCHITECTURE = {
    "headgate": ((6, 6.34, 1.46), headgate),
    "booth": ((4.4, 4.47, 3), booth),
    "arcade": ((4, 3, 4), arcade),
    "flue": ((2.84, 11.1, 2.84), flue),
    "ladle": ((3.06, 1.72, 2.46), ladle),
    "vault": ((11.2, 8.26, 0.84), vault),
    "observation": ((4, 4.26, 1.6), observation),
    "bench": ((2.66, 1.72, 1.14), bench),
    "crane-leg": ((1.48, 9, 6), crane_leg),
    "mast": ((2.66, 9.18, 0.68), mast),
    "reefer": ((8, 2, 3), reefer),
    "annulus": ((9.22, 1.33, 9.22), annulus),
    "shield": ((4, 8.84, 1.52), shield),
    "buttress": ((3.88, 14, 1.6), buttress),
    "penstock": ((2.84, 3, 4), penstock),
    "clerestory": ((4, 7, 0.66), clerestory),
}
