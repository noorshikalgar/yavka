"""Draws the PNG app icons from the Yavka mark (web/static/icon.svg).

Run: python scripts/make-icons.py   (needs Pillow). Writes web/static/icons/.
The mark: a ring open at the top left, a dot and a keyhole, amber on black.
"""

import math
from pathlib import Path

from PIL import Image, ImageDraw

BG = (12, 12, 12, 255)
AMBER = (215, 168, 93, 255)
OUT = Path(__file__).resolve().parent.parent / "web" / "static" / "icons"


def mark(size: int, scale: float, rounded: bool) -> Image.Image:
    """The mark on its background. `scale` is how much of the icon the 28-unit mark fills."""
    big = size * 4  # draw large, then shrink, for smooth edges
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    if rounded:
        d.rounded_rectangle([0, 0, big - 1, big - 1], radius=big * 6 / 28, fill=BG)
    else:
        d.rectangle([0, 0, big, big], fill=BG)
    u = big * scale / 28  # one unit of the 28x28 mark
    off = (big - 28 * u) / 2

    def p(x: float, y: float) -> tuple[float, float]:
        return (off + x * u, off + y * u)

    # Ring: centre (14, 14), radius 9.5, from the top clockwise to (4.75, 11.85).
    cx, cy, r = 14, 14, 9.5
    end = math.degrees(math.atan2(11.85 - cy, 4.75 - cx)) % 360
    w = 2 * u
    box = [p(cx - r, cy - r), p(cx + r, cy + r)]
    d.arc([box[0][0], box[0][1], box[1][0], box[1][1]], start=-90, end=end, fill=AMBER, width=round(w))
    # Round caps at both ends of the ring.
    for ang in (-90, end):
        x = cx + r * math.cos(math.radians(ang))
        y = cy + r * math.sin(math.radians(ang))
        (px, py) = p(x, y)
        # the arc stroke is drawn inside the box edge; shift the cap inward by half a stroke
        px -= math.cos(math.radians(ang)) * w / 2
        py -= math.sin(math.radians(ang)) * w / 2
        d.ellipse([px - w / 2, py - w / 2, px + w / 2, py + w / 2], fill=AMBER)
    # Keyhole: a dot and a trapezoid under it.
    (dx, dy) = p(14, 12.4)
    d.ellipse([dx - 2.3 * u, dy - 2.3 * u, dx + 2.3 * u, dy + 2.3 * u], fill=AMBER)
    d.polygon([p(12.75, 13.7), p(15.25, 13.7), p(16.15, 18.5), p(11.85, 18.5)], fill=AMBER)
    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    mark(192, 1.0, True).save(OUT / "icon-192.png")
    mark(512, 1.0, True).save(OUT / "icon-512.png")
    # Maskable: full-bleed background, mark inside the 80% safe zone.
    mark(512, 0.72, False).save(OUT / "maskable-512.png")
    # iOS rounds the corners itself.
    mark(180, 0.86, False).save(OUT / "apple-touch-icon.png")
    print("wrote", ", ".join(sorted(f.name for f in OUT.iterdir())))


if __name__ == "__main__":
    main()
