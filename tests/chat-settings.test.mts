import assert from "node:assert/strict";
import { CODEX_THREAD_PARAMS, chatAgentLabel, codexMcpToolsRemainMessage, parseChatAgent, toolHint, toolLabel } from "../src/lib/chatSettings.ts";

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

check("parseChatAgent: unset and unknown values are Claude Code", () => {
  assert.deepEqual([undefined, null, "", "codex", "claude", "Codex", "sh", 1].map(parseChatAgent), [
    "claude", "claude", "claude", "codex", "claude", "claude", "claude", "claude",
  ]);
  assert.deepEqual([chatAgentLabel("claude"), chatAgentLabel("codex")], ["Claude Code", "Codex"]);
});

check("Codex is started read-only and asks before anything more", () => {
  assert.deepEqual(CODEX_THREAD_PARAMS, { sandbox: "read-only", approvalPolicy: "untrusted" });
  assert.match(codexMcpToolsRemainMessage(["slack-mcp", "…"]), /MCP servers with tools \(slack-mcp, …\).*The chat was not started/);
});

check("toolLabel names Flashcap's tools in both agents' spellings and leaves the others", () => {
  assert.deepEqual(toolLabel("mcp__flashcap__add_annotations", "flashcap"), { label: "Add annotations", own: true });
  assert.deepEqual(toolLabel("flashcap.view_image", "flashcap"), { label: "Look at the image", own: true });
  assert.deepEqual(toolLabel("flashcap.new_tool", "flashcap"), { label: "new_tool", own: true });
  assert.deepEqual(toolLabel("Shell", "flashcap"), { label: "Shell", own: false });
  assert.deepEqual(toolLabel("mcp__other__add_annotations", "flashcap"), { label: "mcp__other__add_annotations", own: false });
});

check("toolHint summarizes what a call was given", () => {
  assert.equal(toolHint({ annotations: [{ type: "mask" }, { type: "mask" }, { type: "arrow" }] }), "2 × mask, arrow");
  assert.equal(toolHint({ changes: [{ id: "a", x: 1 }, { id: "b" }] }), "2 items");
  assert.equal(toolHint({ ids: ["a"] }), "1 item");
  assert.equal(toolHint({ all: true }), "all");
  assert.equal(toolHint({ region: { x: 10.4, y: 20, width: 300, height: 200 }, grid: true }), "area 10, 20, 300, 200 · grid");
  assert.equal(toolHint({ grid: true }), "grid");
  assert.equal(toolHint({ x: 0, y: 5, width: 100, height: 50 }), "100 × 50 at 0, 5");
  assert.equal(toolHint({ command: "ls -la", cwd: "/tmp" }), "ls -la");
  assert.equal(toolHint({}), "");
  assert.equal(toolHint({ annotations: "nope" }), "");
});

if (failures > 0) {
  console.log(`${failures} failure(s)`);
  process.exit(1);
}
