"""Check the real authoring path and the saved scenes, without rendering."""

import json
import math
import sys
import tempfile
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "recipes"))
import arena_gallery as arena

for width in (12, 16, 32):
    model = arena.gallery(width)
    assert model == arena.gallery(width)
    ramps = [p for p in model["placements"] if p["module"] == "arena.ramp-tall"]
    assert [p["yaw"] for p in ramps] == [0, 180]
    assert [p["at"][0] for p in ramps] == [100 - width * 50, width * 50 - 100]

for width in range(12, 33, 2):
    split = arena.combat(width, "split")
    cargo = arena.combat(width, "cargo")
    assert len(split["routes"]) == len(cargo["routes"]) + 2
    assert split["spawns"] == cargo["spawns"]
    for model in (split, cargo):
        placements = model["placements"]
        assert model == arena.combat(width, model["layout"])
        assert len({(p["module"], *p["at"]) for p in placements}) == len(placements)
        assert (
            sum(p["module"] == "arena.floor" for p in placements) == (width + 12) * 16
        )
        assert sum(p["module"] == "arena.ramp-tall" for p in placements) == 2
        assert all(p["module"] in arena.kit.BOXES for p in placements)
        assert all(
            [x, 0, z] in team
            for team, z in zip(model["spawns"], (-3000, 3000), strict=True)
            for x in (-100, 100)
        )
        symmetric = {
            (p["module"], *p["at"], p["yaw"] % 180)
            for p in placements
            if not p["module"].startswith("arena.sign-")
        }
        assert symmetric == {(key, -x, y, -z, yaw) for key, x, y, z, yaw in symmetric}
        assert len(model["stations"]) == 6 and len(model["modulePads"]) == 3
        assert {tuple(p["at"]) for p in model["modulePads"]} == {
            (0, 300, 0),
            ((width + 10) * 50, 0, 0),
            (-(width + 10) * 50, 0, 0),
        }
        for resource in ("ammo", "energy", "fuel"):
            stations = [
                p for p in model["stations"] if p["key"] == "station." + resource
            ]
            assert len(stations) == 2
            for station in stations:
                x, y, z = station["at"]
                assert station["service"] == [x, 0, 1425 if z > 0 else -1425]
                assert {
                    "module": "arena.station-" + resource,
                    "at": [x, 0, z],
                    "yaw": 180 if z > 0 else 0,
                } in placements

for depth in (56, 80):
    plan = arena.combat(28, "split", depth)
    assert sum(p["module"] == "arena.floor" for p in plan["placements"]) == depth * 10
    assert abs(plan["spawns"][0][0][2]) == depth * 50 - 200
for depth in (40, 58, 84, True):
    try:
        arena.combat(28, "cargo", depth)
    except ValueError:
        continue
    raise AssertionError(depth)

for width, layout in ((11, "split"), (13, "cargo"), (34, "split"), (12, "invalid")):
    try:
        arena.combat(width, layout)
    except ValueError:
        continue
    raise AssertionError((width, layout))

with tempfile.TemporaryDirectory() as tmp:
    sys.argv = ["blender", "--", tmp, "--width", "12", "--arena", "split", "cargo"]
    arena.main()
    bpy.ops.wm.open_mainfile(filepath=str(Path(tmp) / "Combat.blend"))
    for name in ("Split12", "Cargo12"):
        scene = bpy.data.scenes[name]
        model = json.loads((Path(tmp) / (name + ".json")).read_text())
        guides = scene.collection.children[name + " · Routes"]
        assert guides.hide_render and guides.hide_viewport
        assert len(guides.objects) == len(model["routes"]) + 5
        pickups = scene.collection.children[name + " · Pickups"]
        assert len(pickups.objects) == 6
        for pad in model["modulePads"]:
            x, y, z = pad["at"]
            shapes = [
                o
                for o in pickups.objects
                if o.data.name == pad["key"]
                and (
                    o.location - arena.Vector((x / 100, -z / 100, y / 100 + 0.6))
                ).length
                < 0.001
            ]
            assert len(shapes) == 1
            shape = shapes[0].data
            assert len(shape.polygons) > 50 and len(shape.materials) == 4
            assert {p.material_index for p in shape.polygons} == set(range(4))
        assert len([obj for obj in scene.objects if obj.get("part_index") == 1]) == 6
        actual = sorted(
            (
                obj["village_asset"],
                round(obj.location.x * 100),
                round(obj.location.z * 100),
                round(-obj.location.y * 100),
                round(math.degrees(obj.rotation_euler.z)) % 360,
            )
            for obj in scene.objects
            if obj.get("part_index") == 0
        )
        assert actual == sorted(
            (p["module"], *p["at"], p["yaw"]) for p in model["placements"]
        )
