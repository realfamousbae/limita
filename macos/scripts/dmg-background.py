#!/usr/bin/env python3
"""Render the DMG background at 1× and 2×. Requires Pillow.

The arrow and Finder label plates use the same coordinates as make-dmg.sh.
"""
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT.parent / "assets" / "design" / "dmg-background-source.webp"
OUT = ROOT / "dmg"

WIDTH, HEIGHT = 660, 440
APP_X, APPS_X, ICON_Y = 180, 480, 210
LABEL_Y = 285
RENDER_SCALE = 4


def main():
    scale = RENDER_SCALE
    size = (WIDTH * scale, HEIGHT * scale)
    with Image.open(SOURCE) as source:
        image = source.convert("RGB").resize(size, Image.Resampling.LANCZOS)
    draw = ImageDraw.Draw(image)

    # Finder supplies the app icon, Applications alias and text.
    # A flat, light plate keeps the Finder labels legible against the graphite.
    for x in (APP_X, APPS_X):
        plate = tuple(value * scale for value in (x - 51, LABEL_Y - 10, x + 51, LABEL_Y + 10))
        draw.rounded_rectangle(plate, radius=4 * scale, fill="#C9CDD2")

    center = (APP_X + APPS_X) // 2
    start, end, y = (center - 30) * scale, (center + 30) * scale, ICON_Y * scale
    head = 10 * scale
    draw.line((start, y, end, y), fill="#858D96", width=2 * scale)
    draw.line(
        (end - head, y - head, end, y, end - head, y + head),
        fill="#858D96", width=2 * scale, joint="curve",
    )

    OUT.mkdir(exist_ok=True)
    for density, suffix in ((1, ""), (2, "@2x")):
        image.resize((WIDTH * density, HEIGHT * density), Image.Resampling.LANCZOS).save(
            OUT / f"background{suffix}.png"
        )


if __name__ == "__main__":
    main()
