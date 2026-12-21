<script lang="ts">
  import type { MaskRect, MaskSettings } from "./types";
  import { exceedsDragSlop } from "./textHit";

  interface Props {
    /** True while a new mask is being drawn (not yet in `masks`). The magnifier lenses go gray meanwhile (CYBERNEURA-DEV-1482) */
    onDraftingChange?: (drafting: boolean) => void;
    masks: MaskRect[];
    settings: MaskSettings;
    toolActive: boolean;
    interactive: boolean;
    scale: number;
    /** Increments every time the base image is replaced with a different one. Triggers resampling of the mosaic */
    imageRevision: number;
    onMasksChange: (masks: MaskRect[]) => void;
    onBeforeMutate?: () => void;
    /** id of the selected annotation. +page.svelte binds it and shows the selected annotation's settings in the toolbar */
    selectedId?: string | null;
  }

  let { onDraftingChange, masks, settings, toolActive, interactive, scale, imageRevision, onMasksChange, onBeforeMutate, selectedId = $bindable(null) }: Props = $props();

  let dragging = $state<"draw" | "move" | "resize" | "duplicate" | null>(null);
  /** The source to duplicate on Option / Alt+drag (not duplicated until it starts moving) */
  let duplicateSource: MaskRect | null = null;
  let drawingRect = $state<MaskRect | null>(null);
  let dragStart = $state<{ x: number; y: number } | null>(null);
  let hoverCursor = $state<string>("default");

  // Initial state for move/resize
  let dragOrigRect = $state<{ x: number; y: number; width: number; height: number } | null>(null);
  let resizeHandle = $state<string | null>(null); // "nw","n","ne","e","se","s","sw","w"

  function getSvgCoords(e: MouseEvent): { x: number; y: number } | null {
    const svg = (e.currentTarget as SVGSVGElement) ?? (e.target as Element).closest("svg");
    if (!svg) return null;
    const rect = svg.getBoundingClientRect();
    return { x: (e.clientX - rect.left) / scale, y: (e.clientY - rect.top) / scale };
  }

  function handleMouseDown(e: MouseEvent) {
    const pt = getSvgCoords(e);
    if (!pt) return;

    // Pressed an annotation while holding Option / Alt: once it starts moving, duplicate it and move the duplicate
    // (CYBERNEURA-DEV-1321). If just pressed and released, only select it without duplicating
    if (e.altKey) {
      const source = [...masks].reverse().find((m) =>
        pt.x >= m.x && pt.x <= m.x + m.width && pt.y >= m.y && pt.y <= m.y + m.height
      );
      if (source) {
        duplicateSource = source;
        dragging = "duplicate";
        dragStart = pt;
        return;
      }
    }

    // Drag a handle or the body of the selected mask
    if (selectedId) {
      const sel = masks.find((m) => m.id === selectedId);
      if (sel) {
        const handle = hitTestHandle(sel, pt.x, pt.y);
        if (handle) {
          onBeforeMutate?.();
          resizeHandle = handle;
          dragging = "resize";
          dragStart = pt;
          dragOrigRect = { x: sel.x, y: sel.y, width: sel.width, height: sel.height };
          return;
        }
        if (pt.x >= sel.x && pt.x <= sel.x + sel.width && pt.y >= sel.y && pt.y <= sel.y + sel.height) {
          onBeforeMutate?.();
          dragging = "move";
          dragStart = pt;
          dragOrigRect = { x: sel.x, y: sel.y, width: sel.width, height: sel.height };
          return;
        }
      }
    }

    // Click an existing mask to select it
    const hit = [...masks].reverse().find((m) =>
      pt.x >= m.x && pt.x <= m.x + m.width && pt.y >= m.y && pt.y <= m.y + m.height
    );
    if (hit) {
      selectedId = hit.id;
      return;
    }

    if (!toolActive) {
      selectedId = null;
      return;
    }

    // Start drawing a new mask
    onBeforeMutate?.();
    dragStart = pt;
    drawingRect = {
      id: crypto.randomUUID(),
      x: pt.x,
      y: pt.y,
      width: 0,
      height: 0,
      mode: settings.mode,
      color: settings.color,
    };
    dragging = "draw";
    selectedId = null;
  }

  function updateHoverCursor(pt: { x: number; y: number }) {
    if (dragging) return;

    // Over a resize handle of the selected mask → resize cursor
    if (selectedId) {
      const sel = masks.find((m) => m.id === selectedId);
      if (sel) {
        const handle = hitTestHandle(sel, pt.x, pt.y);
        if (handle) {
          hoverCursor = handleCursorForHandle(handle);
          return;
        }
        // Over the body of the selected mask → move
        // Over an edge of the selection frame → move
        const edgeThreshold = HANDLE_SIZE / scale;
        const inX = pt.x >= sel.x - edgeThreshold && pt.x <= sel.x + sel.width + edgeThreshold;
        const inY = pt.y >= sel.y - edgeThreshold && pt.y <= sel.y + sel.height + edgeThreshold;
        const nearLeft = Math.abs(pt.x - sel.x) <= edgeThreshold;
        const nearRight = Math.abs(pt.x - (sel.x + sel.width)) <= edgeThreshold;
        const nearTop = Math.abs(pt.y - sel.y) <= edgeThreshold;
        const nearBottom = Math.abs(pt.y - (sel.y + sel.height)) <= edgeThreshold;
        if ((nearLeft && inY) || (nearRight && inY) || (nearTop && inX) || (nearBottom && inX)) {
          hoverCursor = "move";
          return;
        }
        // Inside the mask → move
        if (pt.x >= sel.x && pt.x <= sel.x + sel.width && pt.y >= sel.y && pt.y <= sel.y + sel.height) {
          hoverCursor = "move";
          return;
        }
      }
    }

    // Over an existing mask → pointer (selectable)
    const hit = [...masks].reverse().find((m) =>
      pt.x >= m.x && pt.x <= m.x + m.width && pt.y >= m.y && pt.y <= m.y + m.height
    );
    if (hit) {
      hoverCursor = "pointer";
      return;
    }

    hoverCursor = toolActive ? "crosshair" : "default";
  }

  function handleMouseMove(e: MouseEvent) {
    const pt = getSvgCoords(e);
    if (!pt) return;

    if (!dragging || !dragStart) {
      updateHoverCursor(pt);
      return;
    }

    const dx = pt.x - dragStart.x;
    const dy = pt.y - dragStart.y;

    if (dragging === "duplicate" && duplicateSource) {
      if (!exceedsDragSlop(dx, dy, scale)) return;
      onBeforeMutate?.();
      const source = duplicateSource;
      const copy = { ...source, id: crypto.randomUUID(), x: source.x + dx, y: source.y + dy };
      onMasksChange([...masks, copy]);
      selectedId = copy.id;
      dragOrigRect = { x: source.x, y: source.y, width: source.width, height: source.height };
      duplicateSource = null;
      dragging = "move";
      return;
    }

    if (dragging === "draw" && drawingRect) {
      const x = Math.min(dragStart.x, pt.x);
      const y = Math.min(dragStart.y, pt.y);
      const width = Math.abs(pt.x - dragStart.x);
      const height = Math.abs(pt.y - dragStart.y);
      drawingRect = { ...drawingRect, x, y, width, height };
    } else if (dragging === "move" && selectedId && dragOrigRect) {
      onMasksChange(
        masks.map((m) =>
          m.id === selectedId
            ? { ...m, x: dragOrigRect!.x + dx, y: dragOrigRect!.y + dy }
            : m
        )
      );
    } else if (dragging === "resize" && selectedId && dragOrigRect && resizeHandle) {
      const updated = computeResize(dragOrigRect, resizeHandle, dx, dy);
      onMasksChange(
        masks.map((m) => (m.id === selectedId ? { ...m, ...updated } : m))
      );
    }
  }

  function handleMouseUp() {
    // Pressed with Option / Alt and released without dragging: select without duplicating
    if (dragging === "duplicate" && duplicateSource) selectedId = duplicateSource.id;
    duplicateSource = null;
    if (dragging === "draw" && drawingRect && drawingRect.width > 3 && drawingRect.height > 3) {
      onMasksChange([...masks, drawingRect]);
      selectedId = drawingRect.id;
    }
    drawingRect = null;
    dragging = null;
    dragStart = null;
    dragOrigRect = null;
    resizeHandle = null;
  }

  function handleKeyDown(e: KeyboardEvent) {
    if ((e.key === "Delete" || e.key === "Backspace") && selectedId) {
      e.preventDefault();
      e.stopPropagation();
      onBeforeMutate?.();
      onMasksChange(masks.filter((m) => m.id !== selectedId));
      selectedId = null;
    }
  }

  // Hit test for the resize handles (8 directions)
  const HANDLE_SIZE = 6;
  function hitTestHandle(mask: MaskRect, px: number, py: number): string | null {
    const { x, y, width: w, height: h } = mask;
    const hitRadius = HANDLE_SIZE / scale;
    const handles: [string, number, number][] = [
      ["nw", x, y], ["n", x + w / 2, y], ["ne", x + w, y],
      ["w", x, y + h / 2], ["e", x + w, y + h / 2],
      ["sw", x, y + h], ["s", x + w / 2, y + h], ["se", x + w, y + h],
    ];
    for (const [name, hx, hy] of handles) {
      if (Math.abs(px - hx) <= hitRadius && Math.abs(py - hy) <= hitRadius) return name;
    }
    return null;
  }

  // Resize calculation depending on the handle direction (guarantees a minimum size)
  function computeResize(
    orig: { x: number; y: number; width: number; height: number },
    handle: string,
    dx: number,
    dy: number
  ): { x: number; y: number; width: number; height: number } {
    let { x, y, width, height } = orig;
    const minSize = 5;

    if (handle.includes("w")) {
      const newX = Math.min(x + dx, x + width - minSize);
      width = width - (newX - x);
      x = newX;
    }
    if (handle.includes("e")) {
      width = Math.max(minSize, width + dx);
    }
    if (handle.includes("n")) {
      const newY = Math.min(y + dy, y + height - minSize);
      height = height - (newY - y);
      y = newY;
    }
    if (handle.includes("s")) {
      height = Math.max(minSize, height + dy);
    }
    return { x, y, width, height };
  }

  function handleCursorForHandle(handle: string): string {
    const map: Record<string, string> = {
      nw: "nwse-resize", se: "nwse-resize",
      ne: "nesw-resize", sw: "nesw-resize",
      n: "ns-resize", s: "ns-resize",
      e: "ew-resize", w: "ew-resize",
    };
    return map[handle] ?? "default";
  }

  let allMasks = $derived(drawingRect ? [...masks, drawingRect] : masks);
  $effect(() => {
    onDraftingChange?.(drawingRect !== null);
  });

  /**
   * Returns a data URL of the given region of the image, pixelated.
   * Coordinates are already based on the natural resolution, so no conversion is needed.
   */
  function pixelateRegion(mask: MaskRect): string | null {
    // Get the original image from the <image> element in the SVG
    const svgEl = document.querySelector(".mask-overlay");
    const imgInParent = svgEl?.parentElement?.querySelector("img") as HTMLImageElement | null;
    if (!imgInParent) return null;

    const sx = Math.round(mask.x);
    const sy = Math.round(mask.y);
    const sw = Math.round(mask.width);
    const sh = Math.round(mask.height);
    if (sw <= 0 || sh <= 0) return null;

    const src = document.createElement("canvas");
    src.width = sw;
    src.height = sh;
    const sCtx = src.getContext("2d")!;
    sCtx.drawImage(imgInParent, sx, sy, sw, sh, 0, 0, sw, sh);

    // Shrink (to 1/block size)
    const blockSize = settings.mosaicBlockSize;
    const tw = Math.max(1, Math.ceil(sw / blockSize));
    const th = Math.max(1, Math.ceil(sh / blockSize));
    const tiny = document.createElement("canvas");
    tiny.width = tw;
    tiny.height = th;
    const tCtx = tiny.getContext("2d")!;
    tCtx.drawImage(src, 0, 0, tw, th);

    // Enlarge (nearest-neighbor)
    const out = document.createElement("canvas");
    out.width = sw;
    out.height = sh;
    const oCtx = out.getContext("2d")!;
    oCtx.imageSmoothingEnabled = false;
    oCtx.drawImage(tiny, 0, 0, sw, sh);

    return out.toDataURL();
  }

  // The mosaic samples the current content of the <img>, so it must be recomputed not only when the mask coordinates change
  // but also when the image itself is replaced (crop, etc.).
  // Calling it directly in the template would not track image replacement as a dependency, leaving it frozen on the old picture
  let mosaicUrls = $derived.by(() => {
    imageRevision;
    const urls = new Map<string, string>();
    for (const mask of allMasks) {
      if (mask.mode !== "mosaic") continue;
      const url = pixelateRegion(mask);
      if (url) urls.set(mask.id, url);
    }
    return urls;
  });

  /** Drops a drag in progress (the image was replaced: a mask being drawn must not land on the new one) */
  export function cancelGesture() {
    drawingRect = null;
    dragging = null;
    dragStart = null;
    dragOrigRect = null;
    resizeHandle = null;
    duplicateSource = null;
  }

  export function deselect() {
    selectedId = null;
  }
</script>

<!-- The release of a mask being drawn is also received on window: released outside the image (a mask
     dragged to the edge) or after the tool was switched off mid-drag, the svg never sees it, and the
     draft would stay on screen looking like a mask without being one (it is not exported, and the
     next press replaces it) -->
<svelte:window onkeydown={handleKeyDown} onmouseup={() => { if (dragging === "draw") handleMouseUp(); }} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svg
  class="mask-overlay"
  onmousedown={handleMouseDown}
  onmousemove={handleMouseMove}
  onmouseup={handleMouseUp}
  style:cursor={dragging === "move" ? "move" : dragging === "resize" && resizeHandle ? handleCursorForHandle(resizeHandle) : hoverCursor}
  style:pointer-events={interactive ? "auto" : "none"}
>
  {#each allMasks as mask (mask.id)}
    {@const isSelected = mask.id === selectedId}

    {#if mask.mode === "blur"}
      <foreignObject x={mask.x} y={mask.y} width={mask.width} height={mask.height}>
        <div
          xmlns="http://www.w3.org/1999/xhtml"
          style="width:100%;height:100%;backdrop-filter:blur({settings.blurRadius}px);-webkit-backdrop-filter:blur({settings.blurRadius}px);"
        ></div>
      </foreignObject>
    {:else if mask.mode === "fill"}
      <rect
        x={mask.x} y={mask.y} width={mask.width} height={mask.height}
        fill={mask.color}
      />
    {:else if mask.mode === "mosaic"}
      {@const url = mosaicUrls.get(mask.id)}
      {#if url}
        <image
          href={url}
          x={mask.x} y={mask.y}
          width={mask.width} height={mask.height}
          preserveAspectRatio="none"
        />
      {:else}
        <rect
          x={mask.x} y={mask.y} width={mask.width} height={mask.height}
          fill="rgba(128,128,128,0.5)"
        />
      {/if}
    {/if}

    {#if isSelected}
      <rect
        x={mask.x} y={mask.y} width={mask.width} height={mask.height}
        fill="none" stroke="#0066cc" stroke-width={2 / scale} stroke-dasharray="{4 / scale} {2 / scale}"
      />
      <!-- 8-direction resize handles -->
      {@const visualHandleSize = HANDLE_SIZE / scale}
      {#each [
        ["nw", mask.x, mask.y],
        ["n", mask.x + mask.width / 2, mask.y],
        ["ne", mask.x + mask.width, mask.y],
        ["w", mask.x, mask.y + mask.height / 2],
        ["e", mask.x + mask.width, mask.y + mask.height / 2],
        ["sw", mask.x, mask.y + mask.height],
        ["s", mask.x + mask.width / 2, mask.y + mask.height],
        ["se", mask.x + mask.width, mask.y + mask.height],
      ] as [name, hx, hy]}
        <rect
          x={Number(hx) - visualHandleSize / 2}
          y={Number(hy) - visualHandleSize / 2}
          width={visualHandleSize}
          height={visualHandleSize}
          fill="white"
          stroke="#0066cc"
          stroke-width={1.5 / scale}
          style:cursor={handleCursorForHandle(String(name))}
          class="handle"
        />
      {/each}
    {/if}
  {/each}
</svg>

<style>
  @reference "../app.css";

  .mask-overlay {
    @apply absolute top-0 left-0 w-full h-full;
  }

  .handle {
    @apply pointer-events-auto;
  }
</style>
