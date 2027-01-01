"""Snap-together industrial studies for Shooter's arena gallery, in glTF metres (+Y up)."""

import argparse
import json
import runpy
import sys
from pathlib import Path

import bpy
from mathutils import Vector

HERE = Path(__file__).resolve().parent
# What these recipes share with other kits is in the asset-tooling checkout beside this repository.
TOOLING = HERE.parents[2] / "asset-tooling/adapters/blender"
sys.path[:0] = [str(HERE), str(TOOLING)]
import kit_common as common
import shooter_arena as kit

# Width, height and depth. Lift registration is the lower landing, not the pit.
SIZES = {
    "passage": (4, 3, 4),
    "canopy": (8, 5, 4),
    "freight": (4, 6.6, 4),
    "belt": (2, 1, 1.2),
    "scanner": (2, 2.7, 2),
}
CYCLE = 144


class Bay(kit.Module):
    def __init__(self, key, level, size=None):
        w, h, d = size or SIZES[key]
        super().__init__(
            key,
            "default",
            level,
            ((-w / 2, -0.25 if key == "freight" else 0, -d / 2), (w / 2, h, d / 2)),
        )
        self.proxies = []
        self.sockets = {}
        self.motion = None

    def solid(self, lo, hi, tag="blocked"):
        p = common.proxy(f"{self.key}-{len(self.proxies)}", tag, lo, hi)
        self.proxies.append(dict(p, node=self.node))

    def ports(self, axis, length, height=0, prefix=""):
        for sign, name in [(-1, "in"), (1, "out")]:
            p = [0, height, 0]
            p[axis] = sign * length / 2
            self.sockets[prefix + name] = p

    def block(self, center, size, paint, **kw):
        point = Vector(center)
        r = Vector(size) * 0.5
        self.box(point - r, point + r, paint, **kw)


def passage(m):
    """Through passage with a second route on the roof."""
    m.ports(2, 4)
    m.ports(2, 4, 3, "roof-")
    m.solid((-2, 2.55, -2), (2, 3, 2), "walkable")
    m.box((-2, 2.55, -1.987), (2, 2.999, 1.987), "panel-dark", {"+y": "deck"})
    for sign in (-1, 1):
        a, b = sorted((sign * 1.35, sign * 2))
        m.solid((a, 0, -2), (b, 2.55, 2))
        m.block((sign * 1.79, 1.275, 0), (0.38, 2.55, 4), "panel")
        m.block((sign * 1.57, 0.51, 0), (0.12, 1.02, 4), "teal")
        m.block((sign * 1.5, 0.18, 0), (0.14, 0.36, 4), "gunmetal")
        for i in (-1, 1):
            m.block(
                (1.99 * sign, 1.9, i * 0.92), (0.02, 0.54, 1.28), "vent", detail=True
            )
            m.block(
                (1.99 * sign, 1.28, i * 0.92), (0.02, 0.08, 1.48), "orange", detail=True
            )
        for t in (-1, 0, 1):
            m.block((1.983 * sign, 1.26, t * 1.85), (0.034, 2.5, 0.14), "gunmetal")
        m.block((sign * 1.985, 0.63, 0), (0.03, 1.12, 3.54), "teal")
        for z in (-1.84, 0, 1.84):
            m.block((sign * 1.485, 1.27, z), (0.27, 2.54, 0.28), "gunmetal")
            m.block((sign * 1.47, 0.43, z), (0.23, 0.56, 0.31), "yellow", detail=True)
            m.block((sign * 1.348, 1.76, z), (0.016, 0.86, 0.08), "glow", detail=True)
            kit.slanted_xy(
                m,
                (sign * 1.46, 2.03),
                (sign * 0.98, 2.57),
                0.22,
                z - 0.13,
                z + 0.13,
                "steel",
            )
        for z in (-1, 1):
            m.block((sign * 1.58, 1.95, z), (0.06, 0.42, 1.25), "vent", detail=True)
            m.block((sign * 0.72, 2.54, z), (0.16, 0.05, 1.48), "glow")
            m.block(
                (sign * 1.51, 2.79, z * 1.99), (0.86, 0.21, 0.02), "hazard", detail=True
            )
            m.block((sign * 0.48, 2.795, z * 1.99), (0.94, 0.19, 0.018), "orange")
        m.block((sign * 1.78, 2.998, 0), (0.12, 0.004, 3.96), "yellow", detail=True)


def canopy(m):
    """Butterfly loading shelter. No central column or wall at the open ends."""
    m.ports(2, 4, prefix="cross-")
    for s in (-1, 1):
        x = s * 3.48
        m.solid((x - 0.48, 0, -0.52), (x + 0.48, 4.24, 0.52))
        m.block((x, 1.99, 0), (0.63, 3.98, 0.65), "teal")
        kit.slanted_xy(m, (0, 4.1), (s * 3.96, 4.81), 0.22, -1.98, 1.98, "panel")
        for a in (0.95, 1.95, 2.95):
            m.block(
                (s * a, 4.21 + a * 0.179, 0), (0.065, 0.065, 3.78), "steel", detail=True
            )
        m.block((x, 0.36, 0), (0.96, 0.72, 1.04), "gunmetal")
        for z in (-1, 1):
            m.block((x, 1.96, z * 0.34), (0.4, 2.5, 0.06), "panel")
            m.block((x, 1.96, z * 0.38), (0.11, 1.96, 0.035), "glow")
            m.block((x, 0.56, z * 0.515), (0.84, 0.15, 0.01), "hazard", detail=True)
            kit.slanted(
                m, (0.13 * z, 2.7), (1.7 * z, 4.35), 0.24, x - 0.16, x + 0.16, "orange"
            )
            kit.slanted_xy(
                m,
                (0, 4.04),
                (s * 3.96, 4.75),
                0.18,
                z * 1.91 - 0.08,
                z * 1.91 + 0.08,
                "orange",
            )
            kit.slanted_xy(
                m,
                (0, 3.91),
                (s * 3.89, 4.61),
                0.065,
                z * 1.62 - 0.06,
                z * 1.62 + 0.06,
                "glow",
                detail=True,
            )
            m.block((s * 1.97, 3.7, z * 1.27), (3.94, 0.15, 0.18), "gunmetal")
            for i in range(6):
                a = i * 0.65
                b = a + 0.65
                kit.slanted_xy(
                    m,
                    (s * a, 3.76 if i % 2 == 0 else 4 + a * 0.18),
                    (s * b, 3.76 if i % 2 else 4 + b * 0.18),
                    0.085,
                    z * 1.27 - 0.05,
                    z * 1.27 + 0.05,
                    "steel",
                    detail=True,
                )
        m.block((x, 3.8, 0), (0.46, 0.29, 3.65), "gunmetal")
    m.solid((-4, 3.62, -2), (4, 4.95, 2))
    m.block((0, 4, 0), (0.3, 0.34, 4), "gunmetal")


def freight(m):
    """Through lift, flush lower landing with 25 cm recessed slab."""
    m.ports(2, 4)
    m.ports(2, 4, 3, "upper-")
    for s in (-1, 1):
        x = s * 1.8
        m.solid((x - 0.2, 0, -2), (x + 0.2, 6.6, 2))
        for t in (-1, 1):
            z = t * 1.8
            m.block((x, 3.3, z), (0.39, 6.6, 0.39), "gunmetal")
            m.block((x, 3.47, t * 1.996), (0.14, 4.94, 0.004), "orange")
            for y in (1.25, 4.25):
                m.block((s * 1.991, y, z), (0.012, 0.54, 0.27), "steel", detail=True)
                m.block((s * 1.997, y, z), (0.006, 0.21, 0.13), "glow", detail=True)
            m.block((x, 0.48, z), (0.4, 0.96, 0.396), "yellow", detail=True)
            m.cylinder((x, 0, t * 1.43), "y", 0.1, 6.18, 12, "steel", detail=True)
            for y in (0.22, 3.22):
                m.block((x, y, t * 1.992), (0.34, 0.18, 0.016), "glow-warn")
        m.block((x, 6.28, 0), (0.4, 0.64, 3.6), "teal")
        for y in (0, 3):
            m.block((x, y + 0.16, 0), (0.37, 0.32, 3.4), "steel")
            for t in (-1, 1):
                kit.slanted(
                    m,
                    (t * 1.55, y + 0.31),
                    (-t * 1.55, y + 2.9),
                    0.145,
                    x - 0.08,
                    x + 0.08,
                    "orange",
                )
        m.block((0, 6.27, s * 1.79), (3.2, 0.62, 0.4), "panel-dark")
        m.block((0, 6.24, s * 1.994), (2.42, 0.19, 0.012), "hazard")
        for t in (-1, 1):
            m.block(
                (t * 1.39, 6.27, s * 1.993),
                (0.18, 0.32, 0.014),
                "glow-warn",
                detail=True,
            )
        m.block((s * 1.27, 6.53, 0), (0.32, 0.14, 2.88), "orange")
        m.block((0, 5.95, s * 1.79), (1.86, 0.04, 0.16), "glow")
    m.solid((-1.6, 5.93, -2), (1.6, 6.6, 2))
    m.block((0, 6.52, 0), (3.2, 0.16, 3.2), "grate")
    m.node = "car"
    m.solid((-1.59, -0.25, -2), (1.59, 0, 2), "walkable")
    m.box((-1.59, -0.25, -1.996), (1.59, 0, 1.996), "gunmetal", {"+y": "deck"})
    for s in (-1, 1):
        m.block((0, -0.12, s * 1.991), (3.04, 0.17, 0.018), "hazard")
        m.block((s * 1.25, -0.002, 0), (0.12, 0.006, 3.86), "hazard", detail=True)
        m.block((s * 1.46, 0.06, 0), (0.2, 0.12, 3.98), "yellow")
        m.block((s * 1.46, 0.96, 0), (0.14, 0.12, 3.96), "yellow")
        m.solid((s * 1.46 - 0.1, 0, -2), (s * 1.46 + 0.1, 1.02, 2))
        for z in (-1.86, 0, 1.86):
            m.block((s * 1.46, 0.51, z), (0.13, 0.96, 0.13), "steel")
    m.motion = {"node": "car", "axis": [0, 1, 0], "stops": [0, 3]}


def belt(m):
    kit.conveyor(m)
    m.ports(0, 2, 0.958)
    m.solid((-1, 0, -0.6), (1, 1, 0.6), "walkable")
    m.motion = {"surface": "body", "direction": [1, 0, 0], "speed": 1.0}
    if m.key == "scanner":
        for s in (-1, 1):
            z = s * 0.81
            m.solid((-0.33, 0, z - 0.19), (0.33, 2.7, z + 0.19))
            m.block((0, 1.585, z), (0.65, 2.23, 0.37), "teal")
            m.block((0, 0.24, z), (0.66, 0.48, 0.38), "gunmetal")
            m.block((0, 1.45, s * 0.991), (0.38, 1.55, 0.01), "vent", detail=True)
            for y in (1.72, 1.86, 2):
                m.block((0, y, s * 0.998), (0.24, 0.065, 0.004), "glow", detail=True)
            for x in (-0.22, 0.22):
                m.block((x, 1.49, s * 0.996), (0.04, 1.62, 0.008), "steel", detail=True)
            m.block((0, 1.61, s * 0.618), (0.17, 1.14, 0.02), "glow")
            for x in (-0.322, 0.322):
                m.block((x, 1.61, z), (0.016, 1.2, 0.12), "glow-warn")
        m.block((0, 2.48, 0), (0.66, 0.44, 1.24), "orange")
        m.block((0, 2.25, 0), (0.23, 0.025, 1.05), "glow")
        m.solid((-0.33, 2.23, -0.62), (0.33, 2.7, 0.62))
    # One continuous raised tread pattern per section. The strip translates by one pitch.
    m.node = "tread"
    for i in range(16):
        m.block((-0.9375 + 0.125 * i, 0.949, 0), (0.041, 0.018, 0.85), "steel", bevel=0)


BUILDERS = {
    "passage": passage,
    "canopy": canopy,
    "freight": freight,
    "belt": belt,
    "scanner": belt,
}


def motion(obj, node):
    if node == "car":
        for frame, h in [(1, 0), (25, 0), (73, 3), (97, 3), (145, 0)]:
            obj.location.z = h
            obj.keyframe_insert(data_path="location", frame=frame)
    if node == "tread":
        for i in range(CYCLE + 1):
            obj.location.x = (i % 3 - 1) / 24
            obj.keyframe_insert(data_path="location", frame=i + 1)


def model(key, level):
    m = Bay(key, level)
    BUILDERS[key](m)
    return validate_bounds(m)


def validate_bounds(m):
    key = m.key
    for node, tris in m.tris.items():
        for tri in tris:
            for p, _ in tri:
                if any(
                    c < a - 0.00001 or c > b + 0.00001 for a, c, b in zip(m.lo, p, m.hi)
                ):
                    raise ValueError(f"{key}/{node} outside mounting envelope: {p}")
    return m


def create(key, level, factory=model):
    m = factory(key, level)
    group = bpy.data.collections.new(f"{key}.lod{level}")
    group.asset_mark()
    root = common.empty(group.name, group, None)
    root["module"] = key
    parts = m.meshes(group)
    nodes = {}
    for node, obj in zip(sorted(m.tris), parts, strict=True):
        obj.parent = root
        obj.name = f"{root.name}.{node}"
        nodes[node] = obj
        motion(obj, node)
    for label, point in m.sockets.items():
        common.empty(f"{root.name}.{label}", group, root, point)
    return group, {
        "root": root.name,
        "nodes": {k: o.name for k, o in nodes.items()},
        "sockets": m.sockets,
        "proxies": m.proxies,
        "motion": m.motion,
        **({"slope": m.slope} if hasattr(m, "slope") else {}),
        "box": [list(m.lo), list(m.hi)],
        "triangles": sum(len(o.data.polygons) for o in parts),
    }


def instance(scene, group, at):
    obj = common.empty(group.name + " instance", scene.collection, None, at)
    obj.instance_type = "COLLECTION"
    obj.instance_collection = group
    return obj


def clearance_scene(library, modules):
    """Keep guide objects outside the reusable assets and both exports."""
    scene = scene_for("Clearances")
    for key, m in modules.items():
        group = bpy.data.collections.new(key + " guides")
        group.children.link(library[key, 0])
        for proxy in m["proxies"]:
            parent = bpy.data.objects[m["nodes"][proxy["node"]]]
            box = common.empty(proxy["name"], group, parent, proxy["center"])
            box.empty_display_type = "CUBE"
            box.empty_display_size = 0.5
            w, h, d = proxy["size"]
            box.scale = (w, d, h)
            box.show_in_front = True
            box["tag"] = proxy["tag"]
        instance(scene, group, m["at"])
    scene.frame_set(73)


def stage(scene):
    scene.world = bpy.data.worlds.new("Overcast")
    scene.world.color = (0.29, 0.41, 0.62)
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 6
    scene.cycles.use_denoising = True
    scene.render.resolution_x = 1200
    scene.render.resolution_y = 840
    scene.render.resolution_percentage = 100
    scene.view_settings.view_transform = "AgX"
    scene.view_settings.look = "AgX - Medium High Contrast"
    scene.view_settings.exposure = 0.25
    camera = bpy.data.objects.new("Inspection", bpy.data.cameras.new("Inspection"))
    scene.collection.objects.link(camera)
    camera.data.lens = 45
    camera.data.clip_end = 1500
    scene.camera = camera
    for direction, color, power in [
        ((0.45, 0.65, -1), (1, 0.83, 0.62), 4),
        ((-0.4, -1, -0.38), (0.45, 0.73, 1), 2.6),
    ]:
        data = bpy.data.lights.new("Key", "SUN")
        data.color = color
        data.energy = power
        data.angle = 0.26
        sun = bpy.data.objects.new("Key", data)
        scene.collection.objects.link(sun)
        sun.rotation_euler = Vector(direction).to_track_quat("-Z", "Y").to_euler()
    return camera


def aim(scene, eye, target):
    c = scene.camera
    c.location = common.to_blender(eye)
    c.rotation_euler = (
        (common.to_blender(target) - c.location).to_track_quat("-Z", "Y").to_euler()
    )


def shot(scene, out, name, eye, target):
    aim(scene, eye, target)
    scene.render.filepath = str(out / (name + ".png"))
    bpy.ops.render.render(write_still=True)


def floor(scene, pit=None):
    # A removable review surface at the lower landing.
    corners = [(-1, -1), (1, -1), (1, 1), (-1, 1)]
    verts = [(1000 * x, 1000 * y, -0.01) for x, y in corners]
    faces = [(0, 1, 2, 3)]
    if pit is not None:
        verts.extend((pit + 1.6 * x, 2 * y, -0.01) for x, y in corners)
        faces = [(i, (i + 1) % 4, 4 + (i + 1) % 4, 4 + i) for i in range(4)]
        verts.extend((pit + 1.6 * x, 2 * y, -0.26) for x, y in corners)
        faces.extend((4 + i, 4 + (i + 1) % 4, 8 + (i + 1) % 4, 8 + i) for i in range(4))
        faces.append((8, 9, 10, 11))
    mesh = bpy.data.meshes.new("Landing")
    mesh.from_pydata(verts, [], faces)
    plane = bpy.data.objects.new("Review floor", mesh)
    scene.collection.objects.link(plane)
    mat = bpy.data.materials.new("Basalt")
    mat.use_nodes = True
    shader = next(n for n in mat.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    shader.inputs["Base Color"].default_value = (0.047, 0.069, 0.097, 1)
    shader.inputs["Roughness"].default_value = 0.55
    plane.data.materials.append(mat)
    plane.hide_select = True
    return plane


def scene_for(name):
    scene = bpy.data.scenes.new(name)
    bpy.context.window.scene = scene
    scene.frame_start = 1
    scene.frame_end = CYCLE
    scene.render.fps = 24
    return scene


def build(out, render=False, export=False):
    out.mkdir(exist_ok=True, parents=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    kit.use_sources(runpy.run_path(str(HERE / "combat_robot.py")), vars(common))
    library = {}
    info = {"schema": 1, "units": "m", "up": "Y", "levels": []}
    for level in (0, 1):
        scene = scene_for("Parts LOD" + str(level))
        modules = {}
        for i, key in enumerate(BUILDERS):
            group, record = create(key, level)
            library[key, level] = group
            modules[key] = record
            # Offset instances only. Each asset stays at its own local origin.
            record["at"] = [(i - 2) * 8, 0, 0]
            instance(scene, group, record["at"])
        info["levels"].append(modules)
        scene.frame_set(1)
        if export:
            bpy.ops.export_scene.gltf(
                filepath=str(out / f"Industrial-{level}.glb"),
                export_format="GLB",
                use_active_scene=True,
                export_yup=True,
                export_extras=True,
                export_animation_mode="SCENE",
                export_frame_range=True,
            )
    (out / "Industrial.json").write_text(json.dumps(info, indent=2) + "\n")
    clearance_scene(library, info["levels"][0])
    scene = scene_for("Transfer hall")
    stage(scene)
    floor(scene, pit=-3)
    for key, at in [
        ("passage", (-3, 0, -4)),
        ("freight", (-3, 0, 0)),
        ("canopy", (3, 0, -3)),
        ("canopy", (3, 0, 1)),
        ("belt", (1, 0, -1)),
        ("scanner", (3, 0, -1)),
        ("belt", (5, 0, -1)),
        ("belt", (7, 0, -1)),
    ]:
        instance(scene, library[key, 0], at)
    # The crate demonstrates clearance and direction in the review scene only.
    (cargo,) = kit.build("arena.crate", scene.collection)
    for frame in (1, CYCLE + 1):
        cargo.location = common.to_blender((0.5 + (frame - 1) / 24, 0.958, -1))
        cargo.keyframe_insert(data_path="location", frame=frame)
    for curve in cargo.animation_data.action.layers[0].strips[0].channelbags[0].fcurves:
        for point in curve.keyframe_points:
            point.interpolation = "LINEAR"
    scene.frame_set(53)
    aim(scene, (13, 11, 18), (0, 2, -1.5))
    if render:
        shot(scene, out, "Transfer", (13, 11, 18), (0, 2, -1.5))
        scene = scene_for("Studies")
        stage(scene)
        floor(scene)
        for key, eye, target in [
            ("passage", (5.4, 4.65, 8.4), (0, 1.4, 0)),
            ("canopy", (7.5, 6.8, 13), (0, 2.45, 0)),
            ("freight", (7.5, 8.1, 14.7), (0, 3.2, 0)),
            ("scanner", (6, 4.7, 9), (0, 1.1, 0)),
        ]:
            items = [instance(scene, library[key, 0], (0, 0, 0))]
            if key == "scanner":
                items.extend(
                    instance(scene, library["belt", 0], (x, 0, 0)) for x in (-2, 2)
                )
            scene.frame_set(53)
            shot(scene, out, key, eye, target)
            for item in items:
                bpy.data.objects.remove(item, do_unlink=True)
        bpy.data.scenes.remove(scene)
    bpy.context.window.scene = bpy.data.scenes["Transfer hall"]
    bpy.data.scenes.remove(bpy.data.scenes["Scene"])
    for area in bpy.context.screen.areas:
        if area.type == "VIEW_3D":
            area.spaces.active.region_3d.view_distance = 21
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=str(out / "Industrial.blend"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("out", type=Path)
    parser.add_argument("--render", action="store_true")
    parser.add_argument("--export", action="store_true")
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    build(args.out, args.render, args.export)
