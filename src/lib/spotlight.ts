// Logic for the spotlight (darkens the outside of the enclosed area) (CYBERNEURA-DEV-1322)
//
// The spotlight is one ShapeType (`spotlight`), and placing / moving / deleting it is shared with rectangles.
// It is drawn as a single layer that "covers the whole image in semi-transparent black and cuts out the spotlight rectangles";
// the calculation of the area to darken lives here so the screen (SpotlightLayer) and the export (renderComposite)
// use the same answer. Written to need neither the DOM nor a canvas, and called directly from tests/spotlight.test.mts.

import type { Shape } from "./types";
import { roundedMaskRect, subtractRects, type Rect } from "./highlight.ts";

/** Default darkness (opacity of the black laid over the outside) */
export const DEFAULT_SPOTLIGHT_DARKNESS = 0.5;

/** Darkness values selectable in the toolbar */
export const SPOTLIGHT_DARKNESS_OPTIONS: readonly number[] = [0.3, 0.5, 0.7, 0.85];

/**
 * Validates the darkness read from the config file. Only numbers greater than 0 and at most 1 pass; anything else falls back to the default
 * (with 0 nothing is visible when placed, and values above 1 have no meaning when drawing).
 */
export function parseSpotlightDarkness(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) && value > 0 && value <= 1
    ? value
    : DEFAULT_SPOTLIGHT_DARKNESS;
}

/**
 * Returns the area to darken as a list of non-overlapping rectangles with integer coordinates.
 *
 * It is what remains of the whole image after cutting out the spotlight rectangles (the union of the holes) and the mask rectangles.
 * - **Splitting into non-overlapping rectangles** avoids painting black twice where they overlap and making it darker.
 *   Cutting holes with clip-path evenodd would make the overlap of two overlapping holes dark again.
 * - **Rounding to integers** avoids fill seams (thin anti-aliasing lines) at the borders between
 *   adjacent rectangles. Masks use the same rounding as the export (`roundedMaskRect`).
 * - **Mask areas are not darkened** (masks take priority, as with the highlighter. A blur mask
 *   blurs the picture below via backdrop-filter, so mixing in a darkened picture would diverge from the export).
 *
 * Empty if there are no spotlights (nothing is darkened).
 */
export function spotlightDarkRects(
  imageWidth: number,
  imageHeight: number,
  shapes: readonly Pick<Shape, "type" | "x" | "y" | "width" | "height">[],
  masks: readonly Rect[],
): Rect[] {
  const spots = shapes
    .filter((s) => s.type === "spotlight")
    .map(roundedMaskRect)
    .filter((r): r is Rect => r !== null);
  if (spots.length === 0) return [];
  const holes = [...spots, ...masks.map(roundedMaskRect).filter((r): r is Rect => r !== null)];
  const full: Rect = { x: 0, y: 0, width: Math.round(imageWidth), height: Math.round(imageHeight) };
  return subtractRects(full, holes);
}

/**
 * The `clip-path` applied to the screen layer (a div the same size as the image). Keeps only the area to darken.
 * When everything is cut out, a path with no area (an empty path is ignored as an invalid value and the whole thing would be darkened).
 */
export function spotlightClipPath(rects: readonly Rect[]): string {
  if (rects.length === 0) return `path("M0 0Z")`;
  const path = rects.map((r) => `M${r.x} ${r.y}h${r.width}v${r.height}h${-r.width}Z`).join("");
  return `path("${path}")`;
}
