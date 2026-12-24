"""Review sheet of the model pipeline (scripts/bake-models.sh): each piece as authored beside its baked body, lit alike.

    blender -b --factory-startup --python-exit-code 1 -P scripts/review-models.py -- SHAPES BAKED SHEET [NAME...]

Look at it at full size before committing a bake. NAMEs pick pieces by a part of their name (default: the largest).
"""
import runpy
import struct
import sys
from pathlib import Path

import bpy
import numpy as np
from mathutils import Euler

TILE, ACROSS = 360, 4
arguments = sys.argv[sys.argv.index("--") + 1:]
shapes, baked, sheet = (Path(argument) for argument in arguments[:3])
module = runpy.run_path(str(Path(__file__).with_name("bake-models.py")), run_name="review")
bpy.ops.wm.read_factory_settings(use_empty=True)
pieces = module["read"](shapes)
data, at = (baked / "models.bin").read_bytes(), 0


def number():
    global at
    at += 4
    return struct.unpack_from("<I", data, at - 4)[0]


def bodies():
    global at
    while at < len(data):
        length = number()
        name = data[at:at + length].decode()
        at += length + 12
        count = number()
        rows = np.frombuffer(data, "<f4", count * 14, at).reshape(-1, 14)
        at += rows.nbytes
        count = number()
        yield name, rows, np.frombuffer(data, "<u4", count, at).reshape(-1, 3)
        at += count * 4


def baked_material():
    material = bpy.data.materials.new("baked")
    material.use_nodes = True
    tree = material.node_tree
    shader = next(n for n in tree.nodes if n.type == "BSDF_PRINCIPLED")
    for file, space in (("colour.png", "sRGB"), ("normal.png", "Non-Color")):
        texture = tree.nodes.new("ShaderNodeTexImage")
        texture.image = bpy.data.images.load(str((baked / file).resolve()))
        texture.image.colorspace_settings.name = space
        if file == "colour.png":
            tree.links.new(texture.outputs["Color"], shader.inputs["Base Color"])
        else:
            normal = tree.nodes.new("ShaderNodeNormalMap")
            normal.uv_map = "atlas"
            tree.links.new(texture.outputs["Color"], normal.inputs["Color"])
            tree.links.new(normal.outputs["Normal"], shader.inputs["Normal"])
    return finish(material)


def finish(material):
    shader = next(n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    shader.inputs["Metallic"].default_value, shader.inputs["Roughness"].default_value = 0.35, 0.42
    return material


found = list(bodies())
assert [name for name, *_ in found] == [piece["name"] for piece in pieces], "the bake is of other models"
wanted = arguments[3:]
extent = lambda i: np.ptp(pieces[i]["positions"], axis=0).max()
chosen = [i for i, piece in enumerate(pieces) if any(name in piece["name"] for name in wanted)] if wanted else \
    sorted(range(len(pieces)), key=extent, reverse=True)[:24]
module["PAINT"] = finish(module["paint"]())
module["authored"].__globals__["PAINT"] = module["PAINT"]
surface = baked_material()

scene = bpy.context.scene
scene.render.engine, scene.cycles.device, scene.cycles.samples = "CYCLES", "CPU", 24
scene.render.resolution_x, scene.render.resolution_y, scene.view_settings.view_transform = TILE, TILE, "Standard"
scene.world = bpy.data.worlds.new("sky")
scene.world.use_nodes = True
scene.world.node_tree.nodes["Background"].inputs[0].default_value = (0.32, 0.36, 0.42, 1)
for strength, turn in ((3.2, (0.7, 0.35, 0.4)), (1.1, (1.1, 0, 3.6))):
    sun = bpy.data.lights.new("sun", "SUN")
    sun.energy = strength
    module["linked"]("sun", sun).rotation_euler = turn
camera = bpy.data.cameras.new("camera")
camera.type, camera.clip_end = "ORTHO", 50
eye = module["linked"]("camera", camera)
scene.camera = eye
# The pieces are in glTF's frame, up along +Y: look at them turned a little to the side and down.
turn = Euler((-0.35, 0.62, 0), "YXZ").to_matrix()
eye.rotation_euler = turn.to_euler()

tiles = []
for index in chosen:
    piece, (name, rows, triangles) = pieces[index], found[index]
    points = piece["positions"]
    middle = (points.min(axis=0) + points.max(axis=0)) / 2
    camera.ortho_scale = float(np.linalg.norm(np.ptp(points, axis=0))) * 1.02
    eye.location = turn @ __import__("mathutils").Vector((0, 0, 10))
    high = module["authored"](piece, lambda p: p - middle)
    mesh = module["mesh"]("low", rows[:, :3] - middle, triangles)
    uv = mesh.uv_layers.new(name="atlas")
    atlas = rows[triangles.ravel(), 8:10].copy()
    atlas[:, 1] = 1 - atlas[:, 1]
    uv.data.foreach_set("uv", atlas.ravel())
    mesh.shade_smooth()
    mesh.normals_split_custom_set(rows[triangles.ravel(), 3:6].tolist())
    mesh.materials.append(surface)
    low = module["linked"]("low", mesh)
    pair = []
    for shown, hidden in ((high, low), (low, high)):
        shown.hide_render, hidden.hide_render = False, True
        path = Path(bpy.app.tempdir) / "tile.png"
        scene.render.filepath = str(path)
        bpy.ops.render.render(write_still=True)
        image = bpy.data.images.load(str(path))
        pixels = np.empty(TILE * TILE * 4, np.float32)
        image.pixels.foreach_get(pixels)
        bpy.data.images.remove(image)
        pair.append(pixels.reshape(TILE, TILE, 4))
    for shown in (high, low):
        bpy.data.objects.remove(shown)
    tiles.append(np.concatenate(pair, axis=1))
    print(f"{len(piece['source']):6} -> {len(triangles):5}  {name}")

rows = -(-len(tiles) // ACROSS)
page = np.zeros((rows * TILE, ACROSS * 2 * TILE, 4), np.float32)
page[..., 3] = 1
for i, tile in enumerate(tiles):
    y, x = rows - 1 - i // ACROSS, i % ACROSS
    page[y * TILE:(y + 1) * TILE, x * 2 * TILE:(x + 1) * 2 * TILE] = tile
    page[y * TILE:(y + 1) * TILE, x * 2 * TILE] = (1, 1, 1, 1)
image = bpy.data.images.new("sheet", page.shape[1], page.shape[0])
image.pixels.foreach_set(page.ravel())
image.filepath_raw, image.file_format = str(sheet), "PNG"
image.save()
