"""Inspect saved Blender assets and the actual binary glTF delivery."""

import json
import struct
import sys
import tempfile
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "recipes"))
import arena_bays as bays


def check_export(path, modules):
    raw = path.read_bytes()
    assert raw[:4] == b"glTF"
    length = struct.unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20 : 20 + length])
    nodes = {n["name"]: n for n in doc["nodes"]}
    assert len(doc["meshes"]) == 8
    assert len(doc["materials"]) == 1
    assert "normalTexture" in doc["materials"][0]
    for m in modules.values():
        assert nodes[m["root"] + " instance"].get("translation", [0, 0, 0]) == m["at"]
        for socket, pos in m["sockets"].items():
            actual = nodes[m["root"] + "." + socket]["translation"]
            assert all(abs(a - b) < 1e-5 for a, b in zip(actual, pos))
        assert all("mesh" in nodes[name] for name in m["nodes"].values())
    # Read the actual animation samples, including the glTF up-axis conversion.
    for animation in doc["animations"]:
        sampler = animation["samplers"][0]
        acc = doc["accessors"][sampler["output"]]
        view = doc["bufferViews"][acc["bufferView"]]
        offset = 28 + length + view.get("byteOffset", 0) + acc.get("byteOffset", 0)
        values = list(
            struct.iter_unpack("<fff", raw[offset : offset + 12 * acc["count"]])
        )
        if animation["name"].endswith(".car"):
            assert values[0] == (0, 0, 0) and values[72] == (0, 3, 0)
        else:
            assert abs(values[1][0] - values[0][0] - 1 / 24) < 1e-6
    animated = {
        doc["nodes"][c["target"]["node"]]["name"]
        for a in doc["animations"]
        for c in a["channels"]
        if c["target"]["path"] == "translation"
    }
    assert animated == {
        modules["freight"]["nodes"]["car"],
        *(modules[k]["nodes"]["tread"] for k in ("belt", "scanner")),
    }


def clear_path(module, width, height):
    for proxy in module["proxies"]:
        x, y, _ = proxy["center"]
        w, h, _ = proxy["size"]
        if abs(x) - w / 2 < width / 2 and y - h / 2 < height and y + h / 2 > 0:
            raise ValueError(proxy["name"])


with tempfile.TemporaryDirectory() as tmp:
    out = Path(tmp)
    bays.build(out, export=True)
    levels = json.loads((out / "Industrial.json").read_text())["levels"]
    bpy.ops.wm.open_mainfile(filepath=str(out / "Industrial.blend"))
    for lod, modules in enumerate(levels):
        check_export(out / f"Industrial-{lod}.glb", modules)
        for key, m in modules.items():
            assert bpy.data.collections[m["root"]].asset_data
            assert m["sockets"] == levels[0][key]["sockets"]
            assert m["proxies"] == levels[0][key]["proxies"]
            for proxy in m["proxies"]:
                assert proxy["node"] in m["nodes"] and min(proxy["size"]) > 0
                if not lod:
                    box = bpy.data.objects[proxy["name"]]
                    assert box.parent.name == m["nodes"][proxy["node"]]
                    assert box.empty_display_type == "CUBE"
            if lod:
                assert m["triangles"] * 2 <= levels[0][key]["triangles"]
            for name in m["nodes"].values():
                mesh = bpy.data.objects[name].data
                assert not mesh.validate(), name
                assert mesh.uv_layers.active
        for key, width in [("canopy", 6), ("passage", 2.5), ("freight", 2.5)]:
            clear_path(modules[key], width, 2)
        assert modules["passage"]["sockets"]["roof-out"] == [0, 3, 2]
        assert modules["freight"]["sockets"]["upper-in"] == [0, 3, -2]
        for key in ("belt", "scanner"):
            assert modules[key]["sockets"] == {
                "in": [-1, 0.958, 0],
                "out": [1, 0.958, 0],
            }
        scene = bpy.data.scenes[f"Parts LOD{lod}"]
        bpy.context.window.scene = scene
        car = bpy.data.objects[modules["freight"]["nodes"]["car"]]
        for f, z in ((1, 0), (73, 3), (145, 0)):
            scene.frame_set(f)
            assert abs(car.location.z - z) < 1e-5
    blocked = {
        "proxies": [
            *levels[0]["canopy"]["proxies"],
            {"name": "central support", "center": [0, 1, 0], "size": [1, 2, 1]},
        ]
    }
    try:
        clear_path(blocked, 6, 2)
    except ValueError as exc:
        assert str(exc) == "central support"
    else:
        raise AssertionError("missed a blocked canopy")
