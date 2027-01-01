"""Generate editable Shooter gallery studies and placement manifests in the game's kit frame."""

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
import arena_pickups
import floorplan
import shooter_arena as kit
import village


def cm(x, y, z):
    return [round(100 * k) for k in (x, y, z)]


def gallery(width):
    if type(width) is not int or width % 2 or not 12 <= width <= 32:
        raise ValueError("Gallery width must be even and between 12 and 32 m")
    plan = floorplan.solve(
        width,
        20,
        run=12,
        lane=2,
        margin=0,
        landing=4,
        clear=8,
        rooms=1,
        sides=("left", "right"),
    )
    placements = []
    paths = []

    def place(key, x, y, z, yaw=0):
        placements.append({"module": "arena." + key, "at": cm(x, y, z), "yaw": yaw})

    half = width // 2
    for x in range(1 - half, half, 2):
        for z in range(-9, 10, 2):
            place("floor", x, 0, z)
        for z in (-8, 8):
            place("walkway", x, 2.6, z)
            place("railing", x, 3, 9.95 if z > 0 else -9.95)
    for flight in plan.flights:
        x = (flight.left + flight.right - width) / 2
        foot = plan.depth / 2 - flight.start
        head = plan.depth / 2 - flight.end
        sign = 1 if foot > 0 else -1
        place("ramp-tall", x, 0, 0, 0 if sign == 1 else 180)
        paths.append(
            [
                cm(x, 0, 8 * sign),
                cm(x, 0, foot),
                cm(x, 3, head),
                cm(x, 3, -8 * sign),
                cm(0, 3, -8 * sign),
            ]
        )
        place("support", 2 * sign, 0, 8 * sign)
        place("support", x, 0, -8 * sign)
        place("cover-low", sign * 2, 0, sign * 2, 90)
        place("crate", sign * 2, 0, sign * 3.6)
        place("generator", sign * (half - 3.1), 0, -sign * 3, 90)
        place("cover-low", sign * (half - 3), 3, sign * 6.4)
        for z in (-9, -7, 7, 9):
            place("railing", sign * (half - 0.05), 3, z, 90)
    for z in (-4, 0, 4):
        place("walkway", 0, 2.6, z)
        for x in (-0.95, 0.95):
            for dz in (-1, 1):
                place("railing", x, 3, z + dz, 90)
    paths.extend([[cm(0, h, -8), cm(0, h, 8)] for h in (0, 3)])
    return {
        "schema": 1,
        "kit": kit.RECIPE,
        "units": "cm",
        "up": "Y",
        "placements": placements,
        "routes": paths,
    }


def combat(width, layout, depth=64):
    """Wrap a gallery in two spawn courts and a pair of flanking loops."""
    if layout not in ("split", "cargo"):
        raise ValueError("Unknown flank layout")
    if type(depth) is not int or depth % 4 or not 56 <= depth <= 80:
        raise ValueError("Arena depth must be 56–80 m in 4 m steps")
    end_wall = depth // 2
    spawn = end_wall - 2
    shield = end_wall - 5
    model = gallery(width)
    half = width // 2
    edge = half + 6
    model.update(
        schema=3,
        depth=depth,
        stations=[],
        modulePads=[{"key": "pickup.rail-capacitor", "at": cm(0, 3, 0)}],
        width=width,
        layout=layout,
        spawns=[],
        objective=cm(0, 0, 0),
        sightlines=[],
    )
    routes = model["routes"]
    routes[2].insert(1, model["objective"])
    routes[3].insert(1, model["modulePads"][0]["at"])

    def place(key, x, z, yaw=0, height=0):
        model["placements"].append(
            {"module": "arena." + key, "at": cm(x, height, z), "yaw": yaw}
        )

    def ground(x, z):
        return cm(x, 0, z)

    def lane(*points):
        routes.append([ground(x, z) for x, z in points])

    # The simulation has an infinite floor. Tile even the untraversed corners explicitly.
    for x in range(1 - edge, edge, 2):
        for z in range(1 - end_wall, end_wall, 2):
            if abs(x) > half or abs(z) > 10:
                place("floor", x, z)
    for side in (-1, 1):
        for x in range(1 - edge, edge, 2):
            place("wall-tall", x, side * (end_wall + 0.3))
        for z in range(1 - end_wall, end_wall, 2):
            place("wall-tall", side * (edge + 0.3), z, 90)
        for end in (-1, 1):
            place("wall-corner-tall", side * (edge + 0.3), end * (end_wall + 0.3))
        for x in (-3, -1, 1, 3):
            place("wall-tall", x, side * shield)
        sector = "sign-sector-a" if side < 0 else "sign-sector-d"
        for face in (-1, 1):
            place(
                sector, 0, side * shield + face * 0.32, 180 if face < 0 else 0, height=2
            )
        team = [ground(x, side * spawn) for x in (-1, 1)]
        model["spawns"].append(team)
        routes.append(team)
        # Join the lower crossing, both exits, the ramp foot and the flank junctions.
        lane((0, side * 8), (0, side * 12))
        for direction in (-1, 1):
            exit_x = direction * 5
            junction = direction * (half + 3)
            lane((direction, side * spawn), (exit_x, side * spawn), (exit_x, side * 12))
            lane((0, side * 12), (exit_x, side * 12), (junction, side * 12))
            lane((junction, side * 12), (junction, side * 8))
            # Cover islands behind the depots keep long courts from becoming open fields.
            island = direction * (half + 1)
            place("generator", island, side * (shield - 3))
            place("barrier", island, side * (shield - 4.5))
            place("cover-low", direction * 3, side * 20)
            place("cover-low", direction * (half + 5), side * 7)
            place("barrier", direction * (half + 1), side * 7)
        # Stagger the services across the front. Each approach joins a checked lane.
        for resource, x in (
            ("energy", -side * (half + 3)),
            ("ammo", 0),
            ("fuel", side * (half + 3)),
        ):
            place("station-" + resource, x, side * 16, 180 if side > 0 else 0)
            approach = [ground(x, side * 12), ground(x, side * 14.25)]
            routes.append(approach)
            model["stations"].append(
                {
                    "key": "station." + resource,
                    "at": ground(x, side * 16),
                    "service": approach[-1],
                }
            )
        ramp = -side * (half - 1)
        lane((ramp, side * 8), (-side * 5, side * 12))
        # Reserve a protected staging pocket and a clear view out over the objective.
        model["sightlines"].append([ground(0, side * 8), model["objective"], True])

        center = side * (half + 3)
        outer = side * (half + 5)
        model["modulePads"].append({"key": "pickup.thrusters", "at": ground(outer, 0)})
        if layout == "split":
            for z in (-1, 1):
                place("wall", center, z, 90)
            for x in (outer, side * (half + 1)):
                lane(
                    (center, -8),
                    (center, -4),
                    (x, -4),
                    (x, 0),
                    (x, 4),
                    (center, 4),
                    (center, 8),
                )
        else:
            place("container", side * (half + 2), 0, 90)
            lane(
                (center, -8),
                (center, -5.5),
                (outer, -5.5),
                (outer, 0),
                (outer, 5.5),
                (center, 5.5),
                (center, 8),
            )
        model["sightlines"].append([ground(center, -8), ground(center, 8), False])
    return model


def guides(scene, model):
    """Inspectable in the viewport, excluded from game geometry and camera renders."""
    group = village.collection(scene.name + " · Routes", scene.collection)
    group.hide_render = True

    def trace(label, points, color, radius):
        data = bpy.data.curves.new(label, "CURVE")
        data.dimensions = "3D"
        data.bevel_depth = radius
        spline = data.splines.new("POLY")
        spline.points.add(len(points) - 1)
        for point, (x, y, z) in zip(spline.points, points, strict=True):
            point.co = (x / 100, -z / 100, y / 100 + 0.12, 1)
        obj = bpy.data.objects.new(label, data)
        group.objects.link(obj)
        obj.show_in_front = True
        material = bpy.data.materials.get(label) or bpy.data.materials.new(label)
        material.diffuse_color = (*color, 1)
        data.materials.append(material)

    for path in model["routes"]:
        if any(p[1] for p in path):
            trace("High route", path, (1, 0.44, 0.05), 0.09)
        else:
            trace("Ground route", path, (0.03, 0.8, 1), 0.075)
    for sector, team in zip(("A-03", "D-17"), model["spawns"], strict=True):
        for x, y, z in team:
            trace(sector, [(x, y, z), (x, y + 165, z)], (0.35, 1, 0.16), 0.32)
    x, y, z = model["objective"]
    trace("Objective", [(x, y, z), (x, y + 80, z)], (1, 0.09, 0.38), 0.55)
    group.hide_viewport = True


def pickup_previews(scene, pads):
    """Match the dimensions of Shooter's client-only plates and floating modules."""
    group = village.collection(scene.name + " · Pickups", scene.collection)
    for pad in pads:
        key = pad["key"]
        x, y, z = pad["at"]
        bpy.ops.mesh.primitive_cube_add(
            size=1, location=(x / 100, -z / 100, y / 100 + 0.01)
        )
        plate = bpy.context.object
        plate.name = key + " plate"
        plate.scale = (1.2, 1.2, 0.02)
        plate.data.materials.append(arena_pickups.paint(key))
        for parent in list(plate.users_collection):
            parent.objects.unlink(plate)
        group.objects.link(plate)
        obj = bpy.data.objects.new(key, arena_pickups.mesh(key))
        obj.location = (x / 100, -z / 100, y / 100 + 0.6)
        group.objects.link(obj)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("out", type=Path)
    parser.add_argument("--width", type=int, nargs="+")
    parser.add_argument("--depth", type=int)
    parser.add_argument("--render", action="store_true")
    parser.add_argument("--arena", nargs="+", choices=("split", "cargo"))
    args = parser.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    if args.depth is not None and not args.arena:
        parser.error("--depth requires --arena")
    widths = args.width or ([28, 32] if args.arena else [12, 16])
    depth = 64 if args.depth is None else args.depth
    args.out.mkdir(exist_ok=True, parents=True)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    kit.use_sources(
        runpy.run_path(str(HERE / "combat_robot.py")),
        runpy.run_path(str(TOOLING / "kit_common.py")),
    )
    library = {}
    designs = [
        (w, a)
        for w in dict.fromkeys(widths)
        for a in dict.fromkeys(args.arena or [None])
    ]
    for i, (width, layout) in enumerate(designs):
        name = (layout.title() if layout else "Gallery") + str(width)
        scene = bpy.context.scene if not i else bpy.data.scenes.new(name)
        scene.name = name
        bpy.context.window.scene = scene
        model = combat(width, layout, depth) if layout else gallery(width)
        (args.out / (name + ".json")).write_text(json.dumps(model, indent=2) + "\n")
        groups = [
            village.collection(name + " · " + label, scene.collection)
            for label in ("Ground", "Upper", "Ramps")
        ]
        for item in model["placements"]:
            key = item["module"]
            x, y, z = item["at"]
            group = groups[
                2
                if key == "arena.ramp-tall"
                else int(y > 0 and not key.startswith("arena.sign-"))
            ]
            if key not in library:
                parts = library[key] = kit.build(key, group)
            else:
                parts = [source.copy() for source in library[key]]
                for part in parts:
                    group.objects.link(part)
            for index, obj in enumerate(parts):
                obj.location = (x / 100, -z / 100, y / 100)
                obj.rotation_euler.z = math.radians(item["yaw"])
                obj["village_asset"] = key
                obj["part_index"] = index
        if layout:
            pickup_previews(scene, model["modulePads"])
            guides(scene, model)
        village.stage(scene, [], active=obj)
        village.frame(scene, [], True)
        if args.render:
            for suffix, overhead in (("", False), ("-plan", True)):
                village.frame(scene, [], overhead)
                scene.render.filepath = str(
                    args.out.resolve() / (name + suffix + ".png")
                )
                bpy.ops.render.render(write_still=True)
            camera = scene.camera
            camera.data.lens = 21
            scene.render.resolution_x = 1200
            scene.render.resolution_y = 675
            views = (
                ("-approach", (1 - width / 2, -7.7, 1.65), (3 - width / 2, 4, 3.4)),
                ("-deck", (1.75, -8.25, 4.65), (-0.8, 2, 2.8)),
            )
            if layout:
                views += (
                    ("-court", (-5, 2.5 - depth / 2, 1.65), (-3, -6, 1.5)),
                    ("-ammo", (2.3, -12.4, 1.65), (0, -16, 1.3)),
                    (
                        "-energy",
                        (-width / 2 - 1, -12, 1.65),
                        (-width / 2 - 3, -16, 1.25),
                    ),
                    ("-fuel", (width / 2 + 1, -12, 1.65), (width / 2 + 3, -16, 1.25)),
                    ("-flank", (width / 2 + 3, 10, 1.65), (width / 2 + 3.8, 0, 1.5)),
                )
            for suffix, position, target in views:
                camera.location = position
                camera.rotation_euler = (
                    (Vector(target) - camera.location)
                    .to_track_quat("-Z", "Y")
                    .to_euler()
                )
                scene.render.filepath = str(
                    args.out.resolve() / (name + suffix + ".png")
                )
                bpy.ops.render.render(write_still=True)
            scene.render.resolution_x, scene.render.resolution_y = 800, 840
            camera.data.lens = 47
            village.frame(scene, [], True)
    bpy.context.window.scene = bpy.data.scenes[0]
    for area in bpy.context.screen.areas:
        if area.type == "VIEW_3D":
            area.spaces.active.region_3d.view_distance = (
                depth * 1.4 if args.arena else 30
            )
            area.spaces.active.region_3d.view_rotation = Vector(
                (-0.5, 0.82, -0.82)
            ).to_track_quat("-Z", "Y")
            area.spaces.active.overlay.show_overlays = False
            area.spaces.active.shading.color_type = "TEXTURE"
    bpy.ops.file.pack_all()
    bpy.context.preferences.filepaths.save_version = 0
    filename = "Combat.blend" if args.arena else "Galleries.blend"
    bpy.ops.wm.save_as_mainfile(
        filepath=str(args.out.resolve() / filename), compress=True
    )


if __name__ == "__main__":
    main()
