"""Shooter's ordnance (docs/shooter-ordnance.md): what is shot, dropped, thrown and stood on in the arena.

``arguments`` are the schema version, the edge of the one atlas (``texture``) and the samples of its bake. The run writes every
piece of ``PIECES`` as one mesh named after it, and what shines on it as a second mesh, ``<piece>.glow``, which has no picture: a
game gives it the colour of a weapon, a team or a state.

Metres, Blender's Z up. What flies or is swung points along -Y (glTF's +Z); what stands has its middle on the floor at the origin.
The outline of a piece is geometry (``solid``). Stripes, seams, bolts and lettering lie a millimetre over it (``detail``) and reach
the game only through the bake.
"""
import math

import bmesh
import bpy
import numpy as np
from mathutils import Matrix, Vector

RECIPE = "shooter-ordnance-v1"

# Linear-light colours, metallic, roughness and how much the paint chips at its edges: the resupply stations' paints.
PAINTS = {
    "cream": ((0.50, 0.47, 0.39), 0.0, 0.50, 1.0),
    "gunmetal": ((0.035, 0.045, 0.055), 0.55, 0.44, 0.8),
    "dark": ((0.012, 0.014, 0.017), 0.1, 0.60, 0.3),
    "steel": ((0.36, 0.38, 0.40), 1.0, 0.32, 0.0),
    "copper": ((0.62, 0.27, 0.12), 1.0, 0.30, 0.0),
    "brass": ((0.66, 0.42, 0.13), 1.0, 0.26, 0.0),
    "rubber": ((0.014, 0.014, 0.015), 0.0, 0.76, 0.0),
    "teal": ((0.012, 0.105, 0.092), 0.0, 0.48, 1.0),
    "orange": ((0.72, 0.13, 0.012), 0.0, 0.46, 1.0),
    "hazard": ((0.72, 0.36, 0.02), 0.0, 0.50, 0.7),
    "white": ((0.80, 0.80, 0.80), 0.0, 0.58, 0.0),
    "red": ((0.52, 0.028, 0.016), 0.0, 0.42, 0.7),
    "deck": ((0.075, 0.085, 0.095), 0.45, 0.55, 0.5),
}
# How fine a piece is painted, against its neighbours: what comes close to the camera gets more of the atlas.
DENSITY = {"rocket": 1.9, "shells": 1.35, "rockets": 1.35, "bullets": 1.35, "cable": 0.8, "claw": 1.9, "blade": 1.2, "pad": 0.80, "point-post": 0.72, "point-segment": 0.46}

MATERIALS, PASSES = {}, {}
CIRCLE = 2 * math.pi


class Piece:
    """The meshes of one piece: its outline, the detail baked onto it and what shines."""

    def __init__(self):
        self.solids, self.details, self.lights = [], [], []

    def put(self, bm, paint, detail=False, smooth=35):
        data = bpy.data.meshes.new("part")
        bm.normal_update()
        bm.to_mesh(data)
        bm.free()
        data.materials.append(MATERIALS["light" if paint == "light" else paint])
        data.shade_smooth()
        data.set_sharp_from_angle(angle=math.radians(smooth))
        thing = bpy.data.objects.new("part", data)
        bpy.context.collection.objects.link(thing)
        (self.lights if paint == "light" else self.details if detail else self.solids).append(thing)
        return thing

    def box(self, x, y, z, paint, bevel=0.006, detail=False, turn=None):
        low, high = Vector((x[0], y[0], z[0])), Vector((x[1], y[1], z[1]))
        middle, size = (low + high) / 2, high - low
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1)
        bmesh.ops.scale(bm, vec=size, verts=bm.verts)
        if bevel and not detail and paint != "light":
            bmesh.ops.bevel(bm, geom=bm.edges[:], offset=min(bevel, min(size) * 0.45), segments=1, affect="EDGES")
        if turn:
            bmesh.ops.rotate(bm, matrix=turn, verts=bm.verts)
        bmesh.ops.translate(bm, vec=middle, verts=bm.verts)
        return self.put(bm, paint, detail)

    def lathe(self, base, axis, profile, paint, sides=16, detail=False, smooth=40, phase=0.5, ends=(True, True)):
        """A turned part: ``profile`` lists (radius, distance along ``axis`` from ``base``). ``ends`` that nothing sees stay open."""
        base = Vector(base)
        turn = Vector((0, 0, 1)).rotation_difference(Vector(axis)).to_matrix()
        bm, rings = bmesh.new(), []
        for radius, along in profile:
            if radius < 1e-5:
                rings.append([bm.verts.new(base + turn @ Vector((0, 0, along)))])
                continue
            rings.append([bm.verts.new(base + turn @ Vector((radius * math.cos(a), radius * math.sin(a), along))) for a in (CIRCLE * (i + phase) / sides for i in range(sides))])
        for a, b in zip(rings, rings[1:]):
            for i in range(sides):
                j = (i + 1) % sides
                bm.faces.new(dict.fromkeys([a[i % len(a)], a[j % len(a)], b[j % len(b)], b[i % len(b)]]))
        for ring, flip, closed in ((rings[0], True, ends[0]), (rings[-1], False, ends[1])):
            if closed and len(ring) > 1:
                bm.faces.new(ring[::-1] if flip else ring)
        return self.put(bm, paint, detail, smooth)

    def tube(self, points, radius, paint, sides=8, steps=4, detail=False):
        """A hose, handle or rod through ``points``, rounded between them."""
        points = [Vector(p) for p in points]
        ends = [2 * points[0] - points[1], *points, 2 * points[-1] - points[-2]]
        path = []
        for a, b, c, d in zip(ends, ends[1:], ends[2:], ends[3:]):
            for i in range(steps):
                t = i / steps
                path.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t**3))
        path.append(points[-1])
        bm, rings, side = bmesh.new(), [], None
        for i, p in enumerate(path):
            along = (path[min(i + 1, len(path) - 1)] - path[max(i - 1, 0)]).normalized()
            side = along.orthogonal() if side is None else side
            side = (side - along * side.dot(along)).normalized()
            up = along.cross(side)
            rings.append([bm.verts.new(p + radius * (math.cos(a) * side + math.sin(a) * up)) for a in (CIRCLE * k / sides for k in range(sides))])
        for a, b in zip(rings, rings[1:]):
            for i in range(sides):
                bm.faces.new((a[i], a[(i + 1) % sides], b[(i + 1) % sides], b[i]))
        bm.faces.new(rings[0][::-1])
        bm.faces.new(rings[-1])
        return self.put(bm, paint, detail, 60)

    def slab(self, outline, origin, right, up, depth, paint, bevel=0.005, detail=False):
        """An outline of (u, v) corners on the plane through ``origin``, ``depth`` thick to both sides of it together."""
        right, up = Vector(right), Vector(up)
        front = right.cross(up).normalized()
        bm = bmesh.new()
        ends = [[bm.verts.new(Vector(origin) + right * u + up * v + front * depth * side) for u, v in outline] for side in (-0.5, 0.5)]
        for i in range(len(outline)):
            j = (i + 1) % len(outline)
            bm.faces.new((ends[0][i], ends[0][j], ends[1][j], ends[1][i]))
        bm.faces.new(ends[0][::-1])
        bm.faces.new(ends[1])
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        if bevel and not detail and paint != "light":
            bmesh.ops.bevel(bm, geom=bm.edges[:], offset=bevel, segments=1, affect="EDGES")
        return self.put(bm, paint, detail)

    def sheet(self, corners, origin, right, up, paint, detail=True):
        """A flat shape of (u, v) corners, seen from where ``right`` x ``up`` points."""
        right, up = Vector(right), Vector(up)
        bm = bmesh.new()
        bm.faces.new([bm.verts.new(Vector(origin) + right * u + up * v) for u, v in corners])
        bmesh.ops.triangulate(bm, faces=[f for f in bm.faces if len(f.verts) > 4])
        return self.put(bm, paint, detail)

    def text(self, words, origin, right, up, height, paint, detail=True):
        curve = bpy.data.curves.new("text", "FONT")
        curve.body, curve.align_x, curve.align_y, curve.resolution_u = words, "CENTER", "CENTER", 2
        thing = bpy.data.objects.new("text", curve)
        bpy.context.collection.objects.link(thing)
        bpy.context.view_layer.update()
        data = bpy.data.meshes.new_from_object(thing.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        bpy.data.objects.remove(thing)
        bpy.data.curves.remove(curve)
        bm = bmesh.new()
        bm.from_mesh(data)
        bpy.data.meshes.remove(data)
        tall = max(v.co.y for v in bm.verts) - min(v.co.y for v in bm.verts)
        right, up = Vector(right), Vector(up)
        for v in bm.verts:
            v.co = Vector(origin) + (right * v.co.x + up * v.co.y) * height / tall
        return self.put(bm, paint, detail)

    def stripes(self, u, v, origin, right, up, pitch=0.05):
        """Hazard stripes on a plane: yellow with leaning black bars."""
        lean = (v[1] - v[0]) * 0.8
        front = Vector(right).cross(Vector(up)).normalized()
        origin = Vector(origin)
        self.sheet([(u[0], v[0]), (u[1], v[0]), (u[1], v[1]), (u[0], v[1])], origin + front * 0.0010, right, up, "hazard")
        at = u[0] - lean
        while at < u[1]:
            corners = clip([(at, v[0]), (at + pitch / 2, v[0]), (at + pitch / 2 + lean, v[1]), (at + lean, v[1])], u)
            if len(corners) > 2:
                self.sheet(corners, origin + front * 0.0017, right, up, "dark")
            at += pitch

    def bolts(self, places, axis, radius=0.007):
        for place in places:
            self.lathe(place, axis, [(radius * 1.4, 0), (radius * 1.4, 0.0008), (radius, 0.0008), (radius * 0.8, 0.003)], "steel", 6, detail=True)

    def frame(self, u, v, origin, right, up, width=0.003, paint="dark"):
        """A panel's outline as a dark groove."""
        front = Vector(right).cross(Vector(up)).normalized()
        for a, b in (((u[0], v[0]), (u[1], v[0] + width)), ((u[0], v[1] - width), (u[1], v[1])), ((u[0], v[0]), (u[0] + width, v[1])), ((u[1] - width, v[0]), (u[1], v[1]))):
            self.sheet([a, (b[0], a[1]), b, (a[0], b[1])], Vector(origin) + front * 0.0008, right, up, paint)

    def vents(self, u, v, count, origin, right, up):
        front, step = Vector(right).cross(Vector(up)).normalized(), (v[1] - v[0]) / count
        for i in range(count):
            low = v[0] + i * step
            self.sheet([(u[0], low), (u[1], low), (u[1], low + step * 0.55), (u[0], low + step * 0.55)], Vector(origin) + front * 0.0010, right, up, "dark")


def clip(corners, u):
    """A convex outline cut to ``u``'s span."""
    for side, sign in ((u[0], 1), (u[1], -1)):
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


def ring_marks(p, base, axis, radius, along, count, paint, share=0.5, lean=0.0):
    """Bars painted round a turned body."""
    turn = Vector((0, 0, 1)).rotation_difference(Vector(axis)).to_matrix()
    for i in range(count):
        for k in range(2):
            a = CIRCLE * (i + share * k / 2) / count
            b = CIRCLE * (i + share * (k + 1) / 2) / count
            bm = bmesh.new()
            corners = [(a, along[0]), (b, along[0]), (b + lean, along[1]), (a + lean, along[1])]
            bm.faces.new([bm.verts.new(Vector(base) + turn @ Vector((radius * math.cos(t), radius * math.sin(t), h))) for t, h in corners])
            p.put(bm, paint, True)


def rocket(p):
    tail = (0, 0.27, 0)
    ahead = (0, -1, 0)
    # The bell, the motor it hangs from and the case.
    p.lathe(tail, ahead, [(0.018, 0.034), (0.040, 0.0), (0.050, 0.0), (0.034, 0.050)], "steel", 14)
    p.lathe(tail, ahead, [(0.042, 0.040), (0.058, 0.058), (0.058, 0.150)], "gunmetal", 14)
    p.lathe(tail, ahead, [(0.053, 0.150), (0.053, 0.168)], "dark", 14)
    p.lathe(tail, ahead, [(0.057, 0.168), (0.057, 0.345)], "cream", 14)
    p.lathe(tail, ahead, [(0.062, 0.345), (0.062, 0.362)], "steel", 14)
    # A warhead wider than its case, and the fuse at its tip.
    p.lathe(tail, ahead, [(0.060, 0.362), (0.066, 0.374), (0.066, 0.418), (0.060, 0.462), (0.047, 0.508), (0.030, 0.545)], "red", 14)
    p.lathe(tail, ahead, [(0.028, 0.543), (0.028, 0.552), (0.016, 0.572), (0.006, 0.582)], "gunmetal", 10)
    # Four swept fins with tabs at their ends.
    for i in range(4):
        out = Matrix.Rotation(math.radians(45 + 90 * i), 3, "Y") @ Vector((0, 0, 1))
        p.slab([(0.050, 0.012), (0.142, -0.020), (0.142, 0.052), (0.050, 0.140)], tail, out, ahead, 0.011, "orange", 0.0035)
        p.slab([(0.136, -0.024), (0.149, -0.024), (0.149, 0.060), (0.136, 0.060)], tail, out, ahead, 0.020, "gunmetal", 0.003)
    p.lathe(tail, ahead, [(0.0555, 0.152), (0.0555, 0.166)], "light", 14)
    p.lathe((0, 0.27 - 0.030, 0), (0, 1, 0), [(0.030, 0.0), (0.0, 0.004)], "light", 10)
    # Painted on: a striped collar, bands, a number on each side.
    p.lathe(tail, ahead, [(0.0577, 0.300), (0.0577, 0.338)], "hazard", 28, detail=True)
    ring_marks(p, tail, ahead, 0.0590, (0.300, 0.338), 9, "dark", 0.5, 0.35)
    p.lathe(tail, ahead, [(0.0668, 0.390), (0.0668, 0.398)], "dark", 28, detail=True)
    p.lathe(tail, ahead, [(0.0577, 0.178), (0.0577, 0.184)], "dark", 28, detail=True)
    for side in (-1, 1):
        p.text("HE-7", (side * 0.0578, 0.27 - 0.240, 0), (0, side, 0), (0, 0, 1), 0.026, "red")
        p.sheet([(-0.02, -0.0025), (0.02, -0.0025), (0.02, 0.0025), (-0.02, 0.0025)], (side * 0.0577, 0.27 - 0.24, -0.024), (0, side, 0), (0, 0, 1), "dark")
    for i in range(6):
        a = CIRCLE * i / 6
        p.bolts([(0.0578 * math.cos(a), 0.27 - 0.076, 0.0578 * math.sin(a))], (math.cos(a), 0, math.sin(a)), 0.004)


def handle(p, x, z, high, grip="orange"):
    """A carrying handle from side to side."""
    p.tube([(-x, 0, z), (-x * 0.94, 0, high * 0.92 + z * 0.08), (-x * 0.72, 0, high), (x * 0.72, 0, high), (x * 0.94, 0, high * 0.92 + z * 0.08), (x, 0, z)], 0.009, "steel", 6, 2)
    p.lathe((-x * 0.55, 0, high), (1, 0, 0), [(0.013, 0), (0.017, 0.006), (0.017, x * 1.1 - 0.006), (0.013, x * 1.1)], grip, 8)


def shell(p, x, y, z, scale=1.0):
    r, h = 0.0255 * scale, 0.150 * scale
    p.lathe((x, y, z), (0, 0, 1), [(r * 1.06, 0), (r, h * 0.36)], "brass", 8, ends=(False, True))
    p.lathe((x, y, z + h * 0.36), (0, 0, 1), [(r * 0.93, 0), (r * 0.93, h * 0.57), (r * 0.70, h * 0.64)], "red", 8, ends=(False, True))


def shells(p):
    """A rack of ten shotgun shells, their red cases standing over its rim."""
    p.box((-0.205, 0.205), (-0.105, 0.105), (0.0, 0.045), "gunmetal", 0.010)
    p.box((-0.185, 0.185), (-0.090, 0.090), (0.045, 0.078), "teal", 0)
    for side in (-1, 1):
        p.slab([(-0.098, 0.040), (0.098, 0.040), (0.098, 0.105), (0.050, 0.168), (-0.050, 0.168), (-0.098, 0.105)], (side * 0.190, 0, 0), (0, 1, 0), (0, 0, 1), 0.022, "cream", 0.004)
        p.box((-0.170, 0.170), sorted((side * 0.088, side * 0.100)), (0.078, 0.092), "steel", 0)
        p.box((-0.150, 0.150), sorted((side * 0.104, side * 0.109)), (0.014, 0.028), "light")
        # What it holds, written on both long sides, and stripes on the ends.
        face = (0, side * 0.0901, 0)
        p.text("SHELLS", (0, side * 0.0906, 0.0615), (-side, 0, 0), (0, 0, 1), 0.020, "white")
        p.stripes((-0.075, 0.075), (0.052, 0.082), (side * 0.2011, 0, 0), (0, side, 0), (0, 0, 1), 0.034)
        p.bolts([(side * 0.2012, y, z) for y in (-0.082, 0.082) for z in (0.055, 0.096)], (side, 0, 0), 0.005)
        p.bolts([(x, side * 0.0902, 0.0615) for x in (-0.165, 0.165)], (0, side, 0), 0.005)
        p.frame((-0.150, 0.150), (0.049, 0.075), face, (-side, 0, 0), (0, 0, 1), 0.002)
    for row in (-1, 1):
        for i in range(5):
            shell(p, -0.136 + i * 0.068, row * 0.040, 0.076)
    handle(p, 0.190, 0.150, 0.252)


def small_rocket(p, y, z):
    """A rocket as it lies in its rack, along X."""
    base, axis = (-0.255, y, z), (1, 0, 0)
    p.lathe(base, axis, [(0.036, 0.0), (0.026, 0.030)], "steel", 8, ends=(True, False))
    p.lathe(base, axis, [(0.026, 0.028), (0.046, 0.040), (0.046, 0.110)], "gunmetal", 10, ends=(False, False))
    p.lathe(base, axis, [(0.045, 0.110), (0.045, 0.320)], "cream", 10, ends=(False, False))
    p.lathe(base, axis, [(0.0457, 0.318), (0.0457, 0.330)], "steel", 24, detail=True)
    p.lathe(base, axis, [(0.045, 0.320), (0.055, 0.342), (0.054, 0.392), (0.039, 0.450), (0.018, 0.486)], "red", 10, ends=(False, False))
    p.lathe(base, axis, [(0.018, 0.484), (0.005, 0.508)], "gunmetal", 6, ends=(False, True))
    p.lathe(base, axis, [(0.0456, 0.292), (0.0456, 0.314)], "hazard", 24, detail=True)
    ring_marks(p, base, axis, 0.0472, (0.292, 0.314), 8, "dark", 0.5, 0.3)


def rockets(p):
    """Two rockets strapped into a carrying frame."""
    for side in (-1, 1):
        x = side * 0.125
        p.slab([(-0.150, 0.0), (0.150, 0.0), (0.150, 0.060), (0.122, 0.090), (0.020, 0.052), (-0.020, 0.052), (-0.122, 0.090), (-0.150, 0.060)], (x, 0, 0), (0, 1, 0), (0, 0, 1), 0.044, "gunmetal", 0)
        p.slab([(-0.022, 0.050), (0.022, 0.050), (0.016, 0.205), (-0.016, 0.205)], (x, 0, 0), (0, 1, 0), (0, 0, 1), 0.030, "gunmetal", 0)
        for y in (-0.066, 0.066):
            p.lathe((x - 0.017, y, 0.098), (1, 0, 0), [(0.0510, 0), (0.0510, 0.034)], "orange", 10)
            p.box((x - 0.013, x + 0.013), (y - 0.012, y + 0.012), (0.146, 0.158), "steel", 0)
        for end in (-1, 1):
            p.box((x - 0.014, x + 0.014), sorted((end * 0.149, end * 0.155)), (0.016, 0.046), "light")
    for y in (-0.112, 0.112):
        p.box((-0.105, 0.105), (y - 0.014, y + 0.014), (0.010, 0.038), "cream", 0)
    for side in (-1, 1):
        p.text("ROCKETS", (0, side * 0.1262, 0.024), (-side, 0, 0), (0, 0, 1), 0.017, "dark")
    small_rocket(p, -0.066, 0.098)
    small_rocket(p, 0.066, 0.098)
    p.tube([(-0.125, 0, 0.195), (-0.112, 0, 0.226), (-0.075, 0, 0.234), (0.075, 0, 0.234), (0.112, 0, 0.226), (0.125, 0, 0.195)], 0.009, "steel", 6, 2)
    p.lathe((-0.070, 0, 0.234), (1, 0, 0), [(0.013, 0), (0.017, 0.006), (0.017, 0.134), (0.013, 0.14)], "orange", 8)


def bullets(p):
    """An open can with its belt over the edge."""
    p.box((-0.165, 0.165), (-0.090, 0.090), (0.0, 0.030), "gunmetal", 0.008)
    p.box((-0.155, 0.155), (-0.080, 0.080), (0.030, 0.185), "teal", 0.008)
    p.box((-0.161, 0.161), (-0.086, 0.086), (0.172, 0.192), "gunmetal", 0)
    p.box((-0.140, 0.140), (-0.066, 0.066), (0.190, 0.1935), "dark", 0)
    # Its lid stands open behind it.
    lid = Matrix.Rotation(math.radians(-14), 3, "X")
    p.box((-0.161, 0.161), (0.088, 0.106), (0.190, 0.345), "teal", 0.005, turn=lid)
    p.box((-0.125, 0.125), (0.083, 0.090), (0.215, 0.318), "cream", 0, turn=lid)
    p.lathe((-0.12, 0.094, 0.192), (1, 0, 0), [(0.010, 0), (0.010, 0.24)], "steel", 8)
    for side in (-1, 1):
        x = sorted((side * 0.155, side * 0.166))
        p.box(x, (-0.050, 0.050), (0.070, 0.140), "cream", 0)
        p.tube([(side * 0.166, -0.036, 0.118), (side * 0.186, -0.030, 0.112), (side * 0.186, 0.030, 0.112), (side * 0.166, 0.036, 0.118)], 0.006, "steel", 5, 1)
        p.box(sorted((side * 0.164, side * 0.170)), (-0.070, 0.070), (0.008, 0.022), "light")
        p.stripes((-0.042, 0.042), (0.076, 0.098), (side * 0.1661, 0, 0), (0, side, 0), (0, 0, 1), 0.022)
        p.bolts([(side * 0.1552, y, z) for y in (-0.066, 0.066) for z in (0.045, 0.160)], (side, 0, 0), 0.005)
    p.box((-0.150, 0.150), (-0.0945, -0.089), (0.008, 0.022), "light")
    p.box((-0.150, 0.150), (0.089, 0.0945), (0.008, 0.022), "light")
    # The belt: up out of the can, over its edge and down its front.
    path = [(0.030, 0.196), (0.000, 0.212), (-0.032, 0.220), (-0.064, 0.217), (-0.092, 0.201), (-0.104, 0.172), (-0.106, 0.140), (-0.106, 0.108), (-0.107, 0.076)]
    for i, (y, z) in enumerate(path):
        x = 0.018 + 0.010 * math.sin(i * 0.9)
        p.lathe((x - 0.066, y, z), (1, 0, 0), [(0.0126, 0), (0.0118, 0.080), (0.0085, 0.092)], "brass", 7, ends=(True, False))
        p.lathe((x + 0.026, y, z), (1, 0, 0), [(0.0085, 0), (0.0, 0.040)], "copper", 7)
        p.box((x - 0.036, x - 0.010), (y - 0.0165, y + 0.0165), (z - 0.0145, z + 0.0145), "gunmetal", 0)
    p.text("BULLETS", (0, 0.0806, 0.105), (-1, 0, 0), (0, 0, 1), 0.030, "white")
    p.frame((-0.135, 0.135), (0.044, 0.158), (0, 0.0801, 0), (-1, 0, 0), (0, 0, 1), 0.0025)


def cable(p):
    """A metre of rope along -Y: three strands wound round each other, one of them lit."""
    turns, steps, r = 2, 18, 0.0085
    for strand in range(3):
        bm, rings, sides = bmesh.new(), [], 5
        for i in range(steps + 1):
            t = i / steps
            a = CIRCLE * (turns * t + strand / 3)
            middle = Vector((r * math.cos(a), -t, r * math.sin(a)))
            rings.append([bm.verts.new(middle + 0.0098 * Vector((math.cos(b), 0, math.sin(b)))) for b in (CIRCLE * (k / sides + turns * t) for k in range(sides))])
        for a, b in zip(rings, rings[1:]):
            for i in range(sides):
                bm.faces.new((a[(i + 1) % sides], a[i], b[i], b[(i + 1) % sides]))
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        p.put(bm, "light" if strand == 0 else "steel" if strand == 1 else "gunmetal", False, 80)


def claw(p):
    """One jaw of the grapple's head: it folds about X at the origin and bites along -Y."""
    p.lathe((-0.020, 0, 0), (1, 0, 0), [(0.018, 0), (0.021, 0.003), (0.021, 0.037), (0.018, 0.040)], "steel", 10)
    p.slab([(-0.006, -0.012), (0.020, -0.012), (0.074, 0.050), (0.080, 0.110), (0.052, 0.170), (0.016, 0.200), (0.030, 0.160), (0.050, 0.108), (0.046, 0.064), (0.004, 0.022)],
           (0, 0, 0), (0, 0, 1), (0, -1, 0), 0.030, "gunmetal", 0.004)  # fmt: skip
    p.slab([(0.034, 0.020), (0.074, 0.056), (0.085, 0.110), (0.074, 0.132), (0.068, 0.106), (0.062, 0.066)], (0, 0, 0), (0, 0, 1), (0, -1, 0), 0.040, "orange", 0.004)
    p.slab([(0.050, 0.168), (0.030, 0.196), (0.006, 0.222), (0.020, 0.186)], (0, 0, 0), (0, 0, 1), (0, -1, 0), 0.020, "steel", 0.003)
    p.box((-0.0225, 0.0225), (-0.104, -0.074), (0.046, 0.054), "light")


def blade(p):
    """The energy blade as it is swung: a lit edge on a dark spine, a metre from the hilt at the origin to its tip."""
    p.slab([(-0.022, 0.0), (0.018, 0.0), (0.020, 0.780), (-0.006, 0.900), (-0.020, 0.780)], (0, 0, 0), (1, 0, 0), (0, -1, 0), 0.014, "gunmetal", 0.004)
    p.box((-0.032, 0.030), (-0.060, 0.030), (-0.016, 0.016), "steel", 0.005)
    p.box((-0.026, 0.024), (-0.100, -0.060), (-0.012, 0.012), "orange", 0.004)
    bm = bmesh.new()
    outline = [(0.016, 0.050), (0.044, 0.085), (0.050, 0.500), (0.044, 0.800), (0.012, 0.960), (-0.012, 1.0), (-0.006, 0.900), (0.018, 0.780)]
    edge = [bm.verts.new((u, -v, 0)) for u, v in outline]
    middle = [(0.030, 0.10), (0.033, 0.50), (0.029, 0.79), (0.004, 0.93)]
    for z in (0.010, -0.010):
        crest = [bm.verts.new((u, -v, z)) for u, v in middle]
        for face in ((edge[0], edge[1], crest[0]), (edge[1], edge[2], crest[1], crest[0]), (edge[2], edge[3], crest[2], crest[1]), (edge[3], edge[4], crest[3], crest[2]), (edge[4], edge[5], crest[3]), (edge[5], edge[6], crest[3]),
                     (edge[6], edge[7], crest[2], crest[3]), (edge[7], edge[0], crest[0], crest[1], crest[2])):  # fmt: skip
            bm.faces.new(face)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    p.put(bm, "light", False, 50)
    for i in range(6):
        p.box((-0.014, 0.010), (-0.72 + i * 0.1, -0.68 + i * 0.1), (0.0071, 0.0078), "steel", 0, detail=True)


def octagon(r, cut):
    return [(-r + cut, -r), (r - cut, -r), (r, -r + cut), (r, r - cut), (r - cut, r), (-r + cut, r), (-r, r - cut), (-r, -r + cut)]


def pad(p):
    """The machine a module is made on: a low deck with a ring in its middle and a clamp at each corner."""
    r, cut = 0.60, 0.17
    outer, top = octagon(r, cut), octagon(r - 0.045, cut - 0.012)
    bm = bmesh.new()
    low, high = [bm.verts.new((x, y, 0)) for x, y in outer], [bm.verts.new((x, y, 0.038)) for x, y in top]
    for i in range(8):
        bm.faces.new((low[i], low[(i + 1) % 8], high[(i + 1) % 8], high[i]))
    bm.faces.new(high)
    p.put(bm, "gunmetal")
    flat = ((1, 0, 0), (0, 1, 0))
    p.lathe((0, 0, 0.036), (0, 0, 1), [(0.505, 0), (0.495, 0.008), (0.405, 0.008), (0.398, 0.002)], "deck", 32)
    p.lathe((0, 0, 0.036), (0, 0, 1), [(0.300, 0), (0.290, 0.018), (0.215, 0.018), (0.200, 0.006), (0.150, 0.006), (0.110, 0.014), (0.0, 0.014)], "steel", 24)
    p.lathe((0, 0, 0.036), (0, 0, 1), [(0.272, 0.017), (0.266, 0.022), (0.240, 0.022), (0.234, 0.017)], "light", 32, ends=(False, False))
    p.lathe((0, 0, 0.050), (0, 0, 1), [(0.075, 0), (0.068, 0.004), (0.0, 0.004)], "light", 16)
    for i in range(4):
        turn = Matrix.Rotation(math.radians(45 + 90 * i), 3, "Z")
        out, side = turn @ Vector((1, 0, 0)), turn @ Vector((0, 1, 0))
        # A clamp: its foot, the arm that leans over the deck and the lamp under its tip.
        p.slab([(0.560, 0.0), (0.735, 0.0), (0.735, 0.036), (0.690, 0.060), (0.560, 0.050)], (0, 0, 0), out, (0, 0, 1), 0.190, "gunmetal", 0.008)
        p.slab([(0.625, 0.050), (0.700, 0.050), (0.690, 0.165), (0.600, 0.225), (0.585, 0.195), (0.640, 0.140)], (0, 0, 0), out, (0, 0, 1), 0.072, "cream", 0.007)
        p.slab([(0.688, 0.080), (0.708, 0.080), (0.698, 0.172), (0.610, 0.232), (0.604, 0.216), (0.682, 0.162)], (0, 0, 0), out, (0, 0, 1), 0.044, "orange", 0.004)
        p.slab([(0.584, 0.190), (0.598, 0.221), (0.588, 0.226), (0.573, 0.195)], (0, 0, 0), out, (0, 0, 1), 0.050, "light")
        p.bolts([out * 0.600 + side * s * 0.078 + Vector((0, 0, 0.0525)) for s in (-1, 1)], (0, 0, 1), 0.008)
        # The four edges between them: stripes, and tread where a foot comes down.
        ahead = Matrix.Rotation(math.radians(90 * i), 3, "Z")
        across, away = ahead @ Vector((1, 0, 0)), ahead @ Vector((0, 1, 0))
        p.stripes((-0.30, 0.30), (0.508, 0.548), (0, 0, 0.038), across, away, 0.062)
        p.text("MODULE", ahead @ Vector((0, -0.350, 0.0385)), across, away, 0.030, "hazard")
        for k in range(5):
            p.sheet([(-0.012, -0.004), (0.012, -0.004), (0.012, 0.004), (-0.012, 0.004)], ahead @ Vector((-0.2 + k * 0.1, -0.3150, 0.0386)), across, away, "steel")
    for i in range(12):
        # The slot each of the twelve lamps of ``pad-tick`` lies in.
        turn = Matrix.Rotation(CIRCLE * (i + 0.5) / 12, 3, "Z")
        p.sheet([(-0.092, -0.026), (0.092, -0.026), (0.092, 0.026), (-0.092, 0.026)], turn @ Vector((0, -0.450, 0.0448)), turn @ Vector((1, 0, 0)), turn @ Vector((0, 1, 0)), "dark")


def pad_tick(p):
    """One of the twelve lamps round a pad, at -Y: a game lights as many as the wait is through."""
    bm = bmesh.new()
    a = math.radians(11.0)
    rings = []
    for i in range(5):
        t = -a + 2 * a * i / 4
        rings.append([bm.verts.new((radius * math.sin(t), -radius * math.cos(t), z)) for radius, z in ((0.472, 0.044), (0.466, 0.050), (0.434, 0.050), (0.428, 0.044))])
    for one, two in zip(rings, rings[1:]):
        for k in range(3):
            bm.faces.new((one[k + 1], one[k], two[k], two[k + 1]))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    if bm.faces[0].normal.z < 0:
        bmesh.ops.reverse_faces(bm, faces=bm.faces)
    p.put(bm, "light")


# The control point's zone is a circle of this radius.
ZONE = 5.0


def arc(p, profile, angle, steps, paint, detail=False, start=None):
    """A strip round the zone's middle: ``profile`` lists (distance beyond the zone's edge, height); its middle lies at -Y."""
    bm, rings = bmesh.new(), []
    first, last = (-angle, angle) if start is None else start
    for i in range(steps + 1):
        t = first + (last - first) * i / steps
        rings.append([bm.verts.new(((ZONE + out) * math.sin(t), -(ZONE + out) * math.cos(t), z)) for out, z in profile])
    for one, two in zip(rings, rings[1:]):
        for k in range(len(profile) - 1):
            bm.faces.new((one[k], one[k + 1], two[k + 1], two[k]))
    if len(profile) > 2 and not detail and paint != "light":
        bm.faces.new(rings[0][::-1])
        bm.faces.new(rings[-1])
    return p.put(bm, paint, detail)


def point_segment(p):
    """A twelfth of the ring round a control point: a kerb low enough to walk over, with a lit channel outside and dashes inside."""
    half = math.radians(13.9)
    arc(p, [(0.215, 0.0), (0.160, 0.052), (0.095, 0.056), (0.095, 0.046), (0.045, 0.046), (0.045, 0.056), (-0.120, 0.056), (-0.200, 0.0)], half, 8, "gunmetal")
    arc(p, [(0.090, 0.047), (0.084, 0.055), (0.056, 0.055), (0.050, 0.047)], half * 0.985, 8, "light")
    for i in range(4):
        middle = half * (-0.75 + 0.5 * i)
        arc(p, [(-0.060, 0.0555), (-0.064, 0.0595), (-0.096, 0.0595), (-0.100, 0.0555)], 0, 2, "light", start=(middle - 0.028, middle + 0.028))
        # Arrows into the zone, and plates between them.
        for lean in (-1, 1):
            t = middle
            out, along = Vector((math.sin(t), -math.cos(t), 0)), Vector((math.cos(t), math.sin(t), 0))
            at = out * (ZONE + 0.006) + Vector((0, 0, 0.0568))
            p.sheet([(0, -0.030), (lean * 0.075, 0.006), (lean * 0.075, 0.030), (0, -0.006)][:: -lean or 1], at, along, out, "orange")
        for edge in (-0.045, 0.045):
            t = middle + edge * 1.25
            out, along = Vector((math.sin(t), -math.cos(t), 0)), Vector((math.cos(t), math.sin(t), 0))
            p.sheet([(-0.0022, -0.112), (0.0022, -0.112), (0.0022, 0.040), (-0.0022, 0.040)], out * ZONE + Vector((0, 0, 0.0568)), along, out, "dark")
            p.bolts([out * (ZONE - 0.108) + along * s * 0.03 + Vector((0, 0, 0.056)) for s in (-1, 1)], (0, 0, 1), 0.007)
    for end in (-1, 1):
        t = end * half * 0.955
        out, along = Vector((math.sin(t), -math.cos(t), 0)), Vector((math.cos(t), math.sin(t), 0))
        p.stripes((-0.115, 0.038), (-0.040, 0.040), out * ZONE + Vector((0, 0, 0.0560)), out, along, 0.040)


def point_post(p):
    """The post that throws the zone's curtain: it stands on the ring and leans over it, its lens toward the middle (-Y)."""
    p.slab(octagon(0.23, 0.07), (0, 0.02, 0.030), (1, 0, 0), (0, 1, 0), 0.060, "gunmetal", 0.012)
    p.slab([(0.11, 0.055), (-0.10, 0.055), (-0.135, 0.42), (-0.170, 0.92), (-0.055, 0.98), (0.015, 0.62)], (0, 0, 0), (0, 1, 0), (0, 0, 1), 0.130, "gunmetal", 0.012)
    # Two shells of armour on its back, a cap and a head.
    p.slab([(0.150, 0.075), (0.085, 0.075), (0.050, 0.46), (0.112, 0.46)], (0, 0, 0), (0, 1, 0), (0, 0, 1), 0.210, "cream", 0.012)
    p.slab([(0.104, 0.50), (0.040, 0.50), (-0.035, 0.90), (0.022, 0.93)], (0, 0, 0), (0, 1, 0), (0, 0, 1), 0.190, "cream", 0.012)
    p.slab([(0.040, 0.945), (-0.060, 0.900), (-0.185, 0.925), (-0.205, 1.030), (-0.150, 1.095), (-0.010, 1.080)], (0, 0, 0), (0, 1, 0), (0, 0, 1), 0.230, "gunmetal", 0.014)
    p.slab([(0.030, 1.070), (-0.010, 1.094), (-0.150, 1.109), (-0.205, 1.045), (-0.196, 1.036), (-0.146, 1.092), (-0.012, 1.078), (0.022, 1.058)], (0, 0, 0), (0, 1, 0), (0, 0, 1), 0.170, "orange", 0.003)
    for side in (-1, 1):
        p.lathe((side * 0.108, -0.085, 1.005), (side, 0, 0), [(0.052, 0), (0.052, 0.012), (0.040, 0.020), (0.0, 0.020)], "steel", 14)
        p.tube([(side * 0.055, 0.03, 0.05), (side * 0.095, 0.0, 0.18), (side * 0.092, -0.07, 0.52), (side * 0.080, -0.10, 0.86)], 0.013, "rubber", 6, 2)
        # Lit down both flanks, so the state reads from every side.
        p.slab([(-0.030, 0.16), (-0.055, 0.16), (-0.100, 0.82), (-0.075, 0.82)], (side * 0.0655, 0, 0), (0, 1, 0), (0, 0, 1), 0.006, "light")
    p.lathe((0, -0.193, 0.985), (0, -1, -0.10), [(0.070, 0), (0.074, 0.010), (0.060, 0.024), (0.052, 0.012)], "steel", 16)
    p.lathe((0, -0.196, 0.985), (0, -1, -0.10), [(0.051, 0.0), (0.040, 0.014), (0.0, 0.020)], "light", 14)
    p.slab([(-0.040, 0.10), (0.040, 0.10), (0.040, 0.43), (-0.040, 0.43)], (0, 0.1495, 0.0), (1, 0, 0), (0, -0.095, 0.995), 0.006, "light")
    p.slab([(-0.040, 0.52), (0.040, 0.52), (0.040, 0.86), (-0.040, 0.86)], (0, 0.2010, 0.0), (1, 0, 0), (0, -0.187, 0.982), 0.006, "light")
    p.bolts([(x, y, 0.060) for x in (-0.175, 0.175) for y in (-0.10, 0.14)], (0, 0, 1), 0.010)
    for side in (-1, 1):
        p.vents((-0.02, 0.05), (0.54, 0.68), 4, (side * 0.0953, 0.02, 0), (0, side, 0), (0, 0, 1))
        p.stripes((0.095, 0.140), (0.085, 0.150), (side * 0.1052, 0, 0), (0, side, 0) if side > 0 else (0, 1, 0), (0, 0, 1) if side > 0 else (0, 0, -1), 0.034) if side > 0 else None
        p.bolts([(side * 0.1055, 0.118, 0.12), (side * 0.1055, 0.092, 0.42)], (side, 0, 0), 0.007)


def bars(p, shapes, depth=0.10):
    """A sign that hangs in the air, a metre high, to be read from both sides."""
    for shape in shapes:
        p.slab(shape, (0, 0, 0), (1, 0, 0), (0, 0, 1), depth, "light")


def hoop(outer, inner, count, offset=0.0, gap=0.0):
    """The sides of a regular outline, each a bar of its own."""
    out = []
    for i in range(count):
        a, b = (CIRCLE * (i + t + offset) / count + math.pi / 2 for t in (gap, 1 - gap))
        out.append([(outer * math.cos(a), outer * math.sin(a)), (outer * math.cos(b), outer * math.sin(b)), (inner * math.cos(b), inner * math.sin(b)), (inner * math.cos(a), inner * math.sin(a))])
    return out


def sign_free(p):
    """Nobody's: an open ring."""
    bars(p, hoop(0.50, 0.40, 12, 0.5, 0.14))


def sign_blue(p):
    """The first team's: a hexagon round a hexagon."""
    bars(p, [*hoop(0.50, 0.39, 6, 0.0, 0.03), [(0.25 * math.cos(CIRCLE * i / 6 + math.pi / 2), 0.25 * math.sin(CIRCLE * i / 6 + math.pi / 2)) for i in range(6)]])


def sign_red(p):
    """The second team's: a triangle round a triangle."""
    bars(p, [*hoop(0.58, 0.41, 3, 0.0, 0.03), [(0.24 * math.cos(CIRCLE * i / 3 + math.pi / 2), 0.24 * math.sin(CIRCLE * i / 3 + math.pi / 2)) for i in range(3)]])


def sign_contested(p):
    """Fought over: two blades crossed."""
    shapes = []
    for side in (-1, 1):
        shapes.append([(side * x, z) for x, z in ((-0.42, 0.50), (-0.46, 0.36), (0.30, -0.30), (0.40, -0.20))])
        shapes.append([(side * x, z) for x, z in ((0.16, -0.40), (0.22, -0.46), (0.50, -0.18), (0.44, -0.12))])
    bars(p, shapes)


PIECES = {
    "rocket": rocket, "shells": shells, "rockets": rockets, "bullets": bullets, "cable": cable, "claw": claw, "blade": blade, "pad": pad, "pad-tick": pad_tick,
    "point-segment": point_segment, "point-post": point_post, "sign-free": sign_free, "sign-blue": sign_blue, "sign-red": sign_red, "sign-contested": sign_contested,
}  # fmt: skip


def material(name, color, metallic, rough, chips):
    """A paint as nodes, with the three things the bake takes: colour, roughness and metal, and relief."""
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    tree = made.node_tree
    nodes, links = tree.nodes, tree.links
    nodes.clear()

    def sums(op, a, b):
        node = nodes.new("ShaderNodeMath")
        node.operation, node.use_clamp = op, True
        for socket, value in zip(node.inputs, (a, b)):
            if isinstance(value, (int, float)):
                socket.default_value = value
            else:
                links.new(value, socket)
        return node.outputs[0]

    def noise(scale, detail=5.0, stretch=None):
        place = nodes.new("ShaderNodeNewGeometry").outputs["Position"]
        if stretch:
            mapping = nodes.new("ShaderNodeMapping")
            mapping.inputs["Scale"].default_value = stretch
            links.new(place, mapping.inputs["Vector"])
            place = mapping.outputs[0]
        node = nodes.new("ShaderNodeTexNoise")
        node.inputs["Scale"].default_value, node.inputs["Detail"].default_value = scale, detail
        links.new(place, node.inputs["Vector"])
        return node.outputs[0]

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
    occlusion.inputs["Distance"].default_value = 0.06
    open_air = ramp(occlusion.outputs["AO"], 0.2, 0.95)
    hidden = sums("SUBTRACT", 1.0, open_air)
    # Where a rounded edge would face elsewhere the paint wears off.
    bevel, geometry, dot = nodes.new("ShaderNodeBevel"), nodes.new("ShaderNodeNewGeometry"), nodes.new("ShaderNodeVectorMath")
    bevel.samples = 8
    bevel.inputs["Radius"].default_value = 0.005
    dot.operation = "DOT_PRODUCT"
    links.new(bevel.outputs[0], dot.inputs[0])
    links.new(geometry.outputs["Normal"], dot.inputs[1])
    edge = ramp(sums("SUBTRACT", 1.0, dot.outputs["Value"]), 0.015, 0.10)
    worn = sums("MULTIPLY", edge, ramp(noise(46), 0.44, 0.60))
    chipped = sums("MULTIPLY", sums("MAXIMUM", worn, ramp(noise(85, 3.0), 0.715, 0.74)), chips)
    streaks = ramp(noise(14), 0.50, 0.80)
    grime = sums("MAXIMUM", sums("MULTIPLY", hidden, 0.85), sums("MULTIPLY", streaks, 0.35))
    dirty = mix(grime, color, tuple(c * 0.24 + 0.004 for c in color))
    finished = mix(chipped, dirty, (0.30, 0.31, 0.32))
    roughness = sums("ADD", rough, sums("MULTIPLY", grime, 0.22))
    roughness = sums("ADD", roughness, sums("MULTIPLY", sums("SUBTRACT", noise(26), 0.5), 0.35))
    roughness = sums("SUBTRACT", roughness, sums("MULTIPLY", chipped, 0.14))
    metal = sums("MAXIMUM", metallic, chipped)
    orm = nodes.new("ShaderNodeCombineColor")
    for socket, value in zip(orm.inputs, (open_air, roughness, metal)):
        links.new(value, socket)
    shader = nodes.new("ShaderNodeBsdfPrincipled")
    links.new(finished, shader.inputs["Base Color"])
    links.new(roughness, shader.inputs["Roughness"])
    links.new(metal, shader.inputs["Metallic"])
    relief = nodes.new("ShaderNodeBump")
    relief.inputs["Distance"].default_value, relief.inputs["Strength"].default_value = 0.0006, 0.5
    links.new(sums("SUBTRACT", sums("MULTIPLY", noise(160, 3.0), 0.35), chipped), relief.inputs["Height"])
    links.new(relief.outputs[0], shader.inputs["Normal"])
    output, emission = nodes.new("ShaderNodeOutputMaterial"), nodes.new("ShaderNodeEmission")
    PASSES[name] = dict(color=finished, orm=orm.outputs[0], emission=emission, shader=shader, output=output, tree=tree)
    links.new(shader.outputs[0], output.inputs["Surface"])
    return made


def light():
    """What shines: white, for the game to colour."""
    made = bpy.data.materials.new("ordnance-light")
    made.use_nodes = True
    shader = next(node for node in made.node_tree.nodes if node.type == "BSDF_PRINCIPLED")
    shader.inputs["Base Color"].default_value = (1, 1, 1, 1)
    shader.inputs["Emission Color"].default_value = (1, 1, 1, 1)
    shader.inputs["Emission Strength"].default_value = 1
    return made


def show(what):
    """Lets every paint give off ``what`` for the bake, or shade as it is."""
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
    """One atlas for all of them, finer for what comes close."""
    bpy.ops.object.select_all(action="DESELECT")
    for low in lows:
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
        uvs = np.empty(2 * len(low.data.loops), np.float32)
        layer = low.data.uv_layers["atlas"].data
        layer.foreach_get("uv", uvs)
        layer.foreach_set("uv", uvs * DENSITY[low.name])
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.pack_islands(margin_method="FRACTION", margin=0.0018, rotate=True, rotate_method="CARDINAL", shape_method="CONCAVE")
    bpy.ops.object.mode_set(mode="OBJECT")


def bake(lows, highs, size, samples):
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.use_denoising = False
    scene.cycles.samples = samples
    images = {}
    for name in ("color", "orm", "normal"):
        image = bpy.data.images.new(name, size, size, alpha=False, float_buffer=name == "color")
        if name != "color":
            image.colorspace_settings.name = "Non-Color"
        image.generated_color = (0.5, 0.5, 1, 1) if name == "normal" else (0.2, 0.2, 0.2, 1) if name == "color" else (1, 0.6, 0, 1)
        show(name)
        for paint in PASSES.values():
            nodes = paint["tree"].nodes
            target = next((n for n in nodes if n.type == "TEX_IMAGE"), None) or nodes.new("ShaderNodeTexImage")
            target.image = image
            nodes.active = target
        for low, high in zip(lows, highs):
            for other in highs + lows:
                other.hide_render = other not in (low, high)
            bpy.ops.object.select_all(action="DESELECT")
            high.select_set(True)
            low.select_set(True)
            bpy.context.view_layer.objects.active = low
            bpy.ops.object.bake(type="NORMAL" if name == "normal" else "EMIT", use_selected_to_active=True, cage_extrusion=0.004, max_ray_distance=0.007, margin=5, use_clear=False)
        if name == "color":
            # Bake in linear light, keep in sRGB.
            values = np.empty(size * size * 4, np.float32)
            image.pixels.foreach_get(values)
            values = np.clip(values.reshape(-1, 4), 0, 1)
            rgb = values[:, :3]
            values[:, :3] = np.where(rgb <= 0.0031308, rgb * 12.92, 1.055 * np.power(rgb, 1 / 2.4) - 0.055)
            values[:, 3] = 1
            image = bpy.data.images.new("color8", size, size, alpha=False)
            image.pixels.foreach_set(values.ravel())
        if name == "orm":
            image.scale(size // 2, size // 2)  # it carries no lettering
        image.pack()
        images[name] = image
    show("shader")
    return images


def finish(images):
    """The one material the game draws: the three pictures of the bake."""
    made = bpy.data.materials.new("ordnance")
    made.use_nodes = True
    nodes, links = made.node_tree.nodes, made.node_tree.links
    shader = next(node for node in nodes if node.type == "BSDF_PRINCIPLED")

    def picture(name):
        node = nodes.new("ShaderNodeTexImage")
        node.image = images[name]
        return node.outputs["Color"]

    links.new(picture("color"), shader.inputs["Base Color"])
    split = nodes.new("ShaderNodeSeparateColor")
    links.new(picture("orm"), split.inputs[0])
    links.new(split.outputs[1], shader.inputs["Roughness"])
    links.new(split.outputs[2], shader.inputs["Metallic"])
    normal = nodes.new("ShaderNodeNormalMap")
    links.new(picture("normal"), normal.inputs["Color"])
    links.new(normal.outputs[0], shader.inputs["Normal"])
    return made


def model():
    """Every piece, as (name, the outline, the outline with its detail, what shines)."""
    MATERIALS.clear()
    PASSES.clear()
    MATERIALS.update({name: material(name, *paint) for name, paint in PAINTS.items()} | {"light": light()})
    made = []
    for name, build in PIECES.items():
        piece = Piece()
        build(piece)
        low = high = glow = None
        if piece.solids:
            copies = []
            for thing in piece.solids:
                copy = thing.copy()
                copy.data = thing.data.copy()
                bpy.context.collection.objects.link(copy)
                copies.append(copy)
            low = join(piece.solids, name)
            high = join(copies + piece.details, f"{name}.high")
        if piece.lights:
            glow = join(piece.lights, f"{name}.glow")
        made.append((name, low, high, glow))
    return made


def generate(output_path, arguments, inputs):
    if set(arguments) != {"schemaVersion", "texture", "samples"} or arguments["schemaVersion"] != 1:
        raise ValueError("shooter-ordnance arguments must be {schemaVersion: 1, texture, samples}")
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete()
    made = model()
    lows, highs = [low for _, low, _, _ in made if low], [high for _, low, high, _ in made if low]
    unwrap(lows)
    images = bake(lows, highs, arguments["texture"], arguments["samples"])
    coat = finish(images)
    for high in highs:
        bpy.data.objects.remove(high)
    facts = {}
    bpy.ops.object.select_all(action="DESELECT")
    for name, low, _, glow in made:
        for thing in (low, glow):
            if thing is None:
                continue
            thing.hide_render = False
            triangulate = thing.modifiers.new("triangles", "TRIANGULATE")
            triangulate.keep_custom_normals = True
            if thing is low:
                thing.data.materials.clear()
                thing.data.materials.append(coat)
                thing.data.polygons.foreach_set("material_index", [0] * len(thing.data.polygons))
            thing.select_set(True)
            facts[thing.name] = sum(len(polygon.vertices) - 2 for polygon in thing.data.polygons)
    bpy.ops.export_scene.gltf(filepath=output_path, export_format="GLB", use_selection=True, export_yup=True, export_apply=True, export_texcoords=True, export_normals=True, export_tangents=True, export_vertex_color="NONE",
                              export_image_format="AUTO", export_animations=False, export_cameras=False, export_lights=False, export_extras=False)  # fmt: skip
    return {"recipe": RECIPE, "unit": "meter", "axes": "right-handed-y-up", "zoneRadius": ZONE, "pieces": facts}
