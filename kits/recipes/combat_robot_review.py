"""Review renders of chosen Shooter combat robot parts (kits/robot.md), built from the recipe.

    <blender> -b --factory-startup -P kits/recipes/combat_robot_review.py -- --parts robot.repair-module[,...] --out target/review/robot [--name repair-module]

Writes three EEVEE sheets, with the lighting and helpers of kits/recipes/shooter_weapons_review.py:

- ``<name>.jpg``: every listed part (and its variants) at full detail from four sides, close up;
- ``<name>-lods.jpg``: each part's three levels side by side;
- ``<name>-mounted.jpg``: the parts on top of the medium chassis beside the sensor and the battery, at third-person
  gameplay scale (3.6 m away, the eye 1.7 m up, 60 degree vertical field of view) and closer.

``--mounts`` lists, per part, the top cell (u, v) and the quarter turns to mount it at (``key:u:v:turns``); by default
the parts take the chassis' top cells in order. ``--extras`` places further parts by hand (``key:x:y:z:turns``, metres in
the chassis' frame), for example a module on a rail's hardpoint or a part too long for the top on the ground; a listed part
named there is not mounted on the top.
"""
import math
import os
import runpy
import sys

import bpy
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__)) if "__file__" in globals() else os.path.join(os.getcwd(), "kits", "recipes")
# kit_common.py, which many kits share, is read from the asset-tooling checkout beside this repository.
COMMON = os.path.join(HERE, "../../../asset-tooling/adapters/blender/kit_common.py")
H = runpy.run_path(os.path.join(HERE, "shooter_weapons_review.py"), run_name="helpers")
CELL = 0.2


def arguments():
    argv = globals().get("ARGS") or (sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])
    out = {"parts": None, "out": None, "name": None, "mounts": "", "extras": ""}
    for i in range(0, len(argv), 2):
        out[argv[i].lstrip("-")] = argv[i + 1]
    if not out["parts"] or not out["out"]:
        raise SystemExit("usage: -- --parts <key>[,<key>...] --out <directory> [--name <sheet>] [--mounts key:u:v:turns,...] [--extras key:x:y:z:turns,...]")
    out["parts"] = out["parts"].split(",")
    out["name"] = out["name"] or out["parts"][0].removeprefix("robot.")
    return out


class Robot:
    def __init__(self, collection):
        self.kit = runpy.run_path(os.path.join(HERE, "combat_robot.py"))
        self.kit["use_common"](runpy.run_path(COMMON))
        self.collection = collection

    def cells(self, key):
        return self.kit["PARTS"][key][0]

    def variants(self, key):
        return self.kit["VARIANTS"].get(key, ("default",))

    def build(self, key, variant="default", level=0, location=(0, 0, 0), turns=0):
        obj, _ = self.kit["build"](key, self.collection, level, variant)
        print(f"part {key} {variant} level {level}: {len(obj.data.polygons)} triangles, bounds {[round(min(v.co[k] for v in obj.data.vertices), 4) for k in range(3)]}..{[round(max(v.co[k] for v in obj.data.vertices), 4) for k in range(3)]}")
        root = obj.parent or obj
        root.location = location
        root.rotation_euler = (0, 0, turns * math.pi / 2)
        return obj


def views(camera, target, size, path_of, panels):
    for azimuth in (35, 125, 215, 305):
        H["orbit"](camera, target, azimuth, distance=max(size * 2.2, 0.45), eye_height=target.z + max(size, 0.2) * 1.1)
        panels.append(H["render"](path_of(azimuth)))


def main():
    args = arguments()
    os.makedirs(args["out"], exist_ok=True)
    scene = H["fresh_scene"]()
    camera = scene.camera
    collection = bpy.data.collections.new("robot-parts-review")
    scene.collection.children.link(collection)
    robot = Robot(collection)
    tmp = os.path.join(args["out"], ".panel.png")
    out = lambda suffix: os.path.join(args["out"], f"{args['name']}{suffix}.jpg")

    entries = [(key, variant) for key in args["parts"] for variant in robot.variants(key)]
    panels = []
    for key, variant in entries:
        H["clear"](collection)
        robot.build(key, variant)
        x, y, z = robot.cells(key)
        size = max(x, y, z) * CELL
        centre = Vector(((x - 1) * CELL / 2, (y - 1) * CELL / 2, z * CELL / 2))
        views(camera, centre, size, lambda _a: tmp, panels)
    H["sheet"](panels, 4, out(""))

    panels = []
    for key, variant in entries:
        H["clear"](collection)
        x, y, z = robot.cells(key)
        size = max(x, y, z) * CELL
        for level in (0, 1, 2):
            robot.build(key, variant, level, location=(0, (level - 1) * (y * CELL + 0.15), 0))
        H["orbit"](camera, Vector(((x - 1) * CELL / 2, (y - 1) * CELL / 2, z * CELL / 2)), 20, distance=max(size * 3.2, 0.5) + 0.8, eye_height=z * CELL / 2 + size * 1.2)
        panels.append(H["render"](tmp))
    H["sheet"](panels, min(len(panels), 3), out("-lods"))

    H["clear"](collection)
    robot.build("robot.chassis.40x40x80", location=(0, 0, 0.0))
    top = 4 * CELL
    mounts = {}
    for spec in filter(None, args["mounts"].split(",")):
        key, u, v, turns = spec.split(":")
        mounts[key] = (int(u), int(v), int(turns))
    free = iter([(0, 0), (1, 0), (0, 1), (1, 1)])
    extras = [spec.split(":") for spec in filter(None, args["extras"].split(","))]
    for key in args["parts"]:
        if any(extra[0] == key for extra in extras):
            continue
        u, v, turns = mounts.get(key) or (*next(free), 0)
        robot.build(key, location=(u * CELL, v * CELL, top), turns=turns)
    for key, x, y, z, turns in extras:  # placed by hand: on another part's socket, or on the ground
        robot.build(key, location=(float(x), float(y), float(z)), turns=int(turns))
    # The sensor and battery for comparison, on a second chassis beside it.
    robot.build("robot.chassis.40x40x80", location=(0, 0.7, 0))
    robot.build("robot.sensor", location=(0, 0.7, top))
    robot.build("robot.battery", location=(CELL, 0.7, top))
    target = Vector((0.1, 0.45, 0.6))
    panels = []
    for azimuth, distance, eye in ((30, 3.6, 1.7), (150, 3.6, 1.7), (40, 1.6, 1.4), (320, 1.6, 1.4)):
        H["orbit"](camera, target, azimuth, distance=distance, eye_height=eye)
        panels.append(H["render"](tmp))
    H["sheet"](panels, 2, out("-mounted"))
    if os.path.exists(tmp):
        os.remove(tmp)


if __name__ in ("__main__", "review"):
    main()
