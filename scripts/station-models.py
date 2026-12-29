"""Models the resupply stations' machines and pads and bakes their paint (scripts/station-models.sh).

    blender -b --factory-startup --python-exit-code 1 -P scripts/station-models.py -- OUT

OUT gets stations.glb (per resource a `body` that casts the shadow, a `pad` and a `glow`), color.png, normal.png and
orm.png for the one atlas they share, and review.png. Metres, Blender's Z up: the pad's middle is the origin, the
machine stands along the pad's back edge (+Y, glTF's -Z) and faces the robot on the pad (-Y, glTF's +Z).

What the outline needs is geometry (`Part.solid`). Stripes, seams, bolts and lettering are laid a few millimetres
over it (`Part.detail`) and only reach the game through the bake.
"""
import math
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

OUT = Path(sys.argv[sys.argv.index("--") + 1]).resolve()
SIZE = 2048
# The machine's back stands this far behind the pad's middle, inside the station's 2 m reach.
BACK = 1.96
REACH = 2.0
PAD = 0.02
# A machine's triangles where it is under 60 pixels a metre.
FAR = 450

# Linear-light colours, metallic, roughness, and how much the paint chips at its edges.
PAINTS = {
    "cream": ((0.50, 0.47, 0.39), 0.0, 0.52, 1.0),
    "gunmetal": ((0.035, 0.045, 0.055), 0.55, 0.46, 0.8),
    "dark": ((0.012, 0.014, 0.017), 0.1, 0.62, 0.4),
    "steel": ((0.36, 0.38, 0.40), 1.0, 0.34, 0.0),
    "copper": ((0.62, 0.27, 0.12), 1.0, 0.30, 0.0),
    "brass": ((0.66, 0.42, 0.13), 1.0, 0.28, 0.0),
    "rubber": ((0.014, 0.014, 0.015), 0.0, 0.78, 0.0),
    "teal": ((0.012, 0.105, 0.092), 0.0, 0.50, 1.0),
    "hazard": ((0.72, 0.36, 0.02), 0.0, 0.52, 0.8),
    "white": ((0.80, 0.80, 0.80), 0.0, 0.60, 0.0),
    "deck": ((0.075, 0.085, 0.095), 0.45, 0.55, 0.5),
    "energy": ((0.03, 0.34, 0.46), 0.0, 0.46, 1.0),
    "fuel": ((0.74, 0.27, 0.015), 0.0, 0.46, 1.0),
    "ammo": ((0.55, 0.035, 0.022), 0.0, 0.46, 1.0),
}
# The pads' floor paint, as vertex colours over the atlas' white.
TINTS = {"energy": (0.05, 0.62, 0.85), "fuel": (0.95, 0.40, 0.02), "ammo": (0.88, 0.09, 0.06)}
WORDS = {"energy": "RECHARGE", "fuel": "REFUEL", "ammo": "RELOAD"}

MATERIALS = {}


def at(x, d, h):
    """A place on the machine: `d` metres forward of its back, `h` over the floor."""
    return Vector((x, BACK - d, h))


class Part:
    """The meshes of one piece: its outline and the detail baked onto it."""

    def __init__(self):
        self.solids, self.details = [], []

    def put(self, bm, paint, detail=False, smooth=None):
        data = bpy.data.meshes.new("part")
        bm.normal_update()
        bm.to_mesh(data)
        bm.free()
        data.materials.append(MATERIALS[paint])
        data.shade_smooth()
        data.set_sharp_from_angle(angle=math.radians(35 if smooth is None else smooth))
        thing = bpy.data.objects.new("part", data)
        bpy.context.collection.objects.link(thing)
        (self.details if detail else self.solids).append(thing)
        return thing

    def box(self, x, d, h, paint, bevel=0.012, detail=False, turn=None):
        """A box between pairs of `x`, `d` and `h`, its edges chamfered; `turn` about its middle."""
        low, high = at(x[0], d[1], h[0]), at(x[1], d[0], h[1])
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1)
        middle, size = (low + high) / 2, high - low
        bmesh.ops.scale(bm, vec=size, verts=bm.verts)
        if bevel:
            bmesh.ops.bevel(bm, geom=bm.edges[:], offset=min(bevel, min(size) * 0.45), segments=1, affect="EDGES")
        if turn:
            bmesh.ops.rotate(bm, matrix=turn, verts=bm.verts)
        bmesh.ops.translate(bm, vec=middle, verts=bm.verts)
        return self.put(bm, paint, detail)

    def lathe(self, base, axis, profile, paint, sides=16, detail=False, smooth=None):
        """A turned part: `profile` lists (radius, distance along `axis` from `base`)."""
        bm = bmesh.new()
        turn = Vector((0, 0, 1)).rotation_difference(Vector(axis)).to_matrix()
        rings = []
        for radius, along in profile:
            if radius < 1e-5:
                rings.append([bm.verts.new(base + turn @ Vector((0, 0, along)))])
                continue
            rings.append([
                bm.verts.new(base + turn @ Vector((radius * math.cos(a), radius * math.sin(a), along)))
                for a in (2 * math.pi * (i + 0.5) / sides for i in range(sides))
            ])
        for a, b in zip(rings, rings[1:]):
            for i in range(sides):
                j = (i + 1) % sides
                corners = [a[i % len(a)], a[j % len(a)], b[j % len(b)], b[i % len(b)]]
                bm.faces.new(dict.fromkeys(corners))
        for ring, flip in ((rings[0], True), (rings[-1], False)):
            if len(ring) > 1:
                bm.faces.new(ring[::-1] if flip else ring)
        return self.put(bm, paint, detail, smooth)

    def column(self, x, d, h, radius, paint, sides=16, chamfer=0.01, detail=False):
        c = min(chamfer, radius * 0.4, (h[1] - h[0]) * 0.4)
        length = h[1] - h[0]
        profile = [(radius - c, 0), (radius, c), (radius, length - c), (radius - c, length)] if c else [(radius, 0), (radius, length)]
        return self.lathe(at(x, d, h[0]), (0, 0, 1), profile, paint, sides, detail)

    def tube(self, points, radius, paint, sides=10, steps=6, detail=False):
        """A hose or pipe through `points`, rounded between them."""
        points = [Vector(p) for p in points]
        ends = [2 * points[0] - points[1], *points, 2 * points[-1] - points[-2]]
        path = []
        for a, b, c, d in zip(ends, ends[1:], ends[2:], ends[3:]):
            for i in range(steps):
                t = i / steps
                path.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t**3))
        path.append(points[-1])
        bm = bmesh.new()
        rings, side = [], None
        for i, p in enumerate(path):
            along = (path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]).normalized()
            if side is None:
                side = along.orthogonal()
            side = (side - along * side.dot(along)).normalized()
            up = along.cross(side)
            rings.append([
                bm.verts.new(p + radius * (math.cos(a) * side + math.sin(a) * up))
                for a in (2 * math.pi * k / sides for k in range(sides))
            ])
        for a, b in zip(rings, rings[1:]):
            for i in range(sides):
                bm.faces.new((a[i], a[(i + 1) % sides], b[(i + 1) % sides], b[i]))
        bm.faces.new(rings[0][::-1])
        bm.faces.new(rings[-1])
        return self.put(bm, paint, detail, 60)

    def prism(self, outline, x, paint, bevel=0.012):
        """An outline of (d, h) corners pulled along X."""
        bm = bmesh.new()
        ends = [[bm.verts.new(at(side, d, h)) for d, h in outline] for side in x]
        for i in range(len(outline)):
            j = (i + 1) % len(outline)
            bm.faces.new((ends[0][i], ends[0][j], ends[1][j], ends[1][i]))
        bm.faces.new(ends[0][::-1])
        bm.faces.new(ends[1])
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        bmesh.ops.bevel(bm, geom=bm.edges[:], offset=bevel, segments=1, affect="EDGES")
        return self.put(bm, paint)

    def sheet(self, corners, origin, right, up, paint, depth=0.0, detail=True):
        """A flat shape of (u, v) corners on the plane through `origin`, `depth` thick toward its front."""
        right, up = Vector(right), Vector(up)
        front = right.cross(up)
        bm = bmesh.new()
        top = [bm.verts.new(origin + right * u + up * v + front * depth) for u, v in corners]
        bm.faces.new(top)
        if depth:
            low = [bm.verts.new(origin + right * u + up * v) for u, v in corners]
            for i in range(len(top)):
                j = (i + 1) % len(top)
                bm.faces.new((low[i], low[j], top[j], top[i]))
        bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 4])
        return self.put(bm, paint, detail)

    def text(self, words, origin, right, up, height, paint, detail=True, width=None):
        """Lettering centred on `origin`, `height` metres tall."""
        curve = bpy.data.curves.new("text", "FONT")
        curve.body, curve.align_x, curve.align_y = words, "CENTER", "CENTER"
        curve.font = FONT
        curve.resolution_u = 2
        thing = bpy.data.objects.new("text", curve)
        bpy.context.collection.objects.link(thing)
        bpy.context.view_layer.update()
        data = bpy.data.meshes.new_from_object(thing.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        bpy.data.objects.remove(thing)
        bm = bmesh.new()
        bm.from_mesh(data)
        tall = max(v.co.y for v in bm.verts) - min(v.co.y for v in bm.verts)
        scale = height / tall
        right, up = Vector(right), Vector(up)
        for v in bm.verts:
            v.co = origin + (right * v.co.x + up * v.co.y) * scale
        return self.put(bm, paint, detail)

    def stripes(self, x, h, d, pitch=0.09):
        """Hazard stripes on a front face at depth `d`: yellow with leaning black bars."""
        lean = (h[1] - h[0]) * 0.8
        front = at(0, d + 0.0015, 0)
        self.sheet([(x[0], h[0]), (x[1], h[0]), (x[1], h[1]), (x[0], h[1])], front, (1, 0, 0), (0, 0, 1), "hazard")
        front = at(0, d + 0.0025, 0)
        u = x[0] - lean
        while u < x[1]:
            corners = [(u, h[0]), (u + pitch / 2, h[0]), (u + pitch / 2 + lean, h[1]), (u + lean, h[1])]
            corners = clip(corners, x)
            if len(corners) > 2:
                self.sheet(corners, front, (1, 0, 0), (0, 0, 1), "dark")
            u += pitch

    def bolts(self, places, radius=0.014):
        """Hexagonal heads on front faces: (x, h, depth of the face)."""
        for x, h, d in places:
            self.lathe(at(x, d, h), (0, -1, 0), [(radius * 1.35, 0), (radius * 1.35, 0.001), (radius, 0.001), (radius * 0.85, 0.0045)], "steel", 6, detail=True)

    def seam(self, x, h, d, width=0.006):
        """A panel's outline on a front face, as a dark groove."""
        for a, b in (((x[0], h[0]), (x[1], h[0] + width)), ((x[0], h[1] - width), (x[1], h[1])),
                     ((x[0], h[0]), (x[0] + width, h[1])), ((x[1] - width, h[0]), (x[1], h[1]))):  # fmt: skip
            self.sheet([a, (b[0], a[1]), b, (a[0], b[1])], at(0, d + 0.001, 0), (1, 0, 0), (0, 0, 1), "dark")

    def vents(self, x, h, d, count):
        """Louvres on a front face."""
        step = (h[1] - h[0]) / count
        for i in range(count):
            low = h[0] + i * step
            self.sheet([(x[0], low), (x[1], low), (x[1], low + step * 0.55), (x[0], low + step * 0.55)], at(0, d + 0.0015, 0), (1, 0, 0), (0, 0, 1), "dark")


def clip(corners, x):
    """A convex outline cut to `x`'s span."""
    for side, sign in ((x[0], 1), (x[1], -1)):
        kept = []
        for a, b in zip(corners, corners[1:] + corners[:1]):
            inside_a, inside_b = sign * (a[0] - side) >= 0, sign * (b[0] - side) >= 0
            if inside_a:
                kept.append(a)
            if inside_a != inside_b:
                t = (side - a[0]) / (b[0] - a[0])
                kept.append((side, a[1] + t * (b[1] - a[1])))
        corners = kept
    return corners


def bolt_icon():
    return [[(0.10, 0.5), (-0.30, -0.08), (-0.03, -0.08), (-0.10, -0.5), (0.30, 0.10), (0.04, 0.10)]]


def drop_icon():
    round_part = [(0.33 * math.cos(a), -0.17 + 0.33 * math.sin(a)) for a in (math.radians(152 + i * 236 / 14) for i in range(15))]
    return [[(0.0, 0.5), *round_part]]


def shell_icon():
    shells = []
    for x in (-0.34, 0.0, 0.34):
        w = 0.125
        shells.append([(x - w, -0.5), (x + w, -0.5), (x + w, -0.38), (x - w, -0.38)])
        shells.append([(x - w, -0.33), (x + w, -0.33), (x + w, 0.14), (x + w * 0.72, 0.34), (x, 0.5), (x - w * 0.72, 0.34), (x - w, 0.14)])
    return shells


ICONS = {"energy": bolt_icon, "fuel": drop_icon, "ammo": shell_icon}


def common(body, glow, kind):
    """What every station has: the plinth, the mast behind and the lit sign on it, seen over cover."""
    body.box((-0.64, 0.64), (0.0, 0.56), (0.0, 0.11), "gunmetal", 0.022)
    body.stripes((-0.56, 0.56), (0.03, 0.085), 0.56)
    body.box((-0.075, 0.075), (0.02, 0.12), (0.1, 2.1), "gunmetal")
    for side in (-1, 1):
        x = sorted((side * 0.075, side * 0.2))
        body.box(x, (0.035, 0.085), (1.9, 1.95), "steel", 0.006)
    # The sign: an eight-sided box, its face sunk in a frame of the resource's paint, lit on both sides.
    w, h, c, middle = 0.36, 0.27, 0.09, 2.27
    ring = [(-w + c, -h), (w - c, -h), (w, -h + c), (w, h - c), (w - c, h), (-w + c, h), (-w, h - c), (-w, -h + c)]
    body.sheet([(u, v + middle) for u, v in ring], at(0, 0.02, 0), (1, 0, 0), (0, 0, 1), "gunmetal", 0.14, detail=False)
    back = body.solids.pop()
    # The back face, which a sheet leaves open.
    bm = bmesh.new()
    bm.from_mesh(back.data)
    bmesh.ops.holes_fill(bm, edges=[e for e in bm.edges if e.is_boundary])
    bpy.data.objects.remove(back)
    body.put(bm, "gunmetal")
    for d, right in ((0.16, 1), (0.02, -1)):
        for i, a in enumerate(ring):
            b = ring[(i + 1) % 8]
            inner = [(u * 0.90, v * 0.87) for u, v in (a, b)]
            depth = 0.014
            body.sheet([a, b, inner[1], inner[0]], at(0, d, middle), (right, 0, 0), (0, 0, 1), kind, depth, detail=False)
        for outline in ICONS[kind]():
            glow.sheet([(u * 0.38, v * 0.38) for u, v in outline], at(0, d, middle), (right, 0, 0), (0, 0, 1), "white", 0.012, detail=False)
    # A light along the sign's top edge, for whoever looks down from a deck.
    glow.box((-0.24, 0.24), (0.07, 0.11), (middle + h - 0.002, middle + h + 0.018), "white", 0)


def energy(body, glow):
    # The cabinet, its console leaning back, with the charge bars on its front.
    body.prism([(0.1, 0.1), (0.44, 0.1), (0.44, 1.0), (0.30, 1.22), (0.1, 1.22)], (-0.215, 0.215), "cream", 0.018)
    body.box((-0.15, 0.15), (0.40, 0.455), (0.44, 0.96), "dark", 0.012)
    for i in range(5):
        glow.box((-0.115, 0.115), (0.45, 0.466), (0.49 + i * 0.09, 0.545 + i * 0.09), "white", 0)
    body.seam((-0.17, 0.17), (0.15, 0.38), 0.44)
    body.vents((-0.13, 0.13), (0.18, 0.35), 0.44, 5)
    body.box((-0.215, 0.215), (0.1, 0.449), (1.0, 1.03), "energy", 0.004)
    # Two capacitor stacks: ribbed insulators and lit coils on a core, copper bars from their heads to the sign.
    for side in (-1, 1):
        x = side * 0.43
        body.column(x, 0.28, (0.1, 0.24), 0.185, "gunmetal", 12, 0.02)
        body.column(x, 0.28, (0.24, 1.62), 0.085, "steel", 6, 0)
        for i in range(4):
            low = 0.27 + i * 0.34
            body.lathe(at(x, 0.28, low), (0, 0, 1), [(0.11, 0), (0.165, 0.035), (0.125, 0.085), (0.165, 0.135), (0.11, 0.17)], "cream" if i != 3 else "energy", 12)
            if i < 3:
                glow.lathe(at(x, 0.28, low + 0.18), (0, 0, 1), [(0.118, 0), (0.118, 0.15)], "white", 12, smooth=60)
        body.lathe(at(x, 0.28, 1.46), (0, 0, 1), [(0.15, 0), (0.15, 0.09), (0.06, 0.17), (0.05, 0.25)], "gunmetal", 12)
        body.tube([at(x, 0.28, 1.68), at(x, 0.24, 1.86), at(side * 0.36, 0.14, 1.99), at(side * 0.22, 0.10, 2.06)], 0.024, "copper", 6, 3)
        # Bus bars along the foot, from the cabinet to the stack.
        for d in (0.2, 0.34):
            body.box(sorted((side * 0.2, side * 0.3)), (d - 0.018, d + 0.018), (0.15, 0.2), "copper", 0.004)
    # The charge arm: a hinge on the console, a jointed boom and the plug held out to the robot.
    body.lathe(at(-0.09, 0.27, 1.27), (1, 0, 0), [(0.06, 0), (0.075, 0.015), (0.075, 0.165), (0.06, 0.18)], "steel", 12)
    boom = Matrix.Rotation(math.radians(12), 3, "X")
    body.box((-0.035, 0.035), (0.27, 0.62), (1.26, 1.34), "energy", 0.012, turn=boom)
    body.box((-0.095, 0.095), (0.58, 0.76), (1.12, 1.30), "gunmetal", 0.03)
    body.box((-0.075, 0.075), (0.70, 0.80), (1.14, 1.28), "cream", 0.02)
    for x in (-0.04, 0.04):
        body.lathe(at(x, 0.79, 1.21), (0, -1, 0), [(0.022, 0), (0.022, 0.06), (0.014, 0.075)], "copper", 8)
    glow.lathe(at(0, 0.798, 1.21), (0, -1, 0), [(0.014, 0), (0.014, 0.012)], "white", 8)
    # Its cable hangs in a loop to the cabinet's side.
    body.tube([at(0.09, 0.67, 1.2), at(0.2, 0.68, 1.08), at(0.27, 0.6, 0.78), at(0.27, 0.5, 0.62), at(0.2, 0.40, 0.66)], 0.022, "rubber", 6, 3)
    body.text("HV", at(0, 0.302, 1.12) + Vector((0, -0.055, 0)), (1, 0, 0), Vector((0, 0.54, 0.84)), 0.06, "dark")
    body.bolts([(x, h, 0.44) for x in (-0.19, 0.19) for h in (0.16, 0.95)])


def fuel(body, glow):
    # The tank: domed, hooped, with a sight gauge down its front.
    x, d, r = -0.29, 0.31, 0.27
    body.lathe(at(x, d, 0.1), (0, 0, 1), [(0.2, 0), (0.2, 0.06), (r, 0.13), (r, 1.42), (r * 0.93, 1.5), (r * 0.6, 1.60), (0.0, 1.63)], "cream", 16, smooth=40)
    body.column(x, d, (0.36, 0.41), r + 0.014, "gunmetal", 16, 0)
    body.column(x, d, (1.40, 1.45), r + 0.014, "gunmetal", 16, 0)
    body.column(x, d, (1.12, 1.30), r + 0.004, "fuel", 16, 0)
    body.box((x - 0.06, x + 0.06), (d + r - 0.03, d + r + 0.035), (0.46, 1.07), "gunmetal", 0.014)
    glow.box((x - 0.026, x + 0.026), (d + r + 0.03, d + r + 0.043), (0.50, 1.03), "white", 0)
    for i in range(6):
        h = 0.53 + i * 0.094
        body.box((x + 0.03, x + 0.052), (d + r + 0.03, d + r + 0.037), (h, h + 0.008), "white", 0, detail=True)
    # The filler neck on the dome, and the pipe over to the pump with its valve wheel.
    body.lathe(at(x, d, 1.70), (0, 0, 1), [(0.075, 0), (0.075, 0.05), (0.055, 0.06), (0.055, 0.1)], "steel", 12)
    body.tube([at(x, d, 1.78), at(x + 0.02, d, 1.87), at(x + 0.14, d, 1.91), at(x + 0.42, d, 1.91), at(x + 0.56, d, 1.86), at(x + 0.58, d, 1.72), at(x + 0.58, d, 1.5)], 0.034, "steel", 8, 2)
    body.lathe(at(0.0, d, 1.91), (1, 0, 0), [(0.05, 0), (0.05, 0.06)], "gunmetal", 10)
    body.lathe(at(0.03, d + 0.02, 1.91), (0, -1, 0), [(0.014, 0), (0.014, 0.09)], "steel", 6)
    wheel = [at(0.03 + 0.07 * math.cos(a), d + 0.105, 1.91 + 0.07 * math.sin(a)) for a in (math.radians(i * 45) for i in range(9))]
    body.tube(wheel, 0.012, "ammo", 4, 1)
    body.box((-0.035, 0.095), (d + 0.099, d + 0.111), (1.902, 1.918), "ammo", 0)
    body.box((0.022, 0.038), (d + 0.099, d + 0.111), (1.845, 1.975), "ammo", 0)
    # The pump cabinet: a cream door in a dark frame, the display, the lever.
    body.prism([(0.08, 0.1), (0.48, 0.1), (0.48, 1.22), (0.36, 1.5), (0.08, 1.5)], (0.06, 0.58), "gunmetal", 0.02)
    body.box((0.095, 0.545), (0.46, 0.496), (0.15, 0.80), "cream", 0.012)
    body.box((0.095, 0.545), (0.46, 0.492), (0.86, 1.17), "dark", 0.01)
    glow.box((0.13, 0.36), (0.48, 0.5), (1.03, 1.13), "white", 0)
    for i in range(4):
        glow.box((0.13 + i * 0.06, 0.17 + i * 0.06), (0.48, 0.5), (0.93, 0.965), "white", 0)
    body.seam((0.125, 0.515), (0.18, 0.77), 0.496)
    body.vents((0.17, 0.33), (0.22, 0.36), 0.496, 4)
    body.text("FUEL", at(0.32, 0.4985, 0.66), (1, 0, 0), (0, 0, 1), 0.085, "fuel")
    body.stripes((0.14, 0.50), (0.42, 0.50), 0.496, 0.08)
    body.bolts([(px, h, 0.496) for px in (0.115, 0.525) for h in (0.17, 0.78)])
    # The nozzle in its cradle, and the hose from the cabinet's head round to it.
    nozzle = 0.47
    body.box((nozzle - 0.055, nozzle + 0.055), (0.48, 0.54), (0.95, 1.10), "gunmetal", 0.01)
    body.box((nozzle - 0.03, nozzle + 0.03), (0.53, 0.60), (0.90, 1.12), "fuel", 0.014)
    body.lathe(at(nozzle, 0.565, 0.91), (0, -0.35, -1), [(0.02, 0), (0.017, 0.16), (0.012, 0.17)], "steel", 8)
    body.box((nozzle - 0.012, nozzle + 0.012), (0.60, 0.635), (0.93, 1.07), "steel", 0.004)
    body.lathe(at(0.54, 0.3, 1.49), (0, 0, 1), [(0.05, 0), (0.05, 0.05), (0.03, 0.06)], "steel", 10)
    body.tube([at(0.54, 0.3, 1.52), at(0.56, 0.32, 1.68), at(0.62, 0.42, 1.76), at(0.67, 0.55, 1.62), at(0.67, 0.62, 1.1), at(0.65, 0.64, 0.6), at(0.58, 0.65, 0.42), at(0.49, 0.66, 0.5), at(0.46, 0.64, 0.75), at(nozzle, 0.585, 1.0), at(nozzle, 0.565, 1.1)], 0.026, "rubber", 6, 3)


def round_of(body, x, d, h, radius, length, tip, paint, sides=8):
    """A round standing on its base: a rimmed case, a driving band and a pointed head."""
    body.lathe(at(x, d, h), (0, 0, 1), [(radius, 0), (radius * 0.94, 0.03), (radius * 0.94, length)], "brass", sides, smooth=50)
    body.lathe(at(x, d, h + length), (0, 0, 1), [(radius * 0.88, 0), (radius * 0.86, tip * 0.3), (radius * 0.58, tip * 0.7), (0.0, tip)], paint, sides, smooth=50)


def ammo(body, glow):
    # An armoured rack: a back plate, two cheeks and a hood, open to the front so the rounds show.
    body.box((-0.55, 0.55), (0.1, 0.16), (0.1, 1.62), "gunmetal")
    for side in (-1, 1):
        x = sorted((side * 0.53, side * 0.61))
        body.prism([(0.1, 0.1), (0.52, 0.1), (0.52, 0.62), (0.44, 0.74), (0.44, 1.62), (0.1, 1.62)], x, "cream", 0.014)
        glow.box(sorted((side * 0.555, side * 0.585)), (0.435, 0.45), (0.84, 1.52), "white", 0)
    body.prism([(0.08, 1.60), (0.50, 1.60), (0.50, 1.70), (0.30, 1.90), (0.08, 1.90)], (-0.63, 0.63), "cream", 0.018)
    body.box((-0.63, 0.63), (0.3, 0.512), (1.60, 1.635), "ammo", 0.006)
    # The counter under the hood's edge: rounds left in the rack.
    lean = math.radians(-45)
    for i in range(6):
        glow.box((-0.29 + i * 0.1, -0.21 + i * 0.1), (0.375, 0.435), (1.79, 1.805), "white", 0, turn=Matrix.Rotation(-lean, 3, "X"))
    # Tall rockets on the lower shelf, shells on the upper one.
    body.box((-0.54, 0.54), (0.14, 0.44), (0.72, 0.76), "steel", 0.008)
    body.box((-0.54, 0.54), (0.405, 0.435), (0.76, 0.84), "gunmetal", 0.008)
    for i in range(5):
        round_of(body, -0.4 + i * 0.2, 0.30, 0.76, 0.078, 0.44, 0.27, "ammo", 8)
    body.box((-0.54, 0.54), (0.39, 0.42), (1.08, 1.12), "steel", 0.006)
    # The drawer of cased rounds, pulled out toward the robot.
    body.box((-0.5, 0.5), (0.16, 0.66), (0.13, 0.40), "teal", 0.018)
    body.box((-0.46, 0.46), (0.40, 0.63), (0.392, 0.404), "dark", 0)
    for i in range(8):
        round_of(body, -0.385 + i * 0.11, 0.52, 0.35, 0.042, 0.10, 0.10, "copper", 6)
    body.box((-0.53, 0.53), (0.14, 0.50), (0.44, 0.50), "gunmetal", 0.012)
    body.vents((-0.45, 0.45), (0.53, 0.70), 0.16, 4)
    body.tube([at(-0.14, 0.655, 0.27), at(-0.13, 0.71, 0.27), at(0.13, 0.71, 0.27), at(0.14, 0.655, 0.27)], 0.014, "steel", 6, 3)
    body.stripes((-0.46, 0.46), (0.145, 0.19), 0.66, 0.08)
    body.text("AMMO", at(-0.31, 0.6625, 0.30), (1, 0, 0), (0, 0, 1), 0.085, "white")
    body.text("MIXED", at(0.32, 0.6625, 0.31), (1, 0, 0), (0, 0, 1), 0.055, "white")
    body.bolts([(x, h, 0.66) for x in (-0.475, 0.475) for h in (0.22, 0.37)])
    # A linked feed chute from the hood down the rack's side.
    path = [at(0.60, 0.3, 1.78), at(0.70, 0.3, 1.74), at(0.72, 0.3, 1.5), at(0.70, 0.32, 1.0), at(0.70, 0.34, 0.6), at(0.60, 0.36, 0.34)]
    body.tube(path, 0.047, "gunmetal", 8, 3)
    for i in range(13):
        h = 1.62 - i * 0.075
        body.lathe(at(0.716 if h > 1.3 else 0.70 + 0.016 * max(0, h - 1.0) / 0.3, 0.3 + 0.03 * (1.62 - h), h), (0, 0, 1), [(0.052, 0), (0.052, 0.035)], "steel", 8, detail=True)


def pad(kind, deck, paint, glow):
    """The 4 m square a robot refills on, as wide as the station's reach: lit corners, a painted edge, the icon and
    the word toward whoever comes in."""
    # One 2 m quarter, mirrored into the four of them: they share its texels.
    if deck is not None:
        r = REACH
        deck.sheet([(0, 0), (r, 0), (r, r), (0, r)], Vector((0, 0, PAD)), (1, 0, 0), (0, 1, 0), "deck", 0, detail=False)
        z = Vector((0, 0, PAD + 0.0015))
        flat = ((1, 0, 0), (0, 1, 0))
        for x0, y0, x1, y1 in ((0, 0.985, 1.86, 0.997), (0.985, 0, 0.997, 1.86), (0, 0, 0.006, 1.86), (0, 0, 1.86, 0.006)):
            deck.sheet([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], z, *flat, "dark")
        # Tread plate: short raised bars, leaning by turns, inside each of the quarter's four panels.
        n = 11
        for px in (0, 1):
            for py in (0, 1):
                if px and py:
                    continue
                for i in range(n):
                    for j in range(n):
                        cx, cy = px + 0.08 + i * 0.082, py + 0.08 + j * 0.082
                        s = 1 if (i + j) % 2 else -1
                        c, e = 0.022, 0.005
                        k = math.sqrt(0.5)
                        along, across = Vector((k, s * k)), Vector((-s * k, k))
                        corners = [Vector((cx, cy)) + along * a + across * b for a, b in ((-c, 0), (0, -e), (c, 0), (0, e))]
                        deck.sheet([tuple(v) for v in corners], z, *flat, "steel" if (i * 7 + j * 5) % 9 == 0 else "gunmetal", 0.003)
        for x, y in ((0.08, 0.92), (0.92, 0.08), (1.06, 1.06), (1.78, 1.06), (1.06, 1.78)):
            deck.lathe(Vector((x + 0.0, y, PAD)), (0, 0, 1), [(0.03, 0), (0.03, 0.001), (0.02, 0.001), (0.017, 0.004)], "steel", 6, detail=True)
        return
    # The pad's rim, so its edge does not float.
    r = REACH
    for right, out in (((1, 0, 0), (0, -1, 0)), ((0, 1, 0), (1, 0, 0)), ((-1, 0, 0), (0, 1, 0)), ((0, -1, 0), (-1, 0, 0))):
        paint.sheet([(-r, 0), (r, 0), (r, PAD), (-r, PAD)], Vector(out) * r, right, (0, 0, 1), "white", 0, detail=False)
    z = Vector((0, 0, PAD + 0.003))
    flat = ((1, 0, 0), (0, 1, 0))
    inner, outer, reach = 1.80, 1.90, 0.62
    # The painted edge between the lit corners.
    for turn in range(4):
        q = Matrix.Rotation(turn * math.pi / 2, 3, "Z")
        paint.sheet([(-inner + reach, -outer), (inner - reach, -outer), (inner - reach - 0.06, -inner), (-inner + reach + 0.06, -inner)], z, q @ Vector((1, 0, 0)), q @ Vector((0, 1, 0)), "white", 0, detail=False)
        corner = [(-outer, -outer), (-inner + reach - 0.12, -outer), (-inner + reach - 0.06, -inner), (-inner, -inner), (-inner, -inner + reach - 0.06), (-outer, -inner + reach - 0.12)]
        glow.sheet(corner, z, q @ Vector((1, 0, 0)), q @ Vector((0, 1, 0)), "white", 0.012, detail=False)
    # The icon in a broken ring round the middle.
    for outline in ICONS[kind]():
        paint.sheet([(u * 0.95, v * 0.95 + 0.12) for u, v in outline], z, *flat, "white", 0, detail=False)
    for start in (0, 120, 240):
        arc = [math.radians(start + 98 + i * 104 / 12) for i in range(13)]
        for a, b in zip(arc, arc[1:]):
            points = [(rad * math.cos(t), rad * math.sin(t) + 0.12) for rad, t in ((0.78, a), (0.84, a), (0.84, b), (0.78, b))]
            paint.sheet(points, z, *flat, "white", 0, detail=False)
    paint.text(WORDS[kind], Vector((0, -1.36, PAD + 0.003)), *flat, 0.26, "white", detail=False)


def material(name, color, metallic, rough, chips):
    """The paint as nodes, with the three things the bake takes: colour, roughness and metal, and relief."""
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    tree = made.node_tree
    nodes, links = tree.nodes, tree.links
    nodes.clear()

    def new(kind, **inputs):
        node = nodes.new(kind)
        for key, value in inputs.items():
            (setattr(node, key, value) if hasattr(node, key) else None)
        return node

    def math_node(op, a, b):
        node = new("ShaderNodeMath", operation=op)
        node.use_clamp = True
        for socket, value in zip(node.inputs, (a, b)):
            if isinstance(value, (int, float)):
                socket.default_value = value
            else:
                links.new(value, socket)
        return node.outputs[0]

    def noise(scale, detail=6.0, stretch=None):
        place = nodes.new("ShaderNodeNewGeometry").outputs["Position"]
        if stretch:
            mapping = nodes.new("ShaderNodeMapping")
            mapping.inputs["Scale"].default_value = stretch
            links.new(place, mapping.inputs["Vector"])
            place = mapping.outputs[0]
        node = nodes.new("ShaderNodeTexNoise")
        node.inputs["Scale"].default_value = scale
        node.inputs["Detail"].default_value = detail
        links.new(place, node.inputs["Vector"])
        return node.outputs["Fac"] if "Fac" in node.outputs else node.outputs[0]

    def ramp(value, low, high):
        node = nodes.new("ShaderNodeMapRange")
        node.inputs["From Min"].default_value, node.inputs["From Max"].default_value = low, high
        links.new(value, node.inputs["Value"])
        return node.outputs[0]

    def mix(factor, a, b):
        node = nodes.new("ShaderNodeMix")
        node.data_type = "RGBA"
        links.new(factor, node.inputs[0])
        for socket, value in zip([s for s in node.inputs if s.type == "RGBA"], (a, b)):
            if isinstance(value, tuple):
                socket.default_value = (*value, 1)
            else:
                links.new(value, socket)
        return next(s for s in node.outputs if s.type == "RGBA")

    occlusion = nodes.new("ShaderNodeAmbientOcclusion")
    occlusion.samples = 16
    occlusion.inputs["Distance"].default_value = 0.22
    open_air = ramp(occlusion.outputs["AO"], 0.25, 0.95)
    hidden = math_node("SUBTRACT", 1.0, open_air)
    # Where a rounded edge would face elsewhere: the corners paint wears off.
    bevel = nodes.new("ShaderNodeBevel")
    bevel.samples = 8
    bevel.inputs["Radius"].default_value = 0.012
    geometry = nodes.new("ShaderNodeNewGeometry")
    dot = nodes.new("ShaderNodeVectorMath")
    dot.operation = "DOT_PRODUCT"
    links.new(bevel.outputs[0], dot.inputs[0])
    links.new(geometry.outputs["Normal"], dot.inputs[1])
    edge = ramp(math_node("SUBTRACT", 1.0, dot.outputs["Value"]), 0.015, 0.10)
    worn = math_node("MULTIPLY", edge, ramp(noise(16), 0.46, 0.62))
    spots = ramp(noise(34, 3.0), 0.705, 0.73)
    chipped = math_node("MULTIPLY", math_node("MAXIMUM", worn, spots), chips)
    streaks = ramp(noise(5, 5.0, (3.0, 3.0, 0.35)), 0.50, 0.78)
    grime = math_node("MAXIMUM", math_node("MULTIPLY", hidden, 0.85), math_node("MULTIPLY", streaks, 0.45))

    shade = tuple(c * 0.22 + 0.004 for c in color)
    dirty = mix(grime, color, shade)
    finished = mix(chipped, dirty, (0.30, 0.31, 0.32))
    roughness = math_node("ADD", rough, math_node("MULTIPLY", grime, 0.22))
    roughness = math_node("ADD", roughness, math_node("MULTIPLY", math_node("SUBTRACT", noise(9), 0.5), 0.35))
    roughness = math_node("SUBTRACT", roughness, math_node("MULTIPLY", chipped, 0.14))
    metal = math_node("MAXIMUM", metallic, chipped)
    orm = nodes.new("ShaderNodeCombineColor")
    for socket, value in zip(orm.inputs, (open_air, roughness, metal)):
        links.new(value, socket)

    shader = nodes.new("ShaderNodeBsdfPrincipled")
    links.new(finished, shader.inputs["Base Color"])
    links.new(roughness, shader.inputs["Roughness"])
    links.new(metal, shader.inputs["Metallic"])
    relief = nodes.new("ShaderNodeBump")
    relief.inputs["Distance"].default_value = 0.0012
    relief.inputs["Strength"].default_value = 0.5
    links.new(math_node("SUBTRACT", math_node("MULTIPLY", noise(60, 3.0), 0.35), chipped), relief.inputs["Height"])
    links.new(relief.outputs[0], shader.inputs["Normal"])
    output = nodes.new("ShaderNodeOutputMaterial")
    emission = nodes.new("ShaderNodeEmission")
    made["passes"] = 1
    PASSES[name] = dict(color=finished, orm=orm.outputs[0], emission=emission, shader=shader, output=output, tree=tree)
    links.new(shader.outputs[0], output.inputs["Surface"])
    return made


PASSES = {}


def show(what):
    """Lets every paint give off `what` for the bake, or shade as it is."""
    for parts in PASSES.values():
        links = parts["tree"].links
        if what in ("color", "orm"):
            links.new(parts[what], parts["emission"].inputs["Color"])
            links.new(parts["emission"].outputs[0], parts["output"].inputs["Surface"])
        else:
            links.new(parts["shader"].outputs[0], parts["output"].inputs["Surface"])


def join(things, name):
    bpy.ops.object.select_all(action="DESELECT")
    for thing in things:
        thing.select_set(True)
    bpy.context.view_layer.objects.active = things[0]
    if len(things) > 1:
        bpy.ops.object.join()
    result = bpy.context.view_layer.objects.active
    result.name = result.data.name = name
    return result


def unwrap(lows):
    """One atlas for the machines and the pad's quarter, which gets fewer texels: it is large and plain."""
    bpy.ops.object.select_all(action="DESELECT")
    for low in lows:
        for layer in list(low.data.uv_layers):
            low.data.uv_layers.remove(layer)
        low.data.uv_layers.new(name="atlas")
        low.select_set(True)
    bpy.context.view_layer.objects.active = lows[0]
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(60), margin_method="FRACTION", island_margin=0, area_weight=0.0, scale_to_bounds=False)
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.average_islands_scale()
    bpy.ops.object.mode_set(mode="OBJECT")
    for low in lows:
        if low.name == "deck":
            for corner in low.data.uv_layers["atlas"].data:
                corner.uv = corner.uv * 0.75
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(margin_method="FRACTION", margin=0.0022, rotate=True, rotate_method="CARDINAL", shape_method="CONCAVE")
    bpy.ops.object.mode_set(mode="OBJECT")
    # Leave a plain corner for the vertex-painted parts.
    keep = 1 - 64 / SIZE
    for low in lows:
        for corner in low.data.uv_layers["atlas"].data:
            corner.uv = corner.uv * keep


def bake(lows, highs):
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.use_denoising = False
    images = {}
    for name, samples in (("color", 12), ("orm", 12), ("normal", 12)):
        scene.cycles.samples = samples
        image = bpy.data.images.new(name, SIZE, SIZE, alpha=False, float_buffer=name == "color")
        if name != "color":
            image.colorspace_settings.name = "Non-Color"
        image.generated_color = (0.5, 0.5, 1, 1) if name == "normal" else (0.8, 0.8, 0.8, 1) if name == "color" else (1, 0.6, 0, 1)
        images[name] = image
        show(name)
        for low in lows:
            for slot in low.data.materials:
                nodes = slot.node_tree.nodes
                target = next((n for n in nodes if n.type == "TEX_IMAGE"), None) or nodes.new("ShaderNodeTexImage")
                target.image = image
                nodes.active = target
        for low, high in zip(lows, highs):
            bpy.ops.object.select_all(action="DESELECT")
            high.hide_render = False
            for other in highs + lows:
                other.hide_render = other not in (low, high)
            high.select_set(True)
            low.select_set(True)
            bpy.context.view_layer.objects.active = low
            bpy.ops.object.bake(type="NORMAL" if name == "normal" else "EMIT", use_selected_to_active=True, cage_extrusion=0.007,
                                max_ray_distance=0.012, margin=6, use_clear=False)  # fmt: skip
        if name == "color":
            # Bake in linear light, keep in sRGB.
            flat = bpy.data.images.new("color8", SIZE, SIZE, alpha=False)
            pixels = [0.0] * (SIZE * SIZE * 4)
            image.pixels.foreach_get(pixels)
            import numpy as np

            values = np.array(pixels, np.float32)
            rgb = np.clip(values, 0, 1)
            srgb = np.where(rgb <= 0.0031308, rgb * 12.92, 1.055 * np.power(rgb, 1 / 2.4) - 0.055)
            srgb[3::4] = 1
            flat.pixels.foreach_set(srgb)
            image = flat
        image.filepath_raw = str(OUT / f"{name}.png")
        image.file_format = "PNG"
        image.save()
        print(f"baked {name}")
    show("shader")


def white_corner(thing):
    """Vertex-painted parts read the atlas' plain corner, in their resource's colour."""
    for layer in list(thing.data.uv_layers):
        thing.data.uv_layers.remove(layer)
    layer = thing.data.uv_layers.new(name="atlas")
    layer.data.foreach_set("uv", [1 - 32 / SIZE] * (2 * len(layer.data)))


def colored(thing, tint):
    paint = thing.data.color_attributes.new("Color", "FLOAT_COLOR", "CORNER")
    paint.data.foreach_set("color", [*tint, 1.0] * len(paint.data))
    thing.data.color_attributes.active_color = paint


def duplicate(thing):
    twin = thing.copy()
    twin.data = thing.data.copy()
    bpy.context.collection.objects.link(twin)
    return twin


def main():
    global FONT
    bpy.ops.wm.read_factory_settings(use_empty=True)
    OUT.mkdir(parents=True, exist_ok=True)
    fonts = Path(__file__).resolve().parents[1] / "crates/shooter-client/assets/fonts"
    FONT = bpy.data.fonts.load(str(sorted(fonts.glob("*.ttf"))[-1]))
    for name, values in PAINTS.items():
        MATERIALS[name] = material(name, *values)

    lows, highs, glows, paints = [], [], {}, {}
    for kind, build in (("energy", energy), ("fuel", fuel), ("ammo", ammo)):
        body, glow, paint = Part(), Part(), Part()
        common(body, glow, kind)
        build(body, glow)
        pad(kind, None, paint, glow)
        solid = join(body.solids, f"{kind}.body")
        highs.append(join([duplicate(solid), *body.details], f"{kind}.high"))
        lows.append(solid)
        glows[kind] = join(glow.solids, f"{kind}.glow")
        paints[kind] = join(paint.solids, f"{kind}.pad")
    quarter = Part()
    pad(None, quarter, None, None)
    deck = join(quarter.solids, "deck")
    highs.append(join([duplicate(deck), *quarter.details], "deck.high"))
    lows.append(deck)

    # Relief is baked for the triangles the game draws.
    for low in lows:
        bm = bmesh.new()
        bm.from_mesh(low.data)
        bmesh.ops.triangulate(bm, faces=bm.faces)
        bm.to_mesh(low.data)
        bm.free()
    unwrap(lows)
    # Stand them apart, or each would shade the others' paint.
    for thing in (*glows.values(), *paints.values()):
        thing.hide_render = True
    for i, pair in enumerate(zip(lows, highs)):
        for thing in pair:
            thing.location.x = 10 * i
    bake(lows, highs)
    for high in highs:
        bpy.data.objects.remove(high)
    for low in lows:
        low.location.x = 0

    # The deck's quarter turned four times into the whole pad, under each resource's paint.
    out = []
    for kind in TINTS:
        thing = paints[kind]
        white_corner(thing)
        colored(thing, TINTS[kind])
        quarters = []
        for turn in range(4):
            q = duplicate(deck)
            q.data.transform(Matrix.Rotation(turn * math.pi / 2, 4, "Z"))
            tint = TINTS[kind]
            colored(q, tuple(0.72 + 0.28 * c for c in tint))
            quarters.append(q)
        out.append(join([thing, *quarters], f"{kind}.pad"))
        white_corner(glows[kind])
        out.append(glows[kind])
    for thing in out:
        bm = bmesh.new()
        bm.from_mesh(thing.data)
        bmesh.ops.triangulate(bm, faces=bm.faces)
        bm.to_mesh(thing.data)
        bm.free()
    bpy.data.objects.remove(deck)
    out.extend(lows[:3])
    # The machines seen from afar: the same paint on far fewer triangles.
    for low in lows[:3]:
        far = duplicate(low)
        far.name = far.data.name = low.name.replace("body", "far")
        bm = bmesh.new()
        bm.from_mesh(far.data)
        bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
        bm.to_mesh(far.data)
        bm.free()
        fewer = far.modifiers.new("fewer", "DECIMATE")
        fewer.ratio = FAR / len(far.data.polygons)
        bpy.context.view_layer.objects.active = far
        bpy.ops.object.modifier_apply(modifier=fewer.name)
        out.append(far)
    plain = bpy.data.materials.new("plain")
    for thing in out:
        thing.data.materials.clear()
        thing.data.materials.append(plain)
        for face in thing.data.polygons:
            face.material_index = 0
        thing.data.calc_loop_triangles()
        print(f"{thing.name}: {len(thing.data.loop_triangles)} triangles")
    bpy.ops.object.select_all(action="DESELECT")
    for thing in out:
        thing.hide_render = False
        thing.select_set(True)
    bpy.ops.export_scene.gltf(
        filepath=str(OUT / "stations.glb"), export_format="GLB", use_selection=True, export_yup=True, export_normals=True,
        export_tangents=True, export_texcoords=True, export_materials="NONE", export_vertex_color="ACTIVE", export_animations=False,
    )  # fmt: skip


main()
