// Arrow shape (with head / without head = straight line) and angle snapping on Shift+drag (CYBERNEURA-DEV-1402)
//
// The DOM-free part. ArrowOverlay.svelte (screen) and renderComposite in +page.svelte (export)
// use the same logic. Called directly from tests/arrow-shape.test.mts.

import type { Arrow, ArrowHead } from "./types";

/** Default shape. Config files and arrows from before this field existed are read as Skitch style (head at the start point) */
export const DEFAULT_ARROW_HEAD: ArrowHead = "start";

/** Turns a config file value into a shape. Unknown or missing values become the default (with head) */
export function parseArrowHead(value: unknown): ArrowHead {
  return value === "none" || value === "both" ? value : DEFAULT_ARROW_HEAD;
}

/** Whether to draw the head (at the start point). Old arrows without `head` have a head */
export function hasArrowHead(arrow: { head?: ArrowHead }): boolean {
  return arrow.head !== "none";
}

/** Whether the end point gets a head too (a double-headed arrow, CYBERNEURA-DEV-1591) */
export function hasEndHead(arrow: { head?: ArrowHead }): boolean {
  return arrow.head === "both";
}

/**
 * The end point snapped to the 0 / 45 / 90 degree direction as seen from the start point.
 *
 * The snapped point is kept inside "the rectangle whose diagonal runs from the start point to the pointer" (horizontal aligns only y,
 * vertical aligns only x with the start point, and diagonal uses the shorter of the two movements). If the length were decided by projection,
 * a diagonal would extend beyond the pointer, and even when dragging inside the image the end point would leave the image
 * and could no longer be grabbed. If it is the same point as the start point, it is returned as is.
 */
export function snapEndpoint(
  fromX: number,
  fromY: number,
  toX: number,
  toY: number,
): { x: number; y: number } {
  const dx = toX - fromX;
  const dy = toY - fromY;
  if (dx === 0 && dy === 0) return { x: toX, y: toY };
  const ax = Math.abs(dx);
  const ay = Math.abs(dy);
  // Horizontal if closer to horizontal than tan(22.5°), vertical if closer to vertical than tan(67.5°), otherwise diagonal
  const tan225 = Math.tan(Math.PI / 8);
  if (ay <= ax * tan225) return { x: toX, y: fromY };
  if (ax <= ay * tan225) return { x: fromX, y: toY };
  const d = Math.min(ax, ay);
  return { x: fromX + Math.sign(dx) * d, y: fromY + Math.sign(dy) * d };
}

// ---- Geometry of the drawn arrow, straight or bent (CYBERNEURA-DEV-1543) ----
//
// `bend` is the point the curve passes through at its middle. The curve is a quadratic Bezier from
// start to end whose control point is derived from it (`arrowControlPoint`), so the handle the user
// drags sits on the line they see. The screen (ArrowOverlay.svelte) and the export (renderComposite)
// both draw `arrowGeometry().shaft` and `.head`, so they cannot drift apart.

export interface ArrowPoint {
  x: number;
  y: number;
}

/** The part of an arrow its shape depends on */
export type ArrowLine = Pick<Arrow, "startX" | "startY" | "endX" | "endY" | "bend">;

/** Middle of the straight line between the ends */
export function arrowChordMidpoint(arrow: ArrowLine): ArrowPoint {
  return { x: (arrow.startX + arrow.endX) / 2, y: (arrow.startY + arrow.endY) / 2 };
}

/** Where the bend handle sits: on the curve's middle, or on the middle of a straight arrow */
export function arrowMidpoint(arrow: ArrowLine): ArrowPoint {
  return arrow.bend ? { x: arrow.bend.x, y: arrow.bend.y } : arrowChordMidpoint(arrow);
}

/**
 * Control point of the quadratic through `bend` at t = 0.5, or null for a straight arrow.
 * B(0.5) = S/4 + C/2 + E/4, so C = 2 * bend - (S + E) / 2
 */
export function arrowControlPoint(arrow: ArrowLine): ArrowPoint | null {
  if (!arrow.bend) return null;
  const mid = arrowChordMidpoint(arrow);
  return { x: 2 * arrow.bend.x - mid.x, y: 2 * arrow.bend.y - mid.y };
}

/**
 * The arrow with its middle dragged to `pt`. Within `straightenWithin` px of the straight line's
 * middle the bend is dropped, so an arrow nudged back is exactly a straight one again
 */
export function withArrowBend<T extends ArrowLine>(arrow: T, pt: ArrowPoint, straightenWithin = 0): T {
  const mid = arrowChordMidpoint(arrow);
  if (Math.hypot(pt.x - mid.x, pt.y - mid.y) <= straightenWithin) return straightenedArrow(arrow);
  return { ...arrow, bend: { x: pt.x, y: pt.y } };
}

/** The arrow without its bend (the key is removed, not set to undefined: it is saved as JSON and compared) */
export function straightenedArrow<T extends ArrowLine>(arrow: T): T {
  if (!arrow.bend) return arrow;
  const { bend: _bend, ...rest } = arrow;
  return rest as T;
}

/**
 * The arrow with one end moved. A bend keeps its offset from the middle of the straight line, so the
 * curve follows the end instead of staying pinned where it was
 */
export function withArrowEnd<T extends ArrowLine>(arrow: T, end: "start" | "end", pt: ArrowPoint): T {
  const moved = end === "start" ? { ...arrow, startX: pt.x, startY: pt.y } : { ...arrow, endX: pt.x, endY: pt.y };
  if (!arrow.bend) return moved;
  const before = arrowChordMidpoint(arrow);
  const after = arrowChordMidpoint(moved);
  return { ...moved, bend: { x: arrow.bend.x + after.x - before.x, y: arrow.bend.y + after.y - before.y } };
}

/** Segments used when the curve is flattened for hit testing */
const ARROW_CURVE_SAMPLES = 16;

/** The arrow's line as a polyline: the two ends when straight, the sampled curve when bent */
export function arrowCurvePoints(arrow: ArrowLine): ArrowPoint[] {
  const s = { x: arrow.startX, y: arrow.startY };
  const e = { x: arrow.endX, y: arrow.endY };
  const c = arrowControlPoint(arrow);
  if (!c) return [s, e];
  const out: ArrowPoint[] = [s];
  for (let i = 1; i <= ARROW_CURVE_SAMPLES; i++) {
    const t = i / ARROW_CURVE_SAMPLES;
    const u = 1 - t;
    out.push({ x: u * u * s.x + 2 * u * t * c.x + t * t * e.x, y: u * u * s.y + 2 * u * t * c.y + t * t * e.y });
  }
  return out;
}

function distToSegment(px: number, py: number, a: ArrowPoint, b: ArrowPoint): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const lenSq = dx * dx + dy * dy;
  if (lenSq === 0) return Math.hypot(px - a.x, py - a.y);
  const t = Math.max(0, Math.min(1, ((px - a.x) * dx + (py - a.y) * dy) / lenSq));
  return Math.hypot(px - (a.x + t * dx), py - (a.y + t * dy));
}

/** Distance from (px, py) to the arrow's line as drawn (the curve when bent) */
export function distToArrow(arrow: ArrowLine, px: number, py: number): number {
  const pts = arrowCurvePoints(arrow);
  let best = Infinity;
  for (let i = 1; i < pts.length; i++) best = Math.min(best, distToSegment(px, py, pts[i - 1], pts[i]));
  return best;
}

type HeadTriangle = [ArrowPoint, ArrowPoint, ArrowPoint];

export interface ArrowGeometry {
  /** SVG path data of the shaft: `M x y L x y` when straight, `M x y Q cx cy x y` when bent */
  shaft: string;
  /** The head triangle at the start (tip first), or null for a line without a head */
  head: HeadTriangle | null;
  /** The head triangle at the end (tip first) of a double-headed arrow, null otherwise */
  endHead: HeadTriangle | null;
}

/** The triangles to draw: the start head and, for a double-headed arrow, the end head */
export function arrowHeads(geo: ArrowGeometry): HeadTriangle[] {
  return [geo.head, geo.endHead].filter((h): h is HeadTriangle => h !== null);
}

/**
 * The head at `s` of the line S-(C)-E and the unit vector it points along, or null when the whole
 * arrow is on one point. Used for the start, and with S and E swapped for the end (the control
 * point of the curve through the same bend is the same either way round).
 */
function headAt(
  s: ArrowPoint,
  c: ArrowPoint | null,
  e: ArrowPoint,
  headSize: number,
  withHead: boolean,
): { ux: number; uy: number; head: HeadTriangle | null } | null {
  // Direction the head points in: from a point of the line back to the start. Straight: the end.
  // Bent: the point of the curve one head length away, so the head's axis is the chord across the
  // stretch of curve it covers and its base sits on the curve. (The tangent at the start alone is
  // wrong when the control point is close to the start: the curve turns away within the head and
  // would leave it through the side, detached from the base.)
  // A loop shorter than the head (the ends on one point, a small bend) never gets a head length
  // away: aim at its farthest point instead of at the end, which is the start itself.
  const toward = c ? headTarget(s, c, e, headSize) : e;
  const len = Math.hypot(s.x - toward.x, s.y - toward.y);
  if (len === 0) return null;
  const ux = (s.x - toward.x) / len;
  const uy = (s.y - toward.y) / len;
  if (!withHead) return { ux, uy, head: null };
  const bx = s.x - ux * headSize;
  const by = s.y - uy * headSize;
  const halfW = headSize * 0.4;
  return {
    ux,
    uy,
    head: [
      { x: s.x, y: s.y },
      { x: bx - uy * halfW, y: by + ux * halfW },
      { x: bx + uy * halfW, y: by - ux * halfW },
    ],
  };
}

/**
 * Where the shaft of the curve S-C-E starts when S has a head: half a head along, or as far as the
 * curve stays inside the head (a tight bend leaves the triangle through its side before that, and a
 * shaft starting out there would not touch it). Never beyond the bend (t <= 0.5), so the two ends
 * of a double-headed arrow never cross.
 */
function shaftStartParam(s: ArrowPoint, c: ArrowPoint, e: ArrowPoint, head: HeadTriangle, headSize: number): number {
  let t = curveParamAtDistance(s, c, e, headSize * 0.5, 0.5);
  const tMax = t;
  for (let i = TRIM_STEPS; i > 0 && !inTriangle(quadPoint(s, c, e, t), head); i--) {
    t = (tMax * (i - 1)) / TRIM_STEPS;
  }
  return t;
}

/**
 * What to draw for an arrow. `headSize` is the head's length in image px (thickness x annotation
 * scale x 4). Never null today (kept nullable for callers); ends on one point give a dot.
 *
 * The head points away from the end when straight; when bent, away from the point of the curve one
 * head length along, so its base sits on the curve. The shaft begins half a head inside the head so
 * that the shadow does not show a seam between them; for a curve that is the same curve cut at the
 * matching t (de Casteljau), not a different curve, so the bend handle stays on the line. The shaft
 * of a short, sharply bent arrow never starts beyond the bend (t <= 0.5).
 */
export function arrowGeometry(arrow: ArrowLine & { head?: ArrowHead }, size: number): ArrowGeometry | null {
  const s = { x: arrow.startX, y: arrow.startY };
  const e = { x: arrow.endX, y: arrow.endY };
  const c = arrowControlPoint(arrow);
  // Two heads longer together than the line would overlap and turn the shaft inside out: shrink
  // them to half the line each, so a short double arrow stays a pair of heads meeting in the middle
  const headSize = hasEndHead(arrow) ? Math.min(size, pathLength(s, c, e) / 2) : size;
  const start = headAt(s, c, e, headSize, hasArrowHead(arrow));
  if (!start) {
    // Everything on one point (an end dragged onto the other, no bend left): a dot, as the round
    // line caps draw it
    return { shaft: `M ${s.x} ${s.y} L ${e.x} ${e.y}`, head: null, endHead: null };
  }
  // The end head is the start head of the same arrow drawn the other way round
  const end = hasEndHead(arrow) ? headAt(e, c, s, headSize, true) : null;
  const head = start.head;
  const endHead = end?.head ?? null;

  if (!c) {
    const from = head ? { x: s.x - start.ux * headSize * 0.5, y: s.y - start.uy * headSize * 0.5 } : s;
    const to = end && endHead ? { x: e.x - end.ux * headSize * 0.5, y: e.y - end.uy * headSize * 0.5 } : e;
    return { shaft: `M ${from.x} ${from.y} L ${to.x} ${to.y}`, head, endHead };
  }
  if (!head && !endHead) return { shaft: `M ${s.x} ${s.y} Q ${c.x} ${c.y} ${e.x} ${e.y}`, head, endHead };
  // The shaft is the same curve cut at t0 (start) and t1 (end), not a different curve, so the bend
  // handle stays on the line. The control point of the piece is the blossom B(t0, t1); with t1 = 1
  // it is (1 - t0) C + t0 E (de Casteljau)
  const t0 = head ? shaftStartParam(s, c, e, head, headSize) : 0;
  const t1 = endHead ? 1 - shaftStartParam(e, c, s, endHead, headSize) : 1;
  const from = t0 === 0 ? s : quadPoint(s, c, e, t0);
  const to = t1 === 1 ? e : quadPoint(s, c, e, t1);
  const control = t1 === 1
    ? { x: (1 - t0) * c.x + t0 * e.x, y: (1 - t0) * c.y + t0 * e.y }
    : {
        x: (1 - t0) * (1 - t1) * s.x + ((1 - t0) * t1 + t0 * (1 - t1)) * c.x + t0 * t1 * e.x,
        y: (1 - t0) * (1 - t1) * s.y + ((1 - t0) * t1 + t0 * (1 - t1)) * c.y + t0 * t1 * e.y,
      };
  return { shaft: `M ${from.x} ${from.y} Q ${control.x} ${control.y} ${to.x} ${to.y}`, head, endHead };
}

/** Length of the line S-E, or of the curve S-C-E (sampled). */
function pathLength(s: ArrowPoint, c: ArrowPoint | null, e: ArrowPoint): number {
  if (!c) return Math.hypot(e.x - s.x, e.y - s.y);
  let total = 0;
  let prev = s;
  for (let i = 1; i <= TRIM_STEPS; i++) {
    const p = quadPoint(s, c, e, i / TRIM_STEPS);
    total += Math.hypot(p.x - prev.x, p.y - prev.y);
    prev = p;
  }
  return total;
}

/** Steps used to find where the shaft of a bent arrow starts */
const TRIM_STEPS = 64;

function quadPoint(s: ArrowPoint, c: ArrowPoint, e: ArrowPoint, t: number): ArrowPoint {
  const u = 1 - t;
  return { x: u * u * s.x + 2 * u * t * c.x + t * t * e.x, y: u * u * s.y + 2 * u * t * c.y + t * t * e.y };
}

/** Whether p is inside (or on the edge of) the triangle. */
function inTriangle(p: ArrowPoint, tri: readonly [ArrowPoint, ArrowPoint, ArrowPoint]): boolean {
  const side = (a: ArrowPoint, b: ArrowPoint) => (p.x - b.x) * (a.y - b.y) - (a.x - b.x) * (p.y - b.y);
  const d1 = side(tri[0], tri[1]);
  const d2 = side(tri[1], tri[2]);
  const d3 = side(tri[2], tri[0]);
  const eps = 1e-9;
  return !((d1 < -eps || d2 < -eps || d3 < -eps) && (d1 > eps || d2 > eps || d3 > eps));
}

/** The point of the quadratic S-C-E the head aims at: one head length from S, or the farthest there is. */
function headTarget(s: ArrowPoint, c: ArrowPoint, e: ArrowPoint, headSize: number): ArrowPoint {
  // Whether the curve gets that far is the search's own answer (a sample at or beyond the
  // distance), not a comparison of the interpolated point, which lands a hair short of it
  const t = firstParamAtDistance(s, c, e, headSize, 1);
  if (t !== null) return quadPoint(s, c, e, t);
  let far = s;
  let farD = 0;
  for (let i = 1; i <= TRIM_STEPS; i++) {
    const p = quadPoint(s, c, e, i / TRIM_STEPS);
    const d = Math.hypot(p.x - s.x, p.y - s.y);
    if (d > farD) {
      far = p;
      farD = d;
    }
  }
  return far;
}

/**
 * The t (0 .. maxT) at which the quadratic S-C-E is first `distance` away from S in a straight line,
 * or maxT if it does not get that far. The head is a straight triangle from S, so distances from S
 * are what matter: estimating from the speed at the start leaves a gap when the control point is
 * close to the start (the curve is slow there and fast afterwards).
 */
function curveParamAtDistance(s: ArrowPoint, c: ArrowPoint, e: ArrowPoint, distance: number, maxT: number): number {
  return firstParamAtDistance(s, c, e, distance, maxT) ?? maxT;
}

/** As curveParamAtDistance, but null when the curve does not get `distance` away within 0 .. maxT. */
function firstParamAtDistance(
  s: ArrowPoint,
  c: ArrowPoint,
  e: ArrowPoint,
  distance: number,
  maxT: number,
): number | null {
  if (distance <= 0) return 0;
  let prevT = 0;
  let prevD = 0;
  for (let i = 1; i <= TRIM_STEPS; i++) {
    const t = (i / TRIM_STEPS) * maxT;
    const p = quadPoint(s, c, e, t);
    const d = Math.hypot(p.x - s.x, p.y - s.y);
    if (d >= distance) return prevT + ((distance - prevD) / (d - prevD)) * (t - prevT);
    prevT = t;
    prevD = d;
  }
  return null;
}

/**
 * Whether the bend handle can be used: it must be clear of both end handles on screen, or a press on
 * it would grab an end instead (short arrows, or a bend dragged next to an end). `clearance` is in
 * image px
 */
export function bendHandleClear(arrow: ArrowLine, clearance: number): boolean {
  const mid = arrowMidpoint(arrow);
  return (
    Math.hypot(mid.x - arrow.startX, mid.y - arrow.startY) >= clearance &&
    Math.hypot(mid.x - arrow.endX, mid.y - arrow.endY) >= clearance
  );
}

/** `points` attribute / polygon outline of the head */
export function arrowHeadPointsAttr(head: NonNullable<ArrowGeometry["head"]>): string {
  return head.map((p) => `${p.x},${p.y}`).join(" ");
}
