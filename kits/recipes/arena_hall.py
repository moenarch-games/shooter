"""Generate Blender libraries and assembled, inspectable industrial spaces."""

import argparse
import json
import math
import runpy
import sys
from pathlib import Path

import bpy
from mathutils import Vector

HERE = Path(__file__).resolve().parent
# What these recipes share with other kits is in the asset-tooling checkout beside this repository.
TOOLING = HERE.parents[2] / "asset-tooling/adapters/blender"
sys.path[:0] = [str(HERE), str(TOOLING)]
import arena_bays as bays
import hall_parts
import hall_surface
import kit_common as common
from hall_plan import THEMES, plan

ACCENT = {
    "foundry": (1, 0.14, 0.012),
    "laboratory": (0.33, 0.9, 1),
    "terminal": (1, 0.56, 0.14),
    "reactor": (0.14, 0.83, 0.62),
    "dam": (0.14, 0.41, 1),
}


def shell(scene, layout, material):
    w, d = layout["width"] / 2, layout["depth"] / 2
    pit = 4 - w
    quads = []

    def deck(x1, x2, z1, z2, y=0):
        quads.append(((0, 2), [(x1, y, z1), (x1, y, z2), (x2, y, z2), (x2, y, z1)]))

    deck(-w, w, -d, -2)
    deck(-w, w, 2, d)
    deck(-w, pit - 1.6, -2, 2)
    deck(pit + 1.6, w, -2, 2)
    deck(pit - 1.6, pit + 1.6, -2, 2, -0.26)
    top = {
        "terminal": 1.35,
        "reactor": 10.32,
        "dam": 15.1,
        "laboratory": 8.58,
        "foundry": 11.2,
    }[layout["theme"]]
    for s in (-1, 1):
        x = pit + s * 1.6
        quads.append(
            (
                (2, 1),
                [(x, 0, -2 * s), (x, -0.26, -2 * s), (x, -0.26, 2 * s), (x, 0, 2 * s)],
            )
        )
        quads.append(
            (
                (0, 1),
                [
                    (pit + 1.6 * s, 0, 2 * s),
                    (pit + 1.6 * s, -0.26, 2 * s),
                    (pit - 1.6 * s, -0.26, 2 * s),
                    (pit - 1.6 * s, 0, 2 * s),
                ],
            )
        )
        quads.append(
            (
                (2, 1),
                [
                    (w * s, 0, -d * s),
                    (w * s, 0, d * s),
                    (w * s, top, d * s),
                    (w * s, top, -d * s),
                ],
            )
        )
        quads.append(
            (
                (0, 1),
                [
                    (w * s, 0, d * s),
                    (-w * s, 0, d * s),
                    (-w * s, top, d * s),
                    (w * s, top, d * s),
                ],
            )
        )
    if layout["theme"] != "terminal":
        for x in range(-int(w), int(w), 4):
            deck(
                x,
                x
                + {"reactor": 4, "dam": 3.92, "laboratory": 3.15, "foundry": 3.45}[
                    layout["theme"]
                ],
                d,
                -d,
                top,
            )
    hall_surface.skin(scene, material, quads)
    # Extrude outward from each rendered plane, keeping the visible face flush.
    proxies = []
    for i, (_, points) in enumerate(quads):
        a, b, c, _ = map(Vector, points)
        normal = (b - a).cross(c - a).normalized()
        lo = [min(axis) - max(0, n) * 0.1 for axis, n in zip(zip(*points), normal)]
        hi = [max(axis) - min(0, n) * 0.1 for axis, n in zip(zip(*points), normal)]
        proxies.append(
            common.proxy(
                f"shell-{i}", "walkable" if normal.y > 0 else "blocked", lo, hi
            )
        )
    return proxies


def lamp(scene, pos, target, color, power, size):
    data = bpy.data.lights.new("Softbox", "AREA")
    data.energy = power
    data.color = color
    data.size = size
    obj = bpy.data.objects.new("Softbox", data)
    scene.collection.objects.link(obj)
    obj.location = common.to_blender(pos)
    obj.rotation_euler = (
        (common.to_blender(target) - obj.location).to_track_quat("-Z", "Y").to_euler()
    )


def lighting(scene, layout):
    theme = layout["theme"]
    accent = ACCENT[theme]
    d = layout["depth"] // 2
    w = layout["width"] // 2
    bays.stage(scene)
    scene.camera.data.lens = 25
    scene.camera.data.clip_end = 250
    scene.cycles.samples = 6
    scene.render.resolution_y = 720
    scene.world.color = (0.34, 0.46, 0.64)
    for obj in scene.objects:
        if obj.type == "LIGHT" and obj.data.type == "SUN":
            obj.data.energy *= 0.78
    if theme == "terminal":
        scene.world.use_nodes = True
        tree = scene.world.node_tree
        sky = tree.nodes.new("ShaderNodeTexSky")
        sky.sky_type = "HOSEK_WILKIE"
        tree.links.new(
            sky.outputs[0],
            next(n for n in tree.nodes if n.type == "BACKGROUND").inputs[0],
        )
    height = {"reactor": 8.9, "laboratory": 7.1, "dam": 12.6}.get(theme, 9.5)
    for z in range(-d + 5, d, 9):
        for x in range(-w + 6, w, 12):
            lamp(
                scene,
                (x, height, z),
                (x, 0, z),
                (0.68, 0.86, 1),
                {"reactor": 430, "laboratory": 2350, "dam": 2800}.get(theme, 1500),
                5,
            )
        for s in (-1, 1):
            lamp(scene, (s * (w - 2.45), 4.6, z), (s * w, 1, z), accent, 510, 2.2)
    for p in layout["parts"]:
        if p["key"] in ("passage", "junction", "arcade", "airlock"):
            x, _, z = p["at"]
            lamp(scene, (x, 2.4, z), (x, 0, z), (0.46, 0.79, 1), 87, 1.8)
        if p["key"] == "ladle":
            x, _, z = p["at"]
            lamp(scene, (x, 1.82, z), (x, 4, z), accent, 380, 1.8)
        if p["key"] == "core":
            x, _, z = p["at"]
            for side in (-1, 1):
                lamp(
                    scene,
                    (x + side * 2.52, 4, z),
                    (x + side * 4, 0, z),
                    accent,
                    1180,
                    3,
                )
        if p["key"] == "furnace":
            x, _, z = p["at"]
            lamp(scene, (x, 1.9, z + 3.06), (x, 0, z + 4), accent, 1050, 1.6)
            lamp(scene, (x, 4, z + 3.5), (x, 5, z), accent, 700, 2)
    lamp(scene, (0, 7, -d + 1), (0, 1, -d + 6), accent, 1900, 4)
    if theme == "foundry":
        # A low density haze for inspection. Keep it out of the exported geometry.
        scene.world.use_nodes = True
        tree = scene.world.node_tree
        scatter = tree.nodes.new("ShaderNodeVolumeScatter")
        scatter.inputs["Density"].default_value = 0.003
        scatter.inputs["Anisotropy"].default_value = 0.24
        tree.links.new(
            scatter.outputs[0],
            next(n for n in tree.nodes if n.type == "OUTPUT_WORLD").inputs["Volume"],
        )


def views(layout):
    lane = layout["width"] / 2 - 4
    d = layout["depth"] / 2
    entry_x = {
        "laboratory": 0,
        "terminal": 0,
        "dam": 0,
        "reactor": 3.05,
        "foundry": 3.72,
    }[layout["theme"]]
    return {
        "entry": ((entry_x, 1.68, 1.94), (0, 3.15, -d + 6)),
        "gallery": ((-4.4, 4.68, 3.6), (1, 2.35, -d + 7)),
        "aisle": ((lane, 1.68, -1), (lane, 1.55, -d)),
        "crossing": ((lane - 3, 1.68, 12), (-lane + 1, 3.3, 1)),
    }


def tour(scene, layout):
    """Camera markers also serve as starting points for Blender Walk Navigation."""
    shifts = {
        "entry": (0, 0, -2.8),
        "gallery": (2.6, 0, 0),
        "aisle": (0, 0, -3.2),
        "crossing": (-2, 0, -2),
    }
    for i, (name, (eye, target)) in enumerate(views(layout).items()):
        if i:
            scene.camera = scene.camera.copy()
            scene.collection.objects.link(scene.camera)
        scene.camera.name = name
        scene.camera.animation_data_clear()
        for delta in (0, 35):
            pos = tuple(
                v + (shift if delta else 0) for v, shift in zip(eye, shifts[name])
            )
            bays.aim(scene, pos, target)
            for path in ("location", "rotation_euler"):
                scene.camera.keyframe_insert(data_path=path, frame=1 + i * 36 + delta)
        mark = scene.timeline_markers.new(name, frame=1 + i * 36)
        mark.camera = scene.camera
    scene.frame_set(1)


def build(out, layouts, render=False, export=False):
    out.mkdir(exist_ok=True, parents=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bays.kit.use_sources(runpy.run_path(str(HERE / "combat_robot.py")), vars(common))
    library = {}
    modules = []
    for level in (0, 1):
        records = {}
        for key in (*bays.BUILDERS, *hall_parts.PARTS, *hall_parts.STOCK):
            group, record = bays.create(key, level, hall_parts.model)
            library[key, level] = group
            record["at"] = [
                (len(records) % 5 - 2) * 10,
                0,
                (len(records) // 5 - 2) * 14,
            ]
            records[key] = record
        modules.append(records)
        parts = bays.scene_for(f"Library {level}")
        for key, m in records.items():
            bays.instance(parts, library[key, level], m["at"])
        parts.frame_set(1)

    materials = {}
    shells = {}
    for layout in layouts:
        name = layout["theme"]
        seed = layout["seed"]
        finish = {"laboratory": "resin", "reactor": "plate", "terminal": "asphalt"}.get(
            name, "concrete"
        )
        if (seed, finish) not in materials:
            materials[seed, finish] = hall_surface.surface(seed, finish)
        scene = bays.scene_for(name)
        shells[name] = shell(scene, layout, materials[seed, finish])
        objects = []
        for item in layout["parts"]:
            obj = bays.instance(scene, library[item["key"], 0], item["at"])
            obj.rotation_euler.z = item["turn"] * math.pi / 2
            obj.name = f"{name}-{len(objects):04}-{item['key']}"
            objects.append(obj)
        scene.frame_set(1)
        if export:
            for level in (1, 0):
                for obj, item in zip(objects, layout["parts"], strict=True):
                    obj.instance_collection = library[item["key"], level]
                bpy.context.view_layer.update()
                bpy.ops.export_scene.gltf(
                    filepath=str(out / f"{name}-{level}.glb"),
                    use_active_scene=True,
                    export_format="GLB",
                    export_animations=False,
                    export_extras=True,
                    export_yup=True,
                )
        for obj, item in zip(objects, layout["parts"], strict=True):
            if item["key"] == "hoist":
                for frame, x in [(1, 2), (73, -2), (145, 2)]:
                    obj.location.x = x
                    obj.keyframe_insert(data_path="location", frame=frame)
        lighting(scene, layout)
        tour(scene, layout)
        if render:
            for i, key in enumerate(views(layout)):
                if name != "foundry" and i != 1:
                    continue
                scene.frame_set(1 + i * 36)
                scene.render.filepath = str(out / f"{name}-{key}.png")
                bpy.ops.render.render(write_still=True)
            scene.frame_set(1)
    bays.clearance_scene(library, modules[0])
    bpy.data.scenes.remove(bpy.data.scenes["Scene"])
    bpy.context.window.scene = bpy.data.scenes[layouts[0]["theme"]]
    for area in bpy.context.screen.areas:
        if area.type == "VIEW_3D":
            area.spaces.active.region_3d.view_perspective = "CAMERA"
            area.spaces.active.overlay.show_overlays = False
            area.spaces.active.shading.color_type = "TEXTURE"
    (out / "Hall.json").write_text(
        json.dumps(
            {
                "schema": 1,
                "units": "m",
                "up": "Y",
                "levels": modules,
                "layouts": layouts,
                "shells": shells,
            },
            indent=2,
        )
        + "\n"
    )
    bpy.context.preferences.filepaths.save_version = 0
    bpy.ops.wm.save_as_mainfile(filepath=str(out / "Hall.blend"))


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("out", type=Path)
    p.add_argument("--theme", choices=(*THEMES, "all"), default="foundry")
    p.add_argument("--width", type=int, default=24)
    p.add_argument("--depth", type=int, default=36)
    p.add_argument("--seed", type=int, default=73)
    p.add_argument("--export", action="store_true")
    p.add_argument("--render", action="store_true")
    args = p.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    names = THEMES if args.theme == "all" else (args.theme,)
    build(
        args.out,
        [plan(n, args.width, args.depth, args.seed) for n in names],
        args.render,
        args.export,
    )
