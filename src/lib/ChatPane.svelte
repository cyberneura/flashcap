<script lang="ts">
  // The chat pane on the right of the editor: a conversation with Claude Code / Codex about the image
  // that is open, in which the agent can also annotate it (the tools are in agentTools.ts).
  // The state and the agent process are in chat.svelte.ts; this is only the view.
  import { tick } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { handleCopyClick } from "$ai-chat/copy.ts";
  import { LINK_ATTRIBUTE, isExternalLink, renderMarkdown } from "$ai-chat/markdown.ts";
  import { shouldFollowBottom, type ScrollMetrics } from "$ai-chat/scroll.ts";
  import type { Item } from "$ai-chat/types.ts";
  import { AGENT_TOOLS_NAME } from "$lib/agentTools";
  import { chat, interrupt, newChat, removeQueued, respondPermission, resumeQueue, submit } from "$lib/chat.svelte";
  import { CHAT_AGENTS, chatAgentLabel, toolHint, toolLabel, type ChatAgent } from "$lib/chatSettings";
  import { historyActionForKey, type HistoryAction } from "$lib/editHistory";
  import { isModKey, isWindows } from "$lib/platform";

  let {
    hasImage,
    autofocus,
    onChangeAgent,
    onHistory,
    onClose,
  }: {
    /** An image is open (the agent can look at it) */
    hasImage: boolean;
    /** The user just opened the pane (as opposed to: it was open when the app started) */
    autofocus: boolean;
    onChangeAgent: (agent: ChatAgent) => void;
    /** Undo / Redo of the editor (the agent's edits are steps of its history) */
    onHistory: (action: HistoryAction) => void;
    onClose: () => void;
  } = $props();

  let rootEl = $state<HTMLElement | null>(null);
  let logEl = $state<HTMLDivElement | null>(null);
  let inputEl = $state<HTMLTextAreaElement | null>(null);

  const agentLabel = $derived(chatAgentLabel(chat.agent));

  const statusText = $derived.by(() => {
    const state = !chat.launched
      ? "Starts with your first message"
      : chat.starting || (!chat.ready && !chat.stopped)
        ? "Starting…"
        : chat.busy
          ? "Working…"
          : chat.ready
            ? "Ready"
            : "Stopped";
    return chat.usage ? `${state} · ${chat.usage}` : state;
  });

  // Whether new output scrolls the log to the end. Stops when the user scrolls up and resumes at the
  // bottom. The position is recorded on every scroll, so that the decision uses the position before
  // new items were appended
  let followBottom = true;
  let lastScroll: ScrollMetrics = { scrollTop: 0, scrollHeight: 0, clientHeight: 0 };
  const readScroll = (): ScrollMetrics => ({
    scrollTop: logEl?.scrollTop ?? 0,
    scrollHeight: logEl?.scrollHeight ?? 0,
    clientHeight: logEl?.clientHeight ?? 0,
  });
  function onLogScroll() {
    const metrics = readScroll();
    followBottom = shouldFollowBottom(followBottom, lastScroll, metrics);
    lastScroll = metrics;
  }

  // A cheap fingerprint of what the log shows: it changes when an item is added and while the last one streams
  const logVersion = $derived.by(() => {
    const last = chat.items[chat.items.length - 1];
    const tail =
      last && (last.kind === "text" || last.kind === "thinking")
        ? last.text.length
        : last && last.kind === "tool_use"
          ? (last.result?.length ?? -1)
          : 0;
    return `${chat.items.length}:${tail}:${chat.busy ? 1 : 0}:${chat.queue.length}`;
  });

  $effect(() => {
    void logVersion;
    void tick().then(() => {
      if (logEl && followBottom) {
        logEl.scrollTop = logEl.scrollHeight;
        lastScroll = readScroll();
      }
    });
  });

  // Shown while the chat is empty. A click puts the text in the input (it is not sent), so that it can be changed first
  const EXAMPLES = ["Blur the faces", "Put an arrow on the Save button", "Hide the email addresses"];

  function useExample(text: string) {
    chat.draft = text;
    inputEl?.focus();
  }

  function send() {
    const text = chat.draft;
    if (!text.trim()) return;
    followBottom = true;
    void submit(text);
  }

  // Keys pressed in the pane belong to the pane. The editor listens on window (Esc closes the window,
  // Delete removes the selected annotation, single letters switch tools), so a native listener on the
  // pane stops them before they get there. Svelte delegates `onkeydown` to the document, which this
  // also stops — so the input's own keys are handled here, not with an attribute on the textarea
  $effect(() => {
    const el = rootEl;
    if (!el) return;
    const onKeydown = (e: KeyboardEvent) => {
      e.stopPropagation();
      // While an IME is composing, Enter confirms and Esc cancels the composition
      if (e.isComposing || e.keyCode === 229) return;
      // ⌘Z / ⌘⇧Z with nothing typed: the user means the image (the agent's last edit), not the empty
      // input. With a draft, they stay the input's own undo / redo
      const history = historyActionForKey({ key: e.key, mod: isModKey(e), shift: e.shiftKey, alt: e.altKey }, isWindows);
      if (history && chat.draft === "") {
        e.preventDefault();
        onHistory(history);
        return;
      }
      // Esc leaves the pane: the editor's keys work again, and the next Esc closes the window as usual
      if (e.key === "Escape") {
        (document.activeElement as HTMLElement | null)?.blur();
        return;
      }
      // Enter sends; Shift+Enter is a line break
      if (e.target !== inputEl || e.key !== "Enter" || e.shiftKey) return;
      e.preventDefault();
      send();
    };
    const onKeyup = (e: KeyboardEvent) => e.stopPropagation();
    el.addEventListener("keydown", onKeydown);
    el.addEventListener("keyup", onKeyup);
    return () => {
      el.removeEventListener("keydown", onKeydown);
      el.removeEventListener("keyup", onKeyup);
    };
  });

  // Opening the pane puts the cursor in the input. Not when the pane was already open at startup:
  // the editor's keys (Esc, ⌘C, the tool letters) must work right after a capture
  $effect(() => {
    if (autofocus) inputEl?.focus();
  });

  function onLogClick(e: MouseEvent) {
    if (handleCopyClick(e)) return;
    const link = (e.target as Element | null)?.closest?.(`[${LINK_ATTRIBUTE}]`);
    const href = link?.getAttribute(LINK_ATTRIBUTE);
    if (href && isExternalLink(href)) {
      e.preventDefault();
      void openUrl(href).catch((err) => console.error("Failed to open the link:", err));
    }
  }

  type ToolItem = Extract<Item, { kind: "tool_use" }>;

  function toolResultPreview(item: ToolItem): string {
    const result = item.result ?? "";
    return result.length > 4000 ? `${result.slice(0, 4000)}…` : result;
  }

  // Only the turn in progress shows "Thinking…" (the text of the reasoning is not shown)
  function isLiveThinking(index: number): boolean {
    const item = chat.items[index];
    return chat.busy && item.kind === "thinking" && item.streaming && index === chat.items.length - 1;
  }

  const showWorking = $derived.by(() => {
    if (!chat.busy) return false;
    const last = chat.items[chat.items.length - 1];
    // Streaming text and a running tool show the progress themselves
    if (!last) return true;
    if (last.kind === "text" && last.streaming) return false;
    if (last.kind === "tool_use" && last.result === null) return false;
    if (last.kind === "permission" && !last.decision) return false;
    return true;
  });
</script>

<aside
  bind:this={rootEl}
  class="chat-pane flex w-90 shrink-0 flex-col border-l border-neutral-700 text-neutral-100"
  data-chat-pane
  aria-label="AI chat"
>
  <header class="flex items-center gap-2 border-b border-neutral-700 px-3 py-2">
    <i class="bi bi-chat-dots text-neutral-400"></i>
    <select
      class="chat-select"
      aria-label="Agent"
      value={chat.agent}
      disabled={chat.starting || chat.busy}
      onchange={(e) => onChangeAgent((e.currentTarget as HTMLSelectElement).value as ChatAgent)}
    >
      {#each CHAT_AGENTS as agent (agent.value)}
        <option value={agent.value}>{agent.label}</option>
      {/each}
    </select>
    <span class="min-w-0 flex-1 truncate text-[11px] text-neutral-400" title={chat.sessionDetail || statusText}>{statusText}</span>
    <button
      class="chat-icon-btn"
      onclick={() => void newChat()}
      disabled={chat.starting || (!chat.launched && chat.items.length === 0)}
      aria-label="New chat"
      title="New chat"
    >
      <i class="bi bi-plus-lg"></i>
    </button>
    <button class="chat-icon-btn" onclick={onClose} aria-label="Hide the chat" title="Hide the chat">
      <i class="bi bi-x-lg"></i>
    </button>
  </header>

  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div bind:this={logEl} class="flex-1 min-h-0 overflow-y-auto px-3 py-3" onscroll={onLogScroll} onclick={onLogClick}>
    {#if chat.items.length === 0 && chat.queue.length === 0}
      <p class="text-xs leading-relaxed text-neutral-400">
        Ask {agentLabel} about the image, or tell it what to change. It looks at the image and uses Flashcap's tools;
        every change can be undone with ⌘Z.
      </p>
      <div class="mt-2 flex flex-wrap gap-1.5">
        {#each EXAMPLES as example (example)}
          <button class="chat-example" onclick={() => useExample(example)}>{example}</button>
        {/each}
      </div>
      <p class="mt-2 text-xs leading-relaxed text-neutral-500">
        The image is sent to {chat.agent === "codex" ? "OpenAI" : "Anthropic"} through your own {agentLabel} login. Areas you have masked are not sent.
      </p>
      {#if !hasImage}
        <p class="mt-2 text-xs leading-relaxed text-amber-300/80">No image is open yet.</p>
      {/if}
    {/if}

    {#each chat.items as item, index (index)}
      {#if item.kind === "user"}
        <div class="chat-user">{item.text}</div>
      {:else if item.kind === "text"}
        <!-- renderMarkdown sanitizes (marked + DOMPurify): only the tags marked emits, links moved to data-href -->
        <div class="chat-markdown" class:streaming={item.streaming}>{@html renderMarkdown(item.text)}</div>
      {:else if item.kind === "thinking"}
        {#if isLiveThinking(index)}
          <div class="chat-meta chat-pulse">Thinking…</div>
        {/if}
      {:else if item.kind === "tool_use"}
        {@const tool = toolLabel(item.name, AGENT_TOOLS_NAME)}
        {@const hint = toolHint(item.input ?? {})}
        <details class="chat-tool" class:error={item.isError}>
          <summary>
            {#if item.result === null}
              <i class="bi bi-arrow-repeat chat-spin"></i>
            {:else if item.isError}
              <i class="bi bi-exclamation-triangle"></i>
            {:else}
              <i class="bi bi-check-lg"></i>
            {/if}
            <span class="font-medium">{tool.label}</span>
            {#if hint}<span class="truncate text-neutral-500">{hint}</span>{/if}
          </summary>
          <pre>{JSON.stringify(item.input ?? {}, null, 2)}</pre>
          {#if item.result !== null}
            <pre>{toolResultPreview(item)}</pre>
          {/if}
        </details>
      {:else if item.kind === "permission"}
        <div class="chat-ask">
          <div class="text-xs font-semibold text-amber-200">{agentLabel} wants to use {item.toolName}</div>
          {#if item.description}
            <div class="mt-1 text-xs text-neutral-200">{item.description}</div>
          {/if}
          <pre>{JSON.stringify(item.input ?? {}, null, 2)}</pre>
          {#if item.decision}
            <div class="chat-meta mt-2">
              {item.decision === "allow" ? "Allowed" : item.decision === "deny" ? "Denied" : "Cancelled"}
            </div>
          {:else}
            <div class="mt-2 flex gap-2">
              <button class="chat-btn primary" onclick={() => void respondPermission(item, "allow")}>Allow</button>
              <button class="chat-btn" onclick={() => void respondPermission(item, "deny")}>Deny</button>
            </div>
          {/if}
        </div>
      {:else if item.kind === "result"}
        <div class="chat-result" title={item.summary}></div>
      {:else if item.kind === "note"}
        <div class="chat-note" class:error={item.level === "error"}>{item.text}</div>
      {/if}
    {/each}

    {#if showWorking}
      <div class="chat-meta chat-pulse">Working…</div>
    {/if}

    {#if chat.queue.length > 0}
      <div class="mt-3 border-t border-neutral-700 pt-2">
        <div class="mb-1 flex items-center gap-2 text-[11px] text-neutral-400">
          <span>{chat.queueHeld ? "Waiting to be sent" : "Sent when the agent is ready"}</span>
          {#if chat.queueHeld && chat.ready && !chat.busy}
            <button class="chat-link" onclick={resumeQueue}>Send now</button>
          {/if}
        </div>
        {#each chat.queue as entry (entry.id)}
          <div class="chat-queued">
            <span class="min-w-0 flex-1 whitespace-pre-wrap break-words">{entry.text}</span>
            <button class="chat-icon-btn small" onclick={() => removeQueued(entry.id)} aria-label="Remove" title="Remove">
              <i class="bi bi-x"></i>
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </div>

  <div class="border-t border-neutral-700 p-2">
    <div class="flex items-end gap-2">
      <textarea
        bind:this={inputEl}
        bind:value={chat.draft}
        class="chat-input"
        rows={Math.min(8, Math.max(2, chat.draft.split("\n").length))}
        placeholder={hasImage ? `Message ${agentLabel}…` : "Open an image first, or just ask"}
        aria-label="Message"
        spellcheck="false"
      ></textarea>
      {#if chat.busy}
        <button class="chat-send stop" onclick={() => void interrupt()} aria-label="Stop" title="Stop">
          <i class="bi bi-stop-fill"></i>
        </button>
      {:else}
        <button class="chat-send" onclick={send} disabled={!chat.draft.trim()} aria-label="Send" title="Send (Enter)">
          <i class="bi bi-arrow-up"></i>
        </button>
      {/if}
    </div>
    <div class="mt-1 px-1 text-[10px] text-neutral-500">Enter to send · Shift+Enter for a new line</div>
  </div>
</aside>

<style>
  @reference "../app.css";

  .chat-pane {
    background: #1d1d1d;
    /* The editor's image area must not be selected along with a drag over the log */
    user-select: text;
    -webkit-user-select: text;
  }

  .chat-select {
    @apply h-7 rounded border border-neutral-600 bg-neutral-800 px-1 text-xs text-neutral-100;
  }

  .chat-select:disabled {
    @apply opacity-60;
  }

  .chat-icon-btn {
    @apply flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded border-none bg-transparent text-sm text-neutral-300;
  }

  .chat-icon-btn.small {
    @apply h-5 w-5 text-xs;
  }

  .chat-icon-btn:hover:not(:disabled) {
    @apply bg-neutral-700 text-white;
  }

  .chat-icon-btn:disabled {
    @apply cursor-not-allowed opacity-40;
  }

  .chat-user {
    @apply mb-2 mt-3 whitespace-pre-wrap break-words rounded-lg bg-blue-600/25 px-3 py-2 text-[13px] leading-relaxed text-neutral-50;
  }

  .chat-user:first-child {
    @apply mt-0;
  }

  .chat-meta {
    @apply my-1 text-[11px] text-neutral-400;
  }

  .chat-pulse {
    animation: chat-pulse 1.6s ease-in-out infinite;
  }

  @keyframes chat-pulse {
    0%,
    100% {
      opacity: 0.45;
    }
    50% {
      opacity: 1;
    }
  }

  .chat-spin {
    display: inline-block;
    animation: chat-spin 1s linear infinite;
  }

  @keyframes chat-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .chat-pulse,
    .chat-spin {
      animation: none;
    }
  }

  .chat-tool {
    @apply my-1 text-[11px] text-neutral-300;
  }

  .chat-tool summary {
    @apply flex cursor-pointer items-center gap-1.5 rounded px-1 py-0.5;
    list-style: none;
  }

  .chat-tool summary::-webkit-details-marker {
    display: none;
  }

  .chat-tool summary:hover {
    @apply bg-neutral-800;
  }

  .chat-tool.error summary {
    @apply text-red-300;
  }

  .chat-pane pre {
    @apply mt-1 max-h-48 overflow-auto rounded bg-neutral-900 p-2 text-[11px] text-neutral-300;
    font-family: ui-monospace, Menlo, Consolas, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .chat-ask {
    @apply my-2 rounded-md border border-amber-500/40 bg-amber-500/10 p-2.5;
  }

  .chat-btn {
    @apply cursor-pointer rounded border-none bg-neutral-600 px-3 py-1 text-xs text-neutral-100;
  }

  .chat-btn:hover {
    @apply bg-neutral-500;
  }

  .chat-btn.primary {
    @apply bg-blue-600 text-white;
  }

  .chat-btn.primary:hover {
    @apply bg-blue-500;
  }

  .chat-example {
    @apply cursor-pointer rounded-full border border-neutral-600 bg-transparent px-2.5 py-1 text-xs text-neutral-200;
  }

  .chat-example:hover {
    @apply border-neutral-400 bg-neutral-800;
  }

  .chat-link {
    @apply cursor-pointer border-none bg-transparent p-0 text-[11px] text-blue-300 underline;
  }

  .chat-result {
    @apply my-3 border-t border-neutral-700/70;
  }

  .chat-result:last-child {
    @apply mb-0;
  }

  .chat-note {
    @apply my-1 whitespace-pre-wrap break-words text-[11px] text-neutral-400;
  }

  .chat-note.error {
    @apply text-red-300;
  }

  .chat-queued {
    @apply mb-1 flex items-start gap-1 rounded border border-dashed border-neutral-600 px-2 py-1 text-xs text-neutral-300;
  }

  .chat-input {
    @apply min-w-0 flex-1 resize-none rounded-md border border-neutral-600 bg-neutral-900 px-2 py-1.5 text-[13px] leading-snug text-neutral-100 outline-none;
  }

  .chat-input:focus {
    @apply border-blue-500;
  }

  .chat-send {
    @apply flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-md border-none bg-blue-600 text-base text-white;
  }

  .chat-send:hover:not(:disabled) {
    @apply bg-blue-500;
  }

  .chat-send:disabled {
    @apply cursor-not-allowed bg-neutral-700 text-neutral-500;
  }

  .chat-send.stop {
    @apply bg-red-600;
  }

  .chat-send.stop:hover {
    @apply bg-red-500;
  }

  .chat-markdown {
    @apply my-1 text-[13px] leading-relaxed text-neutral-100;
    overflow-wrap: anywhere;
  }

  .chat-markdown :global(p),
  .chat-markdown :global(pre),
  .chat-markdown :global(ul),
  .chat-markdown :global(ol),
  .chat-markdown :global(table),
  .chat-markdown :global(blockquote),
  .chat-markdown :global(.code-block),
  .chat-markdown :global(.details) {
    margin: 0 0 6px;
  }

  .chat-markdown :global(> :last-child),
  .chat-markdown :global(li > :last-child),
  .chat-markdown :global(blockquote > :last-child) {
    margin-bottom: 0;
  }

  .chat-markdown :global(ul),
  .chat-markdown :global(ol) {
    padding-left: 20px;
  }

  .chat-markdown :global(ul) {
    list-style: disc;
  }

  .chat-markdown :global(ol) {
    list-style: decimal;
  }

  .chat-markdown :global(li) {
    margin: 2px 0;
  }

  .chat-markdown :global(code) {
    border-radius: 4px;
    background: #2b2b2b;
    padding: 1px 4px;
    font-family: ui-monospace, Menlo, Consolas, monospace;
    font-size: 12px;
  }

  .chat-markdown :global(pre) {
    max-height: 320px;
    overflow: auto;
    border-radius: 6px;
    background: #171717;
    padding: 8px 10px;
    font-family: ui-monospace, Menlo, Consolas, monospace;
    font-size: 12px;
    white-space: pre;
    overflow-wrap: normal;
  }

  .chat-markdown :global(pre code) {
    background: none;
    padding: 0;
    font-size: inherit;
  }

  .chat-markdown :global(h1),
  .chat-markdown :global(h2),
  .chat-markdown :global(h3),
  .chat-markdown :global(h4),
  .chat-markdown :global(h5),
  .chat-markdown :global(h6) {
    margin: 9px 0 4px;
    font-size: 14px;
    font-weight: 600;
    line-height: 1.4;
  }

  .chat-markdown :global(> :first-child) {
    margin-top: 0;
  }

  .chat-markdown :global(a) {
    cursor: pointer;
    color: #8cc5ff;
    text-decoration: underline;
  }

  .chat-markdown :global(table) {
    display: block;
    max-width: 100%;
    overflow-x: auto;
    border-collapse: collapse;
    font-size: 12px;
  }

  .chat-markdown :global(td),
  .chat-markdown :global(th) {
    border: 1px solid #404040;
    padding: 4px 8px;
    vertical-align: top;
  }

  .chat-markdown :global(th) {
    background: #2b2b2b;
    text-align: left;
    font-weight: 600;
  }

  .chat-markdown :global(blockquote) {
    border-left: 2px solid #525252;
    padding: 2px 10px;
    color: #a3a3a3;
  }

  .chat-markdown :global(hr) {
    margin: 8px 0;
    border: 0;
    border-top: 1px solid #404040;
  }

  .chat-markdown :global(.code-block) {
    position: relative;
  }

  .chat-markdown :global(.code-block > pre) {
    margin: 0;
  }

  /* The copy button the markdown renderer puts on every code block (copy.ts toggles .copied) */
  .chat-markdown :global(.copy-code) {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 22px;
    height: 22px;
    border: 0;
    border-radius: 4px;
    background: #404040;
    color: #d4d4d4;
    cursor: pointer;
    opacity: 0;
    font-family: "bootstrap-icons";
    font-size: 12px;
    line-height: 22px;
  }

  .chat-markdown :global(.code-block:hover .copy-code),
  .chat-markdown :global(.copy-code:focus-visible) {
    opacity: 1;
  }

  .chat-markdown :global(.copy-code::before) {
    content: "\F290"; /* bi-clipboard */
  }

  .chat-markdown :global(.copy-code.copied::before) {
    content: "\F633"; /* bi-check-lg */
  }
</style>
