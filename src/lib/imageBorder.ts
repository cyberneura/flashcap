// A thin border along the edge of the whole image (CYBERNEURA-DEV-1662), so that a white screenshot
// does not run into a white page. Drawn inside the image: its size never changes.
// Pure parts, called directly from tests/image-border.test.mts.

import { roundedMaskRect, subtractRects } from "./highlight.ts";
import type { MaskRect } from "./types.ts";

/** Config key: `{ color }`, the color of the next border */
export const IMAGE_BORDER_KEY = "image_border";
/** Config key (bool, missing = OFF): captures and pasted images start with a border. Preferences writes it, `auto_copy.rs` reads it too */
export const IMAGE_BORDER_ALWAYS_KEY = "image_border_always";

export const DEFAULT_IMAGE_BORDER_COLOR = "#CCCCCC";
/** Image px, multiplied by annotationScale (2 for Retina captures) */
export const IMAGE_BORDER_WIDTH = 1;

export interface ImageBorder {
  color: string;
}

/** The color if it is one the color picker can hold (`#rrggbb`), otherwise null */
export function parseImageBorderColor(value: unknown): string | null {
  return typeof value === "string" && /^#[0-9a-f]{6}$/i.test(value) ? value : null;
}

/** A border read back from an editable project. undefined = not a border (the project is not trusted then) */
export function parseImageBorder(value: unknown): ImageBorder | null | undefined {
  if (value === undefined) return null;
  if (typeof value !== "object" || value === null) return undefined;
  const color = parseImageBorderColor((value as { color?: unknown }).color);
  return color ? { color } : undefined;
}

interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** The border without the mask areas: a blur mask samples what is below it (backdrop-filter), so nothing may be drawn there */
export function borderRectsOffMasks(border: readonly Rect[], masks: readonly Pick<MaskRect, "x" | "y" | "width" | "height">[]): Rect[] {
  const holes = masks.map(roundedMaskRect).filter((m): m is Rect => m !== null);
  return border.flatMap((r) => subtractRects(r, holes));
}

/** The parts of the border that lie on a mask, with the same rounding as the masks are drawn */
export function borderRectsOnMasks(border: readonly Rect[], masks: readonly Pick<MaskRect, "x" | "y" | "width" | "height">[]): Rect[] {
  const parts: Rect[] = [];
  for (const mask of masks) {
    const m = roundedMaskRect(mask);
    if (!m) continue;
    for (const r of border) {
      const x = Math.max(r.x, m.x);
      const y = Math.max(r.y, m.y);
      const width = Math.min(r.x + r.width, m.x + m.width) - x;
      const height = Math.min(r.y + r.height, m.y + m.height) - y;
      if (width > 0 && height > 0) parts.push({ x, y, width, height });
    }
  }
  return parts;
}

/** The four sides, without overlap. The screen (ImageBorderLayer) and the export (renderComposite) fill the same rectangles */
export function imageBorderRects(
  width: number,
  height: number,
  annotationScale: number,
): Rect[] {
  if (width <= 0 || height <= 0) return [];
  const t = IMAGE_BORDER_WIDTH * annotationScale;
  // An image thinner than two borders is covered completely
  if (width <= t * 2 || height <= t * 2) return [{ x: 0, y: 0, width, height }];
  return [
    { x: 0, y: 0, width, height: t },
    { x: 0, y: height - t, width, height: t },
    { x: 0, y: t, width: t, height: height - t * 2 },
    { x: width - t, y: t, width: t, height: height - t * 2 },
  ];
}
