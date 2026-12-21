import assert from "node:assert/strict";
import { collapseHome } from "../src/lib/homePath.ts";

{
  // Paths under the home folder are folded to ~
  assert.equal(collapseHome("/Users/alice/Pictures/shots", "/Users/alice"), "~/Pictures/shots");
  assert.equal(collapseHome("/Users/alice", "/Users/alice"), "~");
  // The same even if homeDir() returns it with a trailing separator
  assert.equal(collapseHome("/Users/alice/x", "/Users/alice/"), "~/x");
}

{
  // A different folder whose name merely starts with the same prefix is not folded
  assert.equal(collapseHome("/Users/alice2/x", "/Users/alice"), "/Users/alice2/x");
  // Outside home, left as is
  assert.equal(collapseHome("/Volumes/Share/x", "/Users/alice"), "/Volumes/Share/x");
}

{
  // Windows separators
  assert.equal(collapseHome("C:\\Users\\alice\\Pictures", "C:\\Users\\alice"), "~\\Pictures");
}

{
  // When home is unknown, do nothing
  assert.equal(collapseHome("/Users/alice/x", ""), "/Users/alice/x");
}

console.log("home-path: ok");
