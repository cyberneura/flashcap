#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=10"]
# ///
"""Builds the Windows app icon (`src-tauri/icons/icon.ico`).

    uv run scripts/make-windows-icon.py

The master (`src-tauri/icons/icon.png`) is for macOS and has a transparent margin of about 10%
around the rounded plate. The macOS Dock matches other apps' sizes including that margin, but
the Windows taskbar expects the image to fill the whole area, so using it as is makes it look a size
smaller (CYBERNEURA-DEV-885).

So this crops just the opaque area of the master (= the rounded plate) and writes an ico of
16 / 24 / 32 / 48 / 64 / 256 with no margin, built the same way as a favicon.
It does not touch the icns (macOS).

**Do not regenerate the ico with `pnpm exec tauri icon src-tauri/icons/icon.png`.**
It builds from the master with the margin, so the icon goes back to being small.
"""

from __future__ import annotations

from pathlib import Path

from PIL import Image

ICONS = Path(__file__).resolve().parent.parent / "src-tauri" / "icons"
MASTER = ICONS / "icon.png"
OUT = ICONS / "icon.ico"

# The same set of sizes as the ico tauri icon used to make
SIZES = [16, 24, 32, 48, 64, 256]


def main() -> None:
    master = Image.open(MASTER).convert("RGBA")
    bbox = master.getchannel("A").getbbox()
    if bbox is None:
        raise SystemExit(f"{MASTER} is fully transparent")
    left, top, right, bottom = bbox
    if right - left != bottom - top:
        raise SystemExit(f"opaque area of {MASTER} is not square: {bbox}")

    plate = master.crop(bbox)
    frames = [plate.resize((s, s), Image.Resampling.LANCZOS) for s in SIZES]
    # Save with the largest frame as the base and pass the rest via append_images
    # (Pillow uses the provided frames that match sizes as they are)
    frames[-1].save(
        OUT,
        format="ICO",
        sizes=[(s, s) for s in SIZES],
        append_images=frames[:-1],
    )

    written = Image.open(OUT)
    got = sorted(written.info["sizes"])
    want = sorted((s, s) for s in SIZES)
    if got != want:
        raise SystemExit(f"{OUT} has sizes {got}, expected {want}")
    print(f"cropped {MASTER.name} to {bbox} ({right - left}px) -> {OUT} {SIZES}")


if __name__ == "__main__":
    main()
