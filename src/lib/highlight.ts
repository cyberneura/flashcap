// Logic for the highlighter (a rectangle with a semi-transparent fill) (CYBERNEURA-DEV-1264)
//
// The highlighter is one ShapeType (`highlight`), and placing / moving / deleting it is shared with rectangles.
// This holds only the pure logic, so that the screen (ShapeOverlay) and the export (renderComposite) use the
// same answer. Written to need neither the DOM nor a canvas, and called directly from tests/highlight.test.mts.

import type { Shape, ShapeType } from "./types";

export const SHAPE_TYPES: readonly ShapeType[] = ["rect", "ellipse", "highlight", "spotlight"];

/** Default highlighter color (yellow) */
export const DEFAULT_HIGHLIGHT_COLOR = "#ffe600";

/**
 * Validates the kind read from the config file. config.json may be edited by hand, so
 * unknown values fall back to a rectangle (passing an unknown kind to rendering would produce a shape that draws nothing).
 */
export function parseShapeType(value: unknown): ShapeType {
  return SHAPE_TYPES.includes(value as ShapeType) ? (value as ShapeType) : "rect";
}

/**
 * A coarse brightness map of the image: the image shrunk to a `width` x `height` grid, with
 * `luma` holding each cell's luminance (0 = black, 1 = white) in row-major order.
 */
export interface LumaMap {
  width: number;
  height: number;
  /** Width and height of the original image (natural-resolution px). Used to map annotation coordinates onto the grid */
  imageWidth: number;
  imageHeight: number;
  luma: Float32Array;
}

/** Number of cells along the map's long side. The highlighter only needs "is this area bright or dark", so coarse is fine */
export const LUMA_MAP_MAX_SIDE = 256;

/** Decides the map's cell counts from the image dimensions (fits the long side to LUMA_MAP_MAX_SIDE; never enlarges) */
export function lumaMapSize(imageWidth: number, imageHeight: number): { width: number; height: number } {
  const ratio = Math.min(1, LUMA_MAP_MAX_SIDE / Math.max(imageWidth, imageHeight, 1));
  return {
    width: Math.max(1, Math.round(imageWidth * ratio)),
    height: Math.max(1, Math.round(imageHeight * ratio)),
  };
}

/** Builds the map from RGBA bytes (ImageData.data) */
export function lumaMapFromRgba(
  rgba: ArrayLike<number>,
  width: number,
  height: number,
  imageWidth: number,
  imageHeight: number,
): LumaMap {
  const luma = new Float32Array(width * height);
  for (let i = 0; i < luma.length; i++) {
    const o = i * 4;
    luma[i] = (0.2126 * rgba[o] + 0.7152 * rgba[o + 1] + 0.0722 * rgba[o + 2]) / 255;
  }
  return { width, height, imageWidth, imageHeight, luma };
}

/**
 * Average luminance over a rectangle (natural-resolution px). null for an area that does not overlap the image.
 * Any part sticking out of the image is averaged over the inside of the image only.
 */
export function averageLuma(
  map: LumaMap,
  rect: { x: number; y: number; width: number; height: number },
): number | null {
  if (map.imageWidth <= 0 || map.imageHeight <= 0) return null;
  const sx = map.width / map.imageWidth;
  const sy = map.height / map.imageHeight;
  const left = Math.max(0, Math.floor(rect.x * sx));
  const top = Math.max(0, Math.floor(rect.y * sy));
  const right = Math.min(map.width, Math.ceil((rect.x + rect.width) * sx));
  const bottom = Math.min(map.height, Math.ceil((rect.y + rect.height) * sy));
  if (right <= left || bottom <= top) return null;
  let sum = 0;
  for (let y = top; y < bottom; y++) {
    const row = y * map.width;
    for (let x = left; x < right; x++) sum += map.luma[row + x];
  }
  return sum / ((right - left) * (bottom - top));
}

/** Stop multiplying in areas darker than this */
export const DARK_LUMA_THRESHOLD = 0.35;
/** Opacity when laid over a dark area */
export const DARK_HIGHLIGHT_OPACITY = 0.4;

export interface HighlightPaint {
  /** `multiply` = multiply (the text below stays black). `normal` = normal semi-transparent compositing */
  blend: "multiply" | "normal";
  opacity: number;
}

/**
 * How the highlighter is blended.
 *
 * Bright backgrounds (black text on a white screen) use multiply: the background is tinted and the text stays black and readable.
 * On dark backgrounds (dark-mode screens) multiply only darkens the background further and shows no color, so
 * it switches to normal semi-transparent compositing. While there is no map yet (waiting for the image to decode) and
 * for areas that do not overlap the image, multiply is used.
 *
 * **Both the screen and the export go through this function.** If only one used a different logic, what you see and
 * the saved image would diverge.
 */
export function highlightPaint(
  map: LumaMap | null,
  rect: { x: number; y: number; width: number; height: number },
): HighlightPaint {
  const luma = map ? averageLuma(map, rect) : null;
  if (luma !== null && luma < DARK_LUMA_THRESHOLD) {
    return { blend: "normal", opacity: DARK_HIGHLIGHT_OPACITY };
  }
  return { blend: "multiply", opacity: 1 };
}

/**
 * Hit testing for the highlighter. Unlike a border-only rectangle it is a fill, so pressing anywhere inside hits it.
 * `margin` is the slack allowed outside the edge (natural-resolution px).
 */
export function hitsHighlight(
  shape: Pick<Shape, "x" | "y" | "width" | "height">,
  px: number,
  py: number,
  margin: number,
): boolean {
  return (
    px >= shape.x - margin &&
    px <= shape.x + shape.width + margin &&
    py >= shape.y - margin &&
    py <= shape.y + shape.height + margin
  );
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * Rounds a mask rectangle to integers with the same rounding the export (renderComposite) uses when drawing masks.
 * A collapsed mask (width or height of 0 or less) is null.
 */
export function roundedMaskRect(mask: Rect): Rect | null {
  const width = Math.round(mask.width);
  const height = Math.round(mask.height);
  if (width <= 0 || height <= 0) return null;
  return { x: Math.round(mask.x), y: Math.round(mask.y), width, height };
}

/**
 * Returns what remains of `rect` after cutting out `holes`, as a list of non-overlapping rectangles.
 * For each hole, every rectangle it overlaps is split into at most 4: a top band, a bottom band, a left and a right part.
 */
export function subtractRects(rect: Rect, holes: readonly Rect[]): Rect[] {
  let pieces: Rect[] = rect.width > 0 && rect.height > 0 ? [rect] : [];
  for (const hole of holes) {
    const next: Rect[] = [];
    for (const p of pieces) {
      const left = Math.max(p.x, hole.x);
      const top = Math.max(p.y, hole.y);
      const right = Math.min(p.x + p.width, hole.x + hole.width);
      const bottom = Math.min(p.y + p.height, hole.y + hole.height);
      if (right <= left || bottom <= top) {
        next.push(p);
        continue;
      }
      if (top > p.y) next.push({ x: p.x, y: p.y, width: p.width, height: top - p.y });
      if (bottom < p.y + p.height) {
        next.push({ x: p.x, y: bottom, width: p.width, height: p.y + p.height - bottom });
      }
      if (left > p.x) next.push({ x: p.x, y: top, width: left - p.x, height: bottom - top });
      if (right < p.x + p.width) {
        next.push({ x: right, y: top, width: p.x + p.width - right, height: bottom - top });
      }
    }
    pieces = next;
  }
  return pieces;
}

/**
 * The `clip-path` applied to the highlighter's div (cuts out mask areas). Coordinates have the highlighter's top-left as origin.
 * null if no mask overlaps it (no clip-path is set). A path with no area if it is entirely hidden.
 *
 * Masks "hide" things, so they win over the highlighter. The export cuts out the same rectangles with `clearRect`, so
 * the screen does not leave the highlighter under masks either (a blur mask blurs the picture below via backdrop-filter
 * as-is, so leaving it would mix the highlighter's color into the blur and diverge from the export).
 */
export function highlightClipPath(shape: Rect, masks: readonly Rect[]): string | null {
  const holes = masks.map(roundedMaskRect).filter((m): m is Rect => m !== null);
  const pieces = subtractRects(shape, holes);
  if (pieces.length === 1 && pieces[0] === shape) return null;
  // When entirely hidden. An empty path is ignored as an invalid value, and the whole thing would show without being cut out
  if (pieces.length === 0) return `path("M0 0Z")`;
  const path = pieces
    .map((p) => `M${p.x - shape.x} ${p.y - shape.y}h${p.width}v${p.height}h${-p.width}Z`)
    .join("");
  return `path("${path}")`;
}
