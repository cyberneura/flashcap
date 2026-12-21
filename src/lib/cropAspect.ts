import type { CropRect } from "./types";

/**
 * Minimum size of the crop frame (natural-resolution pixels).
 * With a fixed aspect ratio only one axis never shrinks on its own, so neither axis may go below this.
 */
export const MIN_CROP_SIZE = 8;

export interface Size {
  width: number;
  height: number;
}

/** Selectable aspect ratios. The value is width / height */
export const ASPECT_SQUARE = 1;
export const ASPECT_WIDESCREEN = 16 / 9;

/**
 * Returns dimensions that keep the aspect ratio, fitted to the **larger** of w / h.
 *
 * Fitting to the smaller one (contain) makes the frame shrink and stop following when the pointer moves
 * away from the diagonal. Fitting to the larger one keeps at least one axis up with the pointer.
 */
function coverAspect(width: number, height: number, aspect: number): Size {
  const w = Math.max(width, 0);
  const h = Math.max(height, 0);
  if (w <= 0 && h <= 0) return { width: 0, height: 0 };
  if (w / aspect >= h) return { width: w, height: w / aspect };
  return { width: h * aspect, height: h };
}

/**
 * Room at or below this is treated as "none".
 * The dimensions returned by largestAspectRect carry rounding errors (a 1600px width at 16:9
 * becoming 1599.9999999999998, etc.), so an exact comparison with 0 would miss them.
 */
const ROOM_EPSILON = 1e-6;

/** Fits into maxW × maxH while keeping the aspect ratio (does nothing if it already fits) */
function fitWithin(size: Size, maxW: number, maxH: number): Size {
  if (size.width <= 0 || size.height <= 0) return size;
  // Do not make the dimensions negative even if given negative room
  const k = Math.min(1, Math.max(0, maxW) / size.width, Math.max(0, maxH) / size.height);
  return { width: size.width * k, height: size.height * k };
}

/**
 * Decides the direction to extend along one axis.
 *
 * Simply following the pointer's direction means that **when the grabbed corner sits on the image boundary, the room in that direction
 * is 0 and the frame collapses to 0** (the ratio becomes NaN, and the restore on mouseup exists only on the draw path,
 * so it does not come back). Dragging outside the image clamps the pointer to the boundary so it equals the anchor,
 * so this is hit routinely. A direction with no room is not chosen.
 */
function chooseDirection(
  anchor: number,
  pointer: number,
  limit: number
): { forward: boolean; room: number } {
  const forwardRoom = limit - anchor;
  const backwardRoom = anchor;
  let forward = pointer >= anchor;
  if ((forward ? forwardRoom : backwardRoom) <= ROOM_EPSILON) forward = !forward;
  return { forward, room: Math.max(0, forward ? forwardRoom : backwardRoom) };
}

/**
 * Expands to the minimum size while keeping the aspect ratio, then fits into maxW × maxH.
 *
 * **Fitting comes last.** If the image is too small to hold even a minimum-size frame,
 * prioritizing expansion would make the frame stick out of the image. If it does not fit, compromise within what fits.
 *
 * **If there is no room at all (maxW / maxH is 0), returning 0 is the only option.** The proper fix is for the caller
 * not to choose that direction (chooseDirection). This is the last line of defense, and
 * not adopting a 0 result as the frame is CropOverlay's responsibility.
 */
function atLeastMin(size: Size, aspect: number, maxW: number, maxH: number): Size {
  const base =
    size.width > 0 && size.height > 0
      ? size
      : coverAspect(MIN_CROP_SIZE, MIN_CROP_SIZE, aspect);
  const k = Math.max(1, MIN_CROP_SIZE / base.width, MIN_CROP_SIZE / base.height);
  return fitWithin({ width: base.width * k, height: base.height * k }, maxW, maxH);
}

/** The largest frame of that aspect ratio that fits the whole image (centered) */
export function largestAspectRect(aspect: number, bounds: Size): CropRect {
  const size = fitWithin(
    coverAspect(bounds.width, bounds.height, aspect),
    bounds.width,
    bounds.height
  );
  return {
    x: (bounds.width - size.width) / 2,
    y: (bounds.height - size.height) / 2,
    width: size.width,
    height: size.height,
  };
}

/**
 * Refits an existing frame to an aspect ratio (keeping the center).
 *
 * Called the moment an aspect ratio button is pressed. A similar area feels more natural, so it fits to the
 * **smaller** axis rather than the larger — fitting to the larger one would make the frame stick out of the image,
 * shrink anyway to fit, and shift the center as well.
 */
export function refitToAspect(rect: CropRect, aspect: number, bounds: Size): CropRect {
  const centerX = rect.x + rect.width / 2;
  const centerY = rect.y + rect.height / 2;

  const byWidth = { width: rect.width, height: rect.width / aspect };
  const byHeight = { width: rect.height * aspect, height: rect.height };
  const contained = byWidth.height <= rect.height ? byWidth : byHeight;

  const size = atLeastMin(
    fitWithin(contained, bounds.width, bounds.height),
    aspect,
    bounds.width,
    bounds.height
  );
  return {
    x: clamp(centerX - size.width / 2, 0, bounds.width - size.width),
    y: clamp(centerY - size.height / 2, 0, bounds.height - size.height),
    width: size.width,
    height: size.height,
  };
}

/**
 * Builds a frame with the aspect ratio from a fixed corner (anchor) toward the pointer.
 *
 * Both redrawing the region (anchor = drag start point) and resizing by a corner handle
 * (anchor = the opposite corner) are expressed with this one function. The anchor does not move, so
 * the anchor side does not shrink when fitting into the image either.
 *
 * **When the pointer crosses the anchor, the frame flips to the opposite side.** This is required for redrawing
 * (you must be able to draw toward the top-left). For corner handle resizing this differs from free mode stopping at MIN_SIZE,
 * but even when flipped the anchor stays a corner and moving the pointer back
 * restores it, so we judged it not worth giving up the shared code to make them consistent.
 * **Edge handles (aspectRectFromEdge) do not flip** — they are not shared with redrawing, and
 * flipping would only make the frame grow opposite to the pointer, gaining nothing.
 */
export function aspectRectFromCorner(
  anchor: { x: number; y: number },
  pointer: { x: number; y: number },
  aspect: number,
  bounds: Size
): CropRect {
  // Room to extend from the anchor. Shrink with the aspect ratio so as not to exceed it
  const horizontal = chooseDirection(anchor.x, pointer.x, bounds.width);
  const vertical = chooseDirection(anchor.y, pointer.y, bounds.height);
  const towardRight = horizontal.forward;
  const towardBottom = vertical.forward;
  const availableW = horizontal.room;
  const availableH = vertical.room;

  const wanted = coverAspect(
    Math.abs(pointer.x - anchor.x),
    Math.abs(pointer.y - anchor.y),
    aspect
  );
  const size = atLeastMin(
    fitWithin(wanted, availableW, availableH),
    aspect,
    availableW,
    availableH
  );

  return {
    x: towardRight ? anchor.x : anchor.x - size.width,
    y: towardBottom ? anchor.y : anchor.y - size.height,
    width: size.width,
    height: size.height,
  };
}

/**
 * Edge handle resizing. Only the axis of the moved edge is decided by the pointer; the other comes from the aspect ratio.
 *
 * **The derived side keeps the frame's center while there is room, and slides when it hits the image edge.**
 * When dragging the right edge the height is derived from the width, but there is no way to decide whether to extend up or down,
 * so by default it keeps the center and extends symmetrically.
 *
 * However, **keeping the center must not be a constraint.** If "the range that can extend while keeping the center"
 * (= twice the distance from the center to the nearer edge) were the upper limit, then when the frame touches the image edge
 * that limit equals the current height and **the handle is completely dead** (however far you drag, the dimensions
 * are rounded back to the original). Moving the frame to the top edge always triggers this, so it is not an unusual situation.
 * The upper limit is the image itself, and whatever does not fit is absorbed by shifting the position.
 */
export function aspectRectFromEdge(
  orig: CropRect,
  handle: string,
  pointer: { x: number; y: number },
  aspect: number,
  bounds: Size
): CropRect {
  const horizontal = handle === "e" || handle === "w";

  if (horizontal) {
    const fixedX = handle === "e" ? orig.x : orig.x + orig.width;
    const centerY = orig.y + orig.height / 2;
    const availableW = handle === "e" ? bounds.width - fixedX : fixedX;

    // Anything beyond the fixed edge is clamped to 0. Taking abs would make the frame **start growing opposite to the pointer**
    // the moment it overshoots (free mode stops at MIN_SIZE, so the behavior would also diverge)
    const wantedW = Math.max(0, handle === "e" ? pointer.x - fixedX : fixedX - pointer.x);
    const size = atLeastMin(
      fitWithin({ width: wantedW, height: wantedW / aspect }, availableW, bounds.height),
      aspect,
      availableW,
      bounds.height
    );
    return {
      x: handle === "e" ? fixedX : fixedX - size.width,
      y: clamp(centerY - size.height / 2, 0, bounds.height - size.height),
      width: size.width,
      height: size.height,
    };
  }

  const fixedY = handle === "s" ? orig.y : orig.y + orig.height;
  const centerX = orig.x + orig.width / 2;
  const availableH = handle === "s" ? bounds.height - fixedY : fixedY;

  const wantedH = Math.max(0, handle === "s" ? pointer.y - fixedY : fixedY - pointer.y);
  const size = atLeastMin(
    fitWithin({ width: wantedH * aspect, height: wantedH }, bounds.width, availableH),
    aspect,
    bounds.width,
    availableH
  );
  return {
    x: clamp(centerX - size.width / 2, 0, bounds.width - size.width),
    y: handle === "s" ? fixedY : fixedY - size.height,
    width: size.width,
    height: size.height,
  };
}

function clamp(v: number, lo: number, hi: number): number {
  // In the degenerate case where the frame is larger than the image, lo > hi is possible. Then take lo (= the 0 side)
  return Math.min(Math.max(v, lo), Math.max(lo, hi));
}
