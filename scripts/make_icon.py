"""Generates the app icon (no external assets needed). Requires Pillow."""
from PIL import Image, ImageDraw, ImageFilter
import os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
S = 1024
OUT = os.path.join(ROOT, "src-tauri", "icons")
PUB = os.path.join(ROOT, "public")
os.makedirs(OUT, exist_ok=True)
os.makedirs(PUB, exist_ok=True)


def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))


def make_master():
    # Gradient background
    bg = Image.new("RGB", (S, S))
    px = bg.load()
    c1, c2, c3 = (17, 108, 210), (44, 92, 224), (104, 58, 232)
    for y in range(S):
        for x in range(S):
            t = (x + y) / (2 * (S - 1))
            col = lerp(c1, c2, t / 0.55) if t < 0.55 else lerp(c2, c3, (t - 0.55) / 0.45)
            px[x, y] = col
    # Soft highlight
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse((-260, -360, 760, 560), fill=(255, 255, 255, 46))
    glow = glow.filter(ImageFilter.GaussianBlur(60))
    bg = Image.alpha_composite(bg.convert("RGBA"), glow).convert("RGB")

    img = bg.convert("RGBA")
    d = ImageDraw.Draw(img)
    white = (255, 255, 255, 255)

    # Android head dome
    cx, cy, r = 512, 520, 292
    d.pieslice((cx - r, cy - r, cx + r, cy + r), 180, 360, fill=white)
    # Antennae
    for (x1, y1, x2, y2) in [(348, 305, 270, 185), (676, 305, 754, 185)]:
        d.line((x1, y1, x2, y2), fill=white, width=44)
        rr = 22
        d.ellipse((x2 - rr, y2 - rr, x2 + rr, y2 + rr), fill=white)
    # Eyes (cut-out look: paint with background-ish deep blue)
    eye = (26, 74, 198, 255)
    d.ellipse((cx - 138, cy - 138, cx - 62, cy - 62), fill=eye)
    d.ellipse((cx + 62, cy - 138, cx + 138, cy - 62), fill=eye)

    # Install badge: white circle with down arrow, overlapping bottom of head
    bx, by, br = 512, 730, 196
    d.ellipse((bx - br, by - br, bx + br, by + br), fill=white)
    # thin inner ring for definition
    d.ellipse((bx - br + 16, by - br + 16, bx + br - 16, by + br - 16), outline=(214, 226, 255, 255), width=8)
    blue = (15, 92, 196, 255)
    # arrow shaft
    d.rounded_rectangle((bx - 30, by - 104, bx + 30, by + 6), radius=14, fill=blue)
    # arrow head
    d.polygon([(bx - 92, by - 12), (bx + 92, by - 12), (bx, by + 92)], fill=blue)

    # Rounded mask
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, S - 1, S - 1), radius=232, fill=255)
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    out.paste(img, (0, 0), mask)
    return out


master = make_master()
master.resize((256, 256), Image.LANCZOS).save(os.path.join(OUT, "128x128@2x.png"))
master.resize((128, 128), Image.LANCZOS).save(os.path.join(OUT, "128x128.png"))
master.resize((32, 32), Image.LANCZOS).save(os.path.join(OUT, "32x32.png"))
master.resize((512, 512), Image.LANCZOS).save(os.path.join(PUB, "logo.png"))
master.save(
    os.path.join(OUT, "icon.ico"),
    format="ICO",
    sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
)
print("icons written to", OUT)
