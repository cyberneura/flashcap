import assert from "node:assert/strict";
import {
  DEFAULT_MAGNIFIER_ZOOM,
  MAX_MAGNIFIER_ZOOM,
  MIN_MAGNIFIER_SOURCE,
  connectorSegment,
  dragRect,
  framePath,
  frameRadius,
  insideFrame,
  lensImageTransform,
  lensRect,
  magnifierAt,
  magnifierBounds,
  offsetMagnifierCopy,
  onSourceFrame,
  parseMagnifierShape,
  parseMagnifierZoom,
  placeLens,
  sourceForHandle,
  zoomForLensHandle,
} from "../src/lib/magnify.ts";
import type { Magnifier } from "../src/lib/types.ts";

let failures = 0;
function check(name: string, fn: () => void) {
  try {
    fn();
    console.log(`ok - ${name}`);
  } catch (e) {
    failures++;
    console.error(`not ok - ${name}`);
    console.error(e);
  }
}

const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);

const mag = (over: Partial<Magnifier> = {}): Magnifier => ({
  id: "m",
  sx: 10,
  sy: 20,
  sw: 40,
  sh: 30,
  tx: 100,
  ty: 100,
  zoom: 2,
  shape: "rect",
  connector: true,
  color: "#f00",
  thickness: 4,
  whiteStroke: true,
  dropShadow: true,
  ...over,
});

check("settings from the config file are checked", () => {
  assert.equal(parseMagnifierZoom(3), 3);
  assert.equal(parseMagnifierZoom(0.5), DEFAULT_MAGNIFIER_ZOOM);
  assert.equal(parseMagnifierZoom(MAX_MAGNIFIER_ZOOM + 1), DEFAULT_MAGNIFIER_ZOOM);
  assert.equal(parseMagnifierZoom("2"), DEFAULT_MAGNIFIER_ZOOM);
  assert.equal(parseMagnifierShape("circle"), "circle");
  assert.equal(parseMagnifierShape("star"), "rect");
});

check("the lens is the source size times the zoom at (tx, ty)", () => {
  assert.deepEqual(lensRect(mag()), { x: 100, y: 100, width: 80, height: 60 });
  assert.deepEqual(lensRect(mag({ zoom: 1.5 })), { x: 100, y: 100, width: 60, height: 45 });
});

check("the image transform maps the source corners onto the lens corners", () => {
  const m = mag({ zoom: 3 });
  const { e, f, zoom } = lensImageTransform(m);
  const l = lensRect(m);
  near(m.sx * zoom + e, l.x);
  near(m.sy * zoom + f, l.y);
  near((m.sx + m.sw) * zoom + e, l.x + l.width);
  near((m.sy + m.sh) * zoom + f, l.y + l.height);
});

check("a drag spans the same rectangle in any direction", () => {
  assert.deepEqual(dragRect(50, 60, 10, 20), { x: 10, y: 20, width: 40, height: 40 });
  assert.deepEqual(dragRect(10, 20, 50, 60), { x: 10, y: 20, width: 40, height: 40 });
});

check("a new lens goes below-right, or left / up when it would leave the image, or is pushed inside", () => {
  const src = { x: 10, y: 10, width: 20, height: 20 };
  assert.deepEqual(placeLens(src, 2, 500, 500), { tx: 46, ty: 46 });
  // Retina: the gap doubles
  assert.deepEqual(placeLens(src, 2, 500, 500, 2), { tx: 62, ty: 62 });
  // Near the right / bottom edge: before the source
  const late = { x: 400, y: 400, width: 20, height: 20 };
  assert.deepEqual(placeLens(late, 2, 450, 450), { tx: 400 - 16 - 40, ty: 400 - 16 - 40 });
  // Fits neither side: inside the image
  const mid = { x: 40, y: 40, width: 20, height: 20 };
  assert.deepEqual(placeLens(mid, 3, 100, 100), { tx: 40, ty: 40 });
  // Bigger than the image: starts at 0
  assert.deepEqual(placeLens(mid, 8, 100, 100), { tx: 0, ty: 0 });
});

check("inside tests for both shapes", () => {
  const r = { x: 0, y: 0, width: 100, height: 50 };
  assert.ok(insideFrame("rect", r, 1, 1));
  assert.ok(!insideFrame("circle", r, 1, 1)); // the corner is outside the ellipse
  assert.ok(insideFrame("circle", r, 50, 25));
  assert.ok(!insideFrame("rect", r, 101, 25));
});

check("the source is hit on its outline, not inside", () => {
  const m = mag();
  assert.ok(onSourceFrame(m, 10, 30, 3)); // left edge
  assert.ok(onSourceFrame(m, 30, 50, 3)); // bottom edge
  assert.ok(!onSourceFrame(m, 30, 35, 3)); // middle
  assert.ok(!onSourceFrame(m, 0, 0, 3));
});

check("hit testing follows the drawing order: the last magnifier first, its lens before its source", () => {
  const tol = () => 3;
  const back = mag({ id: "back" });
  const front = mag({ id: "front", tx: 110 });
  assert.equal(magnifierAt([back, front], 150, 120, tol)?.magnifier.id, "front");
  assert.equal(magnifierAt([back, front], 150, 120, tol)?.part, "lens");
  assert.equal(magnifierAt([back], 10, 30, tol)?.part, "source");
  assert.equal(magnifierAt([back], 30, 35, tol), null);
  // A newer magnifier's source outline drawn over an older lens wins
  const newer = mag({ id: "newer", sx: 120, sy: 110, sw: 20, sh: 20, tx: 300, ty: 300 });
  const hit = magnifierAt([back, newer], 120, 120, tol);
  assert.equal(hit?.magnifier.id, "newer");
  assert.equal(hit?.part, "source");
  // The tolerance is the magnifier's own
  assert.equal(magnifierAt([back], 5, 30, (m) => (m.id === "back" ? 6 : 0))?.part, "source");
});

check("the connector runs from the source outline to the lens outline", () => {
  // Source centered at (30, 35), lens centered at (140, 35): a horizontal line between the facing edges
  const m = mag({ tx: 100, ty: 5 });
  const seg = connectorSegment(m)!;
  near(seg.x1, 50);
  near(seg.y1, 35);
  near(seg.x2, 100);
  near(seg.y2, 35);
  // Circles: the ends sit on the ellipses
  const c = connectorSegment(mag({ shape: "circle", tx: 100, ty: 5 }))!;
  near(c.x1, 50);
  near(c.x2, 100);
});

check("no connector when the source and the lens overlap", () => {
  assert.equal(connectorSegment(mag({ tx: 20, ty: 25 })), null);
  assert.equal(connectorSegment(mag({ sx: 0, sy: 0, sw: 10, sh: 10, tx: -5, ty: -5, zoom: 2 })), null);
});

check("the lens handle sets the zoom, within bounds", () => {
  const m = mag();
  near(zoomForLensHandle(m, 100 + 120, 100 + 10), 3); // wider axis wins
  assert.equal(zoomForLensHandle(m, 90, 90), 1);
  assert.equal(zoomForLensHandle(m, 100000, 0), MAX_MAGNIFIER_ZOOM);
});

check("the source handle resizes the source with a minimum", () => {
  assert.deepEqual(sourceForHandle(mag(), 70, 80), { sw: 60, sh: 60 });
  assert.deepEqual(sourceForHandle(mag(), 0, 0), { sw: MIN_MAGNIFIER_SOURCE, sh: MIN_MAGNIFIER_SOURCE });
});

check("copies move source and lens together", () => {
  const c = offsetMagnifierCopy(mag(), 5, -5, "copy");
  assert.equal(c.id, "copy");
  assert.deepEqual([c.sx, c.sy, c.tx, c.ty], [15, 15, 105, 95]);
  assert.equal(c.zoom, 2);
});

check("bounds cover source and lens", () => {
  assert.deepEqual(magnifierBounds(mag()), { x: 10, y: 20, width: 170, height: 140 });
});

check("frame radius: none for circles, scaled and clamped for rectangles", () => {
  const r = { x: 0, y: 0, width: 100, height: 100 };
  assert.equal(frameRadius("circle", r), 0);
  assert.equal(frameRadius("rect", r), 8);
  assert.equal(frameRadius("rect", r, 2), 16);
  assert.equal(frameRadius("rect", { x: 0, y: 0, width: 10, height: 6 }), 3);
});

check("the canvas path: an ellipse for circles, arcs for rounded rectangles", () => {
  const ops: string[] = [];
  const sink = {
    moveTo: (x: number, y: number) => ops.push(`M${x},${y}`),
    arcTo: (_a: number, _b: number, _c: number, _d: number, r: number) => ops.push(`A${r}`),
    ellipse: (x: number, y: number, rx: number, ry: number) => ops.push(`E${x},${y},${rx},${ry}`),
    closePath: () => ops.push("Z"),
  };
  framePath(sink, "circle", { x: 0, y: 0, width: 20, height: 10 });
  assert.deepEqual(ops, ["E10,5,10,5", "Z"]);
  ops.length = 0;
  framePath(sink, "rect", { x: 0, y: 0, width: 100, height: 100 }, 2);
  assert.deepEqual(ops, ["M16,0", "A16", "A16", "A16", "A16", "Z"]);
});

if (failures > 0) {
  console.error(`${failures} test(s) failed`);
  process.exit(1);
}
console.log("All checks passed");
