<script lang="ts">
  // A pinned image (Pin to Screen, CYBERNEURA-DEV-1483). src-tauri/src/pin.rs opens this page in a frameless,
  // always-on-top, transparent `pin-<n>` window and keeps the image; every pin_* command acts on this window only.
  // Drag to move, wheel to resize (the OS edges resize too), double-click or Esc to close, right-click for the
  // native menu (copy, opacity, close). The window is transparent so the opacity lets what is below show through.
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { parsePinOpacity, pinDragStarted } from "$lib/pin";

  interface PinImage {
    data: string;
    width: number;
    height: number;
  }

  let image = $state<PinImage | null>(null);
  let error = $state<string | null>(null);
  let opacity = $state(1);

  const close = () => void invoke("pin_close");

  onMount(() => {
    // app.css paints html / body dark for the other windows; this one shows the desktop behind the image
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    invoke<PinImage>("pin_image").then(
      (img) => (image = img),
      (e) => (error = String(e)),
    );
    // The opacity chosen in the native menu (pin.rs handle_menu_event)
    const unlisten = getCurrentWebviewWindow().listen<number>("pin-opacity", (e) => (opacity = parsePinOpacity(e.payload)));
    const onKeydown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close();
      }
    };
    window.addEventListener("keydown", onKeydown);
    return () => {
      window.removeEventListener("keydown", onKeydown);
      void unlisten.then((f) => f());
    };
  });

  // The window drag starts only once the pointer has moved: starting it on press hands the mouse to the OS,
  // and the second click of a double-click (= close) would not reach the page
  let pressAt: { x: number; y: number } | null = null;

  function handleMouseDown(e: MouseEvent) {
    if (e.button !== 0) return;
    pressAt = { x: e.clientX, y: e.clientY };
  }

  function handleMouseMove(e: MouseEvent) {
    if (!pressAt || (e.buttons & 1) === 0) {
      pressAt = null;
      return;
    }
    if (!pinDragStarted(pressAt.x, pressAt.y, e.clientX, e.clientY)) return;
    pressAt = null;
    void invoke("pin_start_drag");
  }

  // Wheel steps arrive in bursts; apply one resize at a time
  let resizing = false;
  async function handleWheel(e: WheelEvent) {
    e.preventDefault();
    if (resizing || e.deltaY === 0) return;
    resizing = true;
    try {
      await invoke("pin_zoom", { grow: e.deltaY < 0 });
    } finally {
      resizing = false;
    }
  }

  function handleContextMenu(e: MouseEvent) {
    e.preventDefault();
    void invoke("pin_show_menu");
  }
</script>

<svelte:head>
  <title>Flashcap Pin</title>
</svelte:head>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="pin-root"
  onmousedown={handleMouseDown}
  onmousemove={handleMouseMove}
  onmouseup={() => (pressAt = null)}
  ondblclick={close}
  onwheel={handleWheel}
  oncontextmenu={handleContextMenu}
>
  {#if image}
    <img src="data:image/png;base64,{image.data}" alt="Pinned screenshot" draggable="false" style:opacity />
  {:else if error}
    <div class="pin-error">{error}</div>
  {/if}
</div>

<style>
  .pin-root {
    position: fixed;
    inset: 0;
    overflow: hidden;
    cursor: move;
    user-select: none;
  }

  .pin-root img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    pointer-events: none;
  }

  .pin-error {
    color: #ddd;
    background: #1a1a1a;
    font: 12px -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    padding: 8px;
    height: 100%;
  }
</style>
