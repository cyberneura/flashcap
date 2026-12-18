// AI chat (CYBERNEURA: chat with Claude Code / Codex about the image, src/lib/chat.svelte.ts).
// The config keys and the values that are read back from the config file. Rust reads the first
// two as well (`agent_process::ENABLED_KEY` / `PANE_KEY`): keep the spelling the same.

/** bool, missing = OFF. The chat (toolbar button, pane, agent process) exists only while ON */
export const AI_CHAT_KEY = "ai_chat";
/** bool: the pane is open. `resize_window_for_image` makes room for it while it is */
export const AI_CHAT_PANE_KEY = "ai_chat_pane";
/** "claude" | "codex": the agent the next chat starts */
export const AI_CHAT_AGENT_KEY = "ai_chat_agent";

export type ChatAgent = "claude" | "codex";

export const CHAT_AGENTS: readonly { value: ChatAgent; label: string }[] = [
  { value: "claude", label: "Claude Code" },
  { value: "codex", label: "Codex" },
];

/** Unset and unknown values are Claude Code (the config file can be edited by hand) */
export function parseChatAgent(value: unknown): ChatAgent {
  return value === "codex" ? "codex" : "claude";
}

export function chatAgentLabel(agent: ChatAgent): string {
  return agent === "codex" ? "Codex" : "Claude Code";
}

/**
 * What Codex's thread is started with. Rust starts Codex with its own tools switched off
 * (`agent_process::chat_argv`); these are the second line of defence for whatever a Codex version
 * still leaves: nothing may write or use the network (`read-only`), and anything that wants more asks
 * in the chat pane (`untrusted`)
 */
export const CODEX_THREAD_PARAMS: Readonly<Record<string, unknown>> = { sandbox: "read-only", approvalPolicy: "untrusted" };

/** Shown when Codex still has an MCP server with tools after its servers were switched off (the chat does not start then) */
export function codexMcpToolsRemainMessage(servers: string[]): string {
  return (
    `Codex still has MCP servers with tools (${servers.join(", ")}). Flashcap starts Codex without them, ` +
    "because what they do is not limited to the image. The chat was not started. Use Claude Code, or remove these servers from Codex."
  );
}

const TOOL_LABELS: Record<string, string> = {
  view_image: "Look at the image",
  list_annotations: "List annotations",
  add_annotations: "Add annotations",
  update_annotations: "Change annotations",
  remove_annotations: "Remove annotations",
  read_text: "Read text",
  crop: "Crop",
};

/**
 * The name shown for a tool call. Flashcap's own tools arrive as `mcp__flashcap__<tool>` (Claude Code)
 * or `flashcap.<tool>` (Codex) and get a plain label; anything else keeps the agent's name for it
 */
export function toolLabel(name: string, toolsName: string): { label: string; own: boolean } {
  const own = name.startsWith(`mcp__${toolsName}__`)
    ? name.slice(`mcp__${toolsName}__`.length)
    : name.startsWith(`${toolsName}.`)
      ? name.slice(toolsName.length + 1)
      : null;
  if (own === null) return { label: name, own: false };
  return { label: TOOL_LABELS[own] ?? own, own: true };
}

/** A one-line summary of what a tool call was given (the pane shows the full input when opened) */
export function toolHint(input: Record<string, unknown>): string {
  if (typeof input.command === "string") return input.command;
  const list = Array.isArray(input.annotations) ? input.annotations : Array.isArray(input.changes) ? input.changes : null;
  if (list) {
    const types = list.map((item) => (typeof item === "object" && item !== null ? (item as { type?: unknown }).type : null));
    const named = types.filter((type): type is string => typeof type === "string");
    const counts = new Map<string, number>();
    for (const type of named) counts.set(type, (counts.get(type) ?? 0) + 1);
    if (counts.size > 0) return [...counts].map(([type, count]) => (count > 1 ? `${count} × ${type}` : type)).join(", ");
    return `${list.length} item${list.length === 1 ? "" : "s"}`;
  }
  if (Array.isArray(input.ids)) return `${input.ids.length} item${input.ids.length === 1 ? "" : "s"}`;
  if (input.all === true) return "all";
  const region = input.region;
  if (typeof region === "object" && region !== null) {
    const r = region as Record<string, unknown>;
    return `area ${[r.x, r.y, r.width, r.height].map((v) => (typeof v === "number" ? Math.round(v) : "?")).join(", ")}${input.grid === true ? " · grid" : ""}`;
  }
  if (input.grid === true) return "grid";
  if (["x", "y", "width", "height"].every((key) => typeof input[key] === "number")) {
    return `${Math.round(input.width as number)} × ${Math.round(input.height as number)} at ${Math.round(input.x as number)}, ${Math.round(input.y as number)}`;
  }
  return "";
}
