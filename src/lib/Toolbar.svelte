<script lang="ts">
  import "./toolbar.css";
  import type { AutoCopyMode } from "$lib/types";
  import { isWindows, shortcutLabel } from "$lib/platform";
  import ShellCommandMenu from "$lib/ShellCommandMenu.svelte";
  import type { ShellCommand } from "$lib/shellCommands";
  import ToolbarMenu from "$lib/ToolbarMenu.svelte";
  import { hiddenToolbarItems, toolbarContents } from "$lib/toolbarOverflow";
  import type { ZoomAction } from "$lib/viewZoom";

  let {
    hasImage,
    filePath,
    copyPathSuccess,
    copyImageSuccess,
    isCapturing,
    timerDelay,
    onCopyPath,
    onCopyImage,
    onPinToScreen,
    onOpenFolder,
    onCapture,
    onCaptureVideo,
    videoMode,
    ocrSuccessButton,
    ocrSelectionActive,
    onOcrFullImage,
    onOcrRegionSelect,
    onOcrCaptureRegion,
    onDragFile,
    highlightCapture,
    onHighlightEnd,
    autoCopyMode,
    onChangeAutoCopyMode,
    shellCommands,
    onRunShellCommand,
    onOpenShellLogs,
    sidebarVisible,
    viewZoomLabel,
    viewZoomFitted,
    onZoomView,
    sidebarToggleReady,
    onToggleSidebar,
    chatAvailable,
    chatVisible,
    chatBusy,
    onToggleChat,
  }: {
    hasImage: boolean;
    filePath: string | null;
    copyPathSuccess: boolean;
    copyImageSuccess: boolean;
    isCapturing: boolean;
    timerDelay: number;
    onCopyPath: () => void;
    onCopyImage: () => void;
    onPinToScreen: () => void;
    onOpenFolder: () => void;
    ocrSuccessButton: "full" | "region" | "capture" | null;
    ocrSelectionActive: boolean;
    onOcrFullImage: () => void;
    onOcrRegionSelect: () => void;
    onOcrCaptureRegion: () => void;
    onCapture: (command?: string) => void;
    onCaptureVideo: () => void;
    videoMode: boolean;
    onDragFile: () => void;
    highlightCapture: boolean;
    onHighlightEnd: () => void;
    /** null = settings not loaded yet (the button cannot be pressed) */
    autoCopyMode: AutoCopyMode | null;
    onChangeAutoCopyMode: (mode: AutoCopyMode) => void;
    /** Only the runnable ones. If empty, the button is not shown */
    shellCommands: ShellCommand[];
    onRunShellCommand: (command: ShellCommand) => void;
    onOpenShellLogs: () => void;
    /** Whether the thumbnail browser on the left is shown */
    sidebarVisible: boolean;
    /** The current view scale, e.g. "50%" (CYBERNEURA-DEV-1542). */
    viewZoomLabel: string;
    /** Whether the view is fitted to the window (no view zoom set). */
    viewZoomFitted: boolean;
    onZoomView: (action: ZoomAction) => void;
    /** Whether the config file has been loaded (cannot be pressed before then) */
    sidebarToggleReady: boolean;
    onToggleSidebar: () => void;
    /** AI chat is turned on in Preferences (the button is not shown otherwise) */
    chatAvailable: boolean;
    chatVisible: boolean;
    /** The agent is answering (shown on the button while the pane is hidden) */
    chatBusy: boolean;
    onToggleChat: () => void;
  } = $props();

  const AUTO_COPY_OPTIONS: { mode: AutoCopyMode; label: string }[] = [
    { mode: "none", label: "Don't copy" },
    { mode: "path", label: "Copy the image file path" },
    { mode: "image", label: "Copy the image data" },
  ];

  let autoCopyLabel = $derived(
    AUTO_COPY_OPTIONS.find((o) => o.mode === autoCopyMode)?.label ?? "Don't copy"
  );

  // OCR relies on macOS' Vision Framework and recording on screencapture -v, which Windows does not have
  let showOcr = $derived(!isWindows && !videoMode);
  let showZoom = $derived(hasImage && !videoMode);
  // Running shell commands is macOS only (src-tauri/src/shell_command.rs)
  let showShell = $derived(!isWindows && !videoMode && filePath != null && shellCommands.length > 0);

  let barWidth = $state(0);
  let hidden = $derived.by(() => {
    const { contents, present } = toolbarContents({
      file: filePath != null,
      zoom: showZoom,
      ocr: showOcr,
      record: !isWindows,
      shell: showShell,
      chat: chatAvailable,
    });
    return hiddenToolbarItems(barWidth, contents, present);
  });
</script>

{#snippet ocrItems(close: () => void)}
  {#if filePath != null}
    <button class="menu-item" role="menuitem" onclick={() => { close(); onOcrFullImage(); }}>
      <i class="bi bi-body-text"></i>Copy text in the image
    </button>
    <button class="menu-item" role="menuitem" onclick={() => { close(); onOcrRegionSelect(); }}>
      <i class="bi bi-textarea-t"></i>Select an area in the image
    </button>
  {/if}
  <button class="menu-item" role="menuitem" onclick={() => { close(); onOcrCaptureRegion(); }}>
    <i class="bi bi-bounding-box"></i>Select an area on the screen
  </button>
{/snippet}

<!-- `bind:clientWidth` includes the padding, as toolbarOverflow.ts expects -->
<div
  bind:clientWidth={barWidth}
  class="toolbar-ui flex shrink-0 items-center gap-2 px-3 py-2 bg-neutral-800 border-b border-neutral-700"
>
  <!-- The thumbnail browser toggle is leftmost (CYBERNEURA-DEV-995). Shown in video mode too -->
  <button
    class="tool-btn tooltip-start"
    class:active={sidebarVisible}
    onclick={onToggleSidebar}
    disabled={!sidebarToggleReady}
    aria-label={sidebarVisible ? "Hide saved images" : "Show saved images"}
    aria-pressed={sidebarVisible}
    data-tooltip={sidebarVisible ? "Hide saved images" : "Show saved images"}
  >
    <i class="bi bi-layout-sidebar"></i>
  </button>
  <div class="toolbar-divider"></div>

  {#if showZoom}
    <!-- View zoom: how large the image is shown. It never changes the saved image -->
    <div class="flex shrink-0 items-center">
      <button
        class="tool-btn"
        onclick={() => onZoomView("out")}
        aria-label="Zoom out"
        data-tooltip="Zoom out ({shortcutLabel('-')})"
      >
        <i class="bi bi-dash-lg"></i>
      </button>
      <button
        class="zoom-level"
        class:zoomed={!viewZoomFitted}
        onclick={() => onZoomView("fit")}
        aria-label="View zoom {viewZoomLabel}. Fit to window"
        data-tooltip="Fit to window ({shortcutLabel('0')}) · 100% ({shortcutLabel('1')})"
      >
        {viewZoomLabel}
      </button>
      <button
        class="tool-btn"
        onclick={() => onZoomView("in")}
        aria-label="Zoom in"
        data-tooltip="Zoom in ({shortcutLabel('+')})"
      >
        <i class="bi bi-plus-lg"></i>
      </button>
    </div>
    <div class="toolbar-divider"></div>
  {/if}

  {#if !hidden.has("folder")}
    <button
      class="tool-btn"
      onclick={onOpenFolder}
      aria-label="Open save folder"
      data-tooltip="Open save folder"
    >
      <i class="bi bi-folder2-open"></i>
    </button>
  {/if}

  {#if filePath != null}
    <button
      class="tool-btn cursor-grab active:cursor-grabbing"
      aria-label="Drag to share file"
      data-tooltip="Drag to share file"
      onmousedown={onDragFile}
    >
      <i class="bi bi-box-arrow-up"></i>
    </button>
    <input
      type="text"
      class="flex-1 min-w-0 text-ellipsis text-[13px] text-neutral-400 bg-transparent border-none outline-none"
      value={filePath}
      readonly
      title={filePath}
    />
    <button
      class="tool-btn"
      onclick={onCopyPath}
      aria-label="Copy file path"
      data-tooltip="Copy file path ({shortcutLabel('C')})"
    >
      {#if copyPathSuccess}
        <i class="bi bi-check-lg"></i>
      {:else}
        <i class="bi bi-link-45deg"></i>
      {/if}
    </button>
    <button
      class="tool-btn"
      onclick={onCopyImage}
      aria-label="Copy image"
      data-tooltip="Copy image ({shortcutLabel('C', { shift: true })})"
    >
      {#if copyImageSuccess}
        <i class="bi bi-check-lg"></i>
      {:else}
        <i class="bi bi-clipboard"></i>
      {/if}
    </button>
    {#if !hidden.has("pin")}
      <button
        class="tool-btn"
        onclick={onPinToScreen}
        aria-label="Pin to screen"
        data-tooltip="Pin to screen: always on top ({shortcutLabel('P', { shift: true })})"
      >
        <i class="bi bi-pin-angle"></i>
      </button>
    {/if}
  {/if}

  <div class="toolbar-divider"></div>

  {#if showOcr && !hidden.has("ocr")}
    <ToolbarMenu label="Copy text (OCR)" title="Copy text (OCR)" width={240} active={ocrSelectionActive}>
      {#snippet icon()}
        <i class="bi {ocrSuccessButton ? 'bi-check-lg' : 'bi-body-text'}"></i>
      {/snippet}
      {#snippet children(close)}
        {@render ocrItems(close)}
      {/snippet}
    </ToolbarMenu>
  {/if}

  <!-- Auto copy after capture. The icon is "the four corners of a region selection + what is copied" and changes with the selection -->
  <ToolbarMenu
    label="Auto-copy after capture"
    title="Auto-copy after capture"
    tooltip={`Auto-copy after capture: ${autoCopyLabel}`}
    role="dialog"
    width={240}
    disabled={autoCopyMode === null}
  >
    {#snippet icon()}
      <svg
        class="w-[18px] h-[18px]"
        viewBox="0 0 36 36"
        fill="none"
        stroke="currentColor"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path
          d="M3.5 12.5V3.5H12.5M23.5 3.5H32.5V12.5M32.5 23.5V32.5H23.5M12.5 32.5H3.5V23.5"
          stroke-width="3"
        />
        {#if autoCopyMode === "path"}
          <path d="M11.5 13H24.5M11.5 18H24.5M11.5 23H19.5" stroke-width="2.6" />
        {:else if autoCopyMode === "image"}
          <path
            d="M9.5 25.5L15.5 15.5L19.8 21.8L22.3 18.6L26.5 25.5Z"
            fill="currentColor"
            stroke="none"
          />
          <circle cx="23" cy="12" r="2.7" fill="currentColor" stroke="none" />
        {/if}
      </svg>
    {/snippet}
    {#snippet children(close)}
      {#each AUTO_COPY_OPTIONS as option (option.mode)}
        <label class="menu-item">
          <input
            type="radio"
            name="auto-copy-mode"
            value={option.mode}
            checked={autoCopyMode === option.mode}
            onchange={() => {
              onChangeAutoCopyMode(option.mode);
              close();
            }}
            class="accent-blue-600"
          />
          {option.label}
        </label>
      {/each}
    {/snippet}
  </ToolbarMenu>

  {#if !hidden.has("timer")}
    <button
      class="tool-btn"
      onclick={() => onCapture("take_screenshot_timer")}
      disabled={isCapturing}
      aria-label="Timer capture"
      data-tooltip="Timer capture ({timerDelay}s)"
    >
      <i class="bi bi-stopwatch"></i>
    </button>
  {/if}
  <button
    class="tool-btn tooltip-end"
    class:blink={highlightCapture}
    onclick={() => onCapture()}
    onanimationend={onHighlightEnd}
    disabled={isCapturing}
    aria-label="Capture new area"
    data-tooltip={isWindows ? "Capture the screen under the cursor" : "Capture new area"}
  >
    <i class="bi bi-camera"></i>
  </button>
  {#if !isWindows && !hidden.has("record")}
    <button
      class="tool-btn tooltip-end"
      onclick={onCaptureVideo}
      disabled={isCapturing}
      aria-label="Record video"
      data-tooltip="Record video"
    >
      <i class="bi bi-record-circle"></i>
    </button>
  {/if}

  {#if showShell || chatAvailable}
    <div class="toolbar-divider"></div>
  {/if}
  {#if showShell}
    <ShellCommandMenu commands={shellCommands} onRun={onRunShellCommand} onOpenLogs={onOpenShellLogs} />
  {/if}

  <!-- AI chat (src/lib/ChatPane.svelte): toward the right end, above the pane it opens. Only while it is turned on in Preferences -->
  {#if chatAvailable}
    <button
      class="tool-btn tooltip-end"
      class:active={chatVisible}
      onclick={onToggleChat}
      disabled={!sidebarToggleReady}
      aria-label={chatVisible ? "Hide the AI chat" : "Show the AI chat"}
      aria-pressed={chatVisible}
      data-tooltip={chatVisible ? "Hide the AI chat" : "Show the AI chat"}
    >
      <i class="bi {chatBusy && !chatVisible ? 'bi-chat-dots-fill' : 'bi-chat-dots'}"></i>
    </button>
  {/if}

  <!-- What does not fit in a narrow window (toolbarOverflow.ts) -->
  {#if hidden.size > 0}
    <ToolbarMenu label="More" tooltipClass="tooltip-end" width={240} active={hidden.has("ocr") && ocrSelectionActive}>
      {#snippet icon()}
        <i class="bi {hidden.has('ocr') && ocrSuccessButton ? 'bi-check-lg' : 'bi-three-dots'}"></i>
      {/snippet}
      {#snippet children(close)}
        {#if hidden.has("folder")}
          <button class="menu-item" role="menuitem" onclick={() => { close(); onOpenFolder(); }}>
            <i class="bi bi-folder2-open"></i>Open save folder
          </button>
        {/if}
        {#if hidden.has("pin")}
          <button class="menu-item" role="menuitem" onclick={() => { close(); onPinToScreen(); }}>
            <i class="bi bi-pin-angle"></i>Pin to screen
          </button>
        {/if}
        {#if hidden.has("timer")}
          <button class="menu-item" role="menuitem" disabled={isCapturing} onclick={() => { close(); onCapture("take_screenshot_timer"); }}>
            <i class="bi bi-stopwatch"></i>Timer capture ({timerDelay}s)
          </button>
        {/if}
        {#if hidden.has("record")}
          <button class="menu-item" role="menuitem" disabled={isCapturing} onclick={() => { close(); onCaptureVideo(); }}>
            <i class="bi bi-record-circle"></i>Record video
          </button>
        {/if}
        {#if hidden.has("ocr")}
          <div class="my-1 h-px bg-neutral-700"></div>
          <div class="text-[11px] font-semibold text-neutral-400 px-2 pt-1 pb-1.5">Copy text (OCR)</div>
          {@render ocrItems(close)}
        {/if}
      {/snippet}
    </ToolbarMenu>
  {/if}
</div>

<style>
  @reference "../app.css";

  .tool-btn.blink {
    animation: capture-blink 1.2s ease-in-out;
  }

  @keyframes capture-blink {
    0%   { background: transparent; }
    10%  { background: #3b82f6; color: #fff; }
    23%  { background: transparent; color: #d4d4d4; }
    36%  { background: #3b82f6; color: #fff; }
    49%  { background: transparent; color: #d4d4d4; }
    62%  { background: #3b82f6; color: #fff; }
    75%  { background: transparent; color: #d4d4d4; }
    100% { background: transparent; }
  }

  .zoom-level {
    @apply h-8 w-13 px-1 border-none rounded-md bg-transparent text-neutral-300
      text-xs tabular-nums cursor-pointer transition-[background,color] duration-150;
  }

  .zoom-level:hover {
    @apply bg-neutral-700 text-white;
  }

  /* A view zoom is set (not fitted): the label is what brings it back */
  .zoom-level.zoomed {
    @apply text-blue-300;
  }
</style>
