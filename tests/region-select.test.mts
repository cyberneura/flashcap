import assert from "node:assert/strict";
import { CLICK_SLOP, dragRect, isDrag, toImageRect } from "../src/lib/regionSelect.ts";

// The drag rectangle

{
  // Dragging toward the bottom-right or the top-left gives the same rectangle
  assert.deepEqual(dragRect(10, 20, 110, 70, 1000, 800), { x: 10, y: 20, width: 100, height: 50 });
  assert.deepEqual(dragRect(110, 70, 10, 20, 1000, 800), { x: 10, y: 20, width: 100, height: 50 });
}

{
  // A pointer that left the screen is clamped to the edge
  assert.deepEqual(dragRect(900, 700, 1200, -50, 1000, 800), { x: 900, y: 0, width: 100, height: 700 });
}

// Telling a click from a drag

{
  assert.equal(isDrag(10, 10, 10, 10), false);
  assert.equal(isDrag(10, 10, 10 + CLICK_SLOP - 1, 10 + CLICK_SLOP - 1), false);
  assert.equal(isDrag(10, 10, 10 + CLICK_SLOP, 10), true);
  assert.equal(isDrag(10, 10, 10, 10 - CLICK_SLOP), true);
}

// Conversion to image pixels

{
  // At 1x (100% display), unchanged
  assert.deepEqual(toImageRect({ x: 10, y: 20, width: 30, height: 40 }, 1920, 1080, 1920, 1080), {
    x: 10,
    y: 20,
    width: 30,
    height: 40,
  });
}

{
  // A 150% monitor: a 1920x1080 image shown in 1280x720 CSS px
  assert.deepEqual(toImageRect({ x: 10, y: 20, width: 30, height: 40 }, 1280, 720, 1920, 1080), {
    x: 15,
    y: 30,
    width: 45,
    height: 60,
  });
}

{
  // Fractions are rounded outward (so the selected area is never cut short)
  assert.deepEqual(toImageRect({ x: 1, y: 1, width: 1, height: 1 }, 1280, 720, 1920, 1080), {
    x: 1,
    y: 1,
    width: 2,
    height: 2,
  });
}

{
  // The full screen is the full image. Overflow is trimmed
  assert.deepEqual(toImageRect({ x: 0, y: 0, width: 1280, height: 720 }, 1280, 720, 1920, 1080), {
    x: 0,
    y: 0,
    width: 1920,
    height: 1080,
  });
  assert.deepEqual(toImageRect({ x: 1270, y: 710, width: 50, height: 50 }, 1280, 720, 1920, 1080), {
    x: 1905,
    y: 1065,
    width: 15,
    height: 15,
  });
}

{
  // When the display size is not available (0), return empty. Do not divide by 0 and send NaN
  assert.deepEqual(toImageRect({ x: 1, y: 1, width: 1, height: 1 }, 0, 0, 1920, 1080), {
    x: 0,
    y: 0,
    width: 0,
    height: 0,
  });
}

console.log("region-select: ok");
