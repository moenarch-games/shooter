"""Simulates and renders the fire and smoke the game's particles play (assets/effects).

    blender -b --factory-startup -P scripts/bake-flipbooks.py -- <flame|burst|smoke> <directory>

writes `<directory>/<name>_####.png`, one picture a frame; scripts/pack-flipbooks.sh lays them out
as a sheet. Mantaflow simulates gas in a box, Cycles renders it on the CPU. A particle plays its
sheet once over its life, so each starts from next to nothing and ends in nothing.
"""

import math
import sys
import tempfile
from pathlib import Path

import bpy
from mathutils import Vector

NAME, OUT = sys.argv[sys.argv.index("--") + 1 :][:2]
FRAMES = 36
CELL = 160

# Per look: the box (m), cells along its longest side, ticks simulated a picture, the first
# picture's tick, and how long gas flows in.
LOOKS = {
    # A tongue of fire rising from the ground: tall, torn off at the end.
    "flame": dict(box=(1.04, 1.04, 1.6), cells=144, stride=1, first=3, feeds=29),
    # A ball of fire thrown out in every direction.
    "burst": dict(box=(2.0, 2.0, 2.0), cells=144, stride=1, first=2, feeds=14),
    # A billow of smoke, lit from above.
    "smoke": dict(box=(1.8, 1.8, 1.8), cells=128, stride=2, first=9, feeds=16),
}
LOOK = LOOKS[NAME]
WIDE, _, HIGH = LOOK["box"]


def node(tree, kind):
    return next(n for n in tree.nodes if n.type == kind)


def reset():
    for thing in list(bpy.data.objects):
        bpy.data.objects.remove(thing)
    scene = bpy.context.scene
    scene.frame_start = 1
    scene.frame_end = LOOK["first"] + FRAMES * LOOK["stride"]
    scene.gravity = (0, 0, -9.81)
    return scene


def fluid(thing, kind):
    modifier = thing.modifiers.new("Fluid", "FLUID")
    modifier.fluid_type = kind
    return modifier.domain_settings if kind == "DOMAIN" else modifier.flow_settings


def box(cache):
    bpy.ops.mesh.primitive_cube_add(size=1, location=(0, 0, HIGH / 2), scale=(WIDE, WIDE, HIGH))
    thing = bpy.context.object
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    domain = fluid(thing, "DOMAIN")
    domain.domain_type = "GAS"
    domain.resolution_max = LOOK["cells"]
    domain.use_adaptive_domain = False
    domain.cache_directory = cache
    domain.cache_type = "ALL"
    domain.cache_frame_start = 1
    domain.cache_frame_end = bpy.context.scene.frame_end
    domain.vorticity = 0.35
    domain.time_scale = 1.0
    domain.use_dissolve_smoke = True
    for side in ("front", "back", "left", "right", "top", "bottom"):
        setattr(domain, f"use_collision_border_{side}", side == "bottom" and NAME == "flame")
    if NAME == "flame":
        domain.burning_rate = 0.52
        domain.flame_vorticity = 0.9
        domain.flame_max_temp = 2.6
        domain.flame_ignition = 1.3
        domain.dissolve_speed = 8
        domain.beta = 1.6
        domain.alpha = 0.2
    elif NAME == "burst":
        domain.burning_rate = 0.4
        domain.flame_vorticity = 1.0
        domain.flame_max_temp = 2.2
        domain.dissolve_speed = 20
        domain.beta = 0.06
        domain.alpha = 0.0
    else:
        domain.dissolve_speed = 52
        domain.use_dissolve_smoke_log = True
        domain.beta = 0.12
        domain.alpha = 0.0
        domain.vorticity = 0.45
    return thing


def jets(count, speed):
    """Lumps about the middle, each thrown its own way: gas this slow does not swell by itself."""
    for index in range(count):
        up = 1 - 2 * (index + 0.5) / count
        turn = 2.39996 * index
        flat = math.sqrt(1 - up * up)
        way = Vector((flat * math.cos(turn), flat * math.sin(turn), up))
        pace = speed * (0.7 + 0.6 * (index * 0.618 % 1))
        yield Vector((0, 0, HIGH / 2)) + 0.15 * way, 0.11 + 0.05 * (index * 0.41 % 1), pace * way


def source():
    """What burns or smokes: lumps, so that no two sides of the picture are alike."""
    still = Vector()
    lumps = {
        "flame": [
            ((0, 0, 0.12), 0.2, still),
            ((0.17, 0.05, 0.1), 0.11, still),
            ((-0.16, -0.04, 0.11), 0.1, still),
        ],
        "burst": jets(17, 5.0),
        "smoke": jets(15, 2.2),
    }[NAME]
    for index, (at, radius, way) in enumerate(lumps):
        bpy.ops.mesh.primitive_uv_sphere_add(radius=radius, location=at)
        thing = bpy.context.object
        thing.hide_render = True
        if NAME == "flame":
            thing.scale.z = 0.3
        flow = fluid(thing, "FLOW")
        flow.flow_type = "SMOKE" if NAME == "smoke" else "FIRE"
        flow.flow_behavior = "INFLOW"
        flow.surface_distance = 0.5 if NAME == "flame" else 0.3
        # Filled right through, not a skin; the flame's foot stays open.
        flow.volume_density = 0.0 if NAME == "flame" else 1.0
        flow.fuel_amount = 1.6 if NAME == "burst" else 1.0
        flow.density = 1.0
        flow.temperature = 1.0
        flow.use_initial_velocity = True
        flow.velocity_normal = 0.15 if NAME == "flame" else 0.5
        flow.velocity_coord = way
        flow.noise_texture = None
        clouds = bpy.data.textures.new(f"Clouds {index}", "CLOUDS")
        clouds.noise_scale = 0.16
        clouds.contrast = 2.0
        flow.use_texture = True
        flow.noise_texture = clouds
        flow.texture_size = 1.0
        flow.texture_offset = 0.0
        # The texture runs through the source, so that it flickers.
        flow.keyframe_insert("texture_offset", frame=1)
        flow.texture_offset = 3.0
        flow.keyframe_insert("texture_offset", frame=bpy.context.scene.frame_end)
        last = LOOK["feeds"] - 3 * (index % 4)
        for frame, on in ((1, True), (max(last, 2), False)):
            flow.use_inflow = on
            flow.keyframe_insert("use_inflow", frame=frame)


def rounded(tree, value):
    """`value` gone before the box ends, so that no picture is cut at its edge."""
    place = tree.nodes.new("ShaderNodeTexCoord")
    out = tree.nodes.new("ShaderNodeVectorMath")
    out.operation = "DISTANCE"
    out.inputs[1].default_value = (0.5, 0.5, 0.5)
    fade = tree.nodes.new("ShaderNodeMapRange")
    fade.interpolation_type = "SMOOTHSTEP"
    fade.inputs["From Min"].default_value = 0.49
    fade.inputs["From Max"].default_value = 0.3
    faded = tree.nodes.new("ShaderNodeMath")
    faded.operation = "MULTIPLY"
    tree.links.new(place.outputs["Generated"], out.inputs[0])
    tree.links.new(out.outputs["Value"], fade.inputs["Value"])
    tree.links.new(fade.outputs[0], faded.inputs[0])
    tree.links.new(value, faded.inputs[1])
    return faded.outputs[0]


def volume(thing):
    material = bpy.data.materials.new("Gas")
    material.use_nodes = True
    tree = material.node_tree
    tree.nodes.clear()
    out = tree.nodes.new("ShaderNodeOutputMaterial")
    look = tree.nodes.new("ShaderNodeVolumePrincipled")
    tree.links.new(look.outputs[0], out.inputs["Volume"])
    look.inputs["Blackbody Intensity"].default_value = 0
    attribute = tree.nodes.new("ShaderNodeAttribute")
    if NAME == "smoke":
        look.inputs["Color"].default_value = (0.92, 0.92, 0.92, 1)
        look.inputs["Density Attribute"].default_value = ""
        attribute.attribute_name = "density"
        thick = tree.nodes.new("ShaderNodeMath")
        thick.operation = "MULTIPLY"
        thick.inputs[1].default_value = 17
        tree.links.new(attribute.outputs["Fac"], thick.inputs[0])
        tree.links.new(rounded(tree, thick.outputs[0]), look.inputs["Density"])
        look.inputs["Anisotropy"].default_value = 0.2
    else:
        # Only the fire is drawn; its smoke is the smoke sheet's.
        look.inputs["Density"].default_value = 0
        look.inputs["Density Attribute"].default_value = ""
        attribute.attribute_name = "flame"
        ramp = tree.nodes.new("ShaderNodeValToRGB")
        keys = ramp.color_ramp.elements
        keys[0].position, keys[0].color = 0.04, (0, 0, 0, 1)
        keys[1].position, keys[1].color = 1.0, (1.0, 0.62, 0.22, 1)
        for at, colour in ((0.22, (0.32, 0.035, 0.003, 1)), (0.55, (1.0, 0.23, 0.03, 1))):
            key = keys.new(at)
            key.color = colour
        power = tree.nodes.new("ShaderNodeMath")
        power.operation = "MULTIPLY"
        power.inputs[1].default_value = 9.0 if NAME == "flame" else 2.6
        tree.links.new(attribute.outputs["Fac"], ramp.inputs[0])
        tree.links.new(ramp.outputs[0], look.inputs["Emission Color"])
        tree.links.new(attribute.outputs["Fac"], power.inputs[0])
        if NAME == "burst":
            tree.links.new(rounded(tree, power.outputs[0]), look.inputs["Emission Strength"])
        else:
            # Its foot and its tip fade out: no slab below, no cut at the picture's edge.
            place = tree.nodes.new("ShaderNodeTexCoord")
            parts = tree.nodes.new("ShaderNodeSeparateXYZ")
            tree.links.new(place.outputs["Generated"], parts.inputs[0])
            strength = power
            for gone, whole in ((0.01, 0.2), (0.98, 0.7)):
                fade = tree.nodes.new("ShaderNodeMapRange")
                fade.interpolation_type = "SMOOTHSTEP"
                fade.inputs["From Min"].default_value = gone
                fade.inputs["From Max"].default_value = whole
                faded = tree.nodes.new("ShaderNodeMath")
                faded.operation = "MULTIPLY"
                tree.links.new(parts.outputs["Z"], fade.inputs["Value"])
                tree.links.new(fade.outputs[0], faded.inputs[0])
                tree.links.new(strength.outputs[0], faded.inputs[1])
                strength = faded
            tree.links.new(strength.outputs[0], look.inputs["Emission Strength"])
    thing.data.materials.append(material)


def camera(scene):
    data = bpy.data.cameras.new("Camera")
    data.type = "ORTHO"
    data.ortho_scale = max(WIDE, HIGH) * 0.98
    eye = bpy.data.objects.new("Camera", data)
    eye.location = (0, -6, HIGH / 2)
    eye.rotation_euler = (math.pi / 2, 0, 0)
    scene.collection.objects.link(eye)
    scene.camera = eye
    scene.world = scene.world or bpy.data.worlds.new("World")
    scene.world.use_nodes = True
    sky = node(scene.world.node_tree, "BACKGROUND")
    sky.inputs[0].default_value = (1, 1, 1, 1)
    sky.inputs[1].default_value = 0.55 if NAME == "smoke" else 0.0
    if NAME == "smoke":
        sun = bpy.data.lights.new("Sun", "SUN")
        sun.energy = 5.5
        lamp = bpy.data.objects.new("Sun", sun)
        lamp.rotation_euler = (math.radians(-32), math.radians(24), 0)
        scene.collection.objects.link(lamp)


def render(scene):
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 48
    scene.cycles.use_denoising = True
    scene.cycles.volume_bounces = 3
    scene.render.film_transparent = True
    scene.view_settings.view_transform = "Standard"
    # The box is as wide as its cell whatever its shape: a quad's sides differ too.
    scene.render.resolution_y = CELL
    scene.render.resolution_x = round(CELL * WIDE / HIGH)
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA" if NAME == "smoke" else "RGB"
    if NAME != "smoke":
        scene.render.film_transparent = False
    for index in range(FRAMES):
        scene.frame_set(LOOK["first"] + index * LOOK["stride"])
        scene.render.filepath = str(Path(OUT) / f"{NAME}_{index:04}.png")
        bpy.ops.render.render(write_still=True)


with tempfile.TemporaryDirectory(dir=OUT) as cache:
    scene = reset()
    thing = box(cache)
    source()
    volume(thing)
    camera(scene)
    bpy.context.view_layer.objects.active = thing
    thing.select_set(True)
    with bpy.context.temp_override(object=thing, active_object=thing, selected_objects=[thing]):
        bpy.ops.fluid.bake_all()
    render(scene)
