"""One mesh per floating Shooter pickup. Shared by gallery previews and glTF export."""

import math
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix

PALETTE = {
    "graphite": (0.035, 0.051, 0.075),
    "alloy": (0.52, 0.62, 0.69),
    "brass": (0.85, 0.32, 0.06),
    "pickup.rail-capacitor": (0.65, 0.18, 1),
    "pickup.thrusters": (0.1, 1, 0.4),
}


def paint(key):
    name = "Module " + key
    if existing := bpy.data.materials.get(name):
        return existing
    mat = bpy.data.materials.new(name)
    mat.diffuse_color = (*PALETTE[key], 1)
    mat.use_nodes = True
    shader = mat.node_tree.nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = mat.diffuse_color
    shader.inputs["Metallic"].default_value = 0.65
    shader.inputs["Roughness"].default_value = 0.32
    if key.startswith("pickup."):
        shader.inputs["Emission Color"].default_value = mat.diffuse_color
        shader.inputs["Emission Strength"].default_value = 2
    return mat


def mesh(key):
    if existing := bpy.data.meshes.get(key):
        return existing
    bm = bmesh.new()
    data = bpy.data.meshes.new(key)
    paints = ["graphite", "alloy", "brass", key]
    for name in paints:
        data.materials.append(paint(name))

    def part(color, x, z, dims, angle=0):
        local = Matrix.Translation((x, 0, z)) @ Matrix.Rotation(angle, 4, "Y")
        if isinstance(dims, tuple):
            result = bmesh.ops.create_cube(
                bm, size=1, matrix=local @ Matrix.Diagonal((*dims, 1))
            )
        else:
            bottom, top, length = dims
            result = bmesh.ops.create_cone(
                bm,
                cap_ends=True,
                cap_tris=False,
                segments=16,
                radius1=bottom,
                radius2=top,
                depth=length,
                matrix=local,
            )
        for v in result["verts"]:
            for f in v.link_faces:
                f.material_index = paints.index(color)

    if key == "pickup.rail-capacitor":
        # Stacked copper windings around an exposed field, held between two bus bars.
        part(key, 0, 0, [0.105, 0.105, 0.44])
        for i in range(-3, 4):
            part("brass", 0, i * 0.055, [0.137, 0.137, 0.028])
        for sign in (-1, 1):
            part("graphite", 0, sign * 0.227, [0.17, 0.17, 0.063])
            part("alloy", 0, sign * 0.27, [0.15, 0.15, 0.027])
            part("brass", 0, sign * 0.308, [0.068, 0.068, 0.05])
            part("alloy", sign * 0.176, 0, (0.046, 0.087, 0.49))
            part(key, sign * 0.201, 0, (0.009, 0.048, 0.32))
    elif key == "pickup.thrusters":
        part("graphite", 0, 0.055, (0.36, 0.14, 0.23))
        for sign in (-1, 1):
            x = sign * 0.155
            part("alloy", x, 0.06, [0.11, 0.11, 0.29])
            part("graphite", x, 0.236, [0.11, 0.065, 0.068])
            part("brass", x, 0.15, [0.116, 0.116, 0.026])
            part(key, x, -0.1, [0.093, 0.093, 0.055])
            part("graphite", x, -0.177, [0.14, 0.089, 0.1])
            part("alloy", x, -0.236, [0.142, 0.142, 0.02])
            part(key, x, -0.266, [0.057, 0.11, 0.04])
            part(
                "graphite",
                sign * 0.285,
                0.02,
                (0.056, 0.08, 0.25),
                sign * math.radians(16),
            )
            part(key, sign * 0.155, 0.04, (0.06, 0.228, 0.12))
    else:
        raise ValueError(key)
    bm.normal_update()
    bm.to_mesh(data)
    bm.free()
    return data


if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    for name in ("pickup.rail-capacitor", "pickup.thrusters"):
        obj = bpy.data.objects.new(name, mesh(name))
        bpy.context.scene.collection.objects.link(obj)
    bpy.ops.export_scene.gltf(
        filepath=str(Path(sys.argv[-1]).resolve()),
        export_format="GLB",
        export_yup=True,
        export_animations=False,
    )
