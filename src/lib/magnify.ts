// Magnifier annotations (CYBERNEURA-DEV-1482).
//
// A magnifier is a source area of the image and an enlarged copy of it (the lens) placed elsewhere on the
// same image. The geometry lives here so the screen (MagnifierOverlay.svelte) and the export
// (renderComposite in +page.svelte) draw the same picture, like spotlight.ts. No DOM, so
// tests/magnify.test.mts calls it directly.
import type { Magnifier, MagnifierSettings, MagnifierShape } from "./types.ts";

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Zoom choices in the toolbar */
export const MAGNIFIER_ZOOMS: readonly number[] = [1.5, 2, 3];
export const DEFAULT_MAGNIFIER_ZOOM = 2;
/** Bounds when the lens is resized with its handle */
export const MIN_MAGNIFIER_ZOOM = 1;
export const MAX_MAGNIFIER_ZOOM = 8;
/** Smallest source area (image px). A click without a drag does not place a magnifier */
export const MIN_MAGNIFIER_SOURCE = 8;
/** Space between the source and the lens when it is placed (image px before annotationScale) */
export const MAGNIFIER_GAP = 16;
/** Corner radius of the rounded-rectangle lens / source frame (image px before annotationScale) */
export const MAGNIFIER_CORNER_RADIUS = 8;

export const DEFAULT_MAGNIFIER_SETTINGS: MagnifierSettings = { zoom: DEFAULT_MAGNIFIER_ZOOM, shape: "rect", connector: true };

export function parseMagnifierZoom(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) && value >= MIN_MAGNIFIER_ZOOM && value <= MAX_MAGNIFIER_ZOOM
    ? value
    : DEFAULT_MAGNIFIER_ZOOM;
}

export function parseMagnifierShape(value: unknown): MagnifierShape {
  return value === "circle" ? "circle" : "rect";
}

export function sourceRect(m: Pick<Magnifier, "sx" | "sy" | "sw" | "sh">): Rect {
  return { x: m.sx, y: m.sy, width: m.sw, height: m.sh };
}

/** The lens: the source size times the zoom, with its top-left at (tx, ty) */
export function lensRect(m: Pick<Magnifier, "sw" | "sh" | "tx" | "ty" | "zoom">): Rect {
  return { x: m.tx, y: m.ty, width: m.sw * m.zoom, height: m.sh * m.zoom };
}

/** Corner radius of a frame of the given shape (0 for the circle, which is drawn as an ellipse) */
export function frameRadius(shape: MagnifierShape, rect: Rect, annotationScale = 1): number {
  if (shape === "circle") return 0;
  return Math.min(MAGNIFIER_CORNER_RADIUS * annotationScale, rect.width / 2, rect.height / 2);
}

/** The rectangle spanned by a drag, whichever way it went */
export function dragRect(x0: number, y0: number, x1: number, y1: number): Rect {
  return { x: Math.min(x0, x1), y: Math.min(y0, y1), width: Math.abs(x1 - x0), height: Math.abs(y1 - y0) };
}

/**
 * Where a new lens goes: below-right of the source with a gap. If it would leave the image on the right /
 * bottom it goes to the left / top instead, and if it fits neither way it is pushed inside the image
 * (a lens bigger than the image starts at 0)
 */
export function placeLens(source: Rect, zoom: number, imageWidth: number, imageHeight: number, annotationScale = 1): { tx: number; ty: number } {
  const gap = MAGNIFIER_GAP * annotationScale;
  const w = source.width * zoom;
  const h = source.height * zoom;
  const axis = (start: number, size: number, lens: number, limit: number) => {
    const after = start + size + gap;
    if (after + lens <= limit) return after;
    const before = start - gap - lens;
    if (before >= 0) return before;
    return Math.max(0, Math.min(after, limit - lens));
  };
  return { tx: axis(source.x, source.width, w, imageWidth), ty: axis(source.y, source.height, h, imageHeight) };
}

/** Whether (px, py) is inside a frame of the given shape */
export function insideFrame(shape: MagnifierShape, r: Rect, px: number, py: number): boolean {
  if (shape === "circle") {
    const rx = r.width / 2;
    const ry = r.height / 2;
    if (rx <= 0 || ry <= 0) return false;
    const nx = (px - (r.x + rx)) / rx;
    const ny = (py - (r.y + ry)) / ry;
    return nx * nx + ny * ny <= 1;
  }
  return px >= r.x && px <= r.x + r.width && py >= r.y && py <= r.y + r.height;
}

/**
 * Whether (px, py) is on the source frame's outline, within `tolerance` image px. The inside of the source is
 * not a hit: it is the picture being pointed at, and whatever is drawn on it must stay pressable
 */
export function onSourceFrame(m: Magnifier, px: number, py: number, tolerance: number): boolean {
  const r = sourceRect(m);
  const outer = { x: r.x - tolerance, y: r.y - tolerance, width: r.width + tolerance * 2, height: r.height + tolerance * 2 };
  const innerW = r.width - tolerance * 2;
  const innerH = r.height - tolerance * 2;
  if (!insideFrame(m.shape, outer, px, py)) return false;
  if (innerW <= 0 || innerH <= 0) return true;
  return !insideFrame(m.shape, { x: r.x + tolerance, y: r.y + tolerance, width: innerW, height: innerH }, px, py);
}

export type MagnifierPart = "lens" | "source";

/**
 * The frontmost magnifier part at the point. Each magnifier is drawn whole (source outline, then lens) on top
 * of the earlier ones, so magnifiers are checked from the last, and within one the lens before the source.
 * `tolerance` is per magnifier (its own frame thickness)
 */
export function magnifierAt(
  magnifiers: readonly Magnifier[],
  px: number,
  py: number,
  tolerance: (m: Magnifier) => number,
): { magnifier: Magnifier; part: MagnifierPart } | null {
  for (let i = magnifiers.length - 1; i >= 0; i--) {
    const m = magnifiers[i];
    if (insideFrame(m.shape, lensRect(m), px, py)) return { magnifier: m, part: "lens" };
    if (onSourceFrame(m, px, py, tolerance(m))) return { magnifier: m, part: "source" };
  }
  return null;
}

/**
 * Distance along the ray from the frame's center towards (dx, dy) to its outline, as a fraction of (dx, dy)
 */
function exitFraction(shape: MagnifierShape, r: Rect, dx: number, dy: number): number {
  const hw = r.width / 2;
  const hh = r.height / 2;
  if (shape === "circle") {
    const d = Math.sqrt((dx / hw) ** 2 + (dy / hh) ** 2);
    return d === 0 ? Infinity : 1 / d;
  }
  const tx = dx === 0 ? Infinity : hw / Math.abs(dx);
  const ty = dy === 0 ? Infinity : hh / Math.abs(dy);
  return Math.min(tx, ty);
}

/**
 * The connector line from the source outline to the lens outline, along the line between their centers.
 * Null when the two overlap along that line (nothing to connect). For the rounded rectangle the outline is
 * taken as the sharp rectangle; the line ends under the frame's stroke at the corners anyway
 */
export function connectorSegment(m: Magnifier): { x1: number; y1: number; x2: number; y2: number } | null {
  const s = sourceRect(m);
  const l = lensRect(m);
  const sx = s.x + s.width / 2;
  const sy = s.y + s.height / 2;
  const lx = l.x + l.width / 2;
  const ly = l.y + l.height / 2;
  const dx = lx - sx;
  const dy = ly - sy;
  if (dx === 0 && dy === 0) return null;
  const fs = exitFraction(m.shape, s, dx, dy);
  const fl = exitFraction(m.shape, l, -dx, -dy);
  if (fs + fl >= 1) return null;
  return { x1: sx + dx * fs, y1: sy + dy * fs, x2: lx - dx * fl, y2: ly - dy * fl };
}

/** Lens resized by dragging its bottom-right handle to (px, py): the zoom follows the wider of the two axes */
export function zoomForLensHandle(m: Magnifier, px: number, py: number): number {
  const zx = (px - m.tx) / m.sw;
  const zy = (py - m.ty) / m.sh;
  const z = Math.max(zx, zy);
  if (!Number.isFinite(z)) return m.zoom;
  return Math.min(MAX_MAGNIFIER_ZOOM, Math.max(MIN_MAGNIFIER_ZOOM, z));
}

/** Source resized by dragging its bottom-right handle to (px, py). The lens keeps its top-left and zoom */
export function sourceForHandle(m: Magnifier, px: number, py: number): { sw: number; sh: number } {
  return {
    sw: Math.max(MIN_MAGNIFIER_SOURCE, px - m.sx),
    sh: Math.max(MIN_MAGNIFIER_SOURCE, py - m.sy),
  };
}

/** A copy moved by (dx, dy) — source and lens together (⌘D / Option+drag / crop) */
export function offsetMagnifierCopy(m: Magnifier, dx: number, dy: number, id: string): Magnifier {
  return { ...m, id, sx: m.sx + dx, sy: m.sy + dy, tx: m.tx + dx, ty: m.ty + dy };
}

/** The bounding box of source + lens (selection frame) */
export function magnifierBounds(m: Magnifier): Rect {
  const s = sourceRect(m);
  const l = lensRect(m);
  const x = Math.min(s.x, l.x);
  const y = Math.min(s.y, l.y);
  return { x, y, width: Math.max(s.x + s.width, l.x + l.width) - x, height: Math.max(s.y + s.height, l.y + l.height) - y };
}

/**
 * The transform that draws the whole (masked) base image so that the source area lands on the lens:
 * `translate(e, f) scale(zoom)`. The screen uses it on an SVG <image>; the export draws the source area
 * with drawImage(source → lens), which is the same mapping
 */
export function lensImageTransform(m: Pick<Magnifier, "sx" | "sy" | "tx" | "ty" | "zoom">): { e: number; f: number; zoom: number } {
  return { e: m.tx - m.sx * m.zoom, f: m.ty - m.sy * m.zoom, zoom: m.zoom };
}

/** The subset of the canvas / Path2D API `framePath` draws with */
export interface FramePathSink {
  moveTo(x: number, y: number): void;
  arcTo(x1: number, y1: number, x2: number, y2: number, r: number): void;
  ellipse(x: number, y: number, rx: number, ry: number, rotation: number, start: number, end: number): void;
  closePath(): void;
}

/** Add a frame (ellipse or rounded rectangle) to a canvas path. The screen draws the same with <ellipse> / <rect rx> */
export function framePath(p: FramePathSink, shape: MagnifierShape, r: Rect, annotationScale = 1): void {
  if (shape === "circle") {
    p.ellipse(r.x + r.width / 2, r.y + r.height / 2, r.width / 2, r.height / 2, 0, 0, Math.PI * 2);
    p.closePath();
    return;
  }
  const rad = frameRadius(shape, r, annotationScale);
  const { x, y, width: w, height: h } = r;
  p.moveTo(x + rad, y);
  p.arcTo(x + w, y, x + w, y + h, rad);
  p.arcTo(x + w, y + h, x, y + h, rad);
  p.arcTo(x, y + h, x, y, rad);
  p.arcTo(x, y, x + w, y, rad);
  p.closePath();
}
