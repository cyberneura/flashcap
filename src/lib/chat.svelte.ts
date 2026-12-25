// The conversation with the chat agent (Claude Code / Codex) behind the chat pane.
//
// There is one conversation: the editor shows one image. The agent is the user's own CLI, started
// by Rust (`agent_process.rs`) and spoken to over its stdin / stdout; the protocol engines are the
// shared chat engine (`vendor/beckwell-ai-chat`, imported as `$ai-chat`). The tools the agent calls
// run in this page (`ChatSetup.tools`, built in +page.svelte) — the engine hands the calls over.
//
// The rules for queueing, stopping and restarting are Queryfolio's (`conversations.svelte.ts`),
// which took them from Astragal and Beckwell.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createClaudeProtocol } from "$ai-chat/claude.ts";
import { createCodexProtocol } from "$ai-chat/codex.ts";
import type { ChatHost, ChatProtocol, HostTools, Item, PermissionDecision, PermissionItem } from "$ai-chat/types.ts";
import { CODEX_THREAD_PARAMS, codexMcpToolsRemainMessage, type ChatAgent } from "./chatSettings.ts";

export interface QueuedMessage {
  id: number;
  text: string;
}

/** What the page supplies: the tools, and the text for the agent built from what the user typed */
export interface ChatSetup {
  tools: HostTools;
  /** Asked when the message is sent, not when it was typed: a queued message goes out later, and the image may have changed */
  prompt(text: string): string;
  /** The number of the image open in the editor. Also asked when the message is sent (`Conversation.turnImage`) */
  image(): number;
}

/** The turn started by the last dispatch, until its result arrives. Protocols report a turn that never started only by going idle without a result */
interface InFlight {
  started: boolean;
  fail(error?: unknown): void;
}

class Conversation {
  agent = $state<ChatAgent>("claude");
  items = $state<Item[]>([]);
  ready = $state(false);
  busy = $state(false);
  starting = $state(false);
  stopped = $state(false);
  /** Whether the agent process was started. The first message starts it, not opening the pane */
  launched = $state(false);
  usage = $state("");
  /** Model and settings reported by the agent when the session starts */
  sessionDetail = $state("");
  draft = $state("");
  /** Messages sent while the agent is answering, sent in order when it is idle */
  queue = $state<QueuedMessage[]>([]);
  /** Set by Stop, New chat and a failed turn, so that the queue does not start on its own */
  queueHeld = $state(false);

  process: number | null = null;
  protocol: ChatProtocol | null = null;
  sessionId: string | null = null;
  inFlight: InFlight | null = null;
  /** The image that was open when the last message was sent. The tools work on that one only (`assertTurnImage`) */
  turnImage: number | null = null;
  /** Advances with every fresh conversation (New chat, another agent, the chat turned off). What belongs to one conversation is kept per number */
  session = 0;

  /** A message typed now is queued instead of sent */
  get queueing(): boolean {
    // Not only `starting`: that ends when the process is spawned, and the agent is ready only later
    // (with Codex, a whole CLI start later). A message typed in between must wait, not be dropped
    const gettingReady = this.launched && !this.ready && !this.stopped;
    return this.busy || gettingReady || (this.queue.length > 0 && !this.queueHeld);
  }
}

export const chat = new Conversation();

let setup: ChatSetup | null = null;
let generation = 0;
let nextProcessId = 0;
let nextQueuedId = 0;
let initializing: Promise<void> | null = null;
let listeners: Promise<void> | null = null;
// Advanced by every step that starts or ends the agent (start, restart, closeChat). A step that wakes
// up after an await and finds another number was overtaken, and must not go on: a New chat whose stop
// was slow would otherwise start an agent over the one a later step started, and that one would be
// left running with nothing pointing at it
let lifecycle = 0;

/** Result summaries of a turn that completed normally (Claude Code: "success · …", Codex: "completed · …") */
const RESULT_SUCCESS = /^(?:success|completed)\b/;

const CLIENT_INFO = { name: "flashcap", title: "Flashcap", version: "0" };

export function configureChat(value: ChatSetup) {
  setup = value;
}

function note(text: string, error = false) {
  chat.items.push({ kind: "note", text, level: error ? "error" : "info" });
}

/** Registers the event listeners (once per page) */
function listening(): Promise<void> {
  listeners ??= (async () => {
    await listen<{ id: number; line: string }>("agent-event", ({ payload }) => {
      if (payload.id !== chat.process) return;
      try {
        chat.protocol?.handleMessage(JSON.parse(payload.line));
      } catch (e) {
        note(`Invalid agent message: ${String(e)}`, true);
      }
    });
    await listen<{ id: number; line: string }>("agent-stderr", ({ payload }) => {
      if (payload.id === chat.process) note(payload.line, true);
    });
    await listen<{ id: number; code: number | null }>("agent-exit", ({ payload }) => {
      if (payload.id !== chat.process) return;
      // A message that was on its way and that the agent never accepted goes back to the queue
      // (held). The exit can arrive before the failed write does, and after it nothing would put it back
      chat.inFlight?.fail();
      chat.process = null;
      chat.ready = false;
      chat.busy = false;
      chat.stopped = true;
      chat.inFlight = null;
      chat.queueHeld = true;
      note(`The agent exited (${payload.code ?? "unknown status"}). Use New chat to start it again.`, true);
    });
  })();
  return listeners;
}

/**
 * Synchronizes the process IDs and the generation with Rust, which ends an agent left over from a
 * previous load of the page. Every start awaits it
 */
function init(): Promise<void> {
  initializing ??= (async () => {
    await listening();
    const reset = await invoke<{ highestId: number; generation: number }>("agent_reset");
    nextProcessId = Math.max(nextProcessId, reset.highestId);
    generation = reset.generation;
  })();
  return initializing;
}

async function start(resume: string | null = null): Promise<void> {
  const c = chat;
  const turn = ++lifecycle;
  c.starting = true;
  c.ready = false;
  if (!setup) {
    c.starting = false;
    c.stopped = true;
    note("The chat is not set up", true);
    return;
  }
  try {
    await init();
  } catch (e) {
    if (turn !== lifecycle) return;
    c.starting = false;
    c.stopped = true;
    // Keep what is queued, but do not let it look like it is about to be sent
    c.queueHeld = true;
    note(String(e), true);
    return;
  }
  if (turn !== lifecycle) return;
  const id = ++nextProcessId;
  c.process = id;
  const live = () => c.process === id && !c.stopped;
  const host: ChatHost = {
    get items() {
      return c.items;
    },
    push(item) {
      if (!live()) return;
      c.items.push(item);
      if (item.kind === "result") {
        c.inFlight = null;
        // A turn that ended in an error or was interrupted holds the queue: the messages waiting
        // behind it usually depend on it. The turn itself was accepted, so it is not sent again
        if (!RESULT_SUCCESS.test(item.summary)) c.queueHeld = true;
      }
      // Nothing in the page can answer a question card: decline, so that the agent does not wait.
      // The item is taken back from the list: $state wrapped it, and only a change through that shows
      const pushed = c.items[c.items.length - 1];
      if (pushed?.kind === "question" && !pushed.decision) {
        pushed.decision = "declined";
        void c.protocol?.answerQuestion?.(pushed, null);
      }
    },
    note(text, level) {
      if (live()) note(text, level === "error");
    },
    scrollToBottom() {},
    async write(payload) {
      if (!live()) return false;
      try {
        await invoke("agent_write", { id, line: JSON.stringify(payload) });
        return live();
      } catch (e) {
        if (live()) {
          // The pipe to the agent is broken (its process is gone, or going). Nothing more can be sent:
          // stop it and say so, instead of a pane that waits for an agent that will never be ready
          note(String(e), true);
          host.startFailed?.();
        }
        return false;
      }
    },
    setBusy(busy) {
      if (!live()) return;
      c.busy = busy;
      if (!busy) afterIdle();
    },
    turnStarted() {
      if (live() && c.inFlight) c.inFlight.started = true;
    },
    setReady(ready) {
      if (!live()) return;
      c.ready = ready;
      if (ready) afterIdle();
    },
    setSession(session) {
      if (!live()) return;
      c.sessionId = session?.sessionId || null;
      c.sessionDetail = session ? [session.model, session.detail].filter(Boolean).join(" · ") : "";
    },
    setUsage(usage) {
      if (live()) c.usage = usage ?? "";
    },
    setWorkingDirectory() {},
    setCommands() {},
    setModels() {},
    clear() {
      if (live()) c.items = [];
    },
    restart(message) {
      if (!live()) return;
      note(message);
      void restart(c.sessionId);
    },
    interruptFailed(message) {
      if (live()) note(message, true);
    },
    // The agent runs but could not open its session (Codex: an MCP server with tools is left, or the
    // thread was refused). It will never be ready: stop it, so that the pane does not say "Starting…"
    // for good with messages piling up behind it
    startFailed() {
      if (!live()) return;
      // A message that was being sent and never reached the agent goes back to the queue (held),
      // like after any other failed send — before the turn is forgotten below
      c.inFlight?.fail();
      c.process = null;
      c.ready = false;
      c.busy = false;
      c.stopped = true;
      c.inFlight = null;
      c.queueHeld = true;
      note("The agent was stopped. Use New chat to try again.", true);
      invoke("agent_stop", { id }).catch((e) => console.error("Failed to stop the chat agent:", e));
    },
  };
  const options = {
    resume,
    // The pane keeps its items across a restart of the process
    replayHistory: false,
    async readClaudeSessions() {
      return "";
    },
    hostTools: setup.tools,
  };
  c.protocol =
    c.agent === "codex"
      ? createCodexProtocol(host, {
          ...options,
          clientInfo: CLIENT_INFO,
          threadParams: { ...CODEX_THREAD_PARAMS },
          // Rust switched the MCP servers of Codex's config off by name. The config Codex really read
          // can differ (a login shell that sets CODEX_HOME): ask Codex itself before the thread starts
          requireNoMcpTools: true,
          mcpToolsRemainMessage: codexMcpToolsRemainMessage,
        })
      : createClaudeProtocol(host, options);
  try {
    // Rust builds the command line for the provider passed here, the one whose protocol was created above
    const started = await invoke<{ cwd: string }>("agent_start", { id, generation, provider: c.agent });
    if (turn !== lifecycle || c.process !== id || c.stopped) {
      await invoke("agent_stop", { id });
      return;
    }
    c.protocol.start({ cwd: started.cwd });
  } catch (e) {
    if (c.process === id) {
      c.process = null;
      c.stopped = true;
      c.queueHeld = true;
      note(`${String(e)}. Use New chat to try again.`, true);
    }
  } finally {
    if (turn === lifecycle) c.starting = false;
  }
}

/** Starts the agent again: a fresh session (New chat, another agent), or the same session after the process had to be replaced (`resume`) */
async function restart(resume: string | null = null): Promise<void> {
  const c = chat;
  if (c.starting) return;
  if (!c.launched) {
    // Nothing is running yet: the new settings apply when the first message starts the agent
    c.items = [];
    return;
  }
  const turn = ++lifecycle;
  c.starting = true;
  c.queueHeld = true;
  c.stopped = true;
  c.ready = false;
  c.busy = false;
  c.inFlight = null;
  const old = c.process;
  c.process = null;
  if (old !== null) {
    try {
      await invoke("agent_stop", { id: old });
    } catch (e) {
      if (turn !== lifecycle) return;
      c.starting = false;
      note(String(e), true);
      return;
    }
  }
  // The chat was closed, or started again, while the old agent was being stopped
  if (turn !== lifecycle) return;
  if (!resume) {
    c.items = [];
    c.usage = "";
    c.sessionDetail = "";
    c.sessionId = null;
    c.session++;
  }
  c.stopped = false;
  await start(resume);
}

/** New chat: ends the agent and starts a fresh session. Queued messages stay, held */
export function newChat(): Promise<void> {
  return restart();
}

/** Another agent (a fresh session) */
export async function setChatAgent(agent: ChatAgent): Promise<void> {
  if (chat.agent === agent) return;
  chat.agent = agent;
  await restart();
}

/** The agent to start, before anything was sent (the saved setting). Ignored once a chat runs */
export function initChatAgent(agent: ChatAgent) {
  if (!chat.launched) chat.agent = agent;
}

/** Ends the agent and forgets the conversation (the chat was turned off in Preferences) */
export async function closeChat(): Promise<void> {
  const c = chat;
  lifecycle++;
  const old = c.process;
  c.process = null;
  c.protocol = null;
  c.stopped = false;
  c.launched = false;
  c.starting = false;
  c.ready = false;
  c.busy = false;
  c.inFlight = null;
  c.items = [];
  c.queue = [];
  c.queueHeld = false;
  c.usage = "";
  c.sessionDetail = "";
  c.sessionId = null;
  c.session++;
  if (old !== null) {
    try {
      await invoke("agent_stop", { id: old });
    } catch (e) {
      console.error("Failed to stop the chat agent:", e);
    }
  }
}

/** Sends a message, or queues it while the agent is answering or starting (and behind messages still waiting) */
export async function submit(text: string): Promise<void> {
  const c = chat;
  const request = text.trim();
  if (!request) return;
  if (!c.launched) {
    // The first message starts the agent; it is queued below and sent once the agent is ready
    c.launched = true;
    void start();
  }
  if (c.queueing) {
    if (c.queue.length === 0) c.queueHeld = false;
    c.queue.push({ id: ++nextQueuedId, text: request });
    c.draft = "";
    pump();
    return;
  }
  if (!c.ready) {
    // The agent exited or could not be started: the draft stays, and the user is told why nothing happens
    note("The agent is not running. Use New chat to start it again.", true);
    return;
  }
  const sending = dispatch(request);
  if (!sending) return;
  // Clear before awaiting: the user may type the next message or press Stop while this one is written
  c.draft = "";
  c.queueHeld = false;
  await sending;
}

/** Starts one message as a new turn. Null if it could not be started. `onFailed` runs only if the agent never accepted the message */
function dispatch(request: string, onFailed?: () => void): Promise<void> | null {
  const c = chat;
  if (!c.ready || c.busy || !c.protocol || !setup) return null;
  const protocol = c.protocol;
  const process = c.process;
  const prompt = setup.prompt(request);
  c.turnImage = setup.image();
  c.items.push({ kind: "user", text: request });
  c.busy = true;
  const record: InFlight = {
    started: false,
    fail(error?: unknown) {
      if (c.inFlight !== record || c.stopped || c.protocol !== protocol || c.process !== process) return;
      c.inFlight = null;
      c.busy = false;
      c.queueHeld = true;
      if (error !== undefined) note(String(error), true);
      // Only a message the agent never accepted goes back to the queue; one that started may already have edited the image
      if (!record.started) onFailed?.();
    },
  };
  c.inFlight = record;
  return protocol.send(prompt).then(
    () => {},
    (e) => record.fail(e),
  );
}

/** A macrotask, not a microtask: Claude Code reports idle before it pushes the result, and the result must be recorded before the next queued message starts */
function afterIdle() {
  const c = chat;
  const record = c.inFlight;
  if (!record && c.queue.length === 0) return;
  setTimeout(() => {
    // Idle without a result: the turn was rejected, could not be written, or failed
    if (record && c.inFlight === record && !c.busy) record.fail();
    pump();
  }, 0);
}

function pump() {
  const c = chat;
  const running = c.process !== null && !c.stopped;
  if (c.queue.length === 0 || c.queueHeld || c.busy || !c.ready || !running || c.starting) return;
  let request: string | null = null;
  while (c.queue.length > 0 && request === null) {
    const text = c.queue.shift()!.text.trim();
    if (text) request = text;
  }
  if (request === null) return;
  const text = request;
  // Keep a message that was not sent and wait for Resume instead of retrying in a loop
  const restore = () => {
    c.queue.unshift({ id: ++nextQueuedId, text });
    c.queueHeld = true;
  };
  if (!dispatch(text, restore)) restore();
}

/** Resume: lets the held queue start again */
export function resumeQueue() {
  chat.queueHeld = false;
  pump();
}

export function removeQueued(id: number) {
  const index = chat.queue.findIndex((entry) => entry.id === id);
  if (index >= 0) chat.queue.splice(index, 1);
}

/** Stop: interrupts the running turn. Pending approvals are declined first (the agent is waiting for them), and the queue is held */
export async function interrupt(): Promise<void> {
  const c = chat;
  const protocol = c.protocol;
  const process = c.process;
  const live = () => !c.stopped && c.protocol === protocol && c.process === process;
  if (!protocol || !live()) return;
  c.queueHeld = true;
  for (const item of c.items) {
    if (!live()) return;
    if (item.kind === "permission" && !item.decision) await respondPermission(item, "deny");
  }
  if (!live()) return;
  const interrupted = await protocol.interrupt();
  if (live() && !interrupted) note("Could not interrupt the agent. Use New chat to stop its process.", true);
}

/** Answers an approval request. The decision is recorded before it is written, so that a second click cannot send another answer */
export async function respondPermission(item: PermissionItem, decision: PermissionDecision): Promise<void> {
  const c = chat;
  if (c.stopped || !c.protocol || !c.items.includes(item) || item.decision) return;
  item.decision = decision;
  await c.protocol.respondPermission(item, decision);
}
