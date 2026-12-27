import assert from "node:assert/strict";
import {
  continuesNudge,
  isNudgeKeyName,
  NUDGE_PAUSE_MS,
  nudgeForKey,
  nudgeHeldLost,
  nudgePressed,
  nudgeReleased,
  type NudgeKeyEvent,
  type NudgeRun,
} from "../src/lib/nudge.ts";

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

function key(k: string, over: Partial<NudgeKeyEvent> = {}): NudgeKeyEvent {
  return { key: k, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, isComposing: false, ...over };
}
const body = { tagName: "BODY" };

check("each arrow key moves 1 px in its direction", () => {
  assert.deepEqual(nudgeForKey(key("ArrowLeft"), body, 1), { dx: -1, dy: 0 });
  assert.deepEqual(nudgeForKey(key("ArrowRight"), body, 1), { dx: 1, dy: 0 });
  assert.deepEqual(nudgeForKey(key("ArrowUp"), body, 1), { dx: 0, dy: -1 });
  assert.deepEqual(nudgeForKey(key("ArrowDown"), body, 1), { dx: 0, dy: 1 });
});

check("Shift moves 10 px", () => {
  assert.deepEqual(nudgeForKey(key("ArrowLeft", { shiftKey: true }), body, 1), { dx: -10, dy: 0 });
  assert.deepEqual(nudgeForKey(key("ArrowDown", { shiftKey: true }), body, 1), { dx: 0, dy: 10 });
});

check("a Retina capture moves twice as many image px", () => {
  assert.deepEqual(nudgeForKey(key("ArrowRight"), body, 2), { dx: 2, dy: 0 });
  assert.deepEqual(nudgeForKey(key("ArrowUp", { shiftKey: true }), body, 2), { dx: 0, dy: -20 });
});

check("other modifiers and other keys are not a nudge", () => {
  for (const over of [{ metaKey: true }, { ctrlKey: true }, { altKey: true }]) {
    assert.equal(nudgeForKey(key("ArrowLeft", over), body, 1), null);
  }
  for (const k of ["a", "Enter", "PageUp", "Process", "toString"]) {
    assert.equal(nudgeForKey(key(k), body, 1), null);
    assert.equal(isNudgeKeyName(k), false);
  }
});

check("typing, form controls and IME composition keep their arrow keys", () => {
  for (const target of [{ tagName: "TEXTAREA" }, { tagName: "INPUT" }, { tagName: "SELECT" }, { isContentEditable: true }]) {
    assert.equal(nudgeForKey(key("ArrowLeft"), target, 1), null);
  }
  assert.equal(nudgeForKey(key("ArrowLeft", { isComposing: true }), body, 1), null);
});

/** One press and release of `key` on shape:a */
function tap(run: NudgeRun | null, key: string, down: number, up: number): NudgeRun | null {
  return nudgeReleased(nudgePressed(run, "shape:a", key, down), key, up);
}

check("presses close together share one Undo step, a pause after the release splits them", () => {
  assert.equal(continuesNudge(null, "shape:a", 1000), false);
  const run = tap(null, "ArrowLeft", 0, 1000);
  assert.equal(continuesNudge(run, "shape:a", 1000 + NUDGE_PAUSE_MS), true);
  assert.equal(continuesNudge(run, "shape:a", 1001 + NUDGE_PAUSE_MS), false);
});

check("while a key is held the step goes on, however long the first repeat takes", () => {
  let run: NudgeRun | null = nudgePressed(null, "shape:a", "ArrowLeft", 0);
  assert.equal(continuesNudge(run, "shape:a", 5000), true);
  // A second key joins, and the first one is still down after it is released
  run = nudgePressed(run, "shape:a", "ArrowUp", 5000);
  assert.deepEqual(run.held, ["ArrowLeft", "ArrowUp"]);
  run = nudgeReleased(run, "ArrowUp", 5100);
  assert.equal(continuesNudge(run, "shape:a", 9000), true);
  // Repeats do not pile up
  assert.deepEqual(nudgePressed(run, "shape:a", "ArrowLeft", 9000).held, ["ArrowLeft"]);
});

check("releasing a key that moved nothing does not extend the pause", () => {
  const run = tap(null, "ArrowLeft", 0, 0);
  assert.equal(nudgeReleased(run, "ArrowRight", NUDGE_PAUSE_MS + 100), run);
  assert.equal(nudgeReleased(null, "ArrowRight", 0), null);
});

check("a release that never arrives does not keep the step open", () => {
  const run = nudgeHeldLost(nudgePressed(null, "shape:a", "ArrowLeft", 0));
  assert.equal(continuesNudge(run, "shape:a", NUDGE_PAUSE_MS), true);
  assert.equal(continuesNudge(run, "shape:a", NUDGE_PAUSE_MS + 1), false);
  assert.equal(nudgeHeldLost(null), null);
});

check("another annotation starts a new step", () => {
  const run = nudgePressed(null, "shape:a", "ArrowLeft", 0);
  assert.equal(continuesNudge(run, "shape:b", 1), false);
  assert.deepEqual(nudgePressed(run, "step:a", "ArrowUp", 1), { target: "step:a", held: ["ArrowUp"], at: 1 });
});

if (failures > 0) {
  console.log(`${failures} failed`);
  process.exit(1);
}
