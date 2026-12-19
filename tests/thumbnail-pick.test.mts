import assert from "node:assert/strict";
import { test } from "node:test";
import { pickImage, trashTargets, type Picked } from "../src/lib/thumbnailBrowser.ts";

const order = ["a", "b", "c", "d", "e"];
const none: Picked = { paths: [], anchor: null };

test("plain click picks just that image", () => {
  assert.deepEqual(pickImage({ paths: ["a", "c"], anchor: "a" }, order, "d", "plain"), {
    paths: ["d"],
    anchor: "d",
  });
});

test("toggle adds and removes, kept in list order", () => {
  let p = pickImage(none, order, "d", "toggle");
  p = pickImage(p, order, "b", "toggle");
  assert.deepEqual(p.paths, ["b", "d"]);
  p = pickImage(p, order, "d", "toggle");
  assert.deepEqual(p.paths, ["b"]);
  assert.equal(p.anchor, "d");
});

test("range runs from the anchor, either direction, and keeps the anchor", () => {
  const start = pickImage(none, order, "b", "plain");
  assert.deepEqual(pickImage(start, order, "d", "range"), { paths: ["b", "c", "d"], anchor: "b" });
  assert.deepEqual(pickImage(start, order, "a", "range").paths, ["a", "b"]);
  // Without an anchor (or one that left the list) it picks just the clicked one
  assert.deepEqual(pickImage(none, order, "c", "range").paths, ["c"]);
  assert.deepEqual(pickImage({ paths: ["x"], anchor: "x" }, order, "c", "range").paths, ["c"]);
});

test("paths that left the list are dropped", () => {
  assert.deepEqual(pickImage({ paths: ["gone", "a"], anchor: "a" }, order, "c", "toggle").paths, ["a", "c"]);
});

test("trashTargets uses the picked set only when the target is in it", () => {
  assert.deepEqual(trashTargets(["a", "c"], "c"), ["a", "c"]);
  assert.deepEqual(trashTargets(["a", "c"], "b"), ["b"]);
  assert.deepEqual(trashTargets([], "b"), ["b"]);
});
