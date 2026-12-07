import assert from "node:assert/strict";
import {
  DEFAULT_TEXT_BACKGROUND_COLOR,
  measureTextLines,
  roundedRectPath,
  textBackgroundBox,
  textFont,
  textLayout,
  withTextBackgroundDefaults,
} from "../src/lib/textBox.ts";
import { parseProjectAnnotations } from "../src/lib/editableProject.ts";

const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);

// A fake canvas: every character is 0.5 em wide, ascent 0.9 em, descent 0.25 em
function fakeCtx(withMetrics = true) {
  const calls: string[] = [];
  return {
    calls,
    font: "",
    textBaseline: "",
    measureText(text: string) {
      const px = Number(/(\d+(?:\.\d+)?)px/.exec(this.font)![1]);
      calls.push(this.font);
      return withMetrics
        ? { width: text.length * px * 0.5, fontBoundingBoxAscent: px * 0.9, fontBoundingBoxDescent: px * 0.25 }
        : { width: text.length * px * 0.5 };
    },
  };
}

const text = (over: Record<string, unknown> = {}) => ({
  x: 10,
  y: 20,
  text: "hello",
  fontSize: 20,
  bold: true,
  italic: false,
  ...over,
});

// Layout: lines start at x + 4 and sit on the alphabetic baseline y + fontPx + i * lineHeight (same as the SVG)
{
  const l = textLayout(text({ text: "a\nb" }));
  assert.equal(l.textX, 14);
  assert.deepEqual(l.baselines, [40, 40 + 26]);
  assert.equal(l.fontPx, 20);
}

// Retina: everything scales with annotationScale
{
  const l = textLayout(text({ text: "a\nb" }), 2);
  assert.equal(l.textX, 18);
  assert.equal(l.fontPx, 40);
  assert.deepEqual(l.baselines, [60, 60 + 52]);
}

// Font string shared by both paths
assert.equal(textFont(text()), "900 20px -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif");
assert.equal(textFont(text({ bold: false, italic: true }), 2).startsWith("italic normal 40px "), true);

// One line: widest line + padding (0.3 em each side), ascent above the baseline and descent below + 0.15 em
{
  const t = text();
  const ctx = fakeCtx();
  const box = textBackgroundBox(textLayout(t), measureTextLines(ctx, t));
  near(box.x, 14 - 6);
  near(box.width, 5 * 10 + 12);
  near(box.y, 40 - 18 - 3);
  near(box.height, 18 + 5 + 6);
  near(box.radius, 5);
  assert.equal(ctx.textBaseline, "alphabetic");
}

// Several lines: one box, the widest line, from the first line's top to the last line's bottom
{
  const t = text({ text: "ab\nabcdef\na" });
  const box = textBackgroundBox(textLayout(t), measureTextLines(fakeCtx(), t));
  near(box.width, 6 * 10 + 12);
  near(box.y, 40 - 18 - 3);
  near(box.y + box.height, 40 + 2 * 26 + 5 + 3);
}

// Retina doubles the box (padding and radius follow the drawn size)
{
  const t = text();
  const one = textBackgroundBox(textLayout(t), measureTextLines(fakeCtx(), t));
  const two = textBackgroundBox(textLayout(t, 2), measureTextLines(fakeCtx(), t, 2));
  near(two.width, one.width * 2);
  near(two.height, one.height * 2);
  near(two.radius, one.radius * 2);
}

// Engines without font metrics fall back to 0.8 / 0.2 em
{
  const m = measureTextLines(fakeCtx(false), text());
  near(m.ascent, 16);
  near(m.descent, 4);
}

// The radius never exceeds half the box (a single narrow character)
{
  const t = text({ text: "i", fontSize: 100 });
  const box = textBackgroundBox(textLayout(t), measureTextLines(fakeCtx(), t));
  assert.ok(box.radius <= box.width / 2 && box.radius <= box.height / 2);
}

// The canvas path: starts after the top-left corner and closes
{
  const ops: string[] = [];
  roundedRectPath(
    {
      moveTo: (x, y) => ops.push(`M${x},${y}`),
      arcTo: (x1, y1, x2, y2, r) => ops.push(`A${x1},${y1},${x2},${y2},${r}`),
      closePath: () => ops.push("Z"),
    },
    { x: 0, y: 0, width: 100, height: 40, radius: 5 },
  );
  assert.deepEqual(ops, ["M5,0", "A100,0,100,40,5", "A100,40,0,40,5", "A0,40,0,0,5", "A0,0,100,0,5", "Z"]);
}

// Defaults for annotations saved before the field existed
{
  const t = withTextBackgroundDefaults({ id: "a" } as { id: string; background?: boolean; backgroundColor?: string });
  assert.equal(t.background, false);
  assert.equal(t.backgroundColor, DEFAULT_TEXT_BACKGROUND_COLOR);
  const on = withTextBackgroundDefaults({ background: true, backgroundColor: "#000000" });
  assert.equal(on.background, true);
  assert.equal(on.backgroundColor, "#000000");
}

// Editable projects: older texts (no background fields) read as OFF; present values are kept; wrong types are refused
{
  const base = {
    id: "t1", x: 1, y: 2, text: "hi", fontSize: 24, color: "#ff0000",
    bold: true, italic: false, whiteStroke: true, dropShadow: true,
  };
  const old = parseProjectAnnotations({ texts: [base] });
  assert.ok(old);
  assert.equal(old!.texts[0].background, false);
  assert.equal(old!.texts[0].backgroundColor, DEFAULT_TEXT_BACKGROUND_COLOR);
  const kept = parseProjectAnnotations({ texts: [{ ...base, background: true, backgroundColor: "#00ff00" }] });
  assert.equal(kept!.texts[0].background, true);
  assert.equal(kept!.texts[0].backgroundColor, "#00ff00");
  assert.equal(parseProjectAnnotations({ texts: [{ ...base, background: "yes" }] }), null);
  assert.equal(parseProjectAnnotations({ texts: [{ ...base, backgroundColor: 3 }] }), null);
}



// Background colors: only #rgb / #rrggbb, anything else falls back to the default
{
  const { parseTextBackgroundColor } = await import("../src/lib/textBox.ts");
  assert.equal(parseTextBackgroundColor("#000"), "#000");
  assert.equal(parseTextBackgroundColor("#12abEF"), "#12abEF");
  for (const bad of ["none", "red", "#12345", "#1234567", "", 3, null, undefined]) {
    assert.equal(parseTextBackgroundColor(bad), DEFAULT_TEXT_BACKGROUND_COLOR);
  }
  assert.equal(withTextBackgroundDefaults({ background: true, backgroundColor: "none" }).backgroundColor, DEFAULT_TEXT_BACKGROUND_COLOR);
}
console.log("text-box tests passed");
