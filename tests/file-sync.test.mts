import assert from "node:assert/strict";
import { fileHoldsState, type FileSyncState } from "../src/lib/fileSync.ts";

const loaded: FileSyncState = { generation: 3, base: "BASE", signature: "[]", settings: "[8,12,0.5]" };

// A fresh capture with nothing drawn: nothing to write, even after a settings change
assert.equal(fileHoldsState(loaded, { ...loaded }, false), true);
assert.equal(fileHoldsState(loaded, { ...loaded, settings: "[20,12,0.5]" }, false), true);

// Adding an annotation needs a write
const annotated = { ...loaded, signature: '[["arrow"]]' };
assert.equal(fileHoldsState(loaded, annotated, true), false);

// After that write the file holds the annotated state; the same state again is skipped
assert.equal(fileHoldsState(annotated, { ...annotated }, true), true);

// Removing every annotation after the write must write the plain image back
assert.equal(fileHoldsState(annotated, { ...loaded }, false), false);

// With annotations, a changed export setting changes the picture
assert.equal(fileHoldsState(annotated, { ...annotated, settings: "[20,12,0.5]" }, true), false);

// A crop (and undoing a crop that was already written) changes the base image
assert.equal(fileHoldsState(loaded, { ...loaded, base: "CROPPED" }, false), false);
assert.equal(fileHoldsState({ ...loaded, base: "CROPPED" }, { ...loaded }, false), false);
// Undoing a crop that was never written gets back to what the file holds
assert.equal(fileHoldsState(loaded, { ...loaded, base: "BASE" }, false), true);

// Unknown file state, or a state noted for another image, always writes
assert.equal(fileHoldsState(null, { ...loaded }, false), false);
assert.equal(fileHoldsState(loaded, { ...loaded, generation: 4 }, false), false);

console.log("file-sync: ok");
