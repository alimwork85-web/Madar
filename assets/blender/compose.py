# Places Blender's transparent layer on a 1280x640 canvas and adds the Arabic text.
# Blender can't shape Arabic, so all text lives here.
from pathlib import Path

import arabic_reshaper
from bidi.algorithm import get_display
from PIL import Image, ImageDraw, ImageFont

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "social-preview-blender.png"
W, H = 1280, 640
BG = "#0F151C"
FONTS = "C:/Windows/Fonts/"
GRADIENT = ["#7CC4F0", "#FF9A6B", "#C7A6FF", "#F4C04E", "#7FDDB0"]


def ar(text):
    # shortcut: no raqm in this Pillow, so shape with arabic_reshaper + bidi; fine for short titles.
    return get_display(arabic_reshaper.reshape(text))


def gradient(w, h, colors):
    img = Image.new("RGB", (w, h))
    px = img.load()
    rgb = [tuple(int(c[i:i + 2], 16) for i in (1, 3, 5)) for c in colors]
    for x in range(w):
        t = x / max(w - 1, 1) * (len(rgb) - 1)
        i = min(int(t), len(rgb) - 2)
        f = t - i
        col = tuple(round(a + (b - a) * f) for a, b in zip(rgb[i], rgb[i + 1]))
        for y in range(h):
            px[x, y] = col
    return img


canvas = Image.new("RGB", (W, H), BG)

# Wheel: trim transparent margins, fit to 520px tall, put on the left.
layer = Image.open(HERE / "layer.png").convert("RGBA")
layer = layer.crop(layer.getbbox())
scale = 520 / layer.height
layer = layer.resize((round(layer.width * scale), 520), Image.LANCZOS)
canvas.paste(layer, (60, (H - layer.height) // 2), layer)

draw = ImageDraw.Draw(canvas)
right = W - 80  # Arabic text is right-aligned to this edge.

# Title "مدار" filled with Madar's slot colors through a text mask.
title_font = ImageFont.truetype(FONTS + "NotoKufiArabic-Bold.ttf", 150)
title = ar("مدار")
l, t, r, b = draw.textbbox((0, 0), title, font=title_font)
mask = Image.new("L", (r - l, b - t), 0)
ImageDraw.Draw(mask).text((-l, -t), title, font=title_font, fill=255)
fill = gradient(mask.width, mask.height, GRADIENT)
canvas.paste(fill, (right - mask.width, 175), mask)

sub_font = ImageFont.truetype(FONTS + "NotoKufiArabic-Regular.ttf", 40)
draw.text((right, 365), ar("ثمانية أماكن عند مؤشرك"), font=sub_font, fill="#FBEDE6", anchor="ra")

meta_font = ImageFont.truetype(FONTS + "segoeuib.ttf", 24)
draw.text((right, 440), "Windows 11. Developer: Ali Alhumedi", font=meta_font, fill="#D6D6DB", anchor="ra")

canvas.save(OUT)
assert Image.open(OUT).size == (W, H)
print("saved", OUT)
