import assert from "node:assert/strict";
import { PIN_DRAG_SLOP, parsePinOpacity, pinDragStarted } from "../src/lib/pin.ts";

// A press becomes a drag only after the pointer travels the slop
assert.equal(pinDragStarted(10, 10, 11, 11), false);
assert.equal(pinDragStarted(10, 10, 10 + PIN_DRAG_SLOP, 10), true);

// Opacity from the menu event
assert.equal(parsePinOpacity(0.7), 0.7);
assert.equal(parsePinOpacity(0.4), 0.4);
assert.equal(parsePinOpacity(0), 1);
assert.equal(parsePinOpacity(2), 1);
assert.equal(parsePinOpacity("0.5"), 1);
console.log("pin tests passed");
