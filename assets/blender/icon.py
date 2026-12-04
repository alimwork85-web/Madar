# Builds Madar's app icon (assets/madar.svg) in 3D and renders it top-down as a transparent PNG.
# Run from anywhere: blender.exe -b --factory-startup -P assets/blender/icon.py
# Writes icon-layer.png next to this script; then run tools/make_icon.py (adds the shadow, writes the ico).
import argparse, math, os, sys
import bpy, bmesh

argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
ap = argparse.ArgumentParser()
ap.add_argument("--out", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "icon-layer.png"))
ap.add_argument("--size", type=int, default=1024)
args = ap.parse_args(argv)

# Same numbers as tools/make_icon.py, in the svg's 64-unit grid; 16 units = 1 Blender unit.
BLUE, WHITE, MINT = "#1F3FBF", "#FFFFFF", "#9BE8C9"
U = 1 / 16
OUTER, HUB, RAISED, CORNER, SPOKE, GAP = 25 * U, 10 * U, 27.5 * U, 15 * U, 30 * U, 4 * U
TOP = math.radians(90)  # the mint wedge is centered on the top
STEP = math.radians(45)


def lin(hex_):
    c = [int(hex_[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    return (*[x / 12.92 if x <= 0.04045 else ((x + 0.055) / 1.055) ** 2.4 for x in c], 1.0)


def material(name, hex_, rough):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    p = m.node_tree.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = lin(hex_)
    p.inputs["Roughness"].default_value = rough
    p.inputs["Specular IOR Level"].default_value = 0.1  # less grey sheen, truer colors
    return m


def solid(name, outline, z, depth, mat, bevel):
    """Flat polygon at height z, thickened downward by depth, with a soft bevel on its rims."""
    bm = bmesh.new()
    bm.faces.new([bm.verts.new((x, y, z)) for x, y in outline])
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    bm.free()
    ob = bpy.data.objects.new(name, me)
    bpy.context.collection.objects.link(ob)
    ob.data.materials.append(mat)
    so = ob.modifiers.new("solid", "SOLIDIFY")
    so.thickness, so.offset = depth, -1
    bev = ob.modifiers.new("bevel", "BEVEL")
    bev.width, bev.segments, bev.limit_method = bevel, 4, "ANGLE"
    return ob


def arc(r, a0, a1, steps, cx=0.0, cy=0.0):
    return [(cx + r * math.cos(a0 + (a1 - a0) * i / steps), cy + r * math.sin(a0 + (a1 - a0) * i / steps))
            for i in range(steps + 1)]


bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

# Blue rounded square: the plate everything sits on.
h, c = 2.0, 2.0 - CORNER
square = []
for cx, cy, a in ((c, c, 0), (-c, c, 90), (-c, -c, 180), (c, -c, 270)):
    square += arc(CORNER, math.radians(a), math.radians(a + 90), 16, cx, cy)
solid("plate", square, 0.0, 0.4, material("blue", BLUE, 0.4), 0.09)

# White disc, the raised mint wedge on top, and the blue hub.
disc = solid("disc", arc(OUTER, 0, 2 * math.pi, 128)[:-1], 0.10, 0.14, material("white", WHITE, 0.45), 0.035)
mint = solid("mint", [(0, 0)] + arc(RAISED, TOP - STEP / 2, TOP + STEP / 2, 32), 0.15, 0.19,
             material("mint", MINT, 0.4), 0.035)

# Eight blue spokes: cut as grooves through the disc and the wedge, so the blue plate shows between wedges.
bm = bmesh.new()
for k in range(8):
    a = TOP - STEP / 2 + k * STEP
    ux, uy, nx, ny = math.cos(a), math.sin(a), -math.sin(a) * GAP / 2, math.cos(a) * GAP / 2
    pts = [(ux * r + nx * s, uy * r + ny * s) for r, s in ((0, -1), (SPOKE, -1), (SPOKE, 1), (0, 1))]
    bot = [bm.verts.new((x, y, -0.2)) for x, y in pts]
    top = [bm.verts.new((x, y, 0.5)) for x, y in pts]
    bm.faces.new(bot[::-1])
    bm.faces.new(top)
    for i in range(4):
        bm.faces.new((bot[i], bot[(i + 1) % 4], top[(i + 1) % 4], top[i]))
bmesh.ops.recalc_face_normals(bm, faces=bm.faces)  # an inside-out cutter would remove everything
cut_me = bpy.data.meshes.new("spokes")
bm.to_mesh(cut_me)
bm.free()
cutter = bpy.data.objects.new("spokes", cut_me)
bpy.context.collection.objects.link(cutter)
cutter.hide_render = True
for ob in (disc, mint):
    bo = ob.modifiers.new("spokes", "BOOLEAN")
    bo.operation, bo.object = "DIFFERENCE", cutter
    bo.use_self = True  # the eight spoke boxes overlap at the center

hub = solid("hub", arc(HUB, 0, 2 * math.pi, 96)[:-1], 0.24, 0.26, material("hub", BLUE, 0.3), 0.07)

# Orthographic camera straight above, framing the square edge to edge, so the layout matches the svg.
cam_data = bpy.data.cameras.new("cam")
cam_data.type, cam_data.ortho_scale = "ORTHO", 2 * h
cam = bpy.data.objects.new("cam", cam_data)
cam.location = (0, 0, 10)
scene.collection.objects.link(cam)
scene.camera = cam

# Soft sun from the upper left casts the short shadows; an even world light keeps the colors true.
sun = bpy.data.lights.new("sun", "SUN")
sun.energy, sun.angle = 1.0, math.radians(12)
sun_ob = bpy.data.objects.new("sun", sun)
sun_ob.rotation_euler = (math.radians(30), 0, math.radians(-135))
scene.collection.objects.link(sun_ob)
world = bpy.data.worlds.new("world")
world.use_nodes = True
bg = world.node_tree.nodes["Background"]
bg.inputs["Color"].default_value = (1, 1, 1, 1)
bg.inputs["Strength"].default_value = 0.7
scene.world = world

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
