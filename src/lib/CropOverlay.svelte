<script lang="ts">
  import type { CropRect } from "./types";
  import { snapPositions, snapToLine, type EdgeSnapLines } from "./edgeSnap";
  import {
    MIN_CROP_SIZE,
    aspectRectFromCorner,
    aspectRectFromEdge,
  } from "./cropAspect";

  interface Props {
    rect: CropRect;
    imageWidth: number;
    imageHeight: number;
    scale: number;
    snapEnabled: boolean;
    snapLines: EdgeSnapLines | null;
    /** Aspect ratio to lock (width / height). Free if null */
    aspect: number | null;
    onRectChange: (rect: CropRect) => void;
  }

  let {
    rect,
    imageWidth,
    imageHeight,
    scale,
    snapEnabled,
    snapLines,
    aspect,
    onRectChange,
  }: Props = $props();

  // To keep the on-screen look constant, places using scaled values divide by scale
  const HANDLE_SIZE = 8;
  const MIN_SIZE = MIN_CROP_SIZE;
  /** Distance at which the frame snaps to a boundary line (on-screen px) */
  const SNAP_DISTANCE = 6;
  /**
   * Movement that separates "just clicked" from "dragged" (on-screen px).
   *
   * **Do not reuse MIN_SIZE.** With the aspect ratio locked, even a 3px drag makes
   * aspectRectFromCorner produce a legitimate frame expanded to the minimum size and show it on screen, so
   * using MIN_SIZE as the threshold would make "the visible frame vanish the moment you release".
   * What we want to tell apart here is not the dimensions but tiny jitter on press versus a drag.
   */
  const CLICK_SLOP = 2;

  let bounds = $derived({ width: imageWidth, height: imageHeight });

  let svgEl = $state<SVGSVGElement | null>(null);
  let dragging = $state<"draw" | "move" | "resize" | null>(null);
  let dragStart = $state<{ x: number; y: number } | null>(null);
  let dragOrigRect = $state<CropRect | null>(null);
  let resizeHandle = $state<string | null>(null);
  let hoverCursor = $state("crosshair");
  /** Whether the pointer actually moved during a redraw drag (for the "just a click" check with a locked aspect ratio) */
  let drawMoved = false;
  /** The raw pointer position where the redraw started (before snapping). Used for the drawMoved check */
  let drawStartRaw: { x: number; y: number } | null = null;

  // When lo > hi, fall back to lo. A plain Math.min(Math.max(v, lo), hi) would return hi,
  // letting values below the lower bound through (minWidth/minHeight below would stop working for images smaller than MIN_SIZE)
  const clamp = (v: number, lo: number, hi: number) =>
    Math.min(Math.max(v, lo), Math.max(lo, hi));

  // The image itself may be smaller than MIN_SIZE (when a small icon image is opened).
  // Enforcing MIN_SIZE even then would make the frame stick out of the image
  let minWidth = $derived(Math.min(MIN_SIZE, imageWidth));
  let minHeight = $derived(Math.min(MIN_SIZE, imageHeight));

  // Keep the snap tolerance constant on screen (6px in image coordinates does not reach while zoomed out)
  let snapTolerance = $derived(SNAP_DISTANCE / scale);

  // Detection runs only once per image, but thinning must be redone **every time the display scale changes**,
  // so it is derived here. When resizing the window changes scale,
  // how crowded the candidates are on screen changes too
  let snapXs = $derived(
    snapEnabled ? snapPositions(snapLines?.xs, imageWidth, snapTolerance) : undefined
  );
  let snapYs = $derived(
    snapEnabled ? snapPositions(snapLines?.ys, imageHeight, snapTolerance) : undefined
  );

  function snapped(value: number, positions: number[] | undefined): number {
    return snapToLine(value, positions, snapTolerance) ?? value;
  }

  /**
   * Snaps the end point while drawing a region.
   *
   * **Do not snap if snapping would go below the minimum size.** handleWindowMouseUp
   * reverts a redraw smaller than MIN_SIZE to the frame before the drag, so if snapping shrank the width,
   * "a selection that should have been drawn would vanish entirely the moment you release".
   */
  function snapEndpoint(raw: number, anchor: number, positions: number[] | undefined): number {
    const value = snapped(raw, positions);
    return Math.abs(value - anchor) < MIN_SIZE ? raw : value;
  }

  /**
   * Decides the redraw start point per axis. **Snapping the start point can also erase the selection.**
   *
   * The start point is snapped at mousedown, when the drag direction is not yet known.
   * Dragging from just before a snap line toward it cuts the span by however far the start point moved onto the line,
   * so even though the pointer moved enough, it falls below MIN_SIZE and is discarded on mouseup
   * (e.g. start 5 snaps to line 10 → dragging to 14 gives a width of 4).
   * Only that axis goes back to the raw start point. The start-point-side guard paired with snapEndpoint.
   */
  function drawAnchor(snappedStart: number, rawStart: number, pointer: number): number {
    if (Math.abs(pointer - snappedStart) >= MIN_SIZE) return snappedStart;
    if (Math.abs(pointer - rawStart) >= MIN_SIZE) return rawStart;
    return snappedStart;
  }

  /**
   * Passes the frame being dragged to the parent. **Degenerate frames are not passed.**
   *
   * The aspect ratio calculation has no choice but to return 0 in a direction with no room at all. Passing 0×0 would
   * make the ratio NaN, and since the restore on mouseup exists only on the redraw path, it could not be
   * reverted during a resize. If it is not passed, the frame stays in its previous state.
   */
  function emitRect(next: CropRect) {
    if (!(next.width > 0) || !(next.height > 0)) return;
    onRectChange(next);
  }

  function toImageCoords(e: MouseEvent): { x: number; y: number } | null {
    if (!svgEl) return null;
    const r = svgEl.getBoundingClientRect();
    return { x: (e.clientX - r.left) / scale, y: (e.clientY - r.top) / scale };
  }

  function handlePositions(r: CropRect): [string, number, number][] {
    return [
      ["nw", r.x, r.y],
      ["n", r.x + r.width / 2, r.y],
      ["ne", r.x + r.width, r.y],
      ["w", r.x, r.y + r.height / 2],
      ["e", r.x + r.width, r.y + r.height / 2],
      ["sw", r.x, r.y + r.height],
      ["s", r.x + r.width / 2, r.y + r.height],
      ["se", r.x + r.width, r.y + r.height],
    ];
  }

  function hitTestHandle(r: CropRect, px: number, py: number): string | null {
    const hitRadius = HANDLE_SIZE / scale;
    for (const [name, hx, hy] of handlePositions(r)) {
      if (Math.abs(px - hx) <= hitRadius && Math.abs(py - hy) <= hitRadius) return name;
    }
    return null;
  }

  function cursorForHandle(handle: string): string {
    const map: Record<string, string> = {
      nw: "nwse-resize", se: "nwse-resize",
      ne: "nesw-resize", sw: "nesw-resize",
      n: "ns-resize", s: "ns-resize",
      e: "ew-resize", w: "ew-resize",
    };
    return map[handle] ?? "default";
  }

  /**
   * Resizing while the aspect ratio is locked.
   *
   * **Snapping loses to the aspect ratio.** Only the moved axis snaps; the other is derived from the aspect ratio.
   * Snapping both axes would break the ratio, so the locked ratio is treated as the hard constraint.
   */
  function computeAspectResize(orig: CropRect, handle: string, dx: number, dy: number, ratio: number): CropRect {
    const pointer = {
      x: snapped(clamp(orig.x + (handle.includes("w") ? dx : orig.width + dx), 0, imageWidth), snapXs),
      y: snapped(clamp(orig.y + (handle.includes("n") ? dy : orig.height + dy), 0, imageHeight), snapYs),
    };

    // Corner handles drag with the opposite corner fixed. Edge handles have only one axis decided by the pointer
    if (handle.length === 2) {
      const anchor = {
        x: handle.includes("w") ? orig.x + orig.width : orig.x,
        y: handle.includes("n") ? orig.y + orig.height : orig.y,
      };
      return aspectRectFromCorner(anchor, pointer, ratio, bounds);
    }
    return aspectRectFromEdge(orig, handle, pointer, ratio, bounds);
  }

  // Resize in the handle direction. Only the moved edges snap to boundary lines,
  // keeping the minimum size without leaving the image
  function computeResize(orig: CropRect, handle: string, dx: number, dy: number): CropRect {
    if (aspect !== null) return computeAspectResize(orig, handle, dx, dy, aspect);

    let { x, y, width, height } = orig;

    if (handle.includes("w")) {
      const left = clamp(snapped(orig.x + dx, snapXs), 0, orig.x + orig.width - minWidth);
      x = left;
      width = orig.x + orig.width - left;
    }
    if (handle.includes("e")) {
      const right = clamp(
        snapped(orig.x + orig.width + dx, snapXs),
        orig.x + minWidth,
        imageWidth
      );
      width = right - orig.x;
    }
    if (handle.includes("n")) {
      const top = clamp(snapped(orig.y + dy, snapYs), 0, orig.y + orig.height - minHeight);
      y = top;
      height = orig.y + orig.height - top;
    }
    if (handle.includes("s")) {
      const bottom = clamp(
        snapped(orig.y + orig.height + dy, snapYs),
        orig.y + minHeight,
        imageHeight
      );
      height = bottom - orig.y;
    }
    return { x, y, width, height };
  }

  // Moving moves both edges at once, so shift the whole frame to match whichever of the two edges has the nearer snap target
  // (matching both would change the frame's size)
  function snapSpan(start: number, length: number, positions: number[] | undefined): number {
    const head = snapToLine(start, positions, snapTolerance);
    const tail = snapToLine(start + length, positions, snapTolerance);
    const headDistance = head === null ? Infinity : Math.abs(head - start);
    const tailDistance = tail === null ? Infinity : Math.abs(tail - start - length);
    if (headDistance <= tailDistance) return head ?? start;
    return tail === null ? start : tail - length;
  }

  function handleMouseDown(e: MouseEvent) {
    const pt = toImageCoords(e);
    if (!pt) return;
    e.preventDefault();

    const handle = hitTestHandle(rect, pt.x, pt.y);
    if (handle) {
      dragging = "resize";
      resizeHandle = handle;
      dragStart = pt;
      dragOrigRect = { ...rect };
      return;
    }

    if (canMove && isInsideRect(pt)) {
      dragging = "move";
      dragStart = pt;
      dragOrigRect = { ...rect };
      return;
    }

    // A drag from outside the frame redraws the region. The start point also snaps to boundary lines
    dragging = "draw";
    drawMoved = false;
    drawStartRaw = { x: clamp(pt.x, 0, imageWidth), y: clamp(pt.y, 0, imageHeight) };
    dragStart = {
      x: snapped(clamp(pt.x, 0, imageWidth), snapXs),
      y: snapped(clamp(pt.y, 0, imageHeight), snapYs),
    };
    dragOrigRect = { ...rect };
  }

  function updateHoverCursor(pt: { x: number; y: number }) {
    const handle = hitTestHandle(rect, pt.x, pt.y);
    if (handle) {
      hoverCursor = cursorForHandle(handle);
      return;
    }
    hoverCursor = canMove && isInsideRect(pt) ? "move" : "crosshair";
  }

  // Catch move/up during a drag on window, so releasing the mouse outside the image
  // does not leave the drag state behind (this also makes expanding all the way to the image edge in one motion natural)
  function handleWindowMouseMove(e: MouseEvent) {
    const pt = toImageCoords(e);
    if (!pt) return;

    if (!dragging || !dragStart || !dragOrigRect) {
      updateHoverCursor(pt);
      return;
    }

    const dx = pt.x - dragStart.x;
    const dy = pt.y - dragStart.y;

    if (dragging === "resize" && resizeHandle) {
      emitRect(computeResize(dragOrigRect, resizeHandle, dx, dy));
    } else if (dragging === "move") {
      const x = clamp(dragOrigRect.x + dx, 0, imageWidth - dragOrigRect.width);
      const y = clamp(dragOrigRect.y + dy, 0, imageHeight - dragOrigRect.height);
      emitRect({
        ...dragOrigRect,
        x: clamp(snapSpan(x, dragOrigRect.width, snapXs), 0, imageWidth - dragOrigRect.width),
        y: clamp(snapSpan(y, dragOrigRect.height, snapYs), 0, imageHeight - dragOrigRect.height),
      });
    } else if (dragging === "draw") {
      const rawX = clamp(pt.x, 0, imageWidth);
      const rawY = clamp(pt.y, 0, imageHeight);
      // The start point is re-chosen per axis once the drag direction is known (snapped start point / raw start point)
      const ax = drawAnchor(dragStart.x, drawStartRaw?.x ?? dragStart.x, rawX);
      const ay = drawAnchor(dragStart.y, drawStartRaw?.y ?? dragStart.y, rawY);
      const cx = snapEndpoint(rawX, ax, snapXs);
      const cy = snapEndpoint(rawY, ay, snapYs);
      // Look at the raw pointer, not the snapped coordinates. If snapping pulls the end point back toward the start point,
      // it would be judged "not moved" even though it is actually being dragged
      if (drawStartRaw) {
        const slop = CLICK_SLOP / scale;
        if (Math.abs(pt.x - drawStartRaw.x) >= slop || Math.abs(pt.y - drawStartRaw.y) >= slop) {
          drawMoved = true;
        }
      }
      if (aspect !== null) {
        // A redraw can treat the start point as a fixed corner, so it is the same calculation as a corner resize
        emitRect(aspectRectFromCorner({ x: ax, y: ay }, { x: cx, y: cy }, aspect, bounds));
        return;
      }
      emitRect({
        x: Math.min(ax, cx),
        y: Math.min(ay, cy),
        width: Math.abs(cx - ax),
        height: Math.abs(cy - ay),
      });
    }
  }

  function handleWindowMouseUp() {
    // If the redraw is too small, revert to the region before the drag
    // (prevents the region from vanishing on a mere click)
    //
    // **With the aspect ratio locked, the resulting dimensions cannot be used to judge.** To keep the ratio the frame
    // automatically expands to the minimum size, so even a mere click produces a MIN_SIZE frame.
    // Judge by whether the pointer moved
    if (dragging === "draw" && dragOrigRect) {
      const tooSmall =
        aspect !== null ? !drawMoved : rect.width < MIN_SIZE || rect.height < MIN_SIZE;
      if (tooSmall) onRectChange(dragOrigRect);
    }
    dragging = null;
    dragStart = null;
    dragOrigRect = null;
    resizeHandle = null;
  }

  let sizeLabel = $derived(`${Math.round(rect.width)} × ${Math.round(rect.height)}`);
  let visualHandleSize = $derived(HANDLE_SIZE / scale);

  // While the frame fills the image there is no room to move it. Only then is a drag inside it
  // turned into "redrawing the region" (otherwise there would be no outside of the frame and no way to redraw)
  let canMove = $derived(rect.width < imageWidth || rect.height < imageHeight);

  // During a drag, show guides only on edges sitting on a boundary line.
  // Rather than separately remembering "did it snap", this checks whether it matches a candidate, so
  // edges pushed back off the snap target by clamping get no guide
  let activeGuides = $derived.by(() => {
    const guides = { xs: [] as number[], ys: [] as number[] };
    if (!dragging) return guides;
    const xs = new Set(snapXs ?? []);
    const ys = new Set(snapYs ?? []);
    for (const v of [rect.x, rect.x + rect.width]) if (xs.has(v)) guides.xs.push(v);
    for (const v of [rect.y, rect.y + rect.height]) if (ys.has(v)) guides.ys.push(v);
    return guides;
  });

  function isInsideRect(pt: { x: number; y: number }): boolean {
    return (
      pt.x >= rect.x && pt.x <= rect.x + rect.width &&
      pt.y >= rect.y && pt.y <= rect.y + rect.height
    );
  }
</script>

<svelte:window onmousemove={handleWindowMouseMove} onmouseup={handleWindowMouseUp} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svg
  bind:this={svgEl}
  class="crop-overlay"
  onmousedown={handleMouseDown}
  style:cursor={dragging === "move" ? "move" : dragging === "resize" && resizeHandle ? cursorForHandle(resizeHandle) : hoverCursor}
>
  <!-- Darken the area that will be cut off -->
  <g fill="rgba(0,0,0,0.55)">
    <rect x="0" y="0" width={imageWidth} height={rect.y} />
    <rect x="0" y={rect.y + rect.height} width={imageWidth} height={Math.max(0, imageHeight - rect.y - rect.height)} />
    <rect x="0" y={rect.y} width={rect.x} height={rect.height} />
    <rect x={rect.x + rect.width} y={rect.y} width={Math.max(0, imageWidth - rect.x - rect.width)} height={rect.height} />
  </g>

  <!-- Guide lines while snapped -->
  <g stroke="#22d3ee" stroke-width={1 / scale} pointer-events="none">
    {#each activeGuides.xs as gx}
      <line x1={gx} y1="0" x2={gx} y2={imageHeight} />
    {/each}
    {#each activeGuides.ys as gy}
      <line x1="0" y1={gy} x2={imageWidth} y2={gy} />
    {/each}
  </g>

  <rect
    x={rect.x} y={rect.y} width={rect.width} height={rect.height}
    fill="none" stroke="#ffffff" stroke-width={1.5 / scale}
  />

  {#each handlePositions(rect) as [name, hx, hy]}
    <rect
      x={hx - visualHandleSize / 2}
      y={hy - visualHandleSize / 2}
      width={visualHandleSize}
      height={visualHandleSize}
      fill="white"
      stroke="#0066cc"
      stroke-width={1.5 / scale}
      style:cursor={cursorForHandle(name)}
    />
  {/each}

  <!-- An outline keeps it readable on any background (a background rect would require measuring the text width) -->
  <text
    x={rect.x + 8 / scale}
    y={rect.y + 8 / scale}
    font-size={13 / scale}
    fill="#ffffff"
    stroke="rgba(0,0,0,0.85)"
    stroke-width={3 / scale}
    style="paint-order: stroke; dominant-baseline: hanging;"
    class="select-none"
  >{sizeLabel}</text>
</svg>

<style>
  @reference "../app.css";

  .crop-overlay {
    @apply absolute top-0 left-0 w-full h-full z-60;
  }
</style>
