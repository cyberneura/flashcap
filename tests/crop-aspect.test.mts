import assert from "node:assert/strict";
import {
  ASPECT_SQUARE,
  ASPECT_WIDESCREEN,
  MIN_CROP_SIZE,
  aspectRectFromCorner,
  aspectRectFromEdge,
  largestAspectRect,
  refitToAspect,
} from "../src/lib/cropAspect.ts";
import type { CropRect } from "../src/lib/types.ts";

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

const near = (a: number, b: number, tolerance = 1e-9) => Math.abs(a - b) <= tolerance;

/** Checks that the frame has the aspect ratio and fits inside the image */
function assertValid(rect: CropRect, aspect: number, bounds: { width: number; height: number }) {
  assert.ok(
    near(rect.width / rect.height, aspect, 1e-6),
    `ratio is ${(rect.width / rect.height).toFixed(4)}, not ${aspect.toFixed(4)}`
  );
  assert.ok(rect.x >= -1e-9, `x=${rect.x} is negative`);
  assert.ok(rect.y >= -1e-9, `y=${rect.y} is negative`);
  assert.ok(rect.x + rect.width <= bounds.width + 1e-9, `right edge ${rect.x + rect.width} sticks out`);
  assert.ok(rect.y + rect.height <= bounds.height + 1e-9, `bottom edge ${rect.y + rect.height} sticks out`);
}

const wide = { width: 1600, height: 900 };
const tall = { width: 600, height: 1200 };

check("the largest square frame fits the short side and is centered", () => {
  // Arrange / Act
  const rect = largestAspectRect(ASPECT_SQUARE, wide);
  // Assert
  assert.deepEqual(rect, { x: 350, y: 0, width: 900, height: 900 });
  assertValid(rect, ASPECT_SQUARE, wide);
});

check("the largest 16:9 frame fills the width on a portrait image", () => {
  // Arrange / Act
  const rect = largestAspectRect(ASPECT_WIDESCREEN, tall);
  // Assert
  assert.ok(near(rect.width, 600), `width=${rect.width}`);
  assert.ok(near(rect.height, 337.5), `height=${rect.height}`);
  assert.ok(near(rect.y, (1200 - 337.5) / 2), `y=${rect.y}`);
  assertValid(rect, ASPECT_WIDESCREEN, tall);
});

check("refitting an existing frame to the ratio keeps its center and stays inside", () => {
  // Arrange: a landscape frame centered at (500, 500)
  const rect: CropRect = { x: 300, y: 400, width: 400, height: 200 };
  // Act
  const fitted = refitToAspect(rect, ASPECT_SQUARE, wide);
  // Assert: it fits the smaller axis (height 200), so 200x200, and the center does not move
  assert.deepEqual(fitted, { x: 400, y: 400, width: 200, height: 200 });
  assertValid(fitted, ASPECT_SQUARE, wide);
});

check("when refitting would stick out of the image, the center shifts to fit", () => {
  // Arrange: a frame near the right edge
  const rect: CropRect = { x: 1400, y: 100, width: 200, height: 600 };
  // Act
  const fitted = refitToAspect(rect, ASPECT_SQUARE, wide);
  // Assert
  assertValid(fitted, ASPECT_SQUARE, wide);
  assert.ok(near(fitted.x + fitted.width, 1600), `right edge ${fitted.x + fitted.width}`);
});

check("dragging from a corner grows with the ratio, following the axis moved more", () => {
  // Arrange: top-left fixed, toward the bottom-right. Move a lot horizontally and only a little vertically
  const anchor = { x: 100, y: 100 };
  // Act
  const rect = aspectRectFromCorner(anchor, { x: 900, y: 200 }, ASPECT_SQUARE, wide);
  // Assert: it fits the larger one (width 800), so 800x800
  assert.deepEqual(rect, { x: 100, y: 100, width: 800, height: 800 });
  assertValid(rect, ASPECT_SQUARE, wide);
});

check("dragging a corner toward the top-left does not move the fixed corner", () => {
  // Arrange: fix the bottom-right (1000, 800) and drag toward the top-left
  const anchor = { x: 1000, y: 800 };
  // Act
  const rect = aspectRectFromCorner(anchor, { x: 400, y: 700 }, ASPECT_SQUARE, wide);
  // Assert: the fixed corner stays at the bottom-right
  assert.ok(near(rect.x + rect.width, 1000), `right edge ${rect.x + rect.width}`);
  assert.ok(near(rect.y + rect.height, 800), `bottom edge ${rect.y + rect.height}`);
  assertValid(rect, ASPECT_SQUARE, wide);
});

check("dragging a corner toward outside the image shrinks it with the ratio to fit", () => {
  // Arrange: fix the top-left and drag far beyond the outside of the image
  const anchor = { x: 1000, y: 100 };
  // Act
  const rect = aspectRectFromCorner(anchor, { x: 5000, y: 5000 }, ASPECT_SQUARE, wide);
  // Assert: there is only 600 to the right and 800 downward, so it fits at 600x600
  assert.deepEqual(rect, { x: 1000, y: 100, width: 600, height: 600 });
  assertValid(rect, ASPECT_SQUARE, wide);
});

check("the minimum size is kept even if the corner barely moves", () => {
  // Arrange / Act
  const rect = aspectRectFromCorner({ x: 100, y: 100 }, { x: 101, y: 101 }, ASPECT_WIDESCREEN, wide);
  // Assert
  assert.ok(rect.width >= MIN_CROP_SIZE - 1e-9, `width=${rect.width}`);
  assert.ok(rect.height >= MIN_CROP_SIZE - 1e-9, `height=${rect.height}`);
  assertValid(rect, ASPECT_WIDESCREEN, wide);
});

check("dragging the right edge derives the height from the ratio, and the vertical center does not move", () => {
  // Arrange: a frame with center y = 500
  const orig: CropRect = { x: 200, y: 400, width: 300, height: 200 };
  // Act
  const rect = aspectRectFromEdge(orig, "e", { x: 800, y: 0 }, ASPECT_SQUARE, wide);
  // Assert: the left edge is fixed, width 600 → height 600, center y stays 500
  assert.ok(near(rect.x, 200), `x=${rect.x}`);
  assert.ok(near(rect.width, 600), `width=${rect.width}`);
  assert.ok(near(rect.y + rect.height / 2, 500), `center y=${rect.y + rect.height / 2}`);
  assertValid(rect, ASPECT_SQUARE, wide);
});

check("dragging the left edge fixes the right edge", () => {
  // Arrange
  const orig: CropRect = { x: 400, y: 300, width: 300, height: 200 };
  // Act
  const rect = aspectRectFromEdge(orig, "w", { x: 100, y: 0 }, ASPECT_SQUARE, wide);
  // Assert
  assert.ok(near(rect.x + rect.width, 700), `right edge ${rect.x + rect.width}`);
  assertValid(rect, ASPECT_SQUARE, wide);
});

check("when the derived side does not fit in the image, it stops keeping the center and slides", () => {
  // Arrange: a small frame whose center y is near the top (y=50)
  const orig: CropRect = { x: 200, y: 20, width: 60, height: 60 };
  // Act: widen it to 900
  const rect = aspectRectFromEdge(orig, "e", { x: 1100, y: 0 }, ASPECT_SQUARE, wide);
  // Assert: not bound to the fixed center, it grows to 900x900 and moves toward the top to fit
  assert.ok(near(rect.width, 900), `width=${rect.width}`);
  assert.ok(near(rect.height, 900), `height=${rect.height}`);
  assert.ok(near(rect.y, 0), `y=${rect.y}`);
  assertValid(rect, ASPECT_SQUARE, wide);
});

check("an edge handle can grow the frame even when it touches the image edge", () => {
  // Arrange: a frame moved to the top edge with move (move clamps y to 0, so this always happens).
  // If the derived axis's upper bound were "the range it can grow while keeping the center", it would equal
  // the current height and the handle would be completely dead
  const atTop: CropRect = { x: 100, y: 0, width: 200, height: 200 };
  // Act
  const grown = [400, 800, 1600].map((px) =>
    aspectRectFromEdge(atTop, "e", { x: px, y: 0 }, ASPECT_SQUARE, wide)
  );
  // Assert: it grows the further you drag (it does not stay at the original 200)
  assert.ok(grown[0].width > atTop.width, `${grown[0].width} at x=400`);
  assert.ok(grown[1].width > grown[0].width, `${grown[1].width} at x=800`);
  assert.ok(grown[2].width > grown[1].width, `${grown[2].width} at x=1600`);
  for (const rect of grown) assertValid(rect, ASPECT_SQUARE, wide);
});

check("dragging an edge handle past the fixed edge does not grow it the other way", () => {
  // Arrange: grab the right edge of a frame whose left edge is fixed at x=400
  const orig: CropRect = { x: 400, y: 300, width: 300, height: 300 };
  // Act: move the pointer past the fixed edge to the left
  const widths = [500, 410, 400, 390, 300, 0].map(
    (px) => aspectRectFromEdge(orig, "e", { x: px, y: 0 }, ASPECT_SQUARE, wide).width
  );
  // Assert: it shrinks the further left it moves and stops at the minimum size (it does not overshoot and grow again)
  for (let i = 1; i < widths.length; i++) {
    assert.ok(widths[i] <= widths[i - 1] + 1e-9, `grew at ${widths[i - 1]} → ${widths[i]}`);
  }
  assert.ok(near(widths[widths.length - 1], MIN_CROP_SIZE), `final ${widths[widths.length - 1]}`);
});

check("dragging the top edge handle past the fixed edge does not grow it the other way", () => {
  // Arrange: grab the top edge of a frame whose bottom edge is fixed at y=600
  const orig: CropRect = { x: 400, y: 300, width: 300, height: 300 };
  // Act
  const heights = [400, 590, 600, 610, 900].map(
    (py) => aspectRectFromEdge(orig, "n", { x: 0, y: py }, ASPECT_SQUARE, wide).height
  );
  // Assert
  for (let i = 1; i < heights.length; i++) {
    assert.ok(heights[i] <= heights[i - 1] + 1e-9, `grew at ${heights[i - 1]} → ${heights[i]}`);
  }
  assert.ok(near(heights[heights.length - 1], MIN_CROP_SIZE), `final ${heights[heights.length - 1]}`);
});

check("a frame touching the left and right edges can also be grown with a vertical edge handle", () => {
  // Arrange
  const atLeft: CropRect = { x: 0, y: 300, width: 200, height: 200 };
  // Act
  const rect = aspectRectFromEdge(atLeft, "n", { x: 0, y: 0 }, ASPECT_SQUARE, wide);
  // Assert
  assert.ok(rect.height > atLeft.height, `height=${rect.height}`);
  assertValid(rect, ASPECT_SQUARE, wide);
});

check("dragging the bottom edge fixes the top edge, and the horizontal center does not move", () => {
  // Arrange
  const orig: CropRect = { x: 500, y: 100, width: 200, height: 100 };
  // Act
  const rect = aspectRectFromEdge(orig, "s", { x: 0, y: 500 }, ASPECT_WIDESCREEN, wide);
  // Assert
  assert.ok(near(rect.y, 100), `y=${rect.y}`);
  assert.ok(near(rect.x + rect.width / 2, 600), `center x=${rect.x + rect.width / 2}`);
  assertValid(rect, ASPECT_WIDESCREEN, wide);
});

check("the frame does not collapse even when the grabbed corner sits on the image's corner", () => {
  // Arrange: grab the nw handle of a full-image 16:9 frame → the anchor is the bottom-right corner itself.
  // The pointer is clamped into the image, so it equals the anchor and there is 0 room toward the bottom-right
  const anchor = { x: wide.width, y: wide.height };
  // Act
  const rect = aspectRectFromCorner(anchor, { x: wide.width, y: wide.height }, ASPECT_WIDESCREEN, wide);
  // Assert: it flips to the top-left where there is room and makes a minimum-size frame (not 0×0 with a NaN ratio)
  assert.ok(rect.width >= MIN_CROP_SIZE - 1e-9, `width=${rect.width}`);
  assert.ok(rect.height >= MIN_CROP_SIZE - 1e-9, `height=${rect.height}`);
  assert.ok(near(rect.x + rect.width, wide.width), `the fixed corner moved: ${rect.x + rect.width}`);
  assert.ok(near(rect.y + rect.height, wide.height), `the fixed corner moved: ${rect.y + rect.height}`);
  assertValid(rect, ASPECT_WIDESCREEN, wide);
});

check("at all 4 corners, it does not grow in a direction with no room", () => {
  // Arrange / Act / Assert
  for (const anchor of [
    { x: 0, y: 0 },
    { x: wide.width, y: 0 },
    { x: 0, y: wide.height },
    { x: wide.width, y: wide.height },
  ]) {
    for (const pointer of [
      { x: 0, y: 0 },
      { x: wide.width, y: 0 },
      { x: 0, y: wide.height },
      { x: wide.width, y: wide.height },
      { ...anchor },
    ]) {
      const rect = aspectRectFromCorner(anchor, pointer, ASPECT_SQUARE, wide);
      assert.ok(
        rect.width > 0 && rect.height > 0,
        `${JSON.stringify(rect)} for anchor=${JSON.stringify(anchor)} pointer=${JSON.stringify(pointer)}`
      );
      assertValid(rect, ASPECT_SQUARE, wide);
    }
  }
});

check("it does not collapse at a corner whose room is almost 0 due to rounding error", () => {
  // Arrange: the dimensions largestAspectRect returns can carry error, so imitate that
  const anchor = { x: wide.width - 4.5e-13, y: wide.height - 2e-13 };
  // Act
  const rect = aspectRectFromCorner(anchor, { x: wide.width, y: wide.height }, ASPECT_WIDESCREEN, wide);
  // Assert
  assert.ok(rect.width >= MIN_CROP_SIZE - 1e-9, `width=${rect.width}`);
  assertValid(rect, ASPECT_WIDESCREEN, wide);
});

check("with an edge handle too, it does not collapse when the grabbed edge sits on the image edge", () => {
  // Arrange: drag the right edge of a frame touching the image's right edge further outward
  const orig: CropRect = { x: 1000, y: 300, width: 600, height: 600 };
  // Act
  const rect = aspectRectFromEdge(orig, "e", { x: 5000, y: 0 }, ASPECT_SQUARE, wide);
  // Assert
  assert.ok(rect.width > 0 && rect.height > 0, JSON.stringify(rect));
  assertValid(rect, ASPECT_SQUARE, wide);
});

check("even if the image is smaller than the minimum-size frame, it does not stick out", () => {
  // Arrange: a tiny image that cannot fit even the 16:9 minimum frame (14.2 x 8)
  const tiny = { width: 6, height: 6 };
  // Act
  const drawn = aspectRectFromCorner({ x: 0, y: 0 }, { x: 5, y: 5 }, ASPECT_WIDESCREEN, tiny);
  const largest = largestAspectRect(ASPECT_WIDESCREEN, tiny);
  // Assert: fitting inside takes priority over the minimum size
  assertValid(drawn, ASPECT_WIDESCREEN, tiny);
  assertValid(largest, ASPECT_WIDESCREEN, tiny);
});

console.log(failures === 0 ? "\nAll checks passed" : `\n${failures} check(s) failed`);
process.exit(failures === 0 ? 0 : 1);
