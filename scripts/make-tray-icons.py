#!/usr/bin/env python3
"""Draws the menu bar (tray) icon (standard library only).

    python3 scripts/make-tray-icons.py

The output is `src-tauri/icons/tray/menu-bar.png`: 36x36 RGBA, colored black, with the shape
expressed by alpha alone. It is used as a macOS template image (`icon_as_template(true)`),
so the OS handles switching between dark and light.

**It is 36px because the tray-icon crate sizes menu bar icons to 18pt high.**
On Retina 18pt = 36px, so it is shown at 1x with no blur from scaling down.

The glyph is the same line-drawn camera as the app icon (`src-tauri/icons/icon.png`).
In the menu bar, lines of uneven thickness stand out, so every line is drawn at the same thickness.

So that it can be regenerated without Pillow / ImageMagick / rsvg, the shapes are written as distance
functions and filled with 4x4 supersampling.
"""

from __future__ import annotations

import math
import struct
import zlib
from pathlib import Path

SIZE = 36
SUBSAMPLES = 4
OUT_DIR = Path(__file__).resolve().parent.parent / "src-tauri" / "icons" / "tray"


def capsule(ax: float, ay: float, bx: float, by: float, width: float):
    """Draws the segment (ax, ay)-(bx, by) with thickness width and round ends"""
    r = width / 2

    def inside(x: float, y: float) -> bool:
        dx, dy = bx - ax, by - ay
        length2 = dx * dx + dy * dy
        t = 0.0 if length2 == 0 else max(0.0, min(1.0, ((x - ax) * dx + (y - ay) * dy) / length2))
        px, py = ax + t * dx, ay + t * dy
        return math.hypot(x - px, y - py) <= r

    return inside


def circle(cx: float, cy: float, r: float):
    def inside(x: float, y: float) -> bool:
        return math.hypot(x - cx, y - cy) <= r

    return inside


LINE_WIDTH = 2.6


def rounded_rect_outline(x0: float, y0: float, x1: float, y1: float, radius: float, width: float):
    """Outline of a rounded rectangle (the inside is not filled)"""
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    hx, hy = (x1 - x0) / 2 - radius, (y1 - y0) / 2 - radius

    def inside(x: float, y: float) -> bool:
        qx, qy = abs(x - cx) - hx, abs(y - cy) - hy
        outside = math.hypot(max(qx, 0.0), max(qy, 0.0))
        distance = outside + min(max(qx, qy), 0.0) - radius
        return abs(distance) <= width / 2

    return inside


def ring(cx: float, cy: float, r: float, width: float):
    def inside(x: float, y: float) -> bool:
        return abs(math.hypot(x - cx, y - cy) - r) <= width / 2

    return inside


def camera():
    w = LINE_WIDTH
    return [
        # body
        rounded_rect_outline(3.5, 11.0, 32.5, 30.5, 4.5, w),
        # viewfinder bump on top
        capsule(12.0, 11.0, 14.5, 6.5, w),
        capsule(14.5, 6.5, 21.5, 6.5, w),
        capsule(21.5, 6.5, 24.0, 11.0, w),
        # lens
        ring(18.0, 20.5, 5.5, w),
        # flash
        circle(9.0, 16.0, 1.5),
    ]


def render(shapes) -> bytes:
    step = 1.0 / SUBSAMPLES
    offsets = [(i + 0.5) * step for i in range(SUBSAMPLES)]
    total = SUBSAMPLES * SUBSAMPLES
    rows = bytearray()
    for py in range(SIZE):
        rows.append(0)  # filter type None
        for px in range(SIZE):
            covered = 0
            for oy in offsets:
                for ox in offsets:
                    x, y = px + ox, py + oy
                    if any(shape(x, y) for shape in shapes):
                        covered += 1
            rows += bytes((0, 0, 0, round(255 * covered / total)))
    return bytes(rows)


def write_png(path: Path, raw_rows: bytes) -> None:
    def chunk(kind: bytes, data: bytes) -> bytes:
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw_rows, 9))
        + chunk(b"IEND", b"")
    )
    path.write_bytes(png)


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    out = OUT_DIR / "menu-bar.png"
    write_png(out, render(camera()))
    print(out)


if __name__ == "__main__":
    main()
