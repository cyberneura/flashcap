<script lang="ts">
  import type { Magnifier, MagnifierSettings, ShapeSettings } from "./types";
  import { exceedsDragSlop } from "./textHit";
  import {
    MIN_MAGNIFIER_SOURCE,
    connectorSegment,
    dragRect,
    frameRadius,
    lensImageTransform,
    lensRect,
    magnifierAt,
    magnifierBounds,
    offsetMagnifierCopy,
    placeLens,
    sourceForHandle,
    sourceRect,
    zoomForLensHandle,
    type Rect,
  } from "./magnify";

  // Magnifier (CYBERNEURA-DEV-1482). The geometry lives in magnify.ts so that the export (renderComposite)
  // draws the same picture. The lens shows `imageHref`: the base image with the masks applied, so whatever a
  // mask hides is hidden in the lens too (+page.svelte builds it with the export's mask code)

  interface Props {
    magnifiers: Magnifier[];
    settings: MagnifierSettings;
    /** The frame uses the rectangle tool's color / thickness / white border / shadow */
    frameSettings: ShapeSettings;
    toolActive: boolean;
    interactive: boolean;
    scale: number;
    /** Multiplier for thickness and shadow. 2 for Retina captures (AGENTS.md "Annotations on Retina captures") */
    annotationScale?: number;
    imageWidth: number;
    imageHeight: number;
    /** The masked base image for the lens. Null while it is being built (the lens is drawn gray, never unmasked) */
    imageHref: string | null;
    onMagnifiersChange: (magnifiers: Magnifier[]) => void;
    onBeforeMutate?: () => void;
    /** Bound by +page.svelte so the toolbar can show the selected magnifier's settings */
    selectedId?: string | null;
  }

  let {
    magnifiers,
    settings,
    frameSettings,
    toolActive,
    interactive,
    scale,
    annotationScale = 1,
    imageWidth,
    imageHeight,
    imageHref,
    onMagnifiersChange,
    onBeforeMutate,
    selectedId = $bindable(null),
  }: Props = $props();

  type Drag =
    | "draw"
    | "press-lens"
    | "press-source"
    | "move-lens"
    | "move-source"
    | "resize-lens"
    | "resize-source"
    | "duplicate";

  let dragging = $state<Drag | null>(null);
  let draft = $state<Rect | null>(null);
  let pressStart: { x: number; y: number } | null = null;
  /** The magnifier being changed, as it was when the drag started */
  let orig: Magnifier | null = null;
  /** Whether this drag already pushed undo (resizes push on the first movement) */
  let mutated = false;
  let duplicateSource: Magnifier | null = null;
  let hoverCursor = $state<string>("default");

  let svgEl = $state<SVGSVGElement | null>(null);

  const HANDLE_RADIUS = 6;

  function getSvgCoords(e: MouseEvent): { x: number; y: number } | null {
    const svg = svgEl;
    if (!svg) return null;
    const rect = svg.getBoundingClientRect();
    return { x: (e.clientX - rect.left) / scale, y: (e.clientY - rect.top) / scale };
  }

  /** Hit tolerance around the source outline: half the drawn frame + 6 screen px (the shape tool's tolerance) */
  function tolerance(m: Pick<Magnifier, "thickness">): number {
    return (m.thickness * annotationScale) / 2 + 6 / scale;
  }

  function handleAt(pt: { x: number; y: number }): "resize-lens" | "resize-source" | null {
    const sel = magnifiers.find((m) => m.id === selectedId);
    if (!sel) return null;
    const r = (HANDLE_RADIUS + 3) / scale;
    const l = lensRect(sel);
    if (Math.hypot(pt.x - (l.x + l.width), pt.y - (l.y + l.height)) <= r) return "resize-lens";
    const s = sourceRect(sel);
    if (Math.hypot(pt.x - (s.x + s.width), pt.y - (s.y + s.height)) <= r) return "resize-source";
    return null;
  }

  function hitAt(pt: { x: number; y: number }) {
    return magnifierAt(magnifiers, pt.x, pt.y, tolerance);
  }

  function handleMouseDown(e: MouseEvent) {
    const pt = getSvgCoords(e);
    if (!pt) return;

    const handle = handleAt(pt);
    if (handle) {
      orig = magnifiers.find((m) => m.id === selectedId) ?? null;
      pressStart = pt;
      mutated = false;
      dragging = handle;
      e.preventDefault();
      return;
    }

    const hit = hitAt(pt);
    if (hit) {
      pressStart = pt;
      e.preventDefault();
      if (e.altKey) {
        // Option / Alt+drag duplicates (CYBERNEURA-DEV-1321). Releasing without moving only selects
        duplicateSource = hit.magnifier;
        dragging = "duplicate";
        return;
      }
      selectedId = hit.magnifier.id;
      orig = hit.magnifier;
      mutated = false;
      dragging = hit.part === "lens" ? "press-lens" : "press-source";
      return;
    }

    if (!toolActive) {
      selectedId = null;
      return;
    }

    // Undo is pushed when the magnifier is committed (mouseup), not here
    pressStart = pt;
    draft = { x: pt.x, y: pt.y, width: 0, height: 0 };
    dragging = "draw";
    selectedId = null;
  }

  function updateHoverCursor(pt: { x: number; y: number }) {
    if (handleAt(pt)) {
      hoverCursor = "nwse-resize";
      return;
    }
    const hit = hitAt(pt);
    if (hit) {
      hoverCursor = hit.magnifier.id === selectedId ? "move" : "pointer";
      return;
    }
    hoverCursor = toolActive ? "crosshair" : "default";
  }

  function replace(updated: Magnifier) {
    onMagnifiersChange(magnifiers.map((m) => (m.id === updated.id ? updated : m)));
  }

  function handleMouseMove(e: MouseEvent) {
    // Received on window: only read the layout when something here can use it
    if (!dragging && !toolActive && !selectedId) return;
    const pt = getSvgCoords(e);
    if (!pt) return;

    if (!dragging) {
      updateHoverCursor(pt);
      return;
    }
    if (!pressStart) return;

    if (dragging === "draw") {
      draft = dragRect(pressStart.x, pressStart.y, pt.x, pt.y);
      return;
    }

    const dx = pt.x - pressStart.x;
    const dy = pt.y - pressStart.y;

    if (dragging === "duplicate" && duplicateSource) {
      if (!exceedsDragSlop(dx, dy, scale)) return;
      onBeforeMutate?.();
      const copy = offsetMagnifierCopy(duplicateSource, 0, 0, crypto.randomUUID());
      orig = copy;
      onMagnifiersChange([...magnifiers, offsetMagnifierCopy(copy, dx, dy, copy.id)]);
      selectedId = copy.id;
      duplicateSource = null;
      mutated = true;
      dragging = "move-lens";
      // A duplicate moves source and lens together
      moveAll = true;
      return;
    }

    const o = orig;
    if (!o) return;
    // Push undo on the first real movement, not on press (re-selecting must not add an empty step)
    if (!mutated) {
      if (!exceedsDragSlop(dx, dy, scale)) return;
      onBeforeMutate?.();
      mutated = true;
      if (dragging === "press-lens") dragging = "move-lens";
      if (dragging === "press-source") dragging = "move-source";
    }

    if (dragging === "move-lens") {
      replace(moveAll ? offsetMagnifierCopy(o, dx, dy, o.id) : { ...o, tx: o.tx + dx, ty: o.ty + dy });
    } else if (dragging === "move-source") {
      replace({ ...o, sx: o.sx + dx, sy: o.sy + dy });
    } else if (dragging === "resize-lens") {
      replace({ ...o, zoom: zoomForLensHandle(o, pt.x, pt.y) });
    } else if (dragging === "resize-source") {
      replace({ ...o, ...sourceForHandle(o, pt.x, pt.y) });
    }
  }

  /** Set only by the Option+drag duplicate: the copy moves as a whole */
  let moveAll = false;

  function handleMouseUp() {
    if (dragging === "draw" && draft) {
      const d = draft;
      if (d.width >= MIN_MAGNIFIER_SOURCE && d.height >= MIN_MAGNIFIER_SOURCE) {
        const { tx, ty } = placeLens(d, settings.zoom, imageWidth, imageHeight, annotationScale);
        const m: Magnifier = {
          id: crypto.randomUUID(),
          sx: d.x,
          sy: d.y,
          sw: d.width,
          sh: d.height,
          tx,
          ty,
          zoom: settings.zoom,
          shape: settings.shape,
          connector: settings.connector,
          color: frameSettings.color,
          thickness: frameSettings.thickness,
          whiteStroke: frameSettings.whiteStroke,
          dropShadow: frameSettings.dropShadow,
        };
        onBeforeMutate?.();
        onMagnifiersChange([...magnifiers, m]);
        selectedId = m.id;
      }
    }
    if (dragging === "duplicate" && duplicateSource) selectedId = duplicateSource.id;
    cancelGesture();
  }

  // Pressing on the image outside this svg clears the selection (same as StrokeOverlay / StepOverlay),
  // so that Delete after selecting something else does not remove the magnifier too
  function handleWindowMouseDown(e: MouseEvent) {
    if (!selectedId || !svgEl || !(e.target instanceof Node)) return;
    if (svgEl.contains(e.target)) return;
    const imageArea = svgEl.parentElement;
    if (imageArea && !imageArea.contains(e.target)) return;
    selectedId = null;
  }

  function handleKeyDown(e: KeyboardEvent) {
    // The selected id can outlive its magnifier (Undo of the placement): deleting nothing must not push undo / drop Redo
    if ((e.key === "Delete" || e.key === "Backspace") && selectedId && magnifiers.some((m) => m.id === selectedId)) {
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || (e.target as HTMLElement)?.isContentEditable) return;
      e.preventDefault();
      e.stopPropagation();
      onBeforeMutate?.();
      onMagnifiersChange(magnifiers.filter((m) => m.id !== selectedId));
      selectedId = null;
    }
  }

  let selected = $derived(magnifiers.find((m) => m.id === selectedId) ?? null);

  export function deselect() {
    selectedId = null;
  }

  /** Drops a drag in progress without committing it (also called when the image is replaced) */
  export function cancelGesture() {
    draft = null;
    duplicateSource = null;
    orig = null;
    pressStart = null;
    mutated = false;
    moveAll = false;
    dragging = null;
  }
</script>

<svelte:window
  onkeydown={handleKeyDown}
  onmousedown={handleWindowMouseDown}
  onmousemove={handleMouseMove}
  onmouseup={handleMouseUp}
/>

{#snippet frame(shape: Magnifier["shape"], r: Rect, attrs: Record<string, unknown>)}
  {#if shape === "circle"}
    <ellipse cx={r.x + r.width / 2} cy={r.y + r.height / 2} rx={r.width / 2} ry={r.height / 2} {...attrs} />
  {:else}
    {@const rad = frameRadius(shape, r, annotationScale)}
    <rect x={r.x} y={r.y} width={r.width} height={r.height} rx={rad} ry={rad} {...attrs} />
  {/if}
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<!-- The whole svg receives presses only while the tool is active (a drag on empty space places a magnifier).
     Otherwise only the lenses, source outlines and handles do, so this overlay (above the arrows and pen lines)
     does not steal presses meant for the annotations below. Same approach as StrokeOverlay / StepOverlay -->
<svg
  bind:this={svgEl}
  class="magnifier-overlay"
  onmousedown={handleMouseDown}
  style:cursor={dragging?.startsWith("move") ? "move" : dragging?.startsWith("resize") ? "nwse-resize" : hoverCursor}
  style:pointer-events={toolActive ? "auto" : "none"}
>
  <defs>
    <filter id="magnifier-shadow" filterUnits="userSpaceOnUse" x="0" y="0" width="100%" height="100%">
      <feDropShadow dx={2 * annotationScale} dy={2 * annotationScale} stdDeviation={2 * annotationScale} flood-opacity="0.5" />
    </filter>
    {#each magnifiers as m (m.id)}
      <clipPath id="magnifier-clip-{m.id}">
        {@render frame(m.shape, lensRect(m), {})}
      </clipPath>
    {/each}
  </defs>

  {#each magnifiers as m (m.id)}
    {@const t = m.thickness * annotationScale}
    {@const white = (m.thickness + 4) * annotationScale}
    {@const src = sourceRect(m)}
    {@const lens = lensRect(m)}
    {@const seg = m.connector ? connectorSegment(m) : null}
    {@const tf = lensImageTransform(m)}

    {#if seg}
      {#if m.whiteStroke}
        <line x1={seg.x1} y1={seg.y1} x2={seg.x2} y2={seg.y2} stroke="white" stroke-width={white} stroke-linecap="round" />
      {/if}
      <line x1={seg.x1} y1={seg.y1} x2={seg.x2} y2={seg.y2} stroke={m.color} stroke-width={t} stroke-linecap="round" />
    {/if}

    {#if m.whiteStroke}
      {@render frame(m.shape, src, { fill: "none", stroke: "white", "stroke-width": white })}
    {/if}
    {@render frame(m.shape, src, { fill: "none", stroke: m.color, "stroke-width": t })}

    <!-- The lens: a filled shape carries the shadow, the enlarged image is clipped to the same shape on top -->
    {@render frame(m.shape, lens, { fill: imageHref ? "white" : "#555", filter: m.dropShadow ? "url(#magnifier-shadow)" : undefined })}
    {#if imageHref}
      <g clip-path="url(#magnifier-clip-{m.id})">
        <image
          href={imageHref}
          x="0"
          y="0"
          width={imageWidth}
          height={imageHeight}
          preserveAspectRatio="none"
          transform="translate({tf.e} {tf.f}) scale({tf.zoom})"
        />
      </g>
    {/if}
    {#if m.whiteStroke}
      {@render frame(m.shape, lens, { fill: "none", stroke: "white", "stroke-width": white })}
    {/if}
    {@render frame(m.shape, lens, { fill: "none", stroke: m.color, "stroke-width": t })}

    {#if interactive}
      <!-- Hit areas: the whole lens, and the source outline only (its inside is the picture being pointed at) -->
      {@render frame(m.shape, lens, { fill: "transparent", stroke: "none", "pointer-events": "all", style: `cursor:${m.id === selectedId ? "move" : "pointer"}` })}
      {@render frame(m.shape, src, { fill: "none", stroke: "transparent", "stroke-width": tolerance(m) * 2, "pointer-events": "stroke", style: `cursor:${m.id === selectedId ? "move" : "pointer"}` })}
    {/if}
  {/each}

  {#if draft}
    <rect
      x={draft.x} y={draft.y} width={draft.width} height={draft.height}
      fill="none" stroke={frameSettings.color} stroke-width={1.5 / scale} stroke-dasharray="{4 / scale} {3 / scale}"
      pointer-events="none"
    />
  {/if}

  {#if selected}
    {@const b = magnifierBounds(selected)}
    {@const pad = (selected.thickness * annotationScale) / 2 + 6 / scale}
    {@const l = lensRect(selected)}
    {@const s = sourceRect(selected)}
    <rect
      x={b.x - pad} y={b.y - pad} width={b.width + pad * 2} height={b.height + pad * 2}
      fill="none" stroke="#0066cc" stroke-width={1.5 / scale} stroke-dasharray="{4 / scale} {3 / scale}"
      pointer-events="none"
    />
    {#each [{ x: l.x + l.width, y: l.y + l.height }, { x: s.x + s.width, y: s.y + s.height }] as h}
      <circle cx={h.x} cy={h.y} r={HANDLE_RADIUS / scale} fill="white" stroke="#0066cc" stroke-width={2 / scale} pointer-events="all" style="cursor:nwse-resize" />
    {/each}
  {/if}
</svg>

<style>
  @reference "../app.css";

  .magnifier-overlay {
    @apply absolute top-0 left-0 w-full h-full;
  }
</style>
