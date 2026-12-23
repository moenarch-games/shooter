"""Blender half of the model pipeline (scripts/bake-models.sh): unwraps every simple body into one atlas and
bakes the authored mesh's colours and relief onto it.

    blender -b --factory-startup --python-exit-code 1 -P scripts/bake-models.py -- ASSET_TOOLING SHAPES OUT

SHAPES is model-shapes' output: per rigid piece the authored mesh beside its body. OUT gets models.bin (the bodies
with their atlas coordinates, normals and tangents), colour.png and normal.png. Everything stays in glTF's frame:
the maps are tangent space, which survives the pieces moving, and only lengths matter to the bake.
"""
import runpy
import struct
import sys
import time
from pathlib import Path

import bmesh
import bpy
import numpy as np

# Texels across the atlas, between islands, and rays per texel (bakes run at this many times the size).
SIZE, MARGIN, SAMPLES = 2048, 3, 4
# Guns are held up to the eye and carry lettering: their texels are this many times finer.
GUN_SCALE = 1.7
# Body edges sharper than this stay hard; anything softer is rounded by the baked normals.
SHARP = np.radians(50)
# Faces turned less than this from each other share an island.
ISLAND = np.radians(72)
# A block of plain white, for parts the client builds itself (top left of the atlas).
WHITE = 16


PAINT = None


def read(path):
    data, at = Path(path).read_bytes(), 0

    def take(kind, count):
        nonlocal at
        values = np.frombuffer(data, dtype=kind, count=count, offset=at)
        at += values.nbytes
        return values

    pieces = []
    while at < len(data):
        name = bytes(take("u1", int(take("<u4", 1)[0]))).decode()
        emissive = take("<f4", 3)
        count = int(take("<u4", 1)[0])
        positions, normals, colors = (take("<f4", count * 3).reshape(-1, 3) for _ in range(3))
        uvs = take("<f4", int(take("<u4", 1)[0]) * 2).reshape(-1, 2)
        source, body = (take("<u4", int(take("<u4", 1)[0])).reshape(-1, 3) for _ in range(2))
        pieces.append(dict(name=name, emissive=emissive, positions=positions, normals=normals, colors=colors, uvs=uvs,
                           source=source, body=body))
    return pieces


def mesh(name, positions, triangles):
    result = bpy.data.meshes.new(name)
    result.from_pydata(positions.tolist(), [], triangles.tolist())
    return result


def linked(name, data):
    result = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(result)
    return result


def authored(piece, place):
    """The authored mesh with its own normals and paint, ready to be looked at by the bake."""
    data = mesh("high", place(piece["positions"]), piece["source"])
    corners = piece["source"].ravel()
    paint = data.color_attributes.new("paint", "FLOAT_COLOR", "CORNER")
    rgba = np.ones((len(corners), 4), np.float32)
    rgba[:, :3] = piece["colors"][corners]
    paint.data.foreach_set("color", rgba.ravel())
    if len(data.loops) != len(corners):
        raise ValueError(f"{piece['name']}: Blender dropped triangles")
    data.shade_smooth()
    data.normals_split_custom_set(piece["normals"][corners].tolist())
    data.materials.append(PAINT)
    return linked("high", data)


def body(piece, index, place):
    """The simple body, its lights' coordinates beside it, and which piece each face is of."""
    used, triangles = np.unique(piece["body"], return_inverse=True)
    triangles = triangles.reshape(-1, 3)
    data = mesh("low", place(piece["positions"][used]), triangles)
    lights = data.uv_layers.new(name="lights")
    # A new layer holds a square per face, not zeros.
    columns = piece["uvs"][used][triangles.ravel()] if len(piece["uvs"]) else np.zeros((triangles.size, 2), np.float32)
    lights.data.foreach_set("uv", columns.ravel())
    data.attributes.new("piece", "INT", "FACE").data.foreach_set("value", np.full(len(triangles), index, np.int32))
    bm = bmesh.new()
    bm.from_mesh(data)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=2e-5)
    bm.to_mesh(data)
    bm.free()
    data.shade_smooth()
    data.set_sharp_from_angle(angle=SHARP)
    return linked("low", data)


def paint():
    material = bpy.data.materials.new("paint")
    material.use_nodes = True
    tree = material.node_tree
    attribute = tree.nodes.new("ShaderNodeVertexColor")
    attribute.layer_name = "paint"
    shader = next(n for n in tree.nodes if n.type == "BSDF_PRINCIPLED")
    tree.links.new(attribute.outputs["Color"], shader.inputs["Base Color"])
    return material


def unwrap(low):
    """Unique coordinates for every face at one texel density. The packer fits islands by their outline: slow, but
    boxes left four fifths of the atlas empty."""
    low.data.uv_layers.active = low.data.uv_layers.new(name="atlas")
    bpy.ops.object.select_all(action="DESELECT")
    low.select_set(True)
    bpy.context.view_layer.objects.active = low
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=ISLAND, margin_method="FRACTION", island_margin=0, area_weight=0.0, scale_to_bounds=False)
    bpy.ops.uv.select_all(action="SELECT")
    bpy.ops.uv.average_islands_scale()
    bpy.ops.uv.pack_islands(margin_method="FRACTION", margin=MARGIN / SIZE, rotate=True, rotate_method="CARDINAL", shape_method="CONCAVE")
    bpy.ops.object.mode_set(mode="OBJECT")


def bake(kind, image, low, highs, cage, ray, clear=False):
    target = low.data.materials[0].node_tree.nodes["target"]
    target.image = image
    low.data.materials[0].node_tree.nodes.active = target
    bpy.ops.object.select_all(action="DESELECT")
    for high in highs:
        high.select_set(True)
    low.select_set(True)
    bpy.context.view_layer.objects.active = low
    bpy.context.scene.cycles.samples = SAMPLES
    bpy.ops.object.bake(type=kind, use_selected_to_active=bool(highs), cage_extrusion=cage, max_ray_distance=ray, margin=0,
                        use_clear=clear, normal_space="TANGENT", normal_r="POS_X", normal_g="POS_Y", normal_b="POS_Z",
                        target="IMAGE_TEXTURES", uv_layer="atlas")


def corners(low):
    """Every face corner of the baked body: position, normal, lights, atlas, tangent and piece."""
    data = low.data
    data.calc_tangents(uvmap="atlas")
    count = len(data.loops)
    vertices, normals, tangents, signs = np.empty(count, np.int32), np.empty(count * 3, np.float32), np.empty(count * 3, np.float32), np.empty(count, np.float32)
    data.loops.foreach_get("vertex_index", vertices)
    data.loops.foreach_get("normal", normals)
    data.loops.foreach_get("tangent", tangents)
    data.loops.foreach_get("bitangent_sign", signs)
    positions = np.empty(len(data.vertices) * 3, np.float32)
    data.vertices.foreach_get("co", positions)
    layers = {}
    for name in ("lights", "atlas"):
        layers[name] = np.empty(count * 2, np.float32)
        data.uv_layers[name].data.foreach_get("uv", layers[name])
    piece = np.empty(len(data.polygons), np.int32)
    data.attributes["piece"].data.foreach_get("value", piece)
    return (positions.reshape(-1, 3)[vertices], normals.reshape(-1, 3), layers["lights"].reshape(-1, 2),
            layers["atlas"].reshape(-1, 2), np.column_stack([tangents.reshape(-1, 3), signs]), np.repeat(piece, 3))


def save(values, path, color):
    """8-bit PNG, top row first, as the atlas is read."""
    image = bpy.data.images.new(path.stem, SIZE, SIZE, alpha=False)
    image.colorspace_settings.name = "sRGB" if color else "Non-Color"
    rgba = np.ones((SIZE, SIZE, 4), np.float32)
    rgba[..., :3] = values
    image.pixels.foreach_set(rgba.ravel())
    image.filepath_raw, image.file_format = str(path), "PNG"
    image.save()


def main():
    tooling, shapes, out = (Path(argument) for argument in sys.argv[sys.argv.index("--") + 1:])
    helpers = runpy.run_path(str(tooling / "adapters/blender/lod_bake.py"))
    bpy.ops.wm.read_factory_settings(use_empty=True)
    global PAINT
    PAINT = paint()
    pieces = read(shapes)

    # Each piece stands in a cell of its own, far enough apart that no ray reaches a neighbour.
    lows, groups, places = [], {}, []
    for index, piece in enumerate(pieces):
        points = piece["positions"]
        middle = (points.min(axis=0) + points.max(axis=0)) / 2
        gun = "weapon." in piece["name"] or ".cycle" in piece["name"]
        scale = GUN_SCALE if gun else 1.0
        cell = np.array([index % 12, index // 12, 0], np.float32) * 4

        def place(p, middle=middle, scale=scale, cell=cell):
            return (p - middle) * scale + cell

        places.append((middle, scale, cell))
        low = body(piece, index, place)
        lows.append(low)
        groups.setdefault(gun, ([], []))[0].append(low)
        groups[gun][1].append(authored(piece, place))

    # One unwrap over all bodies gives them one texel density; then each group bakes with a cage of its own.
    with bpy.context.temp_override(active_object=lows[0], selected_editable_objects=lows, object=lows[0]):
        for index, low in enumerate(lows):
            low.data.attributes.new("gun", "INT", "FACE").data.foreach_set(
                "value", np.full(len(low.data.polygons), int(low in groups.get(True, ([],))[0]), np.int32))
        bpy.ops.object.join()
    low = lows[0]
    started = time.time()
    unwrap(low)
    print(f"unwrapped in {time.time() - started:.0f} s")
    atlas = low.data.uv_layers["atlas"].data
    uv = np.empty(len(atlas) * 2, np.float32)
    atlas.foreach_get("uv", uv)
    # Leave the corner for the white block.
    uv = uv.reshape(-1, 2) * (1 - (WHITE + MARGIN) / SIZE)
    atlas.foreach_set("uv", uv.ravel())

    material = bpy.data.materials.new("bake")
    material.use_nodes = True
    material.node_tree.nodes.new("ShaderNodeTexImage").name = "target"
    low.data.materials.clear()
    low.data.materials.append(material)
    low.data.uv_layers.active = low.data.uv_layers["atlas"]

    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device, scene.cycles.use_denoising, scene.cycles.seed = "CPU", False, 0
    images = {name: helpers["blank"](name, SIZE, data) for name, data in (("own", True), ("facing", True), ("normal", True), ("colour", False))}
    bake("NORMAL", images["own"], low, [], 0, 0)
    covered = helpers["pixels"](images["own"])[..., 3] > 0.5

    gun_faces = np.empty(len(low.data.polygons), np.int32)
    low.data.attributes["gun"].data.foreach_get("value", gun_faces)
    for gun, (_, highs) in groups.items():
        # The other group's faces are taken out of a copy, so its texels stay untouched.
        part = low.copy()
        part.data = low.data.copy()
        bpy.context.collection.objects.link(part)
        bm = bmesh.new()
        bm.from_mesh(part.data)
        bm.faces.ensure_lookup_table()
        bmesh.ops.delete(bm, geom=[bm.faces[i] for i in np.nonzero(gun_faces != int(gun))[0]], context="FACES")
        bm.to_mesh(part.data)
        bm.free()
        part.data.set_sharp_from_angle(angle=SHARP)
        cage, ray = helpers["reach"](part, highs)
        # What stands proud of the body is all within its tolerance and the small parts' height.
        cage, ray = min(max(cage, 0.012), 0.03), min(max(ray, 0.03), 0.06)
        print(f"bake {'guns' if gun else 'robots'}: cage {cage * 1000:.1f} mm, reach {ray * 1000:.1f} mm")
        bake("NORMAL", images["normal"], part, highs, cage, ray)
        for kind in ("facing", "colour"):
            emitter = PAINT.copy()
            helpers["emitting"](emitter, kind)
            for high in highs:
                high.data.materials[0] = emitter
            bake("EMIT", images[kind], part, highs, cage, ray)
            for high in highs:
                high.data.materials[0] = PAINT
        bpy.data.objects.remove(part)

    # A ray that misses, or meets the authored mesh from inside, says nothing: the body's own surface stands in.
    pixels = {name: helpers["pixels"](image) for name, image in images.items()}
    inside = (pixels["facing"][..., 3] > 0.5) & (pixels["facing"][..., 0] > 0.5)
    hit = covered & (pixels["normal"][..., 3] > 0.5) & ~inside
    normal = np.where(hit[..., None], pixels["normal"][..., :3], np.float32([0.5, 0.5, 1.0])) * 2 - 1
    normal = helpers["fill"](normal.astype(np.float32), covered)
    normal /= np.maximum(np.linalg.norm(normal, axis=-1, keepdims=True), 1e-6)
    known = covered & (pixels["colour"][..., 3] > 0.5) & ~inside
    colour = helpers["fill"](pixels["colour"][..., :3].copy(), known)
    print(f"atlas {covered.mean():.0%} covered, {1 - hit.sum() / covered.sum():.2%} of it missed")

    normal, colour = normal * 0.5 + 0.5, np.clip(colour, 0, 1)
    normal[-WHITE:, -WHITE:], colour[-WHITE:, -WHITE:] = (0.5, 0.5, 1.0), 1.0
    out.mkdir(parents=True, exist_ok=True)
    save(normal, out / "normal.png", False)
    save(colour, out / "colour.png", True)

    # The bodies back where they belong, each vertex once.
    position, normals, lights, uv, tangents, owner = corners(low)
    total = 0
    with open(out / "models.bin", "wb") as file:
        for index, piece in enumerate(pieces):
            mine = owner == index
            middle, scale, cell = places[index]
            rows = np.column_stack([(position[mine] - cell) / scale + middle, normals[mine],
                                    lights[mine], uv[mine][:, :1], 1 - uv[mine][:, 1:], tangents[mine]]).astype("<f4")
            # Positions to 10 micrometres, directions to a tenth of a degree, coordinates to an eighth of a texel.
            for columns, step in ((slice(0, 3), 1e-5), (slice(3, 6), 1 / 512), (slice(6, 8), 1e-4), (slice(8, 10), 1 / SIZE / 8), (slice(10, 13), 1 / 512)):
                rows[:, columns] = np.round(rows[:, columns] / step) * step
            rows = rows + 0.0  # no negative zeros
            _, first, order = np.unique(rows, axis=0, return_index=True, return_inverse=True)
            order = order.ravel()
            # In drawing order, so neighbours sit together.
            rank = np.empty(len(first), np.int64)
            seen = np.argsort(first)
            rank[seen] = np.arange(len(first))
            name = piece["name"].encode()
            file.write(struct.pack("<I", len(name)) + name + piece["emissive"].astype("<f4").tobytes())
            file.write(struct.pack("<I", len(first)) + rows[first[seen]].tobytes())
            file.write(struct.pack("<I", len(order)) + rank[order].astype("<u4").tobytes())
            total += len(order) // 3
    print(f"{len(pieces)} pieces, {total} triangles")


if __name__ == "__main__":
    main()
