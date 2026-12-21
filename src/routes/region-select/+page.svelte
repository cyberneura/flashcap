<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

  // Window label of this overlay (region-selector-N)
  const myLabel = getCurrentWebviewWindow().label;

  // Quartz point origin of the display this overlay is on (URL query from Rust)
  let quartzX = $state(0);
  let quartzY = $state(0);

  // Display size (CSS px = points) and physical pixel ratio
  let dispW = $state(0);
  let dispH = $state(0);
  let dpr = $state(1);

  // Selection rectangle (CSS px / points). Held as l,t,r,b
  let l = $state(0);
  let t = $state(0);
  let r = $state(0);
  let b = $state(0);
  let hasSelection = $state(false);

  let rectX = $derived(Math.min(l, r));
  let rectY = $derived(Math.min(t, b));
  let rectW = $derived(Math.abs(r - l));
  let rectH = $derived(Math.abs(b - t));

  // Drag state
  type DragKind =
    | null
    | { type: "create" }
    | { type: "move"; offX: number; offY: number }
    | { type: "resize"; edges: { left: boolean; top: boolean; right: boolean; bottom: boolean } };
  let drag = $state<DragKind>(null);

  let countdown = $state<number | null>(null);
  // Wait in seconds for a timer recording (the URL's delay). 0 means no timer
  let delaySeconds = 0;
  // Counting down for a timer recording. Do not dim the screen, and let clicks pass through
  // (the timer is for tidying up the screen while waiting, so it does not take over input)
  let passThrough = $state(false);
  // Flag that aborts starting the recording if cancelled during the countdown
  let aborted = false;

  // Window snap mode
  interface CaptureWindow {
    x: number;
    y: number;
    width: number;
    height: number;
    app: string;
    title: string;
  }
  let windowMode = $state(false);
  let captureWindows = $state<CaptureWindow[]>([]);
  let hoverWin = $state<CaptureWindow | null>(null);

  // Whether the cursor is on this display (the mode selection panel is shown only on the screen with the cursor)
  let cursorInside = $state(false);

  // Global Quartz coordinates → local coordinates of this display (clamped to the visible area)
  function toLocalRect(w: CaptureWindow) {
    const x1 = clamp(w.x - quartzX, 0, dispW);
    const y1 = clamp(w.y - quartzY, 0, dispH);
    const x2 = clamp(w.x - quartzX + w.width, 0, dispW);
    const y2 = clamp(w.y - quartzY + w.height, 0, dispH);
    return { x: x1, y: y1, w: x2 - x1, h: y2 - y1 };
  }

  async function enterWindowMode() {
    try {
      captureWindows = await invoke<CaptureWindow[]>("list_capture_windows");
    } catch (e) {
      console.error("Failed to list windows:", e);
      captureWindows = [];
    }
    hoverWin = null;
    hasSelection = false;
    windowMode = true;
  }

  // Frontmost window under the cursor (the list is in front-to-back order)
  function windowAtPoint(px: number, py: number): CaptureWindow | null {
    for (const w of captureWindows) {
      const r = toLocalRect(w);
      if (r.w < 8 || r.h < 8) continue; // a window that is barely on this display
      if (px >= r.x && px < r.x + r.w && py >= r.y && py < r.y + r.h) return w;
    }
    return null;
  }

  function snapToWindow(w: CaptureWindow) {
    const rect = toLocalRect(w);
    l = rect.x;
    t = rect.y;
    r = rect.x + rect.w;
    b = rect.y + rect.h;
    hasSelection = true;
    windowMode = false;
    hoverWin = null;
    invoke("broadcast_region_selecting", { origin: myLabel }).catch(() => {});
  }

  const MIN_SIZE = 16;

  // 8 handles: indicate which edges to move
  const HANDLES = [
    { id: "nw", left: true, top: true, right: false, bottom: false, cursor: "nwse-resize" },
    { id: "n", left: false, top: true, right: false, bottom: false, cursor: "ns-resize" },
    { id: "ne", left: false, top: true, right: true, bottom: false, cursor: "nesw-resize" },
    { id: "e", left: false, top: false, right: true, bottom: false, cursor: "ew-resize" },
    { id: "se", left: false, top: false, right: true, bottom: true, cursor: "nwse-resize" },
    { id: "s", left: false, top: false, right: false, bottom: true, cursor: "ns-resize" },
    { id: "sw", left: true, top: false, right: false, bottom: true, cursor: "nesw-resize" },
    { id: "w", left: true, top: false, right: false, bottom: false, cursor: "ew-resize" },
  ];

  function clamp(v: number, lo: number, hi: number) {
    return Math.min(Math.max(v, lo), hi);
  }

  function normalize() {
    // Guarantee l<r, t<b
    if (l > r) [l, r] = [r, l];
    if (t > b) [t, b] = [b, t];
  }

  // Track where the cursor is + hover detection in window mode
  function onBackgroundPointerMove(e: PointerEvent) {
    cursorInside = true;
    if (!windowMode || countdown != null) return;
    hoverWin = windowAtPoint(e.clientX, e.clientY);
  }

  // --- New drag (from empty space) / window selection in window mode ---
  function onBackgroundPointerDown(e: PointerEvent) {
    if (countdown != null) return;
    if (windowMode) {
      const w = windowAtPoint(e.clientX, e.clientY);
      if (w) snapToWindow(w);
      return;
    }
    const x = clamp(e.clientX, 0, dispW);
    const y = clamp(e.clientY, 0, dispH);
    l = x;
    t = y;
    r = x;
    b = y;
    hasSelection = true;
    drag = { type: "create" };
    // Make the overlays on other displays clear their selection (delivered reliably via Rust)
    invoke("broadcast_region_selecting", { origin: myLabel }).catch(() => {});
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  // --- Move by dragging inside the rectangle ---
  function onRectPointerDown(e: PointerEvent) {
    if (countdown != null) return;
    e.stopPropagation();
    drag = { type: "move", offX: e.clientX - rectX, offY: e.clientY - rectY };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  // --- Resize with the handles ---
  function onHandlePointerDown(e: PointerEvent, h: (typeof HANDLES)[number]) {
    if (countdown != null) return;
    e.stopPropagation();
    normalize();
    drag = {
      type: "resize",
      edges: { left: h.left, top: h.top, right: h.right, bottom: h.bottom },
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  function onMove(e: PointerEvent) {
    if (!drag) return;
    const x = clamp(e.clientX, 0, dispW);
    const y = clamp(e.clientY, 0, dispH);
    if (drag.type === "create") {
      r = x;
      b = y;
    } else if (drag.type === "move") {
      const w = rectW;
      const h = rectH;
      let nx = clamp(e.clientX - drag.offX, 0, dispW - w);
      let ny = clamp(e.clientY - drag.offY, 0, dispH - h);
      l = nx;
      t = ny;
      r = nx + w;
      b = ny + h;
    } else if (drag.type === "resize") {
      if (drag.edges.left) l = Math.min(x, r - MIN_SIZE);
      if (drag.edges.right) r = Math.max(x, l + MIN_SIZE);
      if (drag.edges.top) t = Math.min(y, b - MIN_SIZE);
      if (drag.edges.bottom) b = Math.max(y, t + MIN_SIZE);
    }
  }

  function onUp() {
    if (drag?.type === "create") {
      normalize();
      // Discard selections that are too small
      if (rectW < MIN_SIZE || rectH < MIN_SIZE) {
        hasSelection = false;
      }
    } else {
      normalize();
    }
    drag = null;
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
  }

  function selectFullscreen() {
    // Leave window snap mode and go to the normal selection state
    windowMode = false;
    hoverWin = null;
    l = 0;
    t = 0;
    r = dispW;
    b = dispH;
    hasSelection = true;
    invoke("broadcast_region_selecting", { origin: myLabel }).catch(() => {});
  }

  async function startRecording() {
    if (!hasSelection || rectW < MIN_SIZE || rectH < MIN_SIZE) return;
    // Countdown. If cancelled midway, the recording is not started.
    // A timer recording (delaySeconds > 0) counts that many seconds in 1-second steps; otherwise a short 3-2-1
    aborted = false;
    if (delaySeconds > 0) {
      passThrough = true;
      // Letting clicks pass through and closing the overlays on the other displays are done by Rust
      invoke("release_region_selector_for_countdown").catch((err) =>
        console.error("Failed to release the region selector:", err)
      );
    }
    const from = delaySeconds > 0 ? delaySeconds : 3;
    const step = delaySeconds > 0 ? 1000 : 700;
    for (let n = from; n >= 1; n--) {
      countdown = n;
      await new Promise((res) => setTimeout(res, step));
      if (aborted) {
        countdown = null;
        return;
      }
    }
    countdown = null;
    // Add the Quartz origin to local CSS px (= points) to get global Quartz coordinates
    await invoke("start_video_recording", {
      x: Math.round(quartzX + rectX),
      y: Math.round(quartzY + rectY),
      width: Math.round(rectW),
      height: Math.round(rectH),
    }).catch((err) => console.error("Failed to start recording:", err));
  }

  function cancel() {
    aborted = true;
    countdown = null;
    invoke("cancel_region_selection").catch(() => {});
  }

  // Placement of the control bar (below the frame, or above if it does not fit)
  let barTop = $derived(rectY + rectH + 10 + 44 > dispH ? rectY - 54 : rectY + rectH + 10);
  let barLeft = $derived(clamp(rectX + rectW / 2 - 130, 8, Math.max(8, dispW - 268)));

  onMount(() => {
    const params = new URLSearchParams(window.location.search);
    quartzX = Number(params.get("qx") ?? 0) || 0;
    quartzY = Number(params.get("qy") ?? 0) || 0;
    // Rust caps it at 60 seconds. If it is not an integer, treat it as no timer
    const delay = Number(params.get("delay"));
    delaySeconds = Number.isInteger(delay) && delay > 0 ? Math.min(delay, 60) : 0;
    dispW = window.innerWidth;
    dispH = window.innerHeight;
    dpr = window.devicePixelRatio || 1;

    // When another overlay starts selecting, clear our own selection.
    // Tauri event delivery did not reach the overlay webviews, so
    // this is exposed as a global function that Rust calls directly in each webview via eval
    (window as Window & { __regionClear?: (origin: string) => void }).__regionClear = (
      origin: string
    ) => {
      if (origin === myLabel) return;
      // Stop the countdown if one is running. Otherwise, after the user reselects on another display,
      // our countdown would finish, start recording the old area, and close the new selection along with it
      // (a timer recording waits up to 10 seconds, so reselecting during that time happens routinely)
      aborted = true;
      countdown = null;
      hasSelection = false;
      drag = null;
      windowMode = false;
      hoverWin = null;
    };

    function onResize() {
      dispW = window.innerWidth;
      dispH = window.innerHeight;
    }
    function onKeydown(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.preventDefault();
        cancel();
      } else if (e.key === "Enter" && hasSelection && countdown == null) {
        e.preventDefault();
        startRecording();
      }
    }
    window.addEventListener("resize", onResize);
    window.addEventListener("keydown", onKeydown);
    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("keydown", onKeydown);
      delete (window as Window & { __regionClear?: (origin: string) => void }).__regionClear;
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="fixed inset-0 select-none"
  class:cursor-crosshair={!hasSelection && !windowMode}
  class:cursor-pointer={windowMode}
  onpointerdown={onBackgroundPointerDown}
  onpointermove={onBackgroundPointerMove}
  onpointerenter={() => (cursorInside = true)}
  onpointerleave={() => (cursorInside = false)}
>
  <!-- Dim everything and cut a hole for just the selection (not dimmed during the timer countdown) -->
  {#if !passThrough}
    <div
      class="absolute inset-0 bg-black/35"
      style={hasSelection
        ? `clip-path: polygon(0 0, 100% 0, 100% 100%, 0 100%, 0 0, ${rectX}px ${rectY}px, ${rectX}px ${rectY + rectH}px, ${rectX + rectW}px ${rectY + rectH}px, ${rectX + rectW}px ${rectY}px, ${rectX}px ${rectY}px);`
        : ""}
    ></div>
  {/if}

  {#if hasSelection}
    <!-- Selection frame (drag inside to move) -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="absolute border-2 border-red-500"
      class:cursor-move={countdown == null}
      style="left:{rectX}px;top:{rectY}px;width:{rectW}px;height:{rectH}px;"
      onpointerdown={onRectPointerDown}
    >
      <!-- Size display (output pixels) -->
      <div
        class="absolute left-1 top-1 bg-black/80 text-white text-xs px-1.5 py-0.5 rounded pointer-events-none"
      >
        {Math.round(rectW * dpr)} × {Math.round(rectH * dpr)}
      </div>
    </div>

    {#if countdown == null}
      <!-- Resize handles -->
      {#each HANDLES as h (h.id)}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="absolute w-3 h-3 bg-white border border-red-500 rounded-sm -translate-x-1/2 -translate-y-1/2"
          style="left:{rectX + (h.right ? rectW : h.left ? 0 : rectW / 2)}px;top:{rectY + (h.bottom ? rectH : h.top ? 0 : rectH / 2)}px;cursor:{h.cursor};"
          onpointerdown={(e) => onHandlePointerDown(e, h)}
        ></div>
      {/each}

      <!-- Control bar -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="absolute flex items-center gap-2 bg-neutral-900/95 rounded-lg px-2 py-1.5 shadow-lg"
        style="left:{barLeft}px;top:{barTop}px;"
        onpointerdown={(e) => e.stopPropagation()}
      >
        <button class="ctl-btn" onclick={enterWindowMode} title="Snap to window">
          <i class="bi bi-window"></i>
        </button>
        <button class="ctl-btn" onclick={selectFullscreen} title="Fullscreen">
          <i class="bi bi-fullscreen"></i>
        </button>
        <button class="rec-btn" onclick={startRecording}>
          <span class="w-2.5 h-2.5 rounded-full bg-white"></span>
          Record
        </button>
        <button class="ctl-btn" onclick={cancel} title="Cancel (Esc)">
          <i class="bi bi-x-lg"></i>
        </button>
      </div>
    {/if}
  {/if}

  <!-- Window mode: highlight the hovered window -->
  {#if windowMode && hoverWin}
    {@const hr = toLocalRect(hoverWin)}
    <div
      class="absolute bg-blue-500/25 border-2 border-blue-400 rounded pointer-events-none"
      style="left:{hr.x}px;top:{hr.y}px;width:{hr.w}px;height:{hr.h}px;"
    >
      <div class="absolute left-1 top-1 bg-black/80 text-white text-xs px-1.5 py-0.5 rounded max-w-full truncate">
        {hoverWin.app}{hoverWin.title ? ` — ${hoverWin.title}` : ""}
      </div>
    </div>
  {/if}

  <!-- Countdown -->
  {#if countdown != null && passThrough}
    <!-- With a timer: show it small outside the frame so it does not get in the way of using the screen -->
    <div
      class="absolute bg-neutral-900/90 text-white text-sm rounded-lg px-3 py-1.5 shadow-lg pointer-events-none tabular-nums"
      style="left:{barLeft}px;top:{barTop}px;"
    >
      Recording starts in {countdown}s · Cancel from the menu bar (Open Flashcap)
    </div>
  {:else if countdown != null}
    <div class="absolute inset-0 flex items-center justify-center pointer-events-none">
      <div class="text-white text-[120px] font-bold drop-shadow-lg">{countdown}</div>
    </div>
  {/if}

  <!-- Initial hint / mode selection panel (only on the display with the cursor) -->
  {#if !hasSelection && countdown == null && cursorInside}
    <div class="absolute inset-0 flex items-center justify-center pointer-events-none">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="flex flex-col items-center gap-3 bg-black/70 text-white px-5 py-4 rounded-xl pointer-events-auto"
        onpointerdown={(e) => e.stopPropagation()}
      >
        <div class="text-sm">
          {windowMode
            ? "Click a window to record"
            : "Drag to select the recording area"} · Press Esc to cancel
        </div>
        <div class="flex items-center gap-2">
          <button class="hint-btn" class:active={windowMode} onclick={enterWindowMode}>
            <i class="bi bi-window"></i> Window
          </button>
          <button class="hint-btn" onclick={selectFullscreen}>
            <i class="bi bi-fullscreen"></i> Full screen
          </button>
          <button class="hint-btn" onclick={cancel}>
            <i class="bi bi-x-lg"></i> Cancel
          </button>
        </div>
      </div>
    </div>
  {/if}
</div>

<style>
  @reference "../../app.css";

  :global(html),
  :global(body) {
    background: transparent !important;
  }

  .ctl-btn {
    @apply flex items-center justify-center w-8 h-8 rounded-md bg-neutral-700
      text-neutral-200 cursor-pointer border-none text-sm transition-colors;
  }
  .ctl-btn:hover {
    @apply bg-neutral-600 text-white;
  }

  .rec-btn {
    @apply flex items-center gap-1.5 px-3 h-8 rounded-md bg-red-600 text-white
      text-sm cursor-pointer border-none transition-colors;
  }
  .rec-btn:hover {
    @apply bg-red-500;
  }

  .hint-btn {
    @apply flex items-center gap-1.5 px-3 h-8 rounded-md bg-neutral-700
      text-neutral-200 text-xs cursor-pointer border-none transition-colors;
  }
  .hint-btn:hover {
    @apply bg-neutral-600 text-white;
  }
  .hint-btn.active {
    @apply bg-blue-600 text-white;
  }
</style>
