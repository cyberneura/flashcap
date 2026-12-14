// View zoom of the editor (CYBERNEURA-DEV-1542): how large the image is shown, nothing more.
// Annotations are stored in image pixels and the overlays convert pointer positions with the
// scale they are given, so the saved / copied image never depends on anything in this file.

/** The smallest and largest scale the view can be set to (CSS px per image px). */
export const ZOOM_MIN = 0.1;
export const ZOOM_MAX = 8;

/** The stops of zoom in / zoom out (⌘+ / ⌘-). */
export const ZOOM_STEPS = [0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1, 1.5, 2, 3, 4, 6, 8] as const;

// Two scales closer than this are the same stop (the fit scale is an arbitrary fraction)
const EPSILON = 1e-6;

/**
 * The scale that fits the image into the viewport without enlarging it: the view when the user has
 * not zoomed. Small images stay at 100%.
 */
export function fitScale(
  naturalWidth: number,
  naturalHeight: number,
  viewportWidth: number,
  viewportHeight: number,
): number {
  if (!(naturalWidth > 0 && naturalHeight > 0 && viewportWidth > 0 && viewportHeight > 0)) return 1;
  return Math.min(viewportWidth / naturalWidth, viewportHeight / naturalHeight, 1);
}

/**
 * `floor` is the fit scale when that is below `ZOOM_MIN` (a huge image in a small window): zooming
 * out must be able to come back to what "fit" shows, never stop above it.
 */
export function clampZoom(scale: number, floor: number = ZOOM_MIN): number {
  if (!Number.isFinite(scale)) return 1;
  const min = floor > 0 && floor < ZOOM_MIN ? floor : ZOOM_MIN;
  return Math.min(ZOOM_MAX, Math.max(min, scale));
}

/**
 * The next stop above (`in`) or below (`out`) the current scale. Stays put at either end; the lower
 * end is `floor` when that is below the smallest stop (see `clampZoom`), so zooming out from 10%
 * reaches a 5% fit again.
 */
export function stepZoom(current: number, direction: "in" | "out", floor: number = ZOOM_MIN): number {
  if (direction === "in") {
    const next = ZOOM_STEPS.find((s) => s > current + EPSILON);
    return next ?? Math.max(current, ZOOM_MAX);
  }
  const min = clampZoom(0, floor);
  if (current <= min + EPSILON) return current;
  const below = ZOOM_STEPS.filter((s) => s < current - EPSILON && s > min);
  return below.length > 0 ? below[below.length - 1] : min;
}

// One wheel notch (deltaY 100) is about 22%; trackpads send many small deltas
const WHEEL_SENSITIVITY = 0.002;
// A single event never jumps further than this (a line / page delta mode can be huge)
const MAX_WHEEL_DELTA = 250;

/** The scale after a ⌘ / Ctrl + wheel event. Scrolling up (negative deltaY) zooms in. */
export function wheelZoom(current: number, deltaY: number, floor: number = ZOOM_MIN): number {
  if (!Number.isFinite(deltaY) || deltaY === 0) return clampZoom(current, floor);
  const delta = Math.max(-MAX_WHEEL_DELTA, Math.min(MAX_WHEEL_DELTA, deltaY));
  return clampZoom(current * Math.exp(-delta * WHEEL_SENSITIVITY), floor);
}

/** "50%" / "200%". */
export function zoomLabel(scale: number): string {
  return `${Math.round(scale * 100)}%`;
}

/**
 * How far to scroll so that the image point under the pointer stays under it after the scale
 * changes. `imageStart` is where the image's left (or top) edge is on screen after the change,
 * `imageCoord` the point in image pixels, `pointer` the pointer's screen coordinate.
 */
export function anchorScrollDelta(
  imageStart: number,
  imageCoord: number,
  newScale: number,
  pointer: number,
): number {
  return imageStart + imageCoord * newScale - pointer;
}

export type ZoomAction = "in" | "out" | "fit" | "actual";

export interface ZoomKeyEvent {
  key: string;
  /** ⌘ on macOS, Ctrl on Windows. */
  mod: boolean;
  alt: boolean;
}

/**
 * ⌘+ / ⌘= zoom in, ⌘- zoom out, ⌘0 fit the window, ⌘1 100%.
 *
 * Shift is not looked at: `+` needs Shift on a US layout and `=` needs it on a JIS layout. All of
 * these need the modifier, so they never collide with the one-letter tool keys or with typing.
 */
export function zoomActionForKey(e: ZoomKeyEvent): ZoomAction | null {
  if (!e.mod || e.alt) return null;
  switch (e.key) {
    case "+":
    case "=":
      return "in";
    case "-":
    case "_":
      return "out";
    case "0":
      return "fit";
    case "1":
      return "actual";
    default:
      return null;
  }
}
