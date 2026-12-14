import assert from "node:assert/strict";
import {
  ZOOM_MAX,
  ZOOM_MIN,
  ZOOM_STEPS,
  anchorScrollDelta,
  clampZoom,
  fitScale,
  stepZoom,
  wheelZoom,
  zoomActionForKey,
  zoomLabel,
} from "../src/lib/viewZoom.ts";

let failures = 0;
function check(name: string, fn: () => void) {
  try {
    fn();
    console.log(`ok - ${name}`);
  } catch (e) {
    failures++;
    console.log(`not ok - ${name}`);
    console.log(e);
  }
}

check("fit shrinks a large image and never enlarges a small one", () => {
  // A Retina full-screen capture in a 1400x800 viewport
  assert.equal(fitScale(2880, 1800, 1440, 800), 800 / 1800);
  assert.equal(fitScale(2880, 1000, 1440, 800), 0.5);
  assert.equal(fitScale(300, 200, 1440, 800), 1);
  // Nothing measured yet
  assert.equal(fitScale(0, 0, 1440, 800), 1);
  assert.equal(fitScale(300, 200, 0, 0), 1);
});

check("zoom in / out move to the next stop from any scale", () => {
  assert.equal(stepZoom(0.444, "in"), 0.5);
  assert.equal(stepZoom(0.444, "out"), 0.33);
  assert.equal(stepZoom(0.5, "in"), 0.67);
  assert.equal(stepZoom(0.5, "out"), 0.33);
  assert.equal(stepZoom(1, "in"), 1.5);
  assert.equal(stepZoom(1, "out"), 0.75);
  // A scale that is a stop up to rounding is that stop
  assert.equal(stepZoom(1 + 1e-9, "in"), 1.5);
  assert.equal(stepZoom(1 - 1e-9, "out"), 0.75);
});

check("zoom stops at both ends", () => {
  assert.equal(stepZoom(ZOOM_MAX, "in"), ZOOM_MAX);
  assert.equal(stepZoom(ZOOM_MIN, "out"), ZOOM_MIN);
  // A fit scale below the smallest stop is the lower end: zooming out neither pulls it up nor
  // stops at 10% on the way back
  assert.equal(stepZoom(0.05, "out", 0.05), 0.05);
  assert.equal(stepZoom(0.05, "in", 0.05), ZOOM_MIN);
  assert.equal(stepZoom(ZOOM_MIN, "out", 0.05), 0.05);
  assert.equal(stepZoom(0.25, "out", 0.05), ZOOM_MIN);
  // an ordinary fit scale does not change the stops
  assert.equal(stepZoom(ZOOM_MIN, "out", 0.4), ZOOM_MIN);
  assert.equal(ZOOM_STEPS[0], ZOOM_MIN);
  assert.equal(ZOOM_STEPS[ZOOM_STEPS.length - 1], ZOOM_MAX);
});

check("the wheel zooms in on scroll up and is clamped", () => {
  assert.ok(wheelZoom(1, -100) > 1);
  assert.ok(wheelZoom(1, 100) < 1);
  assert.equal(wheelZoom(1, 0), 1);
  // up then down by the same amount comes back
  assert.ok(Math.abs(wheelZoom(wheelZoom(1, -120), 120) - 1) < 1e-9);
  assert.equal(wheelZoom(ZOOM_MAX, -100), ZOOM_MAX);
  assert.equal(wheelZoom(ZOOM_MIN, 100), ZOOM_MIN);
  // one huge delta (line / page mode) does not jump across the whole range
  assert.ok(wheelZoom(1, -100000) < 2);
  assert.equal(wheelZoom(1, Number.NaN), 1);
});

check("clamp and label", () => {
  assert.equal(clampZoom(100), ZOOM_MAX);
  assert.equal(clampZoom(0), ZOOM_MIN);
  assert.equal(clampZoom(Number.NaN), 1);
  // a fit scale below the minimum is the floor instead
  assert.equal(clampZoom(0.01, 0.05), 0.05);
  assert.equal(clampZoom(0.05, 0.05), 0.05);
  assert.equal(clampZoom(0.01, 0.5), ZOOM_MIN);
  assert.equal(wheelZoom(0.05, 100, 0.05), 0.05);
  assert.equal(zoomLabel(0.5), "50%");
  assert.equal(zoomLabel(0.444), "44%");
  assert.equal(zoomLabel(2), "200%");
});

check("the point under the pointer stays there after zooming", () => {
  // Image edge at x=100 on screen, pointer at 300 -> image px 400 at scale 0.5
  const imageX = (300 - 100) / 0.5;
  // After zooming to 1 the edge is laid out at 20; the point would be at 420, so scroll by 120
  const delta = anchorScrollDelta(20, imageX, 1, 300);
  assert.equal(delta, 120);
  assert.equal(20 - delta + imageX * 1, 300);
});

check("keys: the modifier is required, Shift does not matter", () => {
  const key = (k: string, over = {}) => ({ key: k, mod: true, alt: false, ...over });
  assert.equal(zoomActionForKey(key("+")), "in");
  assert.equal(zoomActionForKey(key("=")), "in");
  assert.equal(zoomActionForKey(key("-")), "out");
  assert.equal(zoomActionForKey(key("0")), "fit");
  assert.equal(zoomActionForKey(key("1")), "actual");
  assert.equal(zoomActionForKey(key("2")), null);
  // typing these without the modifier is text, or nothing
  for (const k of ["+", "=", "-", "0", "1"]) {
    assert.equal(zoomActionForKey(key(k, { mod: false })), null);
    assert.equal(zoomActionForKey(key(k, { alt: true })), null);
  }
});

if (failures > 0) {
  console.log(`\n${failures} failed`);
  process.exit(1);
}
