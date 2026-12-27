import assert from "node:assert/strict";
import {
  buildProjectInput,
  hasAnyAnnotation,
  parseProjectAnnotations,
  restoreProject,
  type ImageProject,
  type ProjectAnnotations,
} from "../src/lib/editableProject.ts";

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

const arrow = {
  id: "a1", startX: 1, startY: 2, endX: 30, endY: 40,
  color: "#ff0000", thickness: 4, whiteStroke: true, dropShadow: false, head: "none",
};
const stroke = { id: "p1", points: [{ x: 1, y: 1 }, { x: 5, y: 5 }], color: "#000", thickness: 2, whiteStroke: false, dropShadow: false };
const mask = { id: "m1", x: 0, y: 0, width: 10, height: 10, mode: "fill", color: "#000000" };
const shape = { id: "s1", type: "highlight", x: 0, y: 0, width: 10, height: 5, color: "#f00", thickness: 3, whiteStroke: false, dropShadow: false };
const text = { id: "t1", x: 3, y: 4, text: "hi", fontSize: 20, color: "#fff", bold: false, italic: true, whiteStroke: true, dropShadow: true, background: false, backgroundColor: "#FFFFFF" };
const step = { id: "n1", x: 9, y: 9, number: 1, color: "#f00", size: 32, whiteStroke: true, dropShadow: true };

const magnifier = {
  id: "z1", sx: 2, sy: 3, sw: 10, sh: 8, tx: 20, ty: 15, zoom: 2, shape: "circle", connector: true,
  color: "#f00", thickness: 4, whiteStroke: true, dropShadow: true,
};

const full = { arrows: [arrow], strokes: [stroke], masks: [mask], shapes: [shape], texts: [text], steps: [step], magnifiers: [magnifier] };

function project(overrides: Partial<ImageProject> = {}): ImageProject {
  return { data: "iVBORw0KGgo=", width: 40, height: 30, annotation_scale: 2, annotations: full, ...overrides };
}

check("parses every annotation kind", () => {
  assert.deepEqual(parseProjectAnnotations(full), full);
});

check("missing kinds read as empty (an older project without strokes)", () => {
  const parsed = parseProjectAnnotations({ arrows: [arrow] });
  assert.ok(parsed);
  assert.deepEqual(parsed.strokes, []);
  assert.deepEqual(parsed.steps, []);
  assert.deepEqual(parsed.magnifiers, []);
});

check("an arrow without head reads as the arrow shape (head is optional)", () => {
  const { head: _head, ...noHead } = arrow;
  assert.ok(parseProjectAnnotations({ arrows: [noHead] }));
});

check("a double-headed arrow is kept (CYBERNEURA-DEV-1591)", () => {
  assert.equal(parseProjectAnnotations({ arrows: [{ ...arrow, head: "both" }] })?.arrows[0].head, "both");
});

check("anything that is not a drawable annotation rejects the whole project", () => {
  assert.equal(parseProjectAnnotations(null), null);
  assert.equal(parseProjectAnnotations([]), null);
  assert.equal(parseProjectAnnotations({ arrows: "x" }), null);
  assert.equal(parseProjectAnnotations({ arrows: [{ ...arrow, id: "" }] }), null);
  assert.equal(parseProjectAnnotations({ arrows: [{ ...arrow, startX: "1" }] }), null);
  assert.equal(parseProjectAnnotations({ arrows: [{ ...arrow, head: "end" }] }), null);
  // bend (CYBERNEURA-DEV-1543): optional, kept when valid, a reason to open flat when not
  assert.deepEqual(parseProjectAnnotations({ arrows: [{ ...arrow, bend: { x: 1, y: 2 } }] })?.arrows[0].bend, { x: 1, y: 2 });
  assert.equal("bend" in parseProjectAnnotations({ arrows: [arrow] })!.arrows[0], false);
  for (const bad of [null, 5, [1, 2], { x: 1 }, { x: "1", y: 2 }, { x: 1, y: Infinity }]) {
    assert.equal(parseProjectAnnotations({ arrows: [{ ...arrow, bend: bad }] }), null);
  }
  assert.equal(parseProjectAnnotations({ masks: [{ ...mask, mode: "pixelate" }] }), null);
  assert.equal(parseProjectAnnotations({ shapes: [{ ...shape, type: "star" }] }), null);
  assert.equal(parseProjectAnnotations({ strokes: [{ ...stroke, points: [] }] }), null);
  assert.equal(parseProjectAnnotations({ strokes: [{ ...stroke, points: [{ x: 1 }] }] }), null);
  assert.equal(parseProjectAnnotations({ texts: [{ ...text, fontSize: Infinity }] }), null);
  assert.equal(parseProjectAnnotations({ steps: [null] }), null);
  assert.equal(parseProjectAnnotations({ arrows: [arrow], masks: null }), null);
  assert.equal(parseProjectAnnotations({ magnifiers: [{ ...magnifier, sw: 0 }] }), null);
  assert.equal(parseProjectAnnotations({ magnifiers: [{ ...magnifier, zoom: 100 }] }), null);
  assert.equal(parseProjectAnnotations({ magnifiers: [{ ...magnifier, shape: "star" }] }), null);
});

check("restores only a project matching the loaded image", () => {
  const restored = restoreProject(project(), 40, 30);
  assert.ok(restored);
  assert.equal(restored.annotationScale, 2);
  assert.equal(restored.data, "iVBORw0KGgo=");
  assert.deepEqual(restored.annotations, full);

  assert.equal(restoreProject(null, 40, 30), null);
  assert.equal(restoreProject(project(), 41, 30), null);
  assert.equal(restoreProject(project({ data: "" }), 40, 30), null);
  assert.equal(restoreProject(project({ annotation_scale: 0 }), 40, 30), null);
  assert.equal(restoreProject(project({ annotation_scale: 1.5 }), 40, 30), null);
  assert.equal(restoreProject(project({ annotations: { arrows: [] } }), 40, 30), null);
  assert.equal(restoreProject(project({ annotations: { arrows: [{ id: "x" }] } }), 40, 30), null);
});

const empty: ProjectAnnotations = { arrows: [], strokes: [], masks: [], shapes: [], texts: [], steps: [], magnifiers: [] };

check("the image border is kept and restored, also without annotations (CYBERNEURA-DEV-1662)", () => {
  const border = { color: "#CCCCCC" };
  const input = buildProjectInput(true, "b64", 40, 30, 2, empty, border);
  assert.deepEqual(input?.annotations, { ...empty, border });
  assert.deepEqual(restoreProject(project({ annotations: input?.annotations }), 40, 30)?.border, border);
  // An older project has none, an invalid one is not trusted
  assert.equal(restoreProject(project(), 40, 30)?.border, null);
  assert.equal(restoreProject(project({ annotations: { ...full, border: { color: "red" } } }), 40, 30), null);
});

check("builds a project only when ON and there is something to keep", () => {
  const annotations = parseProjectAnnotations(full)!;
  assert.deepEqual(buildProjectInput(true, "b64", 40, 30, 2, annotations), {
    originalBase64: "b64", width: 40, height: 30, annotationScale: 2, annotations,
  });
  assert.equal(buildProjectInput(false, "b64", 40, 30, 2, annotations), null);
  assert.equal(buildProjectInput(true, null, 40, 30, 2, annotations), null);
  assert.equal(buildProjectInput(true, "b64", 0, 30, 2, annotations), null);
  assert.equal(buildProjectInput(true, "b64", 40, 30, 2, empty), null);
  assert.equal(hasAnyAnnotation(empty), false);
});

if (failures > 0) {
  console.error(`${failures} test(s) failed`);
  process.exit(1);
}
