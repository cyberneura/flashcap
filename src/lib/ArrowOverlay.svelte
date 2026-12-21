<script lang="ts">
  import type { Arrow, ArrowSettings } from "./types";
  import { exceedsDragSlop } from "./textHit";
  import { offsetArrowCopy } from "./duplicate";
  import {
    arrowGeometry,
    arrowHeads,
    arrowHeadPointsAttr,
    arrowMidpoint,
    bendHandleClear,
    distToArrow,
    snapEndpoint,
    straightenedArrow,
    withArrowBend,
    withArrowEnd,
  } from "./arrowShape";

  interface Props {
    arrows: Arrow[];
    settings: ArrowSettings;
    toolActive: boolean;
    interactive: boolean;
    scale: number;
    /** Factor applied to line width and text size. 2 for Retina captures ("Annotations on Retina captures" in AGENTS.md) */
    annotationScale?: number;
    onArrowsChange: (arrows: Arrow[]) => void;
    onBeforeMutate?: () => void;
    /** id of the selected annotation. +page.svelte binds it and shows the selected annotation's settings in the toolbar */
    selectedId?: string | null;
  }

  let { arrows, settings, toolActive, interactive, scale, annotationScale = 1, onArrowsChange, onBeforeMutate, selectedId = $bindable(null) }: Props = $props();

  // "duplicate" = pressed with Option / Alt, waiting for movement to start. "move-all" = moving the duplicated arrow as a whole
  // "move-bend" = bending by dragging the midpoint handle (CYBERNEURA-DEV-1543)
  let dragging = $state<"draw" | "move-start" | "move-end" | "move-bend" | "duplicate" | "move-all" | null>(null);
  /** Whether the bend drag has already pushed an undo history entry (not pushed by just pressing the handle or by a double-click) */
  let bendMutated = false;
  /** The source to duplicate on Option / Alt+drag, and the press position */
  let duplicateSource: Arrow | null = null;
  let duplicateStart: { x: number; y: number } | null = null;
  /** Starting position of the duplicate being moved as a whole */
  let moveOrig: Arrow | null = null;
  let drawingArrow = $state<Arrow | null>(null);
  /** Whether the pointer moved at all while moving an end point. If released without moving, mouseup does not rewrite the coordinates */
  let endpointMoved = false;
  let hoverCursor = $state<string>("default");

  function headSize(thickness: number): number {
    return thickness * annotationScale * 4;
  }

  /** The shape to draw (shaft and head). The screen and the export (renderComposite) use the same arrowGeometry */
  function geometry(arrow: Arrow) {
    return arrowGeometry(arrow, headSize(arrow.thickness));
  }

  /** Revert to a straight line when the midpoint handle is brought this close to the straight line's midpoint (on-screen px) */
  const STRAIGHTEN_SNAP_PX = 4;
  /**
   * The midpoint handle is shown and grabbable only when it is at least this far from both end handles (on-screen px).
   * If it overlapped the end point hit area (10px), pressing what you meant as the midpoint would move an end point. Short arrows are lengthened by their end points first, then bent
   */
  const BEND_HANDLE_CLEARANCE_PX = 18;

  function bendHandleAt(arrow: Arrow, pt: { x: number; y: number }): boolean {
    if (!bendHandleClear(arrow, BEND_HANDLE_CLEARANCE_PX / scale)) return false;
    const mid = arrowMidpoint(arrow);
    return nearPoint(pt.x, pt.y, mid.x, mid.y);
  }

  function nearPoint(px: number, py: number, x: number, y: number): boolean {
    return Math.sqrt((px - x) ** 2 + (py - y) ** 2) < 10 / scale;
  }

  function getSvgCoords(e: MouseEvent): { x: number; y: number } | null {
    const svg = (e.currentTarget as SVGSVGElement) ?? (e.target as Element).closest("svg");
    if (!svg) return null;
    const rect = svg.getBoundingClientRect();
    return { x: (e.clientX - rect.left) / scale, y: (e.clientY - rect.top) / scale };
  }

  function handleMouseDown(e: MouseEvent) {
    const pt = getSvgCoords(e);
    if (!pt) return;

    // Pressed an annotation while holding Option / Alt: once it starts moving, duplicate it and move the duplicate (arrows move as a whole, not by an end point)
    // (CYBERNEURA-DEV-1321). If just pressed and released, only select it without duplicating
    if (e.altKey) {
      const source = [...arrows].reverse().find((a) => distToArrow(a, pt.x, pt.y) < a.thickness * annotationScale + 6 / scale);
      if (source) {
        duplicateSource = source;
        duplicateStart = pt;
        dragging = "duplicate";
        return;
      }
    }

    // Drag endpoints of selected arrow
    if (selectedId) {
      const sel = arrows.find((a) => a.id === selectedId);
      if (sel) {
        if (nearPoint(pt.x, pt.y, sel.startX, sel.startY)) {
          onBeforeMutate?.();
          dragging = "move-start";
          return;
        }
        if (nearPoint(pt.x, pt.y, sel.endX, sel.endY)) {
          onBeforeMutate?.();
          dragging = "move-end";
          return;
        }
        // Midpoint handle: dragging bends the arrow
        if (bendHandleAt(sel, pt)) {
          bendMutated = false;
          dragging = "move-bend";
          return;
        }
      }
    }

    // Click existing arrow to select
    const hit = [...arrows].reverse().find((a) => distToArrow(a, pt.x, pt.y) < a.thickness * annotationScale + 6 / scale);
    if (hit) {
      selectedId = hit.id;
      return;
    }

    if (!toolActive) {
      selectedId = null;
      return;
    }

    // Start drawing new arrow
    onBeforeMutate?.();
    const id = crypto.randomUUID();
    drawingArrow = {
      id,
      startX: pt.x,
      startY: pt.y,
      endX: pt.x,
      endY: pt.y,
      ...settings,
    };
    dragging = "draw";
    selectedId = null;
  }

  function updateHoverCursor(pt: { x: number; y: number }) {
    // Do not change the cursor while dragging
    if (dragging) return;

    // Over an end point of the selected arrow → grab
    if (selectedId) {
      const sel = arrows.find((a) => a.id === selectedId);
      if (sel) {
        if (nearPoint(pt.x, pt.y, sel.startX, sel.startY) ||
            nearPoint(pt.x, pt.y, sel.endX, sel.endY) ||
            bendHandleAt(sel, pt)) {
          hoverCursor = "move";
          return;
        }
      }
    }

    // Over an existing arrow → pointer (can be reselected)
    const hit = [...arrows].reverse().find((a) => distToArrow(a, pt.x, pt.y) < a.thickness * annotationScale + 6 / scale);
    if (hit) {
      hoverCursor = "pointer";
      return;
    }

    hoverCursor = toolActive ? "crosshair" : "default";
  }

  function handleMouseMove(e: MouseEvent) {
    const pt = getSvgCoords(e);
    if (!pt) return;

    if (!dragging) {
      updateHoverCursor(pt);
      return;
    }

    if (dragging === "duplicate" && duplicateSource && duplicateStart) {
      const dx = pt.x - duplicateStart.x;
      const dy = pt.y - duplicateStart.y;
      if (!exceedsDragSlop(dx, dy, scale)) return;
      onBeforeMutate?.();
      const copy = offsetArrowCopy(duplicateSource, 0, 0, crypto.randomUUID());
      moveOrig = copy;
      onArrowsChange([...arrows, offsetArrowCopy(copy, dx, dy, copy.id)]);
      selectedId = copy.id;
      duplicateSource = null;
      dragging = "move-all";
    } else if (dragging === "move-all" && selectedId && moveOrig && duplicateStart) {
      const moved = offsetArrowCopy(moveOrig, pt.x - duplicateStart.x, pt.y - duplicateStart.y, moveOrig.id);
      onArrowsChange(arrows.map((a) => (a.id === selectedId ? moved : a)));
    } else if (dragging === "move-bend" && selectedId) {
      // Releasing the button outside the image does not deliver mouseup here. If it moves without the button pressed, end there
      if (e.buttons === 0) {
        dragging = null;
        return;
      }
      const current = arrows.find((a) => a.id === selectedId);
      if (!current) return;
      const next = withArrowBend(current, pt, STRAIGHTEN_SNAP_PX / scale);
      // If it is still straight (only moved within the snap range), change nothing. No history is pushed either (so Redo is not discarded)
      if (next === current) return;
      if (!bendMutated) {
        onBeforeMutate?.();
        bendMutated = true;
      }
      onArrowsChange(arrows.map((a) => (a.id === selectedId ? next : a)));
    } else {
      if (dragging === "move-start" || dragging === "move-end") endpointMoved = true;
      applyEndpointDrag(pt, e.shiftKey);
    }
  }

  /** Double-click the midpoint handle: revert to a straight line */
  function handleDoubleClick(e: MouseEvent) {
    if (!selectedId) return;
    const pt = getSvgCoords(e);
    const sel = arrows.find((a) => a.id === selectedId);
    if (!pt || !sel?.bend) return;
    if (!bendHandleAt(sel, pt)) return;
    onBeforeMutate?.();
    onArrowsChange(arrows.map((a) => (a.id === selectedId ? straightenedArrow(a) : a)));
  }

  /**
   * Applies the coordinates while drawing / moving an end point. While Shift is held, snaps to 0 / 45 / 90 degrees (for both arrows and straight lines).
   * Also called on mouseup (so it snaps even when the mouse is released with Shift held without moving)
   */
  function applyEndpointDrag(pt: { x: number; y: number }, shift: boolean) {
    if (dragging === "draw" && drawingArrow) {
      const end = shift ? snapEndpoint(drawingArrow.startX, drawingArrow.startY, pt.x, pt.y) : pt;
      drawingArrow = { ...drawingArrow, endX: end.x, endY: end.y };
    } else if (dragging === "move-start" && selectedId) {
      onArrowsChange(
        arrows.map((a) => {
          if (a.id !== selectedId) return a;
          const start = shift ? snapEndpoint(a.endX, a.endY, pt.x, pt.y) : pt;
          // For a bent arrow, the bend moves along with the end point (withArrowEnd)
          return withArrowEnd(a, "start", start);
        })
      );
    } else if (dragging === "move-end" && selectedId) {
      onArrowsChange(
        arrows.map((a) => {
          if (a.id !== selectedId) return a;
          const end = shift ? snapEndpoint(a.startX, a.startY, pt.x, pt.y) : pt;
          return withArrowEnd(a, "end", end);
        })
      );
    }
  }

  function handleMouseUp(e: MouseEvent) {
    // End points only when actually moved (so just pressing and releasing a handle does not shift the end point to the press position)
    if (dragging === "draw" || ((dragging === "move-start" || dragging === "move-end") && endpointMoved)) {
      const pt = getSvgCoords(e);
      if (pt) applyEndpointDrag(pt, e.shiftKey);
    }
    endpointMoved = false;
    // Pressed with Option / Alt and released without dragging: select without duplicating
    if (dragging === "duplicate" && duplicateSource) selectedId = duplicateSource.id;
    duplicateSource = null;
    duplicateStart = null;
    moveOrig = null;
    if (dragging === "draw" && drawingArrow) {
      const dx = drawingArrow.endX - drawingArrow.startX;
      const dy = drawingArrow.endY - drawingArrow.startY;
      // Minimum drag distance check
      if (Math.sqrt(dx * dx + dy * dy) > 5) {
        onArrowsChange([...arrows, drawingArrow]);
        selectedId = drawingArrow.id;
      }
    }
    drawingArrow = null;
    dragging = null;
  }

  function handleKeyDown(e: KeyboardEvent) {
    if ((e.key === "Delete" || e.key === "Backspace") && selectedId) {
      e.preventDefault();
      e.stopPropagation();
      onBeforeMutate?.();
      onArrowsChange(arrows.filter((a) => a.id !== selectedId));
      selectedId = null;
    }
  }

  let allArrows = $derived(drawingArrow ? [...arrows, drawingArrow] : arrows);

  export function deselect() {
    selectedId = null;
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svg
  class="arrow-overlay"
  onmousedown={handleMouseDown}
  onmousemove={handleMouseMove}
  onmouseup={handleMouseUp}
  ondblclick={handleDoubleClick}
  style:cursor={dragging === "move-start" || dragging === "move-end" || dragging === "move-bend" ? "move" : hoverCursor}
  style:pointer-events={interactive ? "auto" : "none"}
>
  <defs>
    <!-- userSpaceOnUse: with the default objectBoundingBox, a horizontal or vertical straight line (no head) has zero height or width and
         no shadow is drawn (the exported Canvas does get a shadow, so the look would diverge) -->
    <filter id="arrow-shadow" filterUnits="userSpaceOnUse" x="0" y="0" width="100%" height="100%">
      <feDropShadow dx={2 * annotationScale} dy={2 * annotationScale} stdDeviation={2 * annotationScale} flood-opacity="0.5" />
    </filter>
  </defs>

  {#each allArrows as arrow (arrow.id)}
    {@const geo = geometry(arrow)}
    {@const shaft = geo?.shaft ?? ""}
    <!-- One head, two for a double-headed arrow (CYBERNEURA-DEV-1591), none for a line -->
    {@const hps = geo ? arrowHeads(geo).map(arrowHeadPointsAttr) : []}
    {@const isSelected = arrow.id === selectedId}

    {#if arrow.dropShadow && arrow.whiteStroke}
      <!-- Apply the shadow only to the white frame -->
      <g filter="url(#arrow-shadow)">
        <path
          d={shaft} fill="none"
          stroke="white"
          stroke-width={(arrow.thickness + 4) * annotationScale}
          stroke-linecap="round"
        />
        {#each hps as hp}<polygon points={hp} fill="white" stroke="white" stroke-width={4 * annotationScale} stroke-linejoin="round" />{/each}
      </g>
      <!-- Body without shadow -->
      <path
        d={shaft} fill="none"
        stroke={arrow.color}
        stroke-width={arrow.thickness * annotationScale}
        stroke-linecap="round"
      />
      {#each hps as hp}<polygon points={hp} fill={arrow.color} />{/each}
    {:else if arrow.dropShadow}
      <!-- With shadow, without white frame -->
      <g filter="url(#arrow-shadow)">
        <path
          d={shaft} fill="none"
          stroke={arrow.color}
          stroke-width={arrow.thickness * annotationScale}
          stroke-linecap="round"
        />
        {#each hps as hp}<polygon points={hp} fill={arrow.color} />{/each}
      </g>
    {:else}
      <!-- No shadow -->
      {#if arrow.whiteStroke}
        <path
          d={shaft} fill="none"
          stroke="white"
          stroke-width={(arrow.thickness + 4) * annotationScale}
          stroke-linecap="round"
        />
        {#each hps as hp}<polygon points={hp} fill="white" stroke="white" stroke-width={4 * annotationScale} stroke-linejoin="round" />{/each}
      {/if}
      <path
        d={shaft} fill="none"
        stroke={arrow.color}
        stroke-width={arrow.thickness * annotationScale}
        stroke-linecap="round"
      />
      {#each hps as hp}<polygon points={hp} fill={arrow.color} />{/each}
    {/if}

    {#if isSelected}
      <circle cx={arrow.startX} cy={arrow.startY} r={6 / scale} fill="white" stroke="#0066cc" stroke-width={2 / scale} class="handle" />
      <circle cx={arrow.endX} cy={arrow.endY} r={6 / scale} fill="white" stroke="#0066cc" stroke-width={2 / scale} class="handle" />
      <!-- Midpoint handle (drag to bend, double-click to revert to a straight line). Smaller than the end points, with inverted colors to tell them apart -->
      {#if bendHandleClear(arrow, BEND_HANDLE_CLEARANCE_PX / scale)}
        {@const mid = arrowMidpoint(arrow)}
        <circle cx={mid.x} cy={mid.y} r={4.5 / scale} fill="#0066cc" stroke="white" stroke-width={1.5 / scale} class="handle" />
      {/if}
    {/if}
  {/each}
</svg>

<style>
  @reference "../app.css";

  .arrow-overlay {
    @apply absolute top-0 left-0 w-full h-full;
  }

  .handle {
    @apply cursor-grab;
  }

  .handle:active {
    @apply cursor-grabbing;
  }
</style>
