import assert from "node:assert/strict";
import {
  AgentMaskLedger,
  AGENT_ANNOTATION_TYPES,
  AGENT_TOOLS,
  AgentToolError,
  addAnnotations,
  assertTurnImage,
  chatPrompt,
  cropArea,
  gridLines,
  gridStep,
  hiddenImageRects,
  hiddenInView,
  listAnnotations,
  maskSignature,
  planView,
  removeAnnotations,
  updateAnnotations,
  viewCaption,
  visibleTextLines,
  type AgentToolContext,
} from "../src/lib/agentTools.ts";
import { parseProjectAnnotations, type ProjectAnnotations } from "../src/lib/editableProject.ts";
import type { MaskRect } from "../src/lib/types.ts";
import { roundedMaskRect } from "../src/lib/highlight.ts";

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

check("a turn may use only the image that was open when its message was sent", () => {
  assertTurnImage(3, 3);
  // Another image was opened, the image was closed, or nothing was sent yet
  for (const [turn, current] of [[3, 4], [0, 1], [null, 0]] as const) {
    assert.throws(
      () => assertTurnImage(turn, current),
      (e: unknown) => e instanceof AgentToolError && /wait for the user/.test(e.message) && !/view_image/.test(e.message),
    );
  }
});

const empty = (): ProjectAnnotations => ({ arrows: [], strokes: [], masks: [], shapes: [], texts: [], steps: [], magnifiers: [] });

function context(over: Partial<AgentToolContext> = {}): AgentToolContext {
  let serial = 0;
  return {
    imageWidth: 1000,
    imageHeight: 600,
    annotationScale: 1,
    arrow: { color: "#e32400", thickness: 4, whiteStroke: true, dropShadow: true, head: "start" },
    mask: { color: "#000000" },
    shape: { type: "rect", color: "#ff6a00", highlightColor: "#ffe600", spotlightDarkness: 0.5, thickness: 4, whiteStroke: true, dropShadow: true },
    text: { fontSize: 24, color: "#FF0000", bold: true, italic: false, whiteStroke: true, dropShadow: true, background: false, backgroundColor: "#FFFFFF" },
    step: { color: "#FF0000", size: 32, whiteStroke: true, dropShadow: true },
    magnifier: { zoom: 2, shape: "rect", connector: true },
    newId: () => `id${++serial}`,
    ...over,
  };
}

const fails = (fn: () => void, pattern: RegExp) => assert.throws(fn, (e) => e instanceof AgentToolError && pattern.test(e.message));

check("every tool has a name, a description and an object schema", () => {
  assert.deepEqual(
    AGENT_TOOLS.map((tool) => tool.name),
    ["view_image", "list_annotations", "add_annotations", "update_annotations", "remove_annotations", "read_text", "crop"],
  );
  for (const tool of AGENT_TOOLS) {
    assert.ok(tool.description.length > 20, tool.name);
    assert.equal(tool.inputSchema.type, "object", tool.name);
  }
});

check("a mask is a solid fill in the user's color unless a mode is given, and is clamped to the image", () => {
  const { next, changed } = addAnnotations(
    empty(),
    [
      { type: "mask", x: 10, y: 20, width: 30, height: 40 },
      { type: "mask", x: 950, y: -10, width: 100, height: 50, mode: "blur", color: "#fff" },
    ],
    context(),
  );
  assert.deepEqual(next.masks, [
    { id: "id1", x: 10, y: 20, width: 30, height: 40, mode: "fill", color: "#000000" },
    { id: "id2", x: 950, y: 0, width: 50, height: 40, mode: "blur", color: "#fff" },
  ]);
  assert.deepEqual(changed.map((a) => [a.id, a.type, a.mode]), [["id1", "mask", "fill"], ["id2", "mask", "blur"]]);
});

check("a mask does not take a fill color that would hide nothing from the user's setting", () => {
  // The config file can be edited by hand: `transparent` or a color with alpha is not a mask
  for (const color of ["transparent", "#00000000", "rgba(0,0,0,0.1)"]) {
    const { next } = addAnnotations(empty(), [{ type: "mask", x: 0, y: 0, width: 10, height: 10 }], context({ mask: { color } }));
    assert.equal(next.masks[0].color, "#000000", color);
  }
  const kept = addAnnotations(empty(), [{ type: "mask", x: 0, y: 0, width: 10, height: 10 }], context({ mask: { color: "#ff0000" } }));
  assert.equal(kept.next.masks[0].color, "#ff0000");
});

check("a mask outside the image, a bad mode and a bad color are refused", () => {
  fails(() => addAnnotations(empty(), [{ type: "mask", x: 2000, y: 0, width: 10, height: 10 }], context()), /annotations\[0\] \(mask\): is outside the image/);
  fails(() => addAnnotations(empty(), [{ type: "mask", x: 0, y: 0, width: 10, height: 10, mode: "pixelate" }], context()), /mode must be/);
  fails(() => addAnnotations(empty(), [{ type: "mask", x: 0, y: 0, width: 10, height: 10, color: "transparent" }], context()), /color must be a color/);
  fails(() => addAnnotations(empty(), [{ type: "mask", x: 0, y: 0, width: 0, height: 10 }], context()), /at least 1/);
});

check("an arrow's head is at (x2, y2): Flashcap's start point", () => {
  const { next, changed } = addAnnotations(empty(), [{ type: "arrow", x1: 100, y1: 200, x2: 300, y2: 50 }], context());
  assert.deepEqual(next.arrows, [
    { id: "id1", startX: 300, startY: 50, endX: 100, endY: 200, color: "#e32400", thickness: 4, whiteStroke: true, dropShadow: true, head: "start" },
  ]);
  // Told back in the form it was sent
  assert.deepEqual(changed, [{ id: "id1", type: "arrow", x1: 100, y1: 200, x2: 300, y2: 50, color: "#e32400", thickness: 4 }]);
});

check("a line keeps its direction, has no head, and a straight one has no bend key", () => {
  const { next } = addAnnotations(empty(), [{ type: "line", x1: 0, y1: 0, x2: 100, y2: 0, thickness: 2, bend: null }], context());
  assert.deepEqual(next.arrows[0], { id: "id1", startX: 0, startY: 0, endX: 100, endY: 0, color: "#e32400", thickness: 2, whiteStroke: true, dropShadow: true, head: "none" });
  assert.equal("bend" in next.arrows[0], false);
  const bent = addAnnotations(empty(), [{ type: "line", x1: 0, y1: 0, x2: 100, y2: 0, bend: { x: 50, y: 30 } }], context());
  assert.deepEqual(bent.next.arrows[0].bend, { x: 50, y: 30 });
  assert.deepEqual(bent.changed[0].bend, { x: 50, y: 30 });
});

check("a double_arrow has heads at both ends and keeps the agent's direction (CYBERNEURA-DEV-1591)", () => {
  const { next, changed } = addAnnotations(empty(), [{ type: "double_arrow", x1: 10, y1: 20, x2: 200, y2: 20 }], context());
  assert.deepEqual(next.arrows[0], { id: "id1", startX: 10, startY: 20, endX: 200, endY: 20, color: "#e32400", thickness: 4, whiteStroke: true, dropShadow: true, head: "both" });
  assert.deepEqual(changed, [{ id: "id1", type: "double_arrow", x1: 10, y1: 20, x2: 200, y2: 20, color: "#e32400", thickness: 4 }]);
  // and can be turned into a single arrow and back, seen in the same direction each time
  const single = updateAnnotations(next, [{ id: "id1", type: "arrow" }], context());
  assert.deepEqual(single.changed[0], { id: "id1", type: "arrow", x1: 10, y1: 20, x2: 200, y2: 20, color: "#e32400", thickness: 4 });
  assert.equal(single.next.arrows[0].head, "start");
  const back = updateAnnotations(single.next, [{ id: "id1", type: "double_arrow" }], context());
  assert.deepEqual([back.next.arrows[0].head, back.next.arrows[0].startX, back.next.arrows[0].endX], ["both", 10, 200]);
});

check("an arrow shorter than 5 px is refused (the editor discards those too)", () => {
  fails(() => addAnnotations(empty(), [{ type: "arrow", x1: 0, y1: 0, x2: 3, y2: 0 }], context()), /shorter than 5 px/);
});

check("shapes: the highlighter gets the highlight color and neither it nor the spotlight has border or shadow", () => {
  const rect = { x: 1, y: 2, width: 30, height: 40 };
  const { next } = addAnnotations(
    empty(),
    [{ type: "rect", ...rect }, { type: "ellipse", ...rect, color: "#00ff00" }, { type: "highlight", ...rect }, { type: "spotlight", ...rect }],
    context(),
  );
  assert.deepEqual(next.shapes.map((s) => [s.type, s.color, s.whiteStroke, s.dropShadow]), [
    ["rect", "#ff6a00", true, true],
    ["ellipse", "#00ff00", true, true],
    ["highlight", "#ffe600", false, false],
    ["spotlight", "#ff6a00", false, false],
  ]);
});

check("text takes the user's text settings; an empty text is refused", () => {
  const { next } = addAnnotations(empty(), [{ type: "text", x: 5, y: 6, text: "Click\nhere", fontSize: 32, background: true }], context());
  assert.deepEqual(next.texts[0], {
    id: "id1", x: 5, y: 6, text: "Click\nhere", fontSize: 32, color: "#FF0000", bold: true, italic: false,
    whiteStroke: true, dropShadow: true, background: true, backgroundColor: "#FFFFFF",
  });
  fails(() => addAnnotations(empty(), [{ type: "text", x: 0, y: 0, text: "  " }], context()), /text is required/);
});

check("steps are numbered in the order they are added, after the ones already there", () => {
  const first = addAnnotations(empty(), [{ type: "step", x: 10, y: 10 }], context());
  const second = addAnnotations(first.next, [{ type: "step", x: 20, y: 20 }, { type: "step", x: 30, y: 30, size: 48 }], context({ newId: (() => { let n = 1; return () => `more${++n}`; })() }));
  assert.deepEqual(second.next.steps.map((s) => [s.id, s.number, s.size]), [["id1", 1, 32], ["more2", 2, 32], ["more3", 3, 48]]);
  assert.deepEqual(second.changed.map((a) => a.number), [2, 3]);
});

check("a pen line uses the arrow tool's style and needs 2 points", () => {
  const { next } = addAnnotations(empty(), [{ type: "pen", points: [{ x: 0, y: 0 }, { x: 10, y: 5 }, { x: 20, y: 0 }] }], context());
  assert.deepEqual(next.strokes[0], { id: "id1", points: [{ x: 0, y: 0 }, { x: 10, y: 5 }, { x: 20, y: 0 }], color: "#e32400", thickness: 4, whiteStroke: true, dropShadow: true });
  fails(() => addAnnotations(empty(), [{ type: "pen", points: [{ x: 0, y: 0 }] }], context()), /at least 2 points/);
  fails(() => addAnnotations(empty(), [{ type: "pen", points: [{ x: 0, y: 0 }, { x: "1", y: 2 }] }], context()), /points\[1\] must be/);
});

check("a magnifier's lens is placed next to the source unless given", () => {
  const { next } = addAnnotations(
    empty(),
    [{ type: "magnifier", x: 100, y: 100, width: 50, height: 40 }, { type: "magnifier", x: 100, y: 100, width: 50, height: 40, zoom: 3, lensX: 400, lensY: 300 }],
    context(),
  );
  // placeLens: below-right with a 16 px gap
  assert.deepEqual([next.magnifiers[0].tx, next.magnifiers[0].ty, next.magnifiers[0].zoom], [166, 156, 2]);
  assert.deepEqual([next.magnifiers[1].tx, next.magnifiers[1].ty, next.magnifiers[1].zoom], [400, 300, 3]);
  assert.deepEqual([next.magnifiers[0].shape, next.magnifiers[0].connector, next.magnifiers[0].color], ["rect", true, "#ff6a00"]);
  fails(() => addAnnotations(empty(), [{ type: "magnifier", x: 0, y: 0, width: 4, height: 40 }], context()), /at least 8/);
  fails(() => addAnnotations(empty(), [{ type: "magnifier", x: 0, y: 0, width: 40, height: 40, zoom: 20 }], context()), /zoom must be between 1 and 8/);
});

check("one invalid item adds nothing, and the message names the item", () => {
  const state = empty();
  fails(
    () => addAnnotations(state, [{ type: "mask", x: 0, y: 0, width: 10, height: 10 }, { type: "rect", x: 0, y: "0", width: 10, height: 10 }], context()),
    /annotations\[1\] \(rect\): y must be a number/,
  );
  assert.deepEqual(state, empty());
  fails(() => addAnnotations(empty(), [{ type: "circle" }], context()), /type must be one of/);
  fails(() => addAnnotations(empty(), [], context()), /at least one item/);
  fails(() => addAnnotations(empty(), "mask", context()), /must be a list/);
  fails(() => addAnnotations(empty(), [{ type: "rect", x: 1e9, y: 0, width: 10, height: 10 }], context()), /far outside the image/);
  fails(() => addAnnotations(empty(), [{ type: "rect", x: NaN, y: 0, width: 10, height: 10 }], context()), /x must be a number/);
});

check("every annotation type can be added and comes back from listAnnotations with its id", () => {
  const rect = { x: 10, y: 10, width: 40, height: 40 };
  const inputs = [
    { type: "mask", ...rect }, { type: "arrow", x1: 0, y1: 0, x2: 50, y2: 50 }, { type: "line", x1: 0, y1: 0, x2: 50, y2: 50 },
    { type: "double_arrow", x1: 0, y1: 0, x2: 50, y2: 50 },
    { type: "rect", ...rect }, { type: "ellipse", ...rect }, { type: "highlight", ...rect }, { type: "spotlight", ...rect },
    { type: "text", x: 1, y: 1, text: "a" }, { type: "step", x: 1, y: 1 }, { type: "pen", points: [{ x: 0, y: 0 }, { x: 9, y: 9 }] },
    { type: "magnifier", ...rect },
  ];
  const { next } = addAnnotations(empty(), inputs, context());
  const listed = listAnnotations(next);
  assert.deepEqual([...listed.map((a) => a.type)].sort(), [...AGENT_ANNOTATION_TYPES].sort());
  assert.ok(listed.every((a) => typeof a.id === "string" && a.id !== ""));
  // What is listed can be sent back unchanged (the agent copies what it reads)
  const again = addAnnotations(empty(), listed.map(({ id: _id, number: _number, ...rest }) => rest), context());
  assert.deepEqual(listAnnotations(again.next).map(({ id: _id, ...rest }) => rest), listed.map(({ id: _id, ...rest }) => rest));
});

check("update changes only the given fields and keeps the styles the agent cannot set", () => {
  const start = addAnnotations(empty(), [{ type: "mask", x: 10, y: 10, width: 20, height: 20, mode: "blur" }, { type: "arrow", x1: 0, y1: 0, x2: 100, y2: 100 }], context());
  // The user's settings changed since: an update must not pick them up
  const later = context({ arrow: { color: "#0000ff", thickness: 8, whiteStroke: false, dropShadow: false, head: "none" }, mask: { color: "#ffffff" } });
  const { next, changed } = updateAnnotations(start.next, [{ id: "id1", x: 15, mode: "fill" }, { id: "id2", x2: 120 }], later);
  assert.deepEqual(next.masks[0], { id: "id1", x: 15, y: 10, width: 20, height: 20, mode: "fill", color: "#000000" });
  assert.deepEqual(next.arrows[0], { id: "id2", startX: 120, startY: 100, endX: 0, endY: 0, color: "#e32400", thickness: 4, whiteStroke: true, dropShadow: true, head: "start" });
  assert.deepEqual(changed.map((a) => a.id), ["id1", "id2"]);
});

check("update can turn an arrow into a line and a rect into an ellipse, but not a mask into a rect", () => {
  const start = addAnnotations(empty(), [{ type: "arrow", x1: 0, y1: 0, x2: 100, y2: 100 }, { type: "rect", x: 0, y: 0, width: 10, height: 10 }, { type: "mask", x: 0, y: 0, width: 10, height: 10 }], context());
  const { next } = updateAnnotations(start.next, [{ id: "id1", type: "line" }, { id: "id2", type: "ellipse" }], context());
  // The line keeps the direction the agent sees: (0, 0) to (100, 100)
  assert.deepEqual([next.arrows[0].head, next.arrows[0].startX, next.arrows[0].endX], ["none", 0, 100]);
  assert.equal(next.shapes[0].type, "ellipse");
  fails(() => updateAnnotations(start.next, [{ id: "id3", type: "rect" }], context()), /a mask cannot become a rect/);
});

check("update: an unknown id or an invalid change changes nothing; removing a bend straightens", () => {
  const start = addAnnotations(empty(), [{ type: "line", x1: 0, y1: 0, x2: 100, y2: 0, bend: { x: 50, y: 20 } }], context());
  fails(() => updateAnnotations(start.next, [{ id: "nope", x1: 1 }], context()), /no annotation with the id nope/);
  fails(() => updateAnnotations(start.next, [{ id: "id1", thickness: 0 }], context()), /thickness must be between/);
  fails(() => updateAnnotations(start.next, [{ x1: 1 }], context()), /id is required/);
  const { next } = updateAnnotations(start.next, [{ id: "id1", bend: null }], context());
  assert.equal("bend" in next.arrows[0], false);
});

check("update: moving a magnifier's source moves its lens along unless the lens is given", () => {
  const start = addAnnotations(empty(), [{ type: "magnifier", x: 100, y: 100, width: 50, height: 40 }], context());
  const moved = updateAnnotations(start.next, [{ id: "id1", x: 200 }], context());
  assert.deepEqual([moved.next.magnifiers[0].sx, moved.next.magnifiers[0].tx], [200, 266]);
  const restyled = updateAnnotations(updateAnnotations(start.next, [{ id: "id1", lensX: 500, lensY: 300 }], context()).next, [{ id: "id1", color: "#00ff00" }], context());
  assert.deepEqual([restyled.next.magnifiers[0].tx, restyled.next.magnifiers[0].ty, restyled.next.magnifiers[0].color], [500, 300, "#00ff00"]);
});

check("remove takes ids from any kind and renumbers the steps", () => {
  const start = addAnnotations(empty(), [{ type: "step", x: 1, y: 1 }, { type: "step", x: 2, y: 2 }, { type: "step", x: 3, y: 3 }, { type: "mask", x: 0, y: 0, width: 5, height: 5 }], context());
  const { next, removed, kept } = removeAnnotations(start.next, { ids: ["id2", "id4"] });
  assert.equal(removed, 2);
  assert.deepEqual(kept, []);
  assert.deepEqual(next.steps.map((s) => [s.id, s.number]), [["id1", 1], ["id3", 2]]);
  assert.deepEqual(next.masks, []);
  assert.equal(removeAnnotations(start.next, { all: true }).removed, 4);
  fails(() => removeAnnotations(start.next, {}), /Give ids, or all: true/);
  fails(() => removeAnnotations(start.next, { all: "yes" }), /Give ids, or all: true/);
});

check("remove: an id that matches nothing, or is not a string, removes nothing", () => {
  const start = addAnnotations(empty(), [{ type: "step", x: 1, y: 1 }, { type: "mask", x: 0, y: 0, width: 5, height: 5 }], context());
  fails(() => removeAnnotations(start.next, { ids: ["id1", "gone"] }), /no annotation with the id gone\. Nothing was removed/);
  fails(() => removeAnnotations(start.next, { ids: ["id2", 5] }), /ids must be a list of annotation ids/);
  fails(() => removeAnnotations(start.next, { ids: "id1" }), /ids must be a list/);
  // The state the calls were given is untouched
  assert.equal(start.next.steps.length + start.next.masks.length, 2);
});

// The page lets the agent edit only the masks it placed itself, in the state it left them in
const guardFor = (owned: MaskRect[]) => {
  const records = new Map(owned.map((mask) => [mask.id, maskSignature(mask)]));
  return (mask: MaskRect) => records.get(mask.id) === maskSignature(mask);
};

check("the agent cannot remove, move, shrink or weaken a mask the user placed", () => {
  const userMask: MaskRect = { id: "user", x: 100, y: 100, width: 200, height: 40, mode: "fill", color: "#000000" };
  const state = { ...addAnnotations(empty(), [{ type: "mask", x: 500, y: 300, width: 50, height: 50 }, { type: "rect", x: 10, y: 10, width: 50, height: 50 }], context()).next };
  state.masks = [userMask, ...state.masks];
  const guard = guardFor(state.masks.filter((m) => m.id !== "user"));

  fails(() => removeAnnotations(state, { ids: ["user"] }, guard), /The mask user was placed or changed by the user.*Nothing was removed/);
  // Named together with something removable: still nothing is removed
  fails(() => removeAnnotations(state, { ids: ["id2", "user"] }, guard), /only the user can remove it/);
  fails(() => updateAnnotations(state, [{ id: "user", x: 0, y: 590, width: 1, height: 1 }], context(), guard), /mask user was placed or changed by the user/);
  fails(() => updateAnnotations(state, [{ id: "user", mode: "mosaic" }], context(), guard), /only the user can change it/);
  // A change to something else in the same call is not applied either
  fails(() => updateAnnotations(state, [{ id: "id2", x: 20 }, { id: "user", color: "#ffffff" }], context(), guard), /changes\[1\]/);

  // all: true removes what the agent may remove and leaves the user's mask where it is
  const all = removeAnnotations(state, { all: true }, guard);
  assert.deepEqual(all.next.masks, [userMask]);
  assert.deepEqual([all.removed, all.kept], [2, ["user"]]);
  assert.equal(all.next.shapes.length, 0);
});

check("the agent can change and remove its own masks, also twice in one call", () => {
  const state = addAnnotations(empty(), [{ type: "mask", x: 500, y: 300, width: 50, height: 50, mode: "blur" }], context()).next;
  const guard = guardFor(state.masks);
  const moved = updateAnnotations(state, [{ id: "id1", x: 510 }, { id: "id1", mode: "fill" }], context(), guard);
  assert.deepEqual([moved.next.masks[0].x, moved.next.masks[0].mode], [510, "fill"]);
  // Reported once, in its final state
  assert.deepEqual(moved.changed.map((a) => [a.id, a.x, a.mode]), [["id1", 510, "fill"]]);
  assert.equal(removeAnnotations(state, { ids: ["id1"] }, guard).removed, 1);
});

check("an agent's mask the user has changed since is the user's", () => {
  const state = addAnnotations(empty(), [{ type: "mask", x: 500, y: 300, width: 50, height: 50 }], context()).next;
  const guard = guardFor(state.masks);
  // The user drags it over something else
  const dragged = { ...state, masks: [{ ...state.masks[0], x: 100 }] };
  fails(() => updateAnnotations(dragged, [{ id: "id1", x: 500 }], context(), guard), /placed or changed by the user/);
  fails(() => removeAnnotations(dragged, { ids: ["id1"] }, guard), /placed or changed by the user/);
  assert.deepEqual(removeAnnotations(dragged, { all: true }, guard).kept, ["id1"]);
  // Every field that says where a mask is and how it hides is part of the signature
  const changes: Partial<MaskRect>[] = [{ x: 501 }, { y: 301 }, { width: 51 }, { height: 51 }, { mode: "blur" }, { color: "#ffffff" }];
  for (const change of changes) {
    assert.notEqual(maskSignature(state.masks[0]), maskSignature({ ...state.masks[0], ...change }), JSON.stringify(change));
  }
});

check("AgentMaskLedger: the agent owns what it recorded, in that state and on that base image", () => {
  const ledger = new AgentMaskLedger();
  const own: MaskRect = { id: "own", x: 100, y: 100, width: 50, height: 50, mode: "fill", color: "#000000" };
  const user: MaskRect = { id: "user", x: 300, y: 100, width: 50, height: 50, mode: "fill", color: "#000000" };
  ledger.record(["own", undefined, "a-rect-id"], [own, user], 1);
  assert.equal(ledger.owns(own, 1), true);
  assert.equal(ledger.owns(user, 1), false);
  assert.equal(ledger.owns({ ...own, x: 150 }, 1), false);
  // Another base image (a crop): the same numbers are another place
  assert.equal(ledger.owns(own, 2), false);
  assert.deepEqual(ledger.owned([own, user], 1), ["own"]);
  ledger.clear();
  assert.equal(ledger.owns(own, 1), false);
});

check("AgentMaskLedger: a mask the user changed is the user's for good, also when the numbers come back", () => {
  const own: MaskRect = { id: "own", x: 100, y: 100, width: 50, height: 50, mode: "fill", color: "#000000" };
  const moved = { ...own, x: 150, y: 150 };

  // The user drags the mask over something else; the agent's next tool call sees that
  const ledger = new AgentMaskLedger();
  ledger.record(["own"], [own], 1);
  ledger.prune([moved], 1);
  // The agent crops by (50, 50): the mask is at (100, 100) again, on another base image
  assert.equal(ledger.owns(own, 2), false);
  // The crop is undone and the user drags it back: the same numbers on the same base image
  assert.equal(ledger.owns(own, 1), false);

  // Removed (Undo of the agent's add) while a tool call ran, then brought back by Redo
  const gone = new AgentMaskLedger();
  gone.record(["own"], [own], 1);
  gone.prune([], 1);
  assert.equal(gone.owns(own, 1), false);

  // A crop by hand with no tool call in between: the base is another one at the next prune
  const cropped = new AgentMaskLedger();
  cropped.record(["own"], [own], 1);
  cropped.prune([own], 2);
  assert.equal(cropped.owns(own, 2), false);
  assert.equal(cropped.owns(own, 1), false);

  // Untouched masks stay the agent's across tool calls
  const kept = new AgentMaskLedger();
  kept.record(["own"], [own], 1);
  kept.prune([own, moved], 1);
  kept.prune([own], 1);
  assert.equal(kept.owns(own, 1), true);
});

check("AgentMaskLedger: after the agent's own crop its masks are recorded again where they are now", () => {
  const ledger = new AgentMaskLedger();
  const own: MaskRect = { id: "own", x: 100, y: 400, width: 50, height: 50, mode: "fill", color: "#000000" };
  const userMoved: MaskRect = { id: "was-own", x: 150, y: 150, width: 50, height: 50, mode: "fill", color: "#000000" };
  ledger.record(["own", "was-own"], [own, { ...userMoved, x: 100, y: 100 }], 1);
  // The crop call: the user's move was seen (prune), the own ids are noted, the crop moves everything, they are recorded again
  ledger.prune([own, userMoved], 1);
  const ids = ledger.owned([own, userMoved], 1);
  assert.deepEqual(ids, ["own"]);
  const afterCrop = [{ ...own, x: 50, y: 350 }, { ...userMoved, x: 100, y: 100 }];
  ledger.record(ids, afterCrop, 2);
  assert.equal(ledger.owns(afterCrop[0], 2), true);
  // The mask the user had moved lands on its old numbers by the crop, and stays the user's
  assert.equal(ledger.owns(afterCrop[1], 2), false);
});


check("an annotation must be at least partly on the image, and not far outside it", () => {
  const add = (item: Record<string, unknown>) => addAnnotations(empty(), [item], context());
  // Sticking out is fine
  assert.equal(add({ type: "rect", x: -20, y: 550, width: 100, height: 100 }).next.shapes.length, 1);
  assert.equal(add({ type: "arrow", x1: -50, y1: 300, x2: 100, y2: 300 }).next.arrows.length, 1);
  assert.equal(add({ type: "spotlight", x: -100, y: -100, width: 1200, height: 800 }).next.shapes.length, 1);
  // Wholly outside: the user could neither see nor click it
  fails(() => add({ type: "rect", x: 1100, y: 10, width: 50, height: 50 }), /is outside the image \(1000 x 600\)/);
  fails(() => add({ type: "step", x: -50, y: -50 }), /is outside the image/);
  fails(() => add({ type: "text", x: 1500, y: 100, text: "a" }), /is outside the image/);
  fails(() => add({ type: "arrow", x1: 1100, y1: 0, x2: 1200, y2: 100 }), /is outside the image/);
  fails(() => add({ type: "pen", points: [{ x: -100, y: -100 }, { x: -50, y: -10 }] }), /is outside the image/);
  fails(() => add({ type: "magnifier", x: 100, y: 100, width: 50, height: 50, lensX: 1500, lensY: 100 }), /is outside the image/);
  // Far outside is a mistake of scale, and would make the export draw something of that size
  fails(() => add({ type: "highlight", x: 0, y: 0, width: 28800, height: 28800 }), /far outside the image/);
  fails(() => add({ type: "step", x: 2001, y: 100 }), /far outside the image/);
});

check("shapes and lines the editor would discard as too small are refused", () => {
  const add = (item: Record<string, unknown>) => addAnnotations(empty(), [item], context());
  fails(() => add({ type: "rect", x: 10, y: 10, width: 1, height: 1 }), /at least 4/);
  fails(() => add({ type: "highlight", x: 10, y: 10, width: 100, height: 3 }), /at least 4/);
  fails(() => add({ type: "pen", points: [{ x: 10, y: 10 }, { x: 10, y: 10 }] }), /shorter than 5 px/);
  assert.equal(add({ type: "pen", points: [{ x: 10, y: 10 }, { x: 13, y: 14 }] }).next.strokes.length, 1);
});

check("a tool setting that is not a color (a hand-edited config) is not passed on to an annotation", () => {
  const broken = context({
    arrow: { color: "invalid-color", thickness: 4, whiteStroke: true, dropShadow: true, head: "start" },
    shape: { type: "rect", color: "", highlightColor: "yellow", spotlightDarkness: 0.5, thickness: 4, whiteStroke: true, dropShadow: true },
    text: { fontSize: 24, color: "red", bold: true, italic: false, whiteStroke: true, dropShadow: true, background: true, backgroundColor: "white" },
    step: { color: "rgb(1,2,3)", size: 32, whiteStroke: true, dropShadow: true },
  });
  const rect = { x: 10, y: 10, width: 40, height: 40 };
  const { next } = addAnnotations(
    empty(),
    [{ type: "arrow", x1: 0, y1: 0, x2: 50, y2: 50 }, { type: "pen", points: [{ x: 0, y: 0 }, { x: 9, y: 9 }] }, { type: "rect", ...rect }, { type: "highlight", ...rect },
      { type: "text", x: 1, y: 1, text: "a" }, { type: "step", x: 1, y: 1 }, { type: "magnifier", ...rect }],
    broken,
  );
  assert.deepEqual(
    [next.arrows[0].color, next.strokes[0].color, next.shapes[0].color, next.shapes[1].color, next.texts[0].color, next.texts[0].backgroundColor, next.steps[0].color, next.magnifiers[0].color],
    ["#ff0000", "#ff0000", "#ff0000", "#ffe600", "#ff0000", "#ffffff", "#ff0000", "#ff0000"],
  );
  assert.ok(parseProjectAnnotations(next));
});

check("planView: the whole image is scaled down to the limit and never enlarged", () => {
  assert.deepEqual(planView(2880, 1800, undefined), { sx: 0, sy: 0, sw: 2880, sh: 1800, width: 1568, height: 980, scale: 1568 / 2880, whole: true });
  assert.deepEqual(planView(800, 600, null), { sx: 0, sy: 0, sw: 800, sh: 600, width: 800, height: 600, scale: 1, whole: true });
});

check("planView: a region is clamped to the image and enlarged up to 4x", () => {
  assert.deepEqual(planView(1000, 600, { x: 900.5, y: -20, width: 300, height: 100 }), { sx: 900, sy: 0, sw: 100, sh: 80, width: 400, height: 320, scale: 4, whole: false });
  const wide = planView(4000, 3000, { x: 0, y: 0, width: 3136, height: 100 });
  assert.equal(wide.scale, 0.5);
  fails(() => planView(1000, 600, { x: 1000, y: 0, width: 10, height: 10 }), /region is outside the image \(1000 x 600\)/);
  fails(() => planView(1000, 600, { x: 0, y: 0, width: "10", height: 10 }), /with numbers/);
  fails(() => planView(1000, 600, [0, 0, 10, 10]), /region must be/);
  // Rounding outward must not turn an empty area into a pixel
  fails(() => planView(1000, 600, { x: 10.25, y: 10, width: 0, height: 10 }), /width and a height above 0/);
  fails(() => planView(1000, 600, { x: 10.25, y: 10, width: -0.1, height: 10 }), /above 0/);
});

check("hiddenImageRects: the user's masks are blanked for the agent, the agent's own are not", () => {
  const userMask: MaskRect = { id: "user", x: 100.5, y: 50, width: 200, height: 40, mode: "blur", color: "#000000" };
  const ownMask: MaskRect = { id: "own", x: 600, y: 300, width: 50, height: 50, mode: "mosaic", color: "#000000" };
  const guard = guardFor([ownMask]);
  // Two image pixels wider on every side (masks are painted rounded), outward to whole pixels
  const rects = hiddenImageRects([userMask, ownMask], guard);
  assert.deepEqual(rects, [{ x: 98, y: 48, width: 205, height: 44 }]);
  // Whatever the mode: a fill mask is blanked in the base too (a blur the agent puts beside it must not reach under it)
  assert.equal(hiddenImageRects([{ ...userMask, mode: "fill" }], guard).length, 1);
  // Without a guard every mask may be edited, so none is hidden (the pure functions' default)
  assert.deepEqual(hiddenImageRects([userMask]), []);
  // The caption mentions the boxes only for a view that shows one
  assert.equal(hiddenInView(planView(2000, 1200, null), rects), 1);
  assert.equal(hiddenInView(planView(2000, 1200, { x: 250, y: 60, width: 100, height: 100 }), rects), 1);
  assert.equal(hiddenInView(planView(2000, 1200, { x: 1000, y: 600, width: 100, height: 100 }), rects), 0);
});

check("hiddenImageRects: the blanked area always contains the mask as it is painted", () => {
  // applyMasks paints roundedMaskRect; the stored numbers of a hand-drawn mask are fractions
  const guard = guardFor([]);
  let seed = 12345;
  const random = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
  for (let i = 0; i < 2000; i++) {
    const mask: MaskRect = { id: "m", x: random() * 500 - 20, y: random() * 500 - 20, width: random() * 80, height: random() * 80, mode: "blur", color: "#000000" };
    const painted = roundedMaskRect(mask);
    if (!painted) continue;
    const [hidden] = hiddenImageRects([mask], guard);
    assert.ok(
      hidden.x <= painted.x && hidden.y <= painted.y && hidden.x + hidden.width >= painted.x + painted.width && hidden.y + hidden.height >= painted.y + painted.height,
      JSON.stringify({ mask, painted, hidden }),
    );
  }
});

check("AgentMaskLedger: a mask the agent puts on a mask it does not own is not its own", () => {
  const user: MaskRect = { id: "user", x: 100, y: 100, width: 50, height: 20, mode: "fill", color: "#000000" };
  const onTop: MaskRect = { id: "top", x: 90, y: 90, width: 80, height: 40, mode: "blur", color: "#000000" };
  const beside: MaskRect = { id: "beside", x: 151, y: 100, width: 30, height: 20, mode: "blur", color: "#000000" };
  const apart: MaskRect = { id: "apart", x: 300, y: 100, width: 30, height: 20, mode: "blur", color: "#000000" };
  const ledger = new AgentMaskLedger();
  ledger.record(["top", "beside", "apart"], [user, onTop, beside, apart], 1);
  // Under these the agent was shown the blank, not the image: if the user removed their mask, the agent must not be the one who can uncover it
  assert.equal(ledger.owns(onTop, 1), false);
  assert.equal(ledger.owns(beside, 1), false);
  assert.equal(ledger.owns(apart, 1), true);
  // Its own masks may overlap each other
  const second: MaskRect = { ...apart, id: "second", x: 310 };
  ledger.record(["second"], [user, apart, second], 1);
  assert.equal(ledger.owns(second, 1), true);
  // Moving an own mask onto the user's gives it up
  const moved = { ...apart, x: 120 };
  ledger.record(["apart"], [user, moved], 1);
  assert.equal(ledger.owns(moved, 1), false);
});

check("a highlighter is kept to the part on the image", () => {
  const { next } = addAnnotations(empty(), [{ type: "highlight", x: -20, y: 580, width: 100, height: 100 }], context());
  assert.deepEqual([next.shapes[0].x, next.shapes[0].y, next.shapes[0].width, next.shapes[0].height], [0, 580, 80, 20]);
  fails(() => addAnnotations(empty(), [{ type: "highlight", x: -20, y: 598, width: 100, height: 100 }], context()), /less than 4 px on the image/);
  // Outlines may stick out as before
  const rect = addAnnotations(empty(), [{ type: "rect", x: -20, y: 580, width: 100, height: 100 }], context());
  assert.deepEqual([rect.next.shapes[0].x, rect.next.shapes[0].width], [-20, 100]);
});

check("gridStep picks a round spacing with a readable number of lines", () => {
  assert.deepEqual([100, 640, 1000, 1568, 2880, 5000, 37].map(gridStep), [10, 50, 100, 200, 500, 500, 5]);
});

check("gridLines are multiples of the step inside the shown area, at picture positions", () => {
  const plan = planView(2000, 1000, { x: 250, y: 100, width: 200, height: 100 });
  const { step, x, y } = gridLines(plan);
  assert.equal(step, 20);
  assert.deepEqual(x.map((line) => line.label), [260, 280, 300, 320, 340, 360, 380, 400, 420, 440]);
  assert.equal(x[0].at, (260 - 250) * plan.scale);
  assert.deepEqual(y.map((line) => line.label), [100, 120, 140, 160, 180, 200]);
  assert.equal(y[0].at, 0);
});

check("viewCaption says how picture positions become image positions", () => {
  assert.match(viewCaption(planView(800, 600, null), 800, 600, false, 0), /800 x 600 px and has 0 annotations\.\n.*full size/);
  const scaled = viewCaption(planView(2880, 1800, null), 2880, 1800, true, 1);
  assert.match(scaled, /has 1 annotation\./);
  assert.match(scaled, /scaled to 54\.4% \(1568 x 980\).*divide a position measured in the picture by 0\.5444/);
  assert.match(scaled, /grid lines and their numbers are image pixel coordinates/);
  assert.match(viewCaption(planView(1000, 600, { x: 100, y: 50, width: 100, height: 100 }), 1000, 600, false, 2), /area x 100 to 200, y 50 to 150 of the image, at 400%.*\(100, 50\) \+ position in the picture \/ 4/);
  assert.doesNotMatch(viewCaption(planView(800, 600, null), 800, 600, false, 0), /gray boxes/);
  assert.match(viewCaption(planView(800, 600, null), 800, 600, false, 1, 2), /gray boxes are areas the user has masked/);
});

check("visibleTextLines leaves out lines a mask touches", () => {
  const lines = [
    { text: "public", box: [10.4, 10.2, 100, 20] as [number, number, number, number] },
    { text: "secret-token", box: [10, 50, 100, 20] as [number, number, number, number] },
    { text: "next to it", box: [200, 50, 80, 20] as [number, number, number, number] },
  ];
  const visible = visibleTextLines(lines, [{ x: 100, y: 55, width: 50, height: 5 }]);
  // The boxes that are returned are rounded outward
  assert.deepEqual(visible, [{ text: "public", x: 10, y: 10, width: 101, height: 21 }, { text: "next to it", x: 200, y: 50, width: 80, height: 20 }]);
});

check("visibleTextLines tests the overlap before rounding, with a pixel to spare", () => {
  const mask = [{ x: 0, y: 0, width: 40, height: 40 }];
  const line = (box: number[]) => [{ text: "secret", box: box as [number, number, number, number] }];
  // Starts 0.4 px inside the mask: rounding x to 40 first would let it through
  assert.deepEqual(visibleTextLines(line([39.6, 1, 8, 8]), mask), []);
  // Touching the edge, and within a pixel of it
  assert.deepEqual(visibleTextLines(line([40, 1, 8, 8]), mask), []);
  assert.deepEqual(visibleTextLines(line([40.9, 1, 8, 8]), mask), []);
  assert.equal(visibleTextLines(line([42, 1, 8, 8]), mask).length, 1);
  // A box that cannot be tested is not sent
  assert.deepEqual(visibleTextLines(line([50, 50, NaN, 8]), mask), []);
  assert.deepEqual(visibleTextLines(line([50, 50, 8]), mask), []);
  assert.equal(visibleTextLines(line([50, 50, 8, 8]), []).length, 1);
});

check("cropArea rounds, clamps, and is null for the whole image", () => {
  assert.deepEqual(cropArea({ x: 10.2, y: 20.7, width: 100, height: 50 }, 1000, 600), { x: 10, y: 20, width: 101, height: 51 });
  assert.deepEqual(cropArea({ x: 900, y: 500, width: 500, height: 500 }, 1000, 600), { x: 900, y: 500, width: 100, height: 100 });
  assert.equal(cropArea({ x: -5, y: 0, width: 2000, height: 600 }, 1000, 600), null);
  fails(() => cropArea({ x: 0, y: 0, width: 10 }, 1000, 600), /crop needs x, y, width and height/);
  fails(() => cropArea({ x: 2000, y: 0, width: 10, height: 10 }, 1000, 600), /outside the image/);
  fails(() => cropArea({ x: 10.25, y: 10, width: 0, height: 10 }, 1000, 600), /above 0/);
  fails(() => cropArea({ x: 10, y: 10.5, width: 10, height: -0.1 }, 1000, 600), /above 0/);
});

check("chatPrompt puts the editor's state in front of the message", () => {
  assert.equal(
    chatPrompt("Blur the faces", { width: 1200, height: 800, annotations: 1 }),
    "<flashcap-context>\nThe image open in Flashcap is 1200 x 800 px and has 1 annotation. Use the flashcap tools to look at it (view_image) and to annotate it. The user may have changed it since your last turn.\n</flashcap-context>\n\nBlur the faces",
  );
  assert.match(chatPrompt("Hi", null), /No image is open in Flashcap right now\./);
});

if (failures > 0) {
  console.log(`${failures} failure(s)`);
  process.exit(1);
}
