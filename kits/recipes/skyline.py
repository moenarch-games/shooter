"""The skyline behind the open yards (kits/skyline.md): towers, works, a reactor, a crane and the far city, each one mesh to be seen from afar.

``arguments`` are the schema version, the edge of the one atlas (``texture``) and the samples of its bake. A piece comes as up to four
meshes: ``<piece>`` with the painted material; ``<piece>.glow``, its windows and light strips, and ``<piece>.beacon``, its warning
lamps, which have no picture and take their colour from the game; and ``<piece>.shadow``, the few boxes the sun sees of it.

Everything is written in metres, Blender's Z up. A piece stands with the middle of its foot at the origin and faces the arena along +Y
(glTF's -Z); nothing ever sees its back, which is left out. The pieces are modelled at 1:40, where the paints and the baking of
``ordnance.py`` have the right grain, and brought to size at the end.
"""
import math

import bmesh
import bpy
from mathutils import Matrix, Vector

RECIPE = "shooter-skyline-v1"
SCALE = 40.0
RIGHT, UP = (-1, 0, 0), (0, 0, 1)  # as the arena sees a front
# How fine a piece is painted, against its neighbours.
DENSITY = {"tower": 1.0, "spire": 0.9, "works": 1.0, "reactor": 0.9, "crane": 0.8, "city": 0.22, "ground": 0.3, "lane": 2.0}

O = {}  # what ordnance.py defines: its paints, shapes and baking


class Building:
    """A piece in metres. ``x`` counts to the left as the arena sees it, ``y`` toward the arena, ``z`` up."""

    def __init__(self):
        self.piece = O["Piece"]()
        self.beacons, self.hulls = [], []

    def block(self, x, y, z, paint, bevel=0.15, hull=False):
        self.piece.box(*([v / SCALE for v in span] for span in (x, y, z)), paint, bevel / SCALE)
        if hull:
            self.hull(x, y, z)

    def hull(self, x, y, z):
        """A box that stands for the piece in the sun's shadow."""
        self.hulls.append(self.piece.box(*([v / SCALE for v in span] for span in (x, y, z)), "light"))
        self.piece.lights.pop()

    def profile(self, outline, middle, depth, paint, bevel=0.2, side=False):
        """An outline of (x, z) seen from the arena, ``depth`` thick around y = ``middle``; with ``side`` one of (y, z), around x."""
        right = (0, 1, 0) if side else (1, 0, 0)
        origin = (middle / SCALE, 0, 0) if side else (0, middle / SCALE, 0)
        self.piece.slab([(u / SCALE, v / SCALE) for u, v in outline], origin, right, UP, depth / SCALE, paint, bevel / SCALE)

    def drum(self, at, profile, paint, sides=16, smooth=40):
        x, y, z = at
        self.piece.lathe((x / SCALE, y / SCALE, z / SCALE), UP, [(r / SCALE, h / SCALE) for r, h in profile], paint, sides, smooth=smooth, ends=(False, True))

    def beam(self, a, b, width, paint):
        a, b = Vector(a) / SCALE, Vector(b) / SCALE
        self.piece.tube([a, b], width / SCALE * 0.7, paint, sides=4, steps=1)

    def window(self, x, z, y):
        """A lit pane on a front at ``y``."""
        self.piece.sheet([(-x[0] / SCALE, z[0] / SCALE), (-x[1] / SCALE, z[0] / SCALE), (-x[1] / SCALE, z[1] / SCALE), (-x[0] / SCALE, z[1] / SCALE)][::-1], (0, (y + 0.06) / SCALE, 0), RIGHT, UP, "light", detail=False)

    def rows(self, x, floors, y, pitch, pane, seed, share):
        """Floors of windows, some of them lit, always the same ones."""
        n = int((x[1] - x[0]) / pitch)
        for row, z in enumerate(floors):
            for i in range(n):
                if math.sin(seed * 12.9898 + row * 78.233 + (i // 2) * 37.719) * 43758.5453 % 1.0 < share:
                    self.window((x[0] + i * pitch + 0.18, x[0] + (i + 1) * pitch - 0.18), (z, z + pane), y)

    def lamp(self, x, y, z, size=0.45):
        self.piece.box(*([(v - size / 2) / SCALE, (v + size / 2) / SCALE] for v in (x, y, z)), "light")
        self.beacons.append(self.piece.lights.pop())

    def grooves(self, x, z, y, columns, rows):
        """The joints between the panels of a front."""
        for i in range(columns):
            for k in range(rows):
                u = [-(x[0] + (x[1] - x[0]) * (i + d) / columns) / SCALE for d in (1, 0)]
                v = [(z[0] + (z[1] - z[0]) * (k + d) / rows) / SCALE for d in (0, 1)]
                self.piece.frame(u, v, (0, y / SCALE, 0), RIGHT, UP, 0.14 / SCALE)

    def louvres(self, x, z, y, count):
        self.piece.vents([-x[1] / SCALE, -x[0] / SCALE], [v / SCALE for v in z], count, (0, y / SCALE, 0), RIGHT, UP)

    def number(self, words, x, z, y, height, paint="white"):
        self.piece.text(words, (x / SCALE, (y + 0.05) / SCALE, z / SCALE), RIGHT, UP, height / SCALE, paint)

    def band(self, x, z, y):
        self.piece.stripes([-x[1] / SCALE, -x[0] / SCALE], [v / SCALE for v in z], (0, y / SCALE, 0), RIGHT, UP, 1.6 / SCALE)


def tower(p):
    """A block of offices and control rooms, 52 m: two pale shoulders clasp a dark core that carries the light."""
    p.profile([(-5.2, 0), (5.2, 0), (5.2, 40), (3.4, 43.5), (-3.4, 43.5), (-5.2, 41)], -0.6, 9.0, "gunmetal")
    p.profile([(3.0, 0), (8.2, 0), (8.2, 27), (6.6, 30.5), (6.6, 41.5), (5.0, 46), (3.0, 46)], 0.3, 11.4, "cream")
    p.profile([(-3.0, 0), (-8.2, 0), (-8.2, 17), (-6.8, 20), (-6.8, 33), (-5.2, 36.5), (-3.0, 36.5)], 0.3, 11.4, "cream")
    p.hull((-7.2, 7.2), (-5, 5.6), (0, 36))
    p.hull((3, 6.4), (-5, 5.6), (36, 46))
    # Braces at the foot, a gallery across the core and the collars of the shoulders.
    for x in (-8.9, 8.9):
        p.profile([(-5, 0), (9.5, 0), (9.5, 2.5), (6.4, 9), (6.0, 15), (-5, 15)], x, 1.5, "gunmetal", side=True)
    p.block((-3.2, 3.2), (3.6, 6.9), (19.2, 22.0), "deck")
    p.block((-6.6, 6.6), (4.6, 6.7), (36.2, 37.4), "orange")
    p.block((2.7, 8.5), (-4, 6.5), (25.2, 26.6), "gunmetal")
    p.block((-8.5, -2.7), (-4, 6.5), (15.2, 16.6), "gunmetal")
    # What stands on the roof.
    p.block((-2.4, 1.6), (-3, 2), (43.2, 46.4), "deck")
    p.drum((4.6, 0, 45.6), [(0.42, 0), (0.30, 4), (0.16, 4.2), (0.10, 9.5)], "steel", 6)
    p.drum((-1.0, -1, 46), [(0.22, 0), (0.08, 6.0)], "steel", 5)
    p.block((3.4, 5.8), (-0.2, 0.2), (49.0, 49.4), "steel", 0)
    p.lamp(4.6, 0, 55.3, 0.6)
    p.lamp(-1.0, -1, 52.1)
    p.lamp(-7.6, 5.9, 20.6)
    # Light: one tall slot, rooms beside it and the gallery's strip.
    p.window((-0.55, 0.55), (23.4, 41.6), 3.9)
    p.window((-2.8, 2.8), (20.3, 21.1), 6.9)
    p.rows((3.3, 7.9), [6, 8.2, 10.4, 12.6, 14.8, 17, 19.2, 21.4, 23.2], 6.0, 0.9, 0.8, 1, 0.45)
    p.rows((3.3, 6.4), [28.6, 30.6, 38.6, 40.4], 6.0, 0.9, 0.8, 2, 0.5)
    p.rows((-7.9, -3.3), [5, 7.2, 9.4, 11.6, 13.4], 6.0, 0.9, 0.8, 3, 0.45)
    p.rows((-6.6, -3.3), [19.5, 21.7, 23.9, 26.1, 28.3, 30.5, 32.7], 6.0, 0.9, 0.8, 4, 0.4)
    # Painted on.
    p.grooves((3.0, 8.2), (0, 25), 6.0, 2, 5)
    p.grooves((3.0, 6.6), (30, 45), 6.0, 2, 3)
    p.grooves((-8.2, -3.0), (0, 15), 6.0, 2, 3)
    p.grooves((-6.8, -3.0), (20, 36), 6.0, 2, 4)
    p.number("07", 4.8, 34.0, 6.0, 2.2, "orange")
    for z in (24, 30, 36):
        p.louvres((1.0, 2.8), (z, z + 4), 3.9, 8)
        p.louvres((-2.8, -1.0), (z, z + 4), 3.9, 8)


def spire(p):
    """A relay mast, 88 m: three blades round a shaft, cut off at different heights, with decks between them."""
    p.profile([(-2.6, 0), (2.6, 0), (1.7, 62), (-1.7, 62)], 0, 5.0, "gunmetal")
    p.profile([(-8.4, 0), (-3.6, 0), (-1.5, 44), (-1.5, 70), (-2.6, 66), (-4.2, 36)], 0.4, 3.4, "cream", 0.25)
    p.profile([(8.4, 0), (3.6, 0), (1.5, 44), (1.5, 82), (2.4, 78), (4.4, 30)], 0.4, 3.4, "cream", 0.25)
    p.profile([(2.0, 0), (9.0, 0), (5.2, 24), (3.0, 52), (2.0, 52)], 0, 2.0, "deck", 0.2, side=True)
    p.hull((-4.5, 4.5), (-2, 4), (0, 30))
    p.hull((-2.6, 2.6), (-2, 2.4), (30, 78))
    for z, r in ((22, 7.6), (40, 6.0), (56, 4.6)):
        p.drum((0, 0.4, z), [(r * 0.55, -1.4), (r, 0), (r, 0.9), (r * 0.8, 1.3)], "gunmetal", 12, 30)
        p.drum((0, 0.4, z + 0.28), [(r + 0.05, 0), (r + 0.05, 0.36)], "light", 12)
    p.block((-3.1, 3.1), (-1.5, 2.6), (62, 65.5), "orange")
    p.drum((0, 0, 65), [(0.9, 0), (0.7, 9), (0.35, 9.3), (0.28, 17), (0.1, 23)], "steel", 6)
    for z, turn in ((70, 1), (75, -1)):
        p.drum((turn * 1.5, 0.9, z), [(0.1, -0.5), (1.5, 0.3), (1.6, 0.4)], "cream", 10)
    p.lamp(0, 0, 88.2, 0.7)
    p.lamp(1.9, 2.3, 79.5)
    p.lamp(-2.0, 2.3, 67.5)
    p.lamp(-7.6, 2.5, 10)
    p.window((-3.9, -3.3), (6, 34), 2.1)
    p.window((3.3, 3.9), (6, 28), 2.1)
    p.grooves((-6.2, -3.9), (0, 30), 2.1, 1, 6)
    p.grooves((3.9, 6.2), (0, 26), 2.1, 1, 5)
    p.band((-3.1, 3.1), (62.4, 63.6), 2.6)


def works(p):
    """A smelting hall, 38 m wide: a saw-tooth roof, three chimneys at one end, a hopper tower at the other and a pipe bridge in front."""
    p.block((-19, 13), (-7, 6), (0, 13), "gunmetal", hull=True)
    teeth = [(-19, 12.8)]
    for i in range(4):
        x = -19 + i * 6.4
        teeth += [(x + 0.4, 18.4), (x + 6.4, 13.2)]
    p.profile([*teeth, (6.6, 12.8)], -0.8, 12.0, "cream")
    p.block((6.6, 13.4), (-6, 6.6), (12.5, 22), "cream", 0.3, hull=True)
    p.block((6.2, 13.8), (-6, 7.1), (20.2, 21.4), "orange")
    p.profile([(13, 0), (19, 0), (19, 15), (17.2, 19), (17.2, 30), (14.4, 30), (14.4, 19), (13, 16)], 0, 8.0, "deck")
    p.hull((13, 19), (-4, 4), (0, 29))
    p.block((13.9, 17.7), (-4.4, 4.5), (26.5, 29), "cream")
    for x, h in ((-16.5, 34), (-12.3, 38), (-8.1, 29)):
        p.drum((x, -3.5, 12), [(1.5, 0), (1.25, h - 15), (1.55, h - 14.6), (1.55, h - 13), (1.2, h - 12.6)], "cream", 10)
        p.drum((x, -3.5, h - 5.5), [(1.42, 0), (1.42, 1.6)], "orange", 10)
        p.drum((x, -3.5, h - 0.4), [(1.0, 0), (1.0, 0.5)], "dark", 10)
        p.hull((x - 1, x + 1), (-4.5, -2.5), (12, h))
        p.lamp(x, -2.0, h - 1.6, 0.4)
    # Ribs on the front with light between them, and the bridge of pipes.
    for i in range(6):
        x = -18 + i * 6.0
        p.profile([(5.8, 0), (8.6, 0), (8.6, 3), (7.0, 12.6), (5.8, 12.6)], x, 0.9, "cream", 0.12, side=True)
        if i < 5:
            p.window((x + 0.9, x + 5.1), (10.4, 11.2), 6.0)
    for y, z, paint in ((9.4, 8.6, "steel"), (10.6, 8.6, "copper"), (10.0, 9.7, "cream")):
        p.beam((-19, y, z), (18, y, z), 0.9, paint)
    for x in (-15, -3, 9):
        p.block((x - 0.4, x + 0.4), (9.0, 11.0), (0, 8.1), "orange", 0.1)
    p.rows((7.0, 13.0), [13.6, 15.6, 17.6], 6.6, 0.95, 0.9, 7, 0.6)
    p.rows((14.6, 17.2), [20, 21.8, 23.6], 4.0, 0.85, 0.8, 8, 0.6)
    p.lamp(15.8, 0, 30.5, 0.6)
    p.grooves((-19, 13), (0, 10), 6.0, 10, 2)
    p.grooves((6.6, 13.4), (13, 20), 6.6, 2, 1)
    p.louvres((-12, -7), (2, 7), 6.0, 7)
    p.louvres((-6, -1), (2, 7), 6.0, 7)
    p.number("SMELT 3", 3.2, 5.0, 6.0, 2.4)
    p.band((13.2, 18.8), (1, 2.4), 4.0)


def reactor(p):
    """A cooling tower with a power block at its foot, 40 m."""
    p.drum((-4, -3, 0), [(13.5, 0), (11.4, 9), (9.6, 19), (8.9, 27), (9.3, 34), (10.2, 40), (9.7, 40.4), (8.8, 38)], "cream", 24)
    p.hull((-14, 6), (-10, 4), (0, 18))
    p.hull((-12.6, 4.6), (-10, 4), (18, 40))
    for z, r in ((12.6, 10.95), (29.0, 9.15)):
        p.drum((-4, -3, z), [(r + 0.1, -0.5), (r + 0.55, -0.5), (r + 0.55, 0.5), (r, 0.6)], "gunmetal", 24)
    p.drum((-4, -3, 36.6), [(9.95, 0), (10.2, 1.1)], "orange", 24)
    p.drum((-4, -3, 29.05), [(9.78, 0), (9.78, 0.35)], "light", 24)
    for i in range(7):
        a = math.radians(18 + 24 * i)
        out = Vector((math.cos(a), math.sin(a), 0))
        foot, knee = Vector((-4, -3, 0)) + out * 16.2, Vector((-4, -3, 12)) + out * 11.2
        p.beam(foot, knee, 1.1, "gunmetal")
    # The block: a dome on a plinth, pipes to the tower and a mast.
    p.block((7, 20), (-7, 6), (0, 9), "gunmetal", hull=True)
    p.drum((13.5, -0.5, 9), [(5.6, 0), (5.6, 3), (5.1, 5.6), (3.8, 7.7), (2.0, 9.0), (0.0, 9.4)], "cream", 20, 50)
    p.drum((13.5, -0.5, 9), [(5.9, 0.2), (5.9, 1.4)], "orange", 20)
    p.hull((9, 18), (-4, 4), (9, 17))
    for z in (4, 6.4):
        p.beam((7.5, 4, z), (2, 9.5, z), 1.3, "copper" if z == 4 else "steel")
    p.drum((18.6, 3, 9), [(0.35, 0), (0.12, 18)], "steel", 6)
    p.lamp(18.6, 3, 27.3, 0.5)
    for a in (40, 90, 140):
        t = math.radians(a)
        p.lamp(-4 + 10.3 * math.cos(t), -3 + 10.3 * math.sin(t), 40.6)
    p.rows((7.6, 19.4), [2.4, 4.4, 6.4], 6.0, 1.0, 0.9, 11, 0.5)
    p.grooves((7, 20), (0, 9), 6.0, 5, 2)


def crane(p):
    """A tower crane over the yard, 44 m: a braced mast, a jib that reaches along the wall and a slung container."""
    for x in (-1.5, 1.5):
        for y in (-1.5, 1.5):
            p.beam((x, y, 0), (x, y, 32), 0.55, "orange")
    for i in range(8):
        z, s = i * 4.0, 1 if i % 2 else -1
        p.beam((-1.5 * s, 1.5, z), (1.5 * s, 1.5, z + 4), 0.3, "orange")
        p.beam((1.5 * s, -1.5, z), (-1.5 * s, -1.5, z + 4), 0.3, "orange")
        p.beam((1.5, -1.5 * s, z), (1.5, 1.5 * s, z + 4), 0.3, "orange")
        p.beam((-1.5, 1.5 * s, z), (-1.5, -1.5 * s, z + 4), 0.3, "orange")
    p.hull((-0.8, 0.8), (-0.8, 0.8), (0, 33))
    p.hull((-12, 30), (-0.3, 0.3), (33.6, 34.4))
    p.block((-3, 3), (-3, 3), (-0.2, 1.6), "deck")
    p.drum((0, 0, 32), [(2.3, 0), (2.3, 0.9), (1.9, 1.3)], "gunmetal", 12)
    # The jib: two chords below, one above, laced together; the short arm with its ballast.
    for y in (-1.1, 1.1):
        p.beam((-13, y, 33.4), (31, y, 33.4), 0.42, "orange")
    p.beam((2, 0, 35.4), (30, 0, 35.0), 0.42, "orange")
    for i in range(14):
        x = 2 + i * 2.0
        for y in (-1.1, 1.1):
            p.beam((x, y if i % 2 else 0, 33.4 if i % 2 else 35.3), (x + 2, 0 if i % 2 else y, 35.3 if i % 2 else 33.4), 0.2, "orange")
    p.profile([(-1.6, 33), (1.6, 33), (0.4, 43.6), (-0.4, 43.6)], 0, 1.0, "gunmetal", 0.1)
    for x in (-12.4, 14, 28):
        p.beam((0, 0, 43.2), (x, 0, 34.6 if x > 0 else 33.8), 0.16, "steel")
    p.block((-13.4, -8.6), (-1.7, 1.7), (30.4, 33.8), "deck", 0.2)
    p.hull((-13, -9), (-1.5, 1.5), (30.4, 33.8))
    p.block((1.2, 4.0), (1.2, 3.8), (29.8, 32.8), "cream", 0.25)
    p.window((1.5, 3.7), (30.8, 32.2), 3.8)
    p.block((19.2, 21.2), (-1.3, 1.3), (32.3, 33.2), "gunmetal")
    for x in (18.2, 22.2):
        p.beam((20.2, 0, 32.4), (x, 0, 24.6), 0.12, "steel")
    p.block((17.0, 23.4), (-1.25, 1.25), (21.9, 24.6), "teal", 0.1, hull=True)
    p.lamp(0, 0, 44.1, 0.6)
    p.lamp(31, 0, 34.0)
    p.lamp(-13.2, 0, 34.4)


def city(p):
    """The far city, 150 m wide: two rows of blocks that rise to two hearts, seen through the haze."""
    def chance(i, k):
        return math.sin(i * 12.9898 + k * 78.233) * 43758.5453 % 1.0

    i = 0
    for y, low, tall, paint in ((-3, 0.55, 46, "deck"), (-14, 1.0, 88, "gunmetal")):
        x = -76.0
        while x < 70:
            i += 1
            wide = 5.5 + 7.5 * chance(i, 1)
            heart = max(math.exp(-(((x + 34) / 17) ** 2)), 0.72 * math.exp(-(((x - 27) / 24) ** 2)))
            high = tall * (0.20 + 0.10 * chance(i, 2) + heart * (0.45 + 0.35 * chance(i, 3)))
            a, b, kind = x, x + wide, int(4 * chance(i, 4))
            step, in_ = high * (0.55 + 0.2 * chance(i, 5)), wide * 0.24
            outline = [
                [(a, 0), (b, 0), (b, step), (b - in_, step + in_), (b - in_, high), (a, high)],
                [(a, 0), (b, 0), (b - in_ * 0.5, high * 0.82), (a + in_, high), (a + in_ * 0.5, high * 0.9)],
                [(a, 0), (b, 0), (b, high * 0.88), (a + in_, high), (a + in_, step), (a, step - in_)],
                [(a, 0), (b, 0), (b, step), (b - in_, step), (b - in_, high), (a + in_, high), (a + in_, step * 0.8), (a, step * 0.8)],
            ][kind]
            p.profile(outline, y, 8.0, paint, 0.25)
            left, right = a + in_ + 0.3, b - in_ - 0.3
            p.rows((left, right), [3 + 2.6 * k for k in range(int((high * 0.8 - 3) / 2.6))], y + 4, 1.25, 1.0, i, 0.34)
            if heart > 0.5 and chance(i, 6) > 0.35:
                p.beam((left + 0.6, y, high - 2), (left + 0.6, y, high + 9), 0.45, "steel")
                p.lamp(left + 0.6, y, high + 9.4, 1.0)
            x += wide + (1.2 + 3 * chance(i, 7)) * low


TILE = 60.0


def ground(p):
    """A tile of the yard floor, 60 m square: plates, a road with its lines, drains."""
    h = TILE / 2 / SCALE
    flat = ((1, 0, 0), (0, 1, 0))
    p.piece.sheet([(-h, -h), (h, -h), (h, h), (-h, h)], (0, 0, 0), *flat, "deck", detail=False)
    step = TILE / 6 / SCALE
    for i in range(6):
        for k in range(6):
            u, v = -h + i * step, -h + k * step
            p.piece.frame([u, u + step], [v, v + step], (0, 0, 0), *flat, 0.16 / SCALE)
    m = 1 / SCALE
    p.piece.sheet([(-30 * m, 4 * m), (30 * m, 4 * m), (30 * m, 13 * m), (-30 * m, 13 * m)], (0, 0, 0.0012), *flat, "dark")
    for z in (4.6, 12.0):
        p.piece.sheet([(-30 * m, z * m), (30 * m, z * m), (30 * m, (z + 0.35) * m), (-30 * m, (z + 0.35) * m)], (0, 0, 0.0016), *flat, "hazard")
    for i in range(10):
        x = -29 + i * 6.0
        p.piece.sheet([(x * m, 8.3 * m), ((x + 3) * m, 8.3 * m), ((x + 3) * m, 8.7 * m), (x * m, 8.7 * m)], (0, 0, 0.0016), *flat, "white")
    for x, y in ((-20, -15), (10, -25), (20, 20), (-10, 25)):
        p.piece.vents([(x - 2.4) * m, (x + 2.4) * m], [(y - 2.4) * m, (y + 2.4) * m], 6, (0, 0, 0), *flat)


def lane(p):
    """The stencil on a way out of the middle: three chevrons between two lines. It lies on the arena's own floor."""
    for s in (-1, 1):
        for y in (0, -1.05, -2.1):
            corners = [(s * x, y + d) for x, d in ((0.0, 0.25), (0.80, -0.22), (0.80, -0.42), (0.0, 0.05))]
            p.piece.sheet([(x / SCALE, v / SCALE) for x, v in (corners if s < 0 else corners[::-1])], (0, 0, 0.004 / SCALE), (1, 0, 0), (0, 1, 0), "hazard", detail=False)
        p.piece.sheet([(x / SCALE, y / SCALE) for x, y in ((s * 1.14 - 0.045, -2.95), (s * 1.14 + 0.045, -2.95), (s * 1.14 + 0.045, 0.85), (s * 1.14 - 0.045, 0.85))], (0, 0, 0.004 / SCALE), (1, 0, 0), (0, 1, 0), "cream", detail=False)


PIECES = {"tower": tower, "spire": spire, "works": works, "reactor": reactor, "crane": crane, "city": city, "ground": ground, "lane": lane}


def front_only(thing):
    """Takes away what faces straight away from the arena or lies on the ground."""
    bm = bmesh.new()
    bm.from_mesh(thing.data)
    foot = 0.05 / SCALE
    gone = [f for f in bm.faces if f.normal.y < -0.99 or (f.normal.z < -0.99 and all(v.co.z < foot for v in f.verts))]
    bmesh.ops.delete(bm, geom=gone, context="FACES")
    bm.to_mesh(thing.data)
    bm.free()


def generate(output_path, arguments, inputs):
    if set(arguments) != {"schemaVersion", "texture", "samples"} or arguments["schemaVersion"] != 1:
        raise ValueError("shooter-skyline arguments must be {schemaVersion: 1, texture, samples}")
    O.update(inputs.load_source("base"))
    O["DENSITY"].update(DENSITY)
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete()
    O["MATERIALS"].update({name: O["material"](name, *paint) for name, paint in O["PAINTS"].items()} | {"light": O["light"]()})
    lows, highs, plain = [], [], []
    for name, build in PIECES.items():
        building = Building()
        build(building)
        piece = building.piece
        copies = [thing.copy() for thing in piece.solids]
        for copy in copies:
            copy.data = copy.data.copy()
            bpy.context.collection.objects.link(copy)
        lows.append(O["join"](piece.solids, name))
        highs.append(O["join"](copies + piece.details, f"{name}.high"))
        front_only(lows[-1])
        for things, kind in ((piece.lights, "glow"), (building.beacons, "beacon"), (building.hulls, "shadow")):
            if things:
                plain.append(O["join"](things, f"{name}.{kind}"))
    O["unwrap"](lows)
    images = O["bake"](lows, highs, arguments["texture"], arguments["samples"])
    for name in ("normal", "orm"):
        images[name].scale(arguments["texture"] // 2, arguments["texture"] // 2)  # the air takes what is finer
        images[name].pack()
    coat = O["finish"](images)
    for high in highs:
        bpy.data.objects.remove(high)
    facts = {}
    bpy.ops.object.select_all(action="DESELECT")
    for thing in lows + plain:
        thing.hide_render = False
        thing.data.transform(Matrix.Scale(SCALE, 4))
        triangulate = thing.modifiers.new("triangles", "TRIANGULATE")
        triangulate.keep_custom_normals = True
        if thing in lows:
            thing.data.materials.clear()
            thing.data.materials.append(coat)
            thing.data.polygons.foreach_set("material_index", [0] * len(thing.data.polygons))
        thing.select_set(True)
        facts[thing.name] = sum(len(polygon.vertices) - 2 for polygon in thing.data.polygons)
    bpy.ops.export_scene.gltf(filepath=output_path, export_format="GLB", use_selection=True, export_yup=True, export_apply=True, export_texcoords=True, export_normals=True, export_tangents=True, export_vertex_color="NONE",
                              export_image_format="AUTO", export_animations=False, export_cameras=False, export_lights=False, export_extras=False)  # fmt: skip
    return {"recipe": RECIPE, "unit": "meter", "axes": "right-handed-y-up", "pieces": facts}
