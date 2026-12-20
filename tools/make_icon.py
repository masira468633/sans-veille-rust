"""Génère les PNG de l'icône (assets/icon-<taille>.png) pour l'icône de l'app.

Design : carré arrondi dégradé bleu (#3B82F6 -> #1D4ED8) + soleil blanc (rester éveillé).
Rendu en supersampling x4 puis réduction Lanczos pour un anticrénelage propre.
"""
import math
import os
from PIL import Image, ImageDraw

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
TOP = (59, 130, 246)     # #3B82F6
BOTTOM = (29, 78, 216)   # #1D4ED8
WHITE = (255, 255, 255, 255)

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "assets")
os.makedirs(OUT, exist_ok=True)


def make_icon(size: int) -> Image.Image:
    ss = 4
    big = max(256, size * ss)
    s = big

    # Dégradé vertical
    grad = Image.new("RGB", (1, s))
    for y in range(s):
        t = y / (s - 1)
        grad.putpixel((0, y), tuple(round(TOP[i] + (BOTTOM[i] - TOP[i]) * t) for i in range(3)))
    base = grad.resize((s, s), Image.NEAREST).convert("RGBA")

    # Masque carré arrondi
    mask = Image.new("L", (s, s), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, s - 1, s - 1], radius=round(0.23 * s), fill=255)

    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    img.paste(base, (0, 0), mask)

    draw = ImageDraw.Draw(img)
    cx = cy = s / 2.0

    # Coeur du soleil
    r_core = 0.150 * s
    draw.ellipse([cx - r_core, cy - r_core, cx + r_core, cy + r_core], fill=WHITE)

    # 8 rayons arrondis
    r1 = 0.250 * s
    r2 = 0.345 * s
    w = max(2, round(0.085 * s))
    hw = w / 2.0
    for k in range(8):
        a = math.radians(k * 45.0)
        x1, y1 = cx + r1 * math.cos(a), cy + r1 * math.sin(a)
        x2, y2 = cx + r2 * math.cos(a), cy + r2 * math.sin(a)
        draw.line([x1, y1, x2, y2], fill=WHITE, width=w)
        draw.ellipse([x1 - hw, y1 - hw, x1 + hw, y1 + hw], fill=WHITE)
        draw.ellipse([x2 - hw, y2 - hw, x2 + hw, y2 + hw], fill=WHITE)

    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    for size in SIZES:
        ic = make_icon(size)
        ic.save(os.path.join(OUT, f"icon-{size}.png"))
    print("icônes générées :", ", ".join(str(s) for s in SIZES))


if __name__ == "__main__":
    main()
