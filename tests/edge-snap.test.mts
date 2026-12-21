import assert from "node:assert/strict";
import {
  snapLinesFromPixels,
  snapPositions,
  type EdgeSnapRun,
} from "../src/lib/edgeSnap.ts";

type Rgb = [number, number, number];

/** Snap target coordinates without thinning (for tests that want to look at the detection itself) */
function positionsOf(runs: EdgeSnapRun[], imageSize: number): number[] {
  return snapPositions(runs, imageSize, 0);
}

function blank(w: number, h: number, color: Rgb): Uint8Array {
  const data = new Uint8Array(w * h * 4);
  for (let i = 0; i < w * h; i++) {
    data[i * 4] = color[0];
    data[i * 4 + 1] = color[1];
    data[i * 4 + 2] = color[2];
    data[i * 4 + 3] = 255;
  }
  return data;
}

function fillRect(
  data: Uint8Array,
  w: number,
  x0: number,
  y0: number,
  x1: number,
  y1: number,
  color: Rgb
) {
  for (let y = y0; y < y1; y++) {
    for (let x = x0; x < x1; x++) {
      const i = (y * w + x) * 4;
      data[i] = color[0];
      data[i + 1] = color[1];
      data[i + 2] = color[2];
      data[i + 3] = 255;
    }
  }
}

// Deterministic pseudo-random numbers (with Math.random a failure could not be reproduced)
function makeRandom(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 0x100000000;
  };
}

let failures = 0;
function check(name: string, fn: () => void) {
  try {
    fn();
    console.log(`ok   - ${name}`);
  } catch (e) {
    failures++;
    console.log(`FAIL - ${name}\n       ${(e as Error).message.split("\n")[0]}`);
  }
}

check("the image edges are always candidates", () => {
  // Arrange
  const w = 200;
  const h = 120;
  const data = blank(w, h, [255, 255, 255]);
  // Act
  const lines = snapLinesFromPixels(data, w, h);
  // Assert
  assert.deepEqual(positionsOf(lines.xs, w), [0, w]);
  assert.deepEqual(positionsOf(lines.ys, h), [0, h]);
});

check("a 1px vertical line makes the boundaries on both sides candidates", () => {
  // Arrange
  const w = 400;
  const h = 300;
  const data = blank(w, h, [255, 255, 255]);
  fillRect(data, w, 100, 0, 101, h, [0, 0, 0]);
  // Act
  const lines = snapLinesFromPixels(data, w, h);
  // Assert
  assert.ok(positionsOf(lines.xs, w).includes(100), `xs=${positionsOf(lines.xs, w)}`);
  assert.ok(positionsOf(lines.xs, w).includes(101), `xs=${positionsOf(lines.xs, w)}`);
  assert.deepEqual(positionsOf(lines.ys, h), [0, h]);
});

check("all 4 sides of a rectangle become candidates", () => {
  // Arrange
  const w = 800;
  const h = 600;
  const data = blank(w, h, [250, 250, 250]);
  fillRect(data, w, 200, 120, 600, 400, [60, 90, 200]);
  // Act
  const lines = snapLinesFromPixels(data, w, h);
  // Assert
  assert.ok(positionsOf(lines.xs, w).includes(200), `xs=${positionsOf(lines.xs, w)}`);
  assert.ok(positionsOf(lines.xs, w).includes(600), `xs=${positionsOf(lines.xs, w)}`);
  assert.ok(positionsOf(lines.ys, h).includes(120), `ys=${positionsOf(lines.ys, h)}`);
  assert.ok(positionsOf(lines.ys, h).includes(400), `ys=${positionsOf(lines.ys, h)}`);
});

check("a line that spans only part of the image is picked up", () => {
  // Arrange: a vertical line only 30% of the height (a dialog frame, say)
  const w = 600;
  const h = 600;
  const data = blank(w, h, [255, 255, 255]);
  fillRect(data, w, 350, 0, 351, Math.round(h * 0.3), [0, 0, 0]);
  // Act
  const lines = snapLinesFromPixels(data, w, h);
  // Assert
  assert.ok(positionsOf(lines.xs, w).includes(350), `xs=${positionsOf(lines.xs, w)}`);
});

check("a noise image yields hardly any candidates (snapping does not make it unusable)", () => {
  // Arrange: an image that has differences wherever you cut
  const w = 800;
  const h = 600;
  const data = blank(w, h, [0, 0, 0]);
  const rand = makeRandom(12345);
  for (let i = 0; i < w * h; i++) {
    data[i * 4] = Math.floor(rand() * 256);
    data[i * 4 + 1] = Math.floor(rand() * 256);
    data[i * 4 + 2] = Math.floor(rand() * 256);
  }
  // Act
  const lines = snapLinesFromPixels(data, w, h);
  // Assert: ideally only the 2 edges. Even at most, it must stay under 1/4 of the density limit
  assert.ok(positionsOf(lines.xs, w).length <= 6, `xs=${positionsOf(lines.xs, w).length} lines: ${positionsOf(lines.xs, w).slice(0, 20)}`);
  assert.ok(positionsOf(lines.ys, h).length <= 6, `ys=${positionsOf(lines.ys, h).length} lines: ${positionsOf(lines.ys, h).slice(0, 20)}`);
});

check("a straight line inside noise is picked up", () => {
  // Arrange: a noise background + one vertical line
  const w = 800;
  const h = 600;
  const data = blank(w, h, [0, 0, 0]);
  const rand = makeRandom(999);
  for (let i = 0; i < w * h; i++) {
    // weak noise (average difference ~20)
    const v = 100 + Math.floor(rand() * 40);
    data[i * 4] = v;
    data[i * 4 + 1] = v;
    data[i * 4 + 2] = v;
  }
  fillRect(data, w, 500, 0, 501, h, [255, 255, 255]);
  // Act
  const lines = snapLinesFromPixels(data, w, h);
  // Assert
  assert.ok(positionsOf(lines.xs, w).includes(500), `xs=${positionsOf(lines.xs, w)}`);
  assert.ok(positionsOf(lines.xs, w).includes(501), `xs=${positionsOf(lines.xs, w)}`);
});

check("the candidate density is capped", () => {
  // Arrange: stripes with a vertical line every 4px
  const w = 1200;
  const h = 400;
  const data = blank(w, h, [255, 255, 255]);
  for (let x = 0; x < w; x += 4) fillRect(data, w, x, 0, x + 1, h, [0, 0, 0]);
  // Act
  const lines = snapLinesFromPixels(data, w, h);
  // Assert: line cap = max(24, 1200/40=30) lines. 2 boundaries per line + the 2 image edges
  assert.ok(positionsOf(lines.xs, w).length <= 62, `xs=${positionsOf(lines.xs, w).length}`);
});

check("a large image finishes at a practical speed", () => {
  // Arrange: about 5K
  const w = 5120;
  const h = 2880;
  const data = blank(w, h, [255, 255, 255]);
  fillRect(data, w, 1000, 500, 4000, 2000, [30, 30, 30]);
  // Act
  const started = performance.now();
  const lines = snapLinesFromPixels(data, w, h);
  const elapsed = performance.now() - started;
  // Assert: only the detection computation is measured; allocating the canvas, drawImage and getImageData
  // are not included (they are browser-side work that cannot run from node)
  console.log(`       (detection computation only for 5120x2880: ${elapsed.toFixed(0)}ms)`);
  assert.ok(positionsOf(lines.xs, w).includes(1000) && positionsOf(lines.xs, w).includes(4000), `xs=${positionsOf(lines.xs, w)}`);
  assert.ok(elapsed < 1000, `took ${elapsed}ms`);
});

check("a boundary where only alpha differs is picked up", () => {
  // Arrange: an opaque black (0,0,0,255) rectangle on transparent black (0,0,0,0).
  // RGB is 0 in every pixel, so without looking at alpha the difference is zero and not a single line appears
  const w = 400;
  const h = 300;
  const data = new Uint8Array(w * h * 4); // every pixel (0,0,0,0)
  for (let y = 50; y < 250; y++) {
    for (let x = 100; x < 300; x++) data[(y * w + x) * 4 + 3] = 255;
  }
  // Act
  const lines = snapLinesFromPixels(data, w, h);
  // Assert
  assert.ok(positionsOf(lines.xs, w).includes(100), `xs=${positionsOf(lines.xs, w)}`);
  assert.ok(positionsOf(lines.xs, w).includes(300), `xs=${positionsOf(lines.xs, w)}`);
  assert.ok(positionsOf(lines.ys, h).includes(50), `ys=${positionsOf(lines.ys, h)}`);
  assert.ok(positionsOf(lines.ys, h).includes(250), `ys=${positionsOf(lines.ys, h)}`);
});

check("scores of opaque images are the same as before alpha was introduced", () => {
  // Arrange: make the same picture with "every pixel opaque". The alpha difference is always 0, so
  // as long as the sum of the 4 channels is divided by 3, the scores should match the old ones.
  // The old values are guaranteed by the blank/fillRect-based tests, so here we directly check
  // that "changing alpha does not move the result"
  const w = 400;
  const h = 300;
  const opaque = blank(w, h, [250, 250, 250]);
  fillRect(opaque, w, 100, 50, 300, 250, [40, 90, 200]);
  // The same picture, with only alpha uniformly set to another value (128)
  const translucent = blank(w, h, [250, 250, 250]);
  fillRect(translucent, w, 100, 50, 300, 250, [40, 90, 200]);
  for (let i = 0; i < w * h; i++) translucent[i * 4 + 3] = 128;

  // Act
  const a = snapLinesFromPixels(opaque, w, h);
  const b = snapLinesFromPixels(translucent, w, h);

  // Assert: uniform alpha (whether 255 or 128) does not contribute to differences, so the result is the same
  assert.deepEqual(positionsOf(a.xs, w), positionsOf(b.xs, w));
  assert.deepEqual(positionsOf(a.ys, h), positionsOf(b.ys, h));
  assert.ok(positionsOf(a.xs, w).includes(100), `xs=${positionsOf(a.xs, w)}`);
});

// ---- Conversion to snap targets (snapPositions) ----

check("of lines too close together, only the stronger one remains", () => {
  // Arrange
  const runs = [
    { start: 100, end: 100, strength: 20 },
    { start: 110, end: 110, strength: 50 },
    { start: 400, end: 400, strength: 15 },
  ];
  // Act: tolerance 6 → minimum spacing 18
  const positions = snapPositions(runs, 1000, 6);
  // Assert: 100 and 110 are only 10 apart, so the stronger 110 remains
  assert.deepEqual(positions, [0, 110, 400, 1000]);
});

check("thinning does not separate the two boundaries of one line", () => {
  // Arrange: a 1px border (its two boundaries are only 1 apart)
  const runs = [{ start: 300, end: 301, strength: 90 }];
  // Act
  const positions = snapPositions(runs, 1000, 6);
  // Assert
  assert.deepEqual(positions, [0, 300, 301, 1000]);
});

check("image edges do not take part in thinning, so lines near the edge remain", () => {
  // Arrange: a line 3px from the image edge (a window frame, say)
  const runs = [{ start: 3, end: 3, strength: 90 }];
  // Act
  const positions = snapPositions(runs, 1000, 6);
  // Assert: it is not built so that the edge (0) has infinite strength and crushes the line
  assert.deepEqual(positions, [0, 3, 1000]);
});

check("lines taken from an image of a different size are discarded", () => {
  // Arrange: right after the image was replaced, the old image's (width 1000) lines remain
  const runs = [
    { start: 900, end: 900, strength: 90 },
    { start: 200, end: 200, strength: 80 },
  ];
  // Act: the new image is only 400 wide
  const positions = snapPositions(runs, 400, 6);
  // Assert: 900, which points outside the image, is not a snap target (the frame would jump outside the image)
  assert.deepEqual(positions, [0, 200, 400]);
});

check("even when scaled down, enough positions without snapping remain", () => {
  // Arrange: 1px rules every 60px on a 5K screenshot. Fitting it into a 1200x700 viewport gives
  // scale ≈ 0.234, and the tolerance spreads to 25.6 in image px.
  // (the real harm raised in review was that under this condition "86.7% of the positions where an edge can be placed are pulled onto rules")
  const w = 5120;
  const h = 2880;
  const data = blank(w, h, [255, 255, 255]);
  for (let x = 60; x < w; x += 60) fillRect(data, w, x, 0, x + 1, h, [80, 80, 80]);
  const scale = Math.min(1200 / w, 700 / h);
  const tolerance = 6 / scale;

  // Act
  const lines = snapLinesFromPixels(data, w, h);
  const positions = snapPositions(lines.xs, w, tolerance);

  // Assert: count, at 1 image px steps, how many positions snap to nothing
  let free = 0;
  for (let x = 0; x <= w; x++) {
    if (!positions.some((p) => Math.abs(p - x) <= tolerance)) free++;
  }
  const freeRatio = free / (w + 1);
  console.log(`       (scale ${scale.toFixed(3)} / ${positions.length} candidates / ${(freeRatio * 100).toFixed(1)}% free positions)`);
  assert.ok(freeRatio >= 0.25, `only ${(freeRatio * 100).toFixed(1)}% of positions are free`);
});

check("at 1x display, more lines are kept as snap targets than when scaled down", () => {
  // Arrange: use the same image as above at scale 1
  const w = 5120;
  const h = 2880;
  const data = blank(w, h, [255, 255, 255]);
  for (let x = 60; x < w; x += 60) fillRect(data, w, x, 0, x + 1, h, [80, 80, 80]);
  const lines = snapLinesFromPixels(data, w, h);

  // Act
  const atFullScale = snapPositions(lines.xs, w, 6);
  const atReducedScale = snapPositions(lines.xs, w, 6 / Math.min(1200 / w, 700 / h));

  // Assert: thinning follows the display scale (it is not baked into the cache)
  assert.ok(
    atFullScale.length > atReducedScale.length,
    `1x: ${atFullScale.length} / scaled down: ${atReducedScale.length}`
  );
});

console.log(failures === 0 ? "\nAll checks passed" : `\n${failures} check(s) failed`);
process.exit(failures === 0 ? 0 : 1);
