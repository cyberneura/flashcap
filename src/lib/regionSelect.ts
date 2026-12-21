// Geometry for the Windows capture region selection (src/routes/capture-region/+page.svelte).
// Written to need neither the DOM nor a mouse, so it can be called directly from tests/region-select.test.mts.

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** If the pointer moved less than this between press and release, it was a click rather than drawing a region */
export const CLICK_SLOP = 2;

function clamp(v: number, min: number, max: number): number {
  return Math.min(Math.max(v, min), max);
}

/**
 * Builds a rectangle from the drag's start point and current point (width and height are positive whichever way it is drawn).
 * A pointer that leaves the screen (overlay) is clamped to the edge.
 */
export function dragRect(
  ax: number,
  ay: number,
  bx: number,
  by: number,
  viewWidth: number,
  viewHeight: number,
): Rect {
  const x1 = clamp(Math.min(ax, bx), 0, viewWidth);
  const y1 = clamp(Math.min(ay, by), 0, viewHeight);
  const x2 = clamp(Math.max(ax, bx), 0, viewWidth);
  const y2 = clamp(Math.max(ay, by), 0, viewHeight);
  return { x: x1, y: y1, width: x2 - x1, height: y2 - y1 };
}

/** Whether it moved enough to count as drawing a region (CLICK_SLOP or more on either axis) */
export function isDrag(ax: number, ay: number, bx: number, by: number): boolean {
  return Math.abs(bx - ax) >= CLICK_SLOP || Math.abs(by - ay) >= CLICK_SLOP;
}

/**
 * Converts a rectangle on the screen (CSS px) into pixels of the captured image.
 *
 * The overlay shows the captured image stretched to fill the window, so
 * the scale per axis is "image size / displayed size". On a high-DPI monitor one CSS px
 * covers several image pixels, so fractions are rounded outward so the chosen region is not cut short.
 * Anything sticking out of the image is trimmed. Rust (crop_bounds in region_capture.rs) does the same rounding
 * again, so rounding here is to make the displayed size (width x height) match.
 */
export function toImageRect(
  rect: Rect,
  viewWidth: number,
  viewHeight: number,
  imageWidth: number,
  imageHeight: number,
): Rect {
  if (viewWidth <= 0 || viewHeight <= 0) {
    return { x: 0, y: 0, width: 0, height: 0 };
  }
  const sx = imageWidth / viewWidth;
  const sy = imageHeight / viewHeight;
  const left = clamp(Math.floor(rect.x * sx), 0, imageWidth);
  const top = clamp(Math.floor(rect.y * sy), 0, imageHeight);
  const right = clamp(Math.ceil((rect.x + rect.width) * sx), 0, imageWidth);
  const bottom = clamp(Math.ceil((rect.y + rect.height) * sy), 0, imageHeight);
  return { x: left, y: top, width: right - left, height: bottom - top };
}
