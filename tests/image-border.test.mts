import assert from "node:assert/strict";
import { borderRectsOffMasks, borderRectsOnMasks, imageBorderRects, parseImageBorder, parseImageBorderColor } from "../src/lib/imageBorder.ts";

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

/** How often each pixel is covered */
function coverage(width: number, height: number, scale: number): number[][] {
  const grid = Array.from({ length: height }, () => Array<number>(width).fill(0));
  for (const r of imageBorderRects(width, height, scale)) {
    for (let y = r.y; y < r.y + r.height; y++) for (let x = r.x; x < r.x + r.width; x++) grid[y][x]++;
  }
  return grid;
}

check("all four sides have the same width, inside the image, without overlap", () => {
  for (const scale of [1, 2]) {
    for (const [w, h] of [[12, 9], [5, 5], [7, 30]]) {
      coverage(w, h, scale).forEach((row, y) =>
        row.forEach((count, x) => {
          const edge = Math.min(x, y, w - 1 - x, h - 1 - y);
          assert.equal(count, edge < scale ? 1 : 0, `${w}x${h} @${scale} (${x}, ${y})`);
        }),
      );
    }
  }
});

check("an image thinner than two borders is covered once, never outside", () => {
  assert.deepEqual(imageBorderRects(1, 1, 2), [{ x: 0, y: 0, width: 1, height: 1 }]);
  assert.deepEqual(imageBorderRects(100, 2, 1), [{ x: 0, y: 0, width: 100, height: 2 }]);
  assert.deepEqual(imageBorderRects(0, 0, 1), []);
});

check("on a mask, only the border inside it", () => {
  const border = imageBorderRects(20, 10, 1);
  assert.deepEqual(borderRectsOnMasks(border, []), []);
  assert.deepEqual(borderRectsOnMasks(border, [{ x: 5, y: 3, width: 4, height: 4 }]), []);
  // Over the left edge and sticking out, at fractional positions
  assert.deepEqual(borderRectsOnMasks(border, [{ x: -2.6, y: 3.4, width: 6, height: 4 }]), [{ x: 0, y: 3, width: 1, height: 4 }]);
});

check("the parts on and off the masks make up the whole border, without overlap", () => {
  const border = imageBorderRects(20, 10, 2);
  const masks = [{ x: -2.6, y: 3.4, width: 9, height: 4 }, { x: 15, y: -1, width: 9, height: 5 }];
  const count = (rects: { x: number; y: number; width: number; height: number }[], x: number, y: number) =>
    rects.filter((r) => x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height).length;
  const off = borderRectsOffMasks(border, masks);
  const on = borderRectsOnMasks(border, masks);
  for (let y = 0; y < 10; y++) {
    for (let x = 0; x < 20; x++) {
      const masked = (x < 6 && y >= 3 && y < 7) || (x >= 15 && y < 4);
      const edge = count(border, x, y);
      assert.equal(count(off, x, y), masked ? 0 : edge);
      assert.equal(count(on, x, y), masked ? edge : 0);
    }
  }
});

check("only #rrggbb is a color", () => {
  assert.equal(parseImageBorderColor("#a0B1c2"), "#a0B1c2");
  for (const bad of ["red", "#abc", "#12345678", "", null, 5, undefined]) assert.equal(parseImageBorderColor(bad), null);
});

check("a border from a project: missing is none, anything invalid is refused", () => {
  assert.equal(parseImageBorder(undefined), null);
  assert.deepEqual(parseImageBorder({ color: "#112233", extra: 1 }), { color: "#112233" });
  for (const bad of [null, "x", {}, { color: "red" }]) assert.equal(parseImageBorder(bad), undefined);
});

if (failures > 0) {
  console.log(`${failures} test(s) failed`);
  process.exit(1);
}
