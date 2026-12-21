# Builds Madar's 8-slot wheel in 3D and renders it as a transparent PNG.
# Run from anywhere: blender.exe -b --factory-startup -P assets/blender/scene.py
# Writes layer.png next to this script; then run compose.py.
import argparse, math, os, sys
import bpy, bmesh

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument("--out", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "layer.png"))
ap.add_argument("--size", type=int, default=640)
args = ap.parse_args(argv)

# Rim colors of slots 1..8, taken from Madar's existing social preview.
RIMS = ["#D6D6DB", "#7CC4F0", "#FF9A6B", "#C7A6FF", "#F4C04E", "#7FDDB0", "#0A66C2", "#2F5D7C"]
BG = "#0F151C"


def lin(hex_, mix=1.0):
    """sRGB hex -> linear RGBA, optionally mixed toward the background."""
    def ch(h, i):
        return int(h[i:i + 2], 16) / 255
    c = [ch(hex_, i) * mix + ch(BG, i) * (1 - mix) for i in (1, 3, 5)]
    c = [x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c]
    return (*c, 1.0)


def material(name, hex_, mix=1.0, rough=0.35, emit=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    p = m.node_tree.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = lin(hex_, mix)
    p.inputs["Roughness"].default_value = rough
    if emit:
        p.inputs["Emission Color"].default_value = lin(hex_, mix)
        p.inputs["Emission Strength"].default_value = emit
    return m


def sector(name, r1, r2, a0, a1, depth, z, mat, steps=24):
    """Flat annular sector from angle a0 to a1, given thickness by Solidify + soft Bevel."""
    bm = bmesh.new()
    outer = [bm.verts.new((r2 * math.cos(a), r2 * math.sin(a), z))
             for a in (a0 + (a1 - a0) * i / steps for i in range(steps + 1))]
    inner = [bm.verts.new((r1 * math.cos(a), r1 * math.sin(a), z))
             for a in (a1 - (a1 - a0) * i / steps for i in range(steps + 1))]
    bm.faces.new(outer + inner)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    ob.data.materials.append(mat)
    ob.modifiers.new("solid", "SOLIDIFY").thickness = depth
    bev = ob.modifiers.new("bevel", "BEVEL")
    bev.width, bev.segments = 0.02, 3
    bev.limit_method = "ANGLE"
    return ob


# Empty scene.
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

# Wheel: 8 slots, slot 1 at the top, going clockwise like the 2D logo.
gap = math.radians(3.2)
span = 2 * math.pi / 8
for i, rim in enumerate(RIMS):
    mid = math.pi / 2 - i * span
    a0, a1 = mid + span / 2 - gap / 2, mid - span / 2 + gap / 2
    a0, a1 = min(a0, a1), max(a0, a1)
    sector(f"slot{i + 1}", 0.95, 2.05, a0, a1, 0.28, 0.0, material(f"fill{i + 1}", rim, 0.28, 0.5))
    sector(f"rim{i + 1}", 2.12, 2.42, a0, a1, 0.42, 0.0, material(f"rim{i + 1}", rim, 1.0, 0.3, 0.6))

# Center hub: the "pointer" sphere, slightly raised.
bpy.ops.mesh.primitive_uv_sphere_add(radius=0.78, location=(0, 0, 0.1), segments=64, ring_count=32)
hub = bpy.context.object
hub.scale.z = 0.45
bpy.ops.object.shade_smooth()
hub.data.materials.append(material("hub", "#7CC4F0", 1.0, 0.2, 0.15))

# Tilt the whole wheel toward the camera so the 3D depth shows.
bpy.ops.object.empty_add(location=(0, 0, 0))
pivot = bpy.context.object
for ob in scene.objects:
    if ob.type == "MESH":
        ob.parent = pivot
pivot.rotation_euler = (math.radians(28), math.radians(-14), 0)

# Camera straight above, framing the wheel.
cam_data = bpy.data.cameras.new("cam")
cam_data.lens = 60
cam = bpy.data.objects.new("cam", cam_data)
cam.location = (0, 0, 12.5)
scene.collection.objects.link(cam)
scene.camera = cam

# Lights: warm key from upper left, cool fill from the right.
for name, loc, energy, color in (("key", (-5, 4, 8), 1300, (1.0, 0.96, 0.9)),
                                 ("fill", (6, -3, 5), 450, (0.75, 0.85, 1.0))):
    ld = bpy.data.lights.new(name, "AREA")
    ld.energy, ld.color, ld.size = energy, color, 5
    lo = bpy.data.objects.new(name, ld)
    lo.location = loc
    lo.rotation_euler = (0, 0, 0)
    con = lo.constraints.new("TRACK_TO")
    con.target = pivot
    scene.collection.objects.link(lo)

world = bpy.data.worlds.new("world")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.25
scene.world = world

# Renderer: pick EEVEE by whatever id this Blender version uses.
engines = bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items.keys()
scene.render.engine = next(e for e in engines if "EEVEE" in e)
r = scene.render
r.resolution_x = r.resolution_y = args.size
r.film_transparent = True
r.image_settings.file_format = "PNG"
r.image_settings.color_mode = "RGBA"
scene.view_settings.view_transform = "Standard"
r.filepath = os.path.abspath(args.out)
bpy.ops.render.render(write_still=True)
print("RENDERED", r.engine, r.filepath)
