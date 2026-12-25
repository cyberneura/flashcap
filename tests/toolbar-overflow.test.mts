import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { OVERFLOW_ORDER, hiddenToolbarItems, toolbarContents, toolbarWidth } from "../src/lib/toolbarOverflow.ts";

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

// macOS with an image, shell commands and AI chat: everything the bar can hold
const FULL = toolbarContents({ file: true, zoom: true, ocr: true, record: true, shell: true, chat: true }).contents;
const { minWidth } = JSON.parse(
  readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"),
).app.windows[0];

check("nothing is hidden while everything fits, to the pixel", () => {
  const width = toolbarWidth(FULL);
  assert.equal(width, 704);
  assert.equal(hiddenToolbarItems(width, FULL, OVERFLOW_ORDER).size, 0);
  assert.notEqual(hiddenToolbarItems(width - 1, FULL, OVERFLOW_ORDER).size, 0);
});

check("the first hidden button also makes room for the … button", () => {
  // One button too narrow: hiding one and adding … gains nothing, so two go
  const hidden = hiddenToolbarItems(toolbarWidth(FULL) - 1, FULL, OVERFLOW_ORDER);
  assert.deepEqual([...hidden], ["folder", "pin"]);
});

check("every combination fits in the window's minimum width", () => {
  const keys = ["file", "zoom", "ocr", "record", "shell", "chat"] as const;
  for (let bits = 0; bits < 1 << keys.length; bits++) {
    const state = Object.fromEntries(keys.map((k, i) => [k, (bits & (1 << i)) !== 0])) as Record<(typeof keys)[number], boolean>;
    const { contents, present } = toolbarContents(state);
    const hidden = hiddenToolbarItems(minWidth, contents, present);
    const buttons = contents.buttons - hidden.size + (hidden.size > 0 ? 1 : 0);
    assert.ok(toolbarWidth({ ...contents, buttons }) <= minWidth, JSON.stringify(state));
  }
});

check("Toolbar.svelte has as many buttons and dividers as are counted", () => {
  const source = readFileSync(new URL("../src/lib/Toolbar.svelte", import.meta.url), "utf8");
  const bar = source.slice(source.indexOf("bind:clientWidth"), source.indexOf("<!-- What does not fit"));
  // The zoom group's two buttons are counted in its width
  const buttons = (bar.match(/class="tool-btn/g) ?? []).length - 2 + (bar.match(/<(ToolbarMenu|ShellCommandMenu)\b/g) ?? []).length;
  assert.equal(buttons, FULL.buttons);
  assert.equal((bar.match(/toolbar-divider/g) ?? []).length, FULL.dividers);
});

check("a button that is not on the bar is neither hidden nor counted", () => {
  // Windows: no OCR, no recording
  const contents = { buttons: 9, dividers: 3, zoom: true, path: true };
  const hidden = hiddenToolbarItems(400, contents, ["folder", "pin", "timer"]);
  assert.deepEqual([...hidden], ["folder", "pin", "timer"]);
});

check("nothing is hidden before the bar is measured", () => {
  assert.equal(hiddenToolbarItems(0, FULL, OVERFLOW_ORDER).size, 0);
});

if (failures > 0) process.exit(1);
