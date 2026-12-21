import assert from "node:assert/strict";
import { DRAG_SLOP_PX, exceedsDragSlop, hitsText, textBBox, topmostTextAt } from "../src/lib/textHit.ts";

type Text = { id: string; x: number; y: number; text: string; fontSize: number };

const text = (over: Partial<Text> = {}): Text => ({
  id: "a",
  x: 0,
  y: 0,
  text: "hello",
  fontSize: 20,
  ...over,
});

// Box

{
  // A one-line box is characters x font-size x 0.6 plus padding. The height is one line.
  const bbox = textBBox(text({ text: "hello", fontSize: 20 }));
  assert.equal(bbox.width, 5 * 20 * 0.6 + 8);
  assert.equal(bbox.height, 20 * 1.3 + 8);
}

{
  // Multiple lines: the width of the longest line, and the height of all the lines
  const bbox = textBBox(text({ text: "ab\nabcd\na", fontSize: 10 }));
  assert.equal(bbox.width, 4 * 10 * 0.6 + 8);
  assert.equal(bbox.height, 10 * 1.3 * 3 + 8);
}

{
  // An empty annotation that has just started being typed still has a grabbable size. If it could not
  // be grabbed, it would stay on screen with no way to select or delete it.
  const bbox = textBBox(text({ text: "", fontSize: 20 }));
  assert.ok(bbox.width >= 40);
  assert.ok(bbox.height > 0);
  assert.ok(hitsText(text({ text: "" }), 5, 5));
}

// Hit testing

{
  const t = text({ x: 100, y: 50, text: "ab", fontSize: 10 });
  const bbox = textBBox(t);
  assert.ok(hitsText(t, 100, 50), "the top-left corner is inside");
  assert.ok(hitsText(t, 100 + bbox.width, 50 + bbox.height), "the bottom-right corner is inside too");
  assert.ok(!hitsText(t, 99, 50), "1px to the left is outside");
  assert.ok(!hitsText(t, 100, 49), "1px above is outside");
  assert.ok(!hitsText(t, 100 + bbox.width + 1, 50), "1px to the right is outside");
}

// Overlap

{
  // Later additions are drawn in front, so search from the end.
  const back = text({ id: "back", x: 0, y: 0 });
  const front = text({ id: "front", x: 0, y: 0 });
  assert.equal(topmostTextAt([back, front], 5, 5)?.id, "front");
}

{
  assert.equal(topmostTextAt([text({ x: 0, y: 0 })], 1000, 1000), null);
  assert.equal(topmostTextAt([], 0, 0), null);
}

// Drag threshold

{
  // The second press of a double-click also starts a move, so if a tiny finger wobble
  // counted as "moved", the text would shift and undo would be pushed every time editing opens.
  assert.ok(!exceedsDragSlop(0, 0, 1));
  assert.ok(!exceedsDragSlop(1, 1, 1));
  assert.ok(exceedsDragSlop(DRAG_SLOP_PX, 0, 1));
  assert.ok(exceedsDragSlop(0, -DRAG_SLOP_PX, 1), "direction does not matter");
}

{
  // Coordinates are natural resolution, so the more it is scaled down, the smaller the dx that reaches the threshold.
  // Without judging by the on-screen distance, the threshold would effectively grow only when scaled down.
  assert.ok(exceedsDragSlop(1, 0, 2), "at 2x display a 1px coordinate difference is 2px on screen");
  assert.ok(!exceedsDragSlop(1, 0, 0.5), "when scaled down the same coordinate difference does not reach it");
}

{
  // Even if scale comes in as 0, do not divide by 0
  assert.ok(!exceedsDragSlop(0, 0, 0));
  assert.ok(exceedsDragSlop(100, 0, 0));
}

{
  // On a Retina capture (scale 2) the glyphs are drawn at 2x, so the box doubles too, padding included
  const bbox = textBBox(text({ text: "hello", fontSize: 20 }), 2);
  assert.equal(bbox.width, (5 * 20 * 0.6 + 8) * 2);
  assert.equal(bbox.height, (20 * 1.3 + 8) * 2);
  const inDoubledBox = bbox.width - 1;
  assert.ok(!hitsText(text(), inDoubledBox, 1), "outside the box at scale 1");
  assert.ok(hitsText(text(), inDoubledBox, 1, 2), "inside the box at scale 2");
  assert.equal(topmostTextAt([text()], inDoubledBox, 1, 2)?.id, "a");
}

console.log("text-hit: ok");
