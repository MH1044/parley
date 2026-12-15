"""Parley's icon: a green rounded square, a cream speech bubble with a green "á", and a quill.

Usage: python scripts/make-icon.py
Writes app/src-tauri/icons/ (32x32.png, 128x128.png, icon.png at 512, icon.ico, and icon-1024.png
for store and listing pages). Needs Pillow and a bold serif font (Georgia, Times or DejaVu Serif).
"""
import math
import sys
from PIL import Image, ImageDraw, ImageFilter, ImageFont

S = 2048  # drawn large, scaled down for smooth edges
OUT = sys.argv[1] if len(sys.argv) > 1 else None

img = Image.new('RGBA', (S, S), (0, 0, 0, 0))

# Background: rounded square with a vertical green gradient.
top, bottom = (46, 160, 103), (16, 96, 62)
grad = Image.new('RGBA', (S, S))
gd = ImageDraw.Draw(grad)
for y in range(S):
    t = y / (S - 1)
    gd.line([(0, y), (S, y)], fill=tuple(int(top[i] + (bottom[i] - top[i]) * t) for i in range(3)) + (255,))
mask = Image.new('L', (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=int(S * 0.22), fill=255)
img.paste(grad, (0, 0), mask)

cream = (250, 245, 232, 255)
green = (22, 110, 70, 255)
dark = (12, 70, 44, 255)

# Speech bubble (left, upper middle) with a tail at the bottom left.
layer = Image.new('RGBA', (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(layer)
bx0, by0, bx1, by1 = int(S * 0.13), int(S * 0.17), int(S * 0.66), int(S * 0.60)
d.rounded_rectangle([bx0, by0, bx1, by1], radius=int(S * 0.11), fill=cream)
d.polygon([(int(S * 0.23), by1 - 10), (int(S * 0.35), by1 - 10), (int(S * 0.19), int(S * 0.70))], fill=cream)

# "á" in the bubble.
font = None
for name in ['C:/Windows/Fonts/georgiab.ttf', 'C:/Windows/Fonts/timesbd.ttf',
             '/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf', '/Library/Fonts/Georgia Bold.ttf']:
    try:
        font = ImageFont.truetype(name, int(S * 0.36))
        break
    except OSError:
        pass
text = 'á'
box = d.textbbox((0, 0), text, font=font)
tw, th = box[2] - box[0], box[3] - box[1]
cx, cy = (bx0 + bx1) / 2, (by0 + by1) / 2
d.text((cx - tw / 2 - box[0], cy - th / 2 - box[1] - S * 0.005), text, font=font, fill=green)

# Soft shadow under the bubble.
shadow = Image.new('RGBA', (S, S), (0, 0, 0, 0))
shadow.paste((0, 40, 20, 90), (0, 0), layer.split()[3])
shadow = shadow.filter(ImageFilter.GaussianBlur(S * 0.012))
img.alpha_composite(shadow, (int(S * 0.008), int(S * 0.016)))
img.alpha_composite(layer)

# Quill: a feather along a diagonal from the lower right nib up to the top right.
q = Image.new('RGBA', (S, S), (0, 0, 0, 0))
qd = ImageDraw.Draw(q)
nib = (S * 0.50, S * 0.88)      # writing tip
tip = (S * 0.90, S * 0.12)      # top of the feather
ang = math.atan2(tip[1] - nib[1], tip[0] - nib[0])
L = math.dist(nib, tip)
ux, uy = math.cos(ang), math.sin(ang)       # along the shaft
px, py = -uy, ux                            # across it

def at(s, w):
    """Point s along the shaft (0 nib, 1 top), w across it (in pixels)."""
    return (nib[0] + ux * L * s + px * w, nib[1] + uy * L * s + py * w)

# Vane: a leaf shape, wider on one side, from 0.22 to 1.0 of the shaft.
pts_a, pts_b = [], []
for i in range(41):
    s = 0.22 + 0.78 * i / 40
    k = math.sin(math.pi * (s - 0.22) / 0.78) ** 0.8
    pts_a.append(at(s, S * 0.115 * k))
    pts_b.append(at(s, -S * 0.07 * k))
qd.polygon(pts_a + pts_b[::-1], fill=cream)
# Barb notches: thin green cuts that stay inside the vane.
def width(s, side):
    k = math.sin(math.pi * (s - 0.22) / 0.78) ** 0.8 if 0.22 <= s <= 1 else 0
    return (S * 0.115 if side > 0 else S * 0.07) * k
for s0, side in [(0.42, 1), (0.58, 1), (0.74, 1)]:
    s1 = s0 + 0.07
    qd.line([at(s0, 0), at(s1, side * width(s1, side) * 0.82)], fill=(46, 140, 92, 255), width=int(S * 0.011))
# Shaft.
qd.line([at(0.08, 0), at(0.98, 0)], fill=dark, width=int(S * 0.018))
# Nib: a dark tapered point.
qd.polygon([at(0.0, 0), at(0.09, S * 0.020), at(0.15, S * 0.012), at(0.15, -S * 0.012), at(0.09, -S * 0.020)], fill=dark)
qd.line([at(0.01, 0), at(0.07, 0)], fill=cream, width=int(S * 0.004))
qshadow = Image.new('RGBA', (S, S), (0, 0, 0, 0))
qshadow.paste((0, 40, 20, 110), (0, 0), q.split()[3])
qshadow = qshadow.filter(ImageFilter.GaussianBlur(S * 0.012))
img.alpha_composite(qshadow, (int(S * 0.01), int(S * 0.018)))
img.alpha_composite(q)

# Keep everything inside the rounded square.
clip = Image.new('RGBA', (S, S), (0, 0, 0, 0))
clip.paste(img, (0, 0), mask)
big = clip.resize((1024, 1024), Image.LANCZOS)
if OUT:
    big.save(OUT)
else:
    import os
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'app', 'src-tauri', 'icons')
    big.save(os.path.join(here, 'icon-1024.png'))
    big.resize((512, 512), Image.LANCZOS).save(os.path.join(here, 'icon.png'))
    big.resize((128, 128), Image.LANCZOS).save(os.path.join(here, '128x128.png'))
    big.resize((32, 32), Image.LANCZOS).save(os.path.join(here, '32x32.png'))
    big.save(os.path.join(here, 'icon.ico'), sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
    print('wrote', os.path.normpath(here))
