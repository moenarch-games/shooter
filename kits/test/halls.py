"""Verify actual assembled geometry, transforms, texture response and saved libraries."""

import json
import struct
import sys
import tempfile
from pathlib import Path

import bpy
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "recipes"))
import arena_hall as hall
from hall_plan import THEMES, plan
from hall_surface import fields


def check_bridge(layout):
    lane = layout["width"] // 2 - 4
    spans = [p for p in layout["parts"] if p["key"] == "bridge"]
    assert sorted(p["at"][0] for p in spans) == list(range(-lane + 4, lane, 4))
    assert all(p["at"][1:] == [2.6, 4] and p["turn"] == 1 for p in spans)
    for s in (-1, 1):
        assert any(
            p["key"] == "junction" and p["at"] == [s * lane, 0, 4]
            for p in layout["parts"]
        )
        (ramp,) = [
            p
            for p in layout["parts"]
            if p["key"].startswith("ramp-") and p["at"][0] == s * lane
        ]
        run = {"ramp-tall": 12, "ramp-short": 10}[ramp["key"]]
        assert ramp["at"][2] - run / 2 == 6
        assert ramp["at"][2] + run / 2 <= layout["depth"] / 2 - 2


def check_character(layout):
    """Check physical arrangements independently of the theme label."""

    def points(key):
        return [tuple(p["at"]) for p in layout["parts"] if p["key"] == key]

    theme = layout["theme"]
    if theme == "foundry":
        assert len(points("ladle")) == len(points("flue")) == 2
        assert points("flue")[0][0] < points("furnace")[0][0] < points("flue")[1][0]
    elif theme == "laboratory":
        assert len(points("vault")) >= 7
        assert all(x == 0 and abs(z - 4) > 1 for x, _, z in points("vault"))
        assert len({x for x, _, _ in points("bench")}) >= 4
    elif theme == "reactor":
        assert points("core")
        assert points("annulus") == [(x, 5.62, z) for x, _, z in points("core")]
    elif theme == "terminal":
        assert len(points("hoist")) == 2
        for _, _, z in points("hoist"):
            assert len([x for x, _, row in points("crane-leg") if row == z]) == 2
        assert points("booth") and points("reefer")
    else:
        assert points("headgate") and points("clerestory")
        for key in ["turbine", "penstock", "buttress"]:
            assert len({x for x, _, _ in points(key)}) >= 2
    # Reserve the upper crossing and the entire swept volume of the lift.
    w = layout["width"] / 2
    for p in layout["parts"]:
        if p["key"] in (
            "bridge",
            "freight",
            "junction",
            "arcade",
            "ramp-short",
            "ramp-tall",
        ):
            continue
        key = p["key"]
        if key in hall.hall_parts.PARTS:
            (width, height, depth), _ = hall.hall_parts.PARTS[key]
        elif key in hall.bays.SIZES:
            width, height, depth = hall.bays.SIZES[key]
        else:
            lo, hi = hall.bays.kit.BOXES["arena." + key]
            width, height, depth = [b - a for a, b in zip(lo, hi)]
        x, y, z = p["at"]
        if p["turn"] % 2:
            width, depth = depth, width
        assert not (
            abs(x + w - 4) < width / 2 + 2 and abs(z) < depth / 2 + 2 and y < 6.6
        ), p
        assert not (
            abs(x) < w - 2 + width / 2
            and abs(z - 4) < 1 + depth / 2
            and y < 5.2
            and y + height > 2.6
        ), p


def check_surface(tile):
    # The source repeats every four metres along either axis.
    for axis in (0, 1):
        twin = np.roll(tile, 128, axis)
        assert abs(np.corrcoef(tile.ravel(), twin.ravel())[0, 1]) < 0.15
        edge = np.abs(tile.take(0, axis) - tile.take(-1, axis)).mean()
        assert edge < 1.5 * np.abs(np.diff(tile, axis=axis)).mean()


def reject(check, value):
    try:
        check(value)
    except AssertionError:
        return
    raise AssertionError("failed to reject negative control")


source, bake = fields(73)
assert np.array_equal(bake, fields(73)[1])
assert not np.array_equal(bake, fields(74)[1])
assert bake.std() > 0.75 * source.std()
check_surface(bake)
reject(check_surface, np.tile(source, (8, 8)))
for width in range(24, 65, 4):
    for depth in range(36, 81, 4):
        for theme in THEMES:
            layout = plan(theme, width, depth, 73)
            check_bridge(layout)
            check_character(layout)
            assert all(
                abs(p["at"][0]) < width / 2 and abs(p["at"][2]) < depth / 2
                for p in layout["parts"]
            )
for args in [("foundry", 25, 36, 73), ("foundry", 24, 20, 73), ("bogus", 28, 40, 73)]:
    try:
        plan(*args)
    except ValueError:
        continue
    raise AssertionError(args)
layouts = [plan(theme, 24, 36, 73) for theme in THEMES]
assert layouts[0] == plan("foundry", 24, 36, 73)
assert layouts[0]["parts"] != plan("foundry", 24, 36, 74)["parts"]
assert len({tuple(p["key"] for p in l["parts"]) for l in layouts}) == 5
reject(
    check_bridge,
    {**layouts[0], "parts": [p for p in layouts[0]["parts"] if p["at"] != [0, 2.6, 4]]},
)
reject(check_character, {**layouts[0], "theme": "laboratory"})
reject(
    check_character,
    {
        **layouts[1],
        "parts": [*layouts[1]["parts"], {"key": "vault", "at": [0, 0, 4], "turn": 0}],
    },
)
with tempfile.TemporaryDirectory() as tmp:
    out = Path(tmp)
    hall.build(out, layouts, export=True)
    data = json.loads((out / "Hall.json").read_text())
    assert data["layouts"] == layouts
    for theme in THEMES:
        solids = data["shells"][theme]
        deck = [
            p
            for p in solids
            if p["tag"] == "walkable" and abs(p["center"][1] + 0.05) < 1e-5
        ]
        assert np.isclose(
            sum(p["size"][0] * p["size"][2] for p in deck), 24 * 36 - 3.2 * 4
        )
        for p in deck:
            x, _, z = p["center"]
            w, _, d = p["size"]
            assert abs(x + 8) >= w / 2 + 1.6 - 1e-5 or abs(z) >= d / 2 + 2 - 1e-5
        assert all(min(p["size"]) > 0 for p in solids)
    bpy.ops.wm.open_mainfile(filepath=str(out / "Hall.blend"))
    finishes = {}
    for lod, modules in enumerate(data["levels"]):
        for m in modules.values():
            assert bpy.data.collections[m["root"]].asset_data
            for name in m["nodes"].values():
                assert not bpy.data.objects[name].data.validate(), name
        for layout in layouts:
            name = layout["theme"]
            scene = bpy.data.scenes[name]
            assert len(scene.timeline_markers) == 4
            bpy.context.window.scene = scene
            for mark in scene.timeline_markers:
                scene.frame_set(mark.frame)
                start = scene.camera.location.copy()
                scene.frame_set(mark.frame + 35)
                assert (scene.camera.location - start).length > 2
            raw = (out / f"{name}-{lod}.glb").read_bytes()
            gltf = json.loads(raw[20 : 20 + struct.unpack_from("<I", raw, 12)[0]])
            assert len(gltf["materials"]) == 2 and all(
                "normalTexture" in mat for mat in gltf["materials"]
            )
            # Compare embedded map bytes. Renaming a material cannot satisfy this.
            finish = {
                "laboratory": "resin",
                "reactor": "plate",
                "terminal": "asphalt",
            }.get(name, "concrete")
            (material,) = [
                m for m in gltf["materials"] if m["name"] == "Hall " + finish
            ]
            texture = material["pbrMetallicRoughness"]["metallicRoughnessTexture"][
                "index"
            ]
            image = gltf["images"][gltf["textures"][texture]["source"]]
            view = gltf["bufferViews"][image["bufferView"]]
            start = (
                28 + struct.unpack_from("<I", raw, 12)[0] + view.get("byteOffset", 0)
            )
            pixels = raw[start : start + view["byteLength"]]
            assert finishes.setdefault(finish, pixels) == pixels
            nodes = {n["name"]: n for n in gltf["nodes"]}
            assert len(gltf["meshes"]) < len(layout["parts"])
            for i, p in enumerate(layout["parts"]):
                n = nodes[f"{name}-{i:04}-{p['key']}"]
                assert np.allclose(n.get("translation", [0, 0, 0]), p["at"])
                assert (
                    gltf["nodes"][n["children"][0]]["name"] == modules[p["key"]]["root"]
                )
                if p["key"] == "bridge":
                    assert np.allclose(
                        np.abs(n["rotation"]), [0, 0.70710678, 0, 0.70710678]
                    )
    assert len(set(finishes.values())) == 4
    assert sum(m["triangles"] for m in data["levels"][1].values()) < sum(
        m["triangles"] for m in data["levels"][0].values()
    )
