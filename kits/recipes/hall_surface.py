"""Portable hex-blended concrete. Bake scalar relief before deriving tangent normals."""

import bpy
import kit_common as common
import numpy as np

PERIOD = 32


def hex_field(tile, repeats, seed):
    """Three neighbours of the triangular lattice in render-engine's hex_cell.
    Wrap vertex identities on an even number of rows for a seamless square bake.
    """
    size = len(tile)
    n = size * repeats
    cols = 2 * repeats
    rows = 2 * round(cols / np.sqrt(3))
    rng = np.random.default_rng(seed)
    offsets = rng.integers(size, size=(rows, cols, 2))
    turns = rng.integers(4, size=(rows, cols))
    out = np.empty((n, n), dtype=np.float32)
    for start in range(0, n, 128):
        y, x = np.mgrid[start : min(start + 128, n), :n]
        v = y * rows / n
        u = x * cols / n - v * 0.5
        a, b = np.floor(u).astype(int), np.floor(v).astype(int)
        f, g = u - a, v - b
        z = 1 - f - g
        upper = (z < 0).astype(int)
        total = weight = 0
        for i, j, w in [
            (a + upper, b + upper, abs(z)),
            (a + 1, b, np.where(upper, 1 - g, f)),
            (a, b + 1, np.where(upper, 1 - f, g)),
        ]:
            ix = (i + (j // rows) * (rows // 2)) % cols
            iy = j % rows
            dx, dy = offsets[iy, ix].transpose(2, 0, 1)
            rot = turns[iy, ix]
            tx = np.choose(rot, [x, y, -x, -y])
            ty = np.choose(rot, [y, -x, -y, x])
            share = w**3
            total += share * tile[(ty + dy) % size, (tx + dx) % size]
            weight += share
        out[start : start + 128] = total / weight
    return out


def fields(seed, n=128, repeats=8):
    source = common.fbm(n, 4, 5, seed)
    source += 0.38 * common.fbm(n, 36, 2, seed + 7)
    return source, hex_field(source, repeats, seed + 1)


# Base reflectance, mottle, roughness, relief, metalness and joint spacing in metres.
FINISHES = {
    "concrete": (0.39, 1, 0.59, 0.94, 0, 0),
    "resin": (0.61, 0.20, 0.29, 0.12, 0, 2),
    "asphalt": (0.24, 0.74, 0.81, 1.42, 0, 0),
    "plate": (0.32, 0.43, 0.38, 0.42, 0.68, 4),
}


def surface(seed, finish):
    _source, h = fields(seed)
    n = len(h)
    macro = common.fbm(n, 4, 5, seed + 17)
    pits = np.clip((0.55 - h) * 7, 0, 1)
    base, contrast, roughness, strength, metal, spacing = FINISHES[finish]
    value = np.clip(
        base + contrast * (0.38 * (h - 0.69) + 0.21 * (macro - 0.5) - 0.08 * pits),
        0.08,
        0.76,
    )
    relief = strength * (h - 0.1 * pits)
    if spacing:
        # Keep construction joints straight. Only the weathering is hex blended.
        pitch = round(n * spacing / PERIOD)
        axis = np.arange(n) % pitch == 0
        joints = axis[:, None] | axis[None, :]
        value[joints] *= 0.76
        relief[joints] -= 0.13
    albedo = value[..., None] * np.array([0.92, 0.98, 1.04])
    rough = np.clip(
        roughness + contrast * (0.44 * (macro - 0.5) - 0.25 * pits), 0.18, 0.95
    )
    orm = np.stack([1 - 0.23 * contrast * pits, rough, np.full_like(h, metal)], -1)
    normal = common.normal_map(relief, 1)
    mat = bpy.data.materials.new(f"Hall {finish}")
    mat.use_nodes = True
    tree = mat.node_tree

    def texture(name, pixels, color=False):
        node = tree.nodes.new("ShaderNodeTexImage")
        node.image = common.make_image(f"{finish}-{seed}-{name}", pixels, color)
        return node.outputs[0]

    bsdf = next(node for node in tree.nodes if node.type == "BSDF_PRINCIPLED")
    tree.links.new(texture("Slab", albedo, True), bsdf.inputs["Base Color"])
    nm = tree.nodes.new("ShaderNodeNormalMap")
    tree.links.new(texture("Slab relief", normal), nm.inputs["Color"])
    tree.links.new(nm.outputs[0], bsdf.inputs["Normal"])
    split = tree.nodes.new("ShaderNodeSeparateColor")
    tree.links.new(texture("Slab ORM", orm), split.inputs[0])
    tree.links.new(split.outputs[1], bsdf.inputs["Roughness"])
    tree.links.new(split.outputs[2], bsdf.inputs["Metallic"])
    return mat


def skin(scene, material, quads):
    """One indexed batch with projected UVs shared across bay boundaries."""
    verts = []
    uvs = []
    for axis, points in quads:
        verts.extend(common.to_blender(p) for p in points)
        uvs.extend((p[axis[0]] / PERIOD, p[axis[1]] / PERIOD) for p in points)
    mesh = bpy.data.meshes.new("Shell")
    mesh.from_pydata(
        verts, [], [tuple(range(i, i + 4)) for i in range(0, len(verts), 4)]
    )
    mesh.uv_layers.new().data.foreach_set("uv", np.array(uvs, dtype=np.float32).ravel())
    mesh.materials.append(material)
    obj = bpy.data.objects.new("Shell", mesh)
    scene.collection.objects.link(obj)
    return obj
