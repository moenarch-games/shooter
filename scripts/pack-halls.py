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


TICKS = 60  # shooter_sim::TICK_HZ
STATICS = 898  # what fits between the floor's body and the lifts' (machinery.rs)


def collision(data, layout):
    def box(center, size, into):
        if center[1] + size[1] / 2 <= 0.0001:
            return  # the simulation already owns the continuous ground plane
        into.append(
            ([round(100 * x) for x in center], [max(1, round(50 * x)) for x in size])
        )

    boxes, ramps, lifts, belts = [], [], [], []
    for p in data["shells"][layout["theme"]]:
        box(p["center"], p["size"], boxes)
    for part in layout["parts"]:
        item = data["levels"][0][part["key"]]
        turn = part["turn"]
        moves = part.get("moves", {})
        motion = item["motion"] or {}

        def world(local):
            return [x + y for x, y in zip(part["at"], rotate(local, turn))]

        riding = [
            p for p in item["proxies"] if "travel" in moves and p["node"] == motion["node"]
        ]
        for p in item["proxies"]:
            if p not in riding:
                box(world(p["center"]), list(map(abs, rotate(p["size"], turn))), boxes)
        if riding:
            low, high = motion["stops"]
            if motion["axis"] != [0, 1, 0] or low != 0:
                raise ValueError("Expected a lift from its lower stop")
            deck, *rails = sorted(riding, key=lambda p: p["tag"] != "walkable")
            if deck["tag"] != "walkable":
                raise ValueError("A lift needs a deck")
            # The deck stands on a column down to the pit, whatever its height.
            top = deck["center"][1] + deck["size"][1] / 2
            column = high + deck["size"][1]
            cars = []
            for center, size in [
                ([deck["center"][0], top - column / 2, deck["center"][2]],
                 [deck["size"][0], column, deck["size"][2]]),
                *((p["center"], p["size"]) for p in rails),
            ]:  # fmt: skip
                at = world(center)
                size = list(map(abs, rotate(size, turn)))
                cars.append(([round(100 * x) for x in at], [round(50 * x) for x in size]))
            travel, dwell = [round(TICKS * moves[k]) for k in ("travel", "dwell")]
            phase = round(2 * (travel + dwell) * moves["phase"])
            lifts.append((cars, round(100 * high), travel, dwell, phase))
        if "speed" in moves:
            if "surface" not in motion or len(item["proxies"]) != 1:
                raise ValueError("Expected a plain belt")
            p = item["proxies"][0]
            x, _, z = [round(50 * abs(v)) for v in rotate(p["size"], turn)]
            top = world([p["center"][0], p["center"][1] + p["size"][1] / 2, p["center"][2]])
            along = rotate(motion["direction"], turn)
            belts.append(
                (
                    [round(100 * v) for v in top],
                    [x, z],
                    [round(100 * moves["speed"] * along[k]) for k in (0, 2)],
                )
            )
        if slope := item.get("slope"):
            foot, top = [world(item["sockets"][slope[k]]) for k in ("from", "to")]
            run = [round(100 * (b - a)) for a, b in zip(foot, top)]
            if run[1] <= 0 or (run[0] == 0) == (run[2] == 0):
                raise ValueError("Expected an ascent along one axis")
            wide = round(50 * slope["width"])
            ramps.append(
                (
                    [round(50 * (a + b)) for a, b in zip(foot, top)],
                    [
                        abs(run[0]) // 2 or wide,
                        run[1] // 2,
                        abs(run[2]) // 2 or wide,
                    ],
                    ("Pos" if sum(run[::2]) > 0 else "Neg") + ("X" if run[0] else "Z"),
                )
            )
    if len(ramps) != 2 or len(boxes) + len(ramps) > STATICS:
        raise ValueError("Invalid ramp count or static body budget")
    return boxes, ramps, lifts, belts


def pack(source):
    data = json.loads((source / "Hall.json").read_text())
    if (data["schema"], data["units"], data["up"]) != (1, "m", "Y"):
        raise ValueError("Expected Hall schema 1 in glTF metres")
    text = "// Generated by scripts/pack-halls.py from Hall.json. Coordinates in cm.\n"
    for layout in sorted(data["layouts"], key=lambda x: x["theme"]):
        geometry(source, layout)
        boxes, ramps, lifts, belts = collision(data, layout)
        text += f"pub(crate) const {layout['theme'].upper()}: Hall = Hall {{\n    width: {layout['width']}, depth: {layout['depth']},\n"
        text += "    blocks: &[\n"
        text += "".join(f"        ({c}, {h}),\n" for c, h in boxes)
        text += "    ],\n    ramps: &[\n"
        text += "".join(
            f"        ({c}, {h}, RampRise::{rises}),\n" for c, h, rises in ramps
        )
        text += "    ],\n"
        text += "    lifts: &[\n"
        for cars, rise, travel, dwell, phase in lifts:
            cars = ", ".join(f"({c}, {h})" for c, h in cars)
            text += f"        HallLift {{ boxes: &[{cars}], rise: {rise}, travel: {travel}, dwell: {dwell}, phase: {phase} }},\n"
        text += "    ],\n    belts: &[\n"
        text += "".join(
            f"        ({at}, {half}, {speed}),\n" for at, half, speed in belts
        )
        text += "    ],\n"
        text += "};\n"
    (ROOT / "shooter-sim/src/hall_data.rs").write_text(text)


if __name__ == "__main__":
    pack(Path(sys.argv[1]))
