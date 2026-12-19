"""Pack Blender geometry and its companion proxies together. Requires toktx 4.4."""

import math
import subprocess
import json
import struct
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1] / "crates"


def geometry(source, layout):
    theme = layout["theme"]
    raw = (source / f"{theme}-0.glb").read_bytes()
    end = 20 + struct.unpack_from("<I", raw, 12)[0]
    doc = json.loads(raw[20:end])
    binary = raw[end + 8 :]
    nodes = {n["name"]: n for n in doc["nodes"]}
    if any(len(mesh["primitives"]) != 1 for mesh in doc["meshes"]):
        raise ValueError("Each module must use one primitive")
    for index, part in enumerate(layout["parts"]):
        node = nodes[f"{theme}-{index:04}-{part['key']}"]
        if any(
            abs(a - b) > 1e-4
            for a, b in zip(node.get("translation", [0] * 3), part["at"])
        ):
            raise ValueError(f"{theme} placement {index} moved")
        x, y, z, w = node.get("rotation", [0, 0, 0, 1])
        angle = part["turn"] * math.pi / 4
        if (
            abs(y * math.sin(angle) + w * math.cos(angle)) < 0.999999
            or node.get("scale", [1] * 3) != [1] * 3
        ):
            raise ValueError(f"{theme} placement {index} turned or scaled")
    # Keep shared meshes, transforms and UVs. Reuse the game's arena atlas.
    out = ROOT / "shooter-client/assets/halls"
    out.mkdir(exist_ok=True)
    views = doc["bufferViews"]
    for mat in doc["materials"]:
        if mat["name"].startswith("Hall "):
            pbr = mat["pbrMetallicRoughness"]
            for name, ref in [
                ("color", pbr["baseColorTexture"]),
                ("normal", mat["normalTexture"]),
                ("orm", pbr["metallicRoughnessTexture"]),
            ]:
                image = doc["images"][doc["textures"][ref["index"]]["source"]]
                view = views[image["bufferView"]]
                a = view.get("byteOffset", 0)
                tile = source / f"{theme}-{name}.png"
                tile.write_bytes(binary[a : a + view["byteLength"]])
                subprocess.run(
                    [
                        "toktx",
                        "--t2",
                        "--encode",
                        "uastc",
                        "--uastc_quality",
                        "2",
                        "--threads",
                        "1",
                        "--genmipmap",
                        "--resize",
                        "512x512",
                        "--assign_primaries",
                        "bt709",
                        "--assign_oetf",
                        "srgb" if name == "color" else "linear",
                        str(out / f"{theme}-{name}.ktx2"),
                        str(tile),
                    ],
                    check=True,
                )
        elif mat["name"] != "arena-metal":
            raise ValueError(mat["name"])
    doc["materials"] = [dict(name=m["name"]) for m in doc["materials"]]
    for key in ("images", "textures", "samplers"):
        doc.pop(key, None)
    packed = bytearray()
    remap = {}
    doc["bufferViews"] = []
    for accessor in doc["accessors"]:
        old = accessor["bufferView"]
        if old not in remap:
            view = views[old]
            a = view.get("byteOffset", 0)
            remap[old] = len(doc["bufferViews"])
            doc["bufferViews"].append(dict(view, byteOffset=len(packed)))
            packed.extend(binary[a : a + view["byteLength"]])
            packed.extend(bytes(-len(packed) % 4))
        accessor["bufferView"] = remap[old]
    doc["buffers"] = [dict(byteLength=len(packed))]
    header = json.dumps(doc, separators=(",", ":")).encode()
    header += b" " * (-len(header) % 4)
    (out / f"{theme}.glb").write_bytes(
        struct.pack(
            "<4sIIII",
            b"glTF",
            2,
            28 + len(header) + len(packed),
            len(header),
            0x4E4F534A,
        )
        + header
        + struct.pack("<II", len(packed), 0x004E4942)
        + packed
    )


def rotate(xyz, turn):
    x, y, z = xyz
    for _ in range(turn):
        x, z = z, -x
    return [x, y, z]


def collision(data, layout):
    def box(center, size):
        if center[1] + size[1] / 2 <= 0.0001:
            return  # the simulation already owns the continuous ground plane
        boxes.append(
            ([round(100 * x) for x in center], [max(1, round(50 * x)) for x in size])
        )

    boxes, ramps = [], []
    for p in data["shells"][layout["theme"]]:
        box(p["center"], p["size"])
    for part in layout["parts"]:
        item = data["levels"][0][part["key"]]
        turn = part["turn"]

        def world(local):
            return [x + y for x, y in zip(part["at"], rotate(local, turn))]

        for p in item["proxies"]:
            box(world(p["center"]), list(map(abs, rotate(p["size"], turn))))
        if slope := item.get("slope"):
            foot, top = [world(item["sockets"][slope[k]]) for k in ("from", "to")]
            if foot[0] != top[0] or foot[2] <= top[2] or foot[1] >= top[1]:
                raise ValueError("Expected northbound ascent")
            ramps.append(
                (
                    [round(50 * (a + b)) for a, b in zip(foot, top)],
                    [
                        round(50 * slope["width"]),
                        round(50 * (top[1] - foot[1])),
                        round(50 * (foot[2] - top[2])),
                    ],
                )
            )
    if len(ramps) != 2 or len(boxes) + len(ramps) >= 999:
        raise ValueError("Invalid ramp count or static body budget")
    return boxes, ramps


def pack(source):
    data = json.loads((source / "Hall.json").read_text())
    if (data["schema"], data["units"], data["up"]) != (1, "m", "Y"):
        raise ValueError("Expected Hall schema 1 in glTF metres")
    text = "// Generated by scripts/pack-halls.py from Hall.json. Coordinates in cm.\n"
    for layout in sorted(data["layouts"], key=lambda x: x["theme"]):
        geometry(source, layout)
        boxes, ramps = collision(data, layout)
        text += f"pub(crate) const {layout['theme'].upper()}: Hall = Hall {{\n    width: {layout['width']}, depth: {layout['depth']},\n"
        for name, items in [("blocks", boxes), ("ramps", ramps)]:
            text += (
                f"    {name}: &[\n"
                + "".join(f"        ({c}, {h}),\n" for c, h in items)
                + "    ],\n"
            )
        text += "};\n"
    (ROOT / "shooter-sim/src/hall_data.rs").write_text(text)


if __name__ == "__main__":
    pack(Path(sys.argv[1]))
