<script lang="ts">
  import type { Step, StepSettings } from "./types";
  import { exceedsDragSlop } from "./textHit";
  import { nextStep, renumber, stepFontSize, stepLabelBaseline, topmostStepAt } from "./steps";
  import { stepsWithDuplicate } from "./duplicate";

  /**
   * Overlay for numbered steps (counters) (CYBERNEURA-DEV-1209).
   * While the tool is active, a click appends a 1, 2, 3… badge; the selected badge is
   * moved by dragging and deleted with Delete / Backspace (deleting renumbers the following ones).
   * Just pressing does not push an undo entry (like TextOverlay, it is pushed on the first actual movement).
   */
  interface Props {
    steps: Step[];
    settings: StepSettings;
    toolActive: boolean;
    interactive: boolean;
    scale: number;
    /** Factor applied to line width and text size. 2 for Retina captures ("Annotations on Retina captures" in AGENTS.md) */
    annotationScale?: number;
    onStepsChange: (steps: Step[]) => void;
    onBeforeMutate?: () => void;
    /** When a badge is selected (the parent clears the other overlays' selection, so Delete does not affect both) */
    onSelect?: () => void;
    /** id of the selected annotation. +page.svelte binds it and shows the selected annotation's settings in the toolbar */
    selectedId?: string | null;
  }

  let { steps, settings, toolActive, interactive, scale, annotationScale = 1, onStepsChange, onBeforeMutate, onSelect, selectedId = $bindable(null) }: Props = $props();

  let dragging = $state(false);
  /** Whether this move has pushed an undo entry. A flag so that a press without movement does not push one */
  let dragMutated = $state(false);
  /** The source to duplicate on Option / Alt+drag (not duplicated until it starts moving) */
  let duplicateSource: Step | null = null;
  let dragStart = $state<{ x: number; y: number } | null>(null);
  let dragOrigPos = $state<{ x: number; y: number } | null>(null);
  let svgEl = $state<SVGSVGElement | null>(null);

  // Coordinates are taken from the svg element's rect. While the tool is inactive the svg itself does not receive pointer events (to pass them
  // to the ArrowOverlay below) and only the badges receive them, so we do not rely on currentTarget
  function getSvgCoords(e: MouseEvent): { x: number; y: number } | null {
    const svg = svgEl ?? (e.target as Element).closest("svg");
    if (!svg) return null;
    const rect = svg.getBoundingClientRect();
    return { x: (e.clientX - rect.left) / scale, y: (e.clientY - rect.top) / scale };
  }

  // Add a 4px on-screen tolerance to make it easier to grab (consistent in visual distance even when zoomed out)
  const hitSlack = () => 4 / (scale || 1);

  function handleMouseDown(e: MouseEvent) {
    const pt = getSvgCoords(e);
    if (!pt) return;

    const hit = topmostStepAt(steps, pt.x, pt.y, hitSlack(), annotationScale);
    if (hit) {
      // Selecting also lets you start moving right away (undo is pushed when it moves).
      // If Option / Alt is held, duplicate when it starts moving and move the duplicate (CYBERNEURA-DEV-1321.
      // The duplicate is appended at the end, so it gets the next number)
      duplicateSource = e.altKey ? hit : null;
      selectedId = hit.id;
      onSelect?.();
      dragging = true;
      dragMutated = false;
      dragStart = pt;
      dragOrigPos = { x: hit.x, y: hit.y };
      return;
    }

    if (!toolActive) {
      selectedId = null;
      return;
    }

    onBeforeMutate?.();
    const step = nextStep(steps, pt.x, pt.y, settings);
    onStepsChange([...steps, step]);
    selectedId = step.id;
    onSelect?.();
  }

  // mousemove during a drag is received on window. While the tool is inactive the svg does not receive pointer events, so
  // the move would stop the moment the pointer left the badge
  function handleMouseMove(e: MouseEvent) {
    if (!dragging) return;
    const pt = getSvgCoords(e);
    if (!pt) return;

    if (dragging && selectedId && dragStart && dragOrigPos) {
      const dx = pt.x - dragStart.x;
      const dy = pt.y - dragStart.y;
      if (!dragMutated) {
        if (!exceedsDragSlop(dx, dy, scale)) return;
        dragMutated = true;
        onBeforeMutate?.();
        if (duplicateSource) {
          const id = crypto.randomUUID();
          onStepsChange(stepsWithDuplicate(steps, duplicateSource, dx, dy, id));
          selectedId = id;
          duplicateSource = null;
          return;
        }
      }
      onStepsChange(
        steps.map((s) =>
          s.id === selectedId ? { ...s, x: dragOrigPos!.x + dx, y: dragOrigPos!.y + dy } : s
        )
      );
      return;
    }
  }

  function handleMouseUp() {
    duplicateSource = null;
    dragging = false;
    dragMutated = false;
    dragStart = null;
    dragOrigPos = null;
  }

  // Clear the selection when pressing on the image outside our own svg (another overlay's annotation, an empty spot). Otherwise,
  // after selecting a badge, then selecting an arrow and pressing Delete, both window keydown handlers run
  // (stopPropagation does not stop other listeners on the same window) and the badge gets deleted too.
  // Clicks outside the image (toolbar settings, sidebar) do not clear it — if the selection vanished the moment a setting
  // was pressed, color and size could not be applied to the selected badge (updateStepSetting in +page.svelte)
  function handleWindowMouseDown(e: MouseEvent) {
    if (!selectedId || !svgEl || !(e.target instanceof Node)) return;
    if (svgEl.contains(e.target)) return;
    const imageArea = svgEl.parentElement;
    if (imageArea && !imageArea.contains(e.target)) return;
    selectedId = null;
  }

  function handleKeyDown(e: KeyboardEvent) {
    if ((e.key === "Delete" || e.key === "Backspace") && selectedId) {
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || (e.target as HTMLElement)?.isContentEditable) return;
      e.preventDefault();
      e.stopPropagation();
      onBeforeMutate?.();
      onStepsChange(renumber(steps.filter((s) => s.id !== selectedId)));
      selectedId = null;
    }
  }

  export function deselect() {
    selectedId = null;
  }
</script>

<!-- mousemove / mouseup are received on window: releasing the button outside the image still ends the move (so it does not
     move when the pointer comes back), and the drag continues while the tool is inactive and the svg does not receive pointer events -->
<svelte:window
  onkeydown={handleKeyDown}
  onmousedown={handleWindowMouseDown}
  onmousemove={handleMouseMove}
  onmouseup={handleMouseUp}
/>

<!-- Only while the tool is active does the whole svg receive clicks (a click on an empty spot = add). Otherwise
     the svg lets pointer events through (so the ArrowOverlay below can receive arrow selection) and only the badges receive them -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<svg
  bind:this={svgEl}
  class="step-overlay"
  onmousedown={handleMouseDown}
  style:cursor={dragging ? "move" : toolActive ? "crosshair" : "default"}
  style:pointer-events={interactive && toolActive ? "auto" : "none"}
>
  <defs>
    <filter id="step-shadow" x="-30%" y="-30%" width="160%" height="160%">
      <feDropShadow dx={2 * annotationScale} dy={2 * annotationScale} stdDeviation={2 * annotationScale} flood-opacity="0.5" />
    </filter>
  </defs>

  {#each steps as s (s.id)}
    {@const isSelected = s.id === selectedId}
    {@const size = s.size * annotationScale}
    {@const r = size / 2}
    {@const rim = 2 * annotationScale}
    {@const fontSize = stepFontSize(size, s.number)}
    <!-- The white edge is 2px outside the circle (the outer half of a width-4 line). The shadow goes on the white edge if present, otherwise on the body.
         Only the group of badges receives pointer events (while interactive). The hit circle is wider by hitSlack -->
    <g
      class="step-badge"
      style:pointer-events={interactive ? "auto" : "none"}
      style:cursor={dragging ? "move" : isSelected ? "move" : "pointer"}
    >
    <circle cx={s.x} cy={s.y} r={r + rim + hitSlack()} fill="transparent" />
    {#if s.whiteStroke}
      <circle
        cx={s.x} cy={s.y} r={r + rim}
        fill="white"
        filter={s.dropShadow ? "url(#step-shadow)" : undefined}
      />
    {/if}
    <circle
      cx={s.x} cy={s.y} r={r}
      fill={s.color}
      filter={s.dropShadow && !s.whiteStroke ? "url(#step-shadow)" : undefined}
    />
    <!-- The digits are centered with the alphabetic baseline + a fixed downward offset from the badge center (same geometry as the canvas side; see steps.ts) -->
    <text
      x={s.x} y={stepLabelBaseline(s.y, fontSize)}
      fill="white"
      font-size={fontSize}
      font-weight="700"
      font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif"
      text-anchor="middle"
      style="pointer-events: none; user-select: none;"
    >{s.number}</text>
    {#if isSelected}
      <circle
        cx={s.x} cy={s.y} r={r + 4 * annotationScale}
        fill="none" stroke="#0066cc" stroke-width={2 / scale} stroke-dasharray="{4 / scale} {2 / scale}"
      />
    {/if}
    </g>
  {/each}
</svg>

<style>
  @reference "../app.css";

  .step-overlay {
    @apply absolute top-0 left-0 w-full h-full;
  }
</style>
