<script lang="ts">
  import type { TextAnnotation, TextSettings } from "./types";
  import { isModKey } from "./platform";
  import {
    exceedsDragSlop,
    hitsText,
    LINE_HEIGHT_RATIO,
    textBBox,
  } from "./textHit";
  import { measureTextLines, TEXT_FONT_FAMILY, textBackgroundBox, textFont, textLayout, type TextBackgroundBox, type TextMeasure } from "./textBox";

  interface Props {
    texts: TextAnnotation[];
    settings: TextSettings;
    toolActive: boolean;
    interactive: boolean;
    scale: number;
    /** Factor applied to line width and text size. 2 for Retina captures ("Annotations on Retina captures" in AGENTS.md) */
    annotationScale?: number;
    onTextsChange: (texts: TextAnnotation[]) => void;
    onBeforeMutate?: () => void;
    /** id of the selected annotation. +page.svelte binds it and shows the selected annotation's settings in the toolbar */
    selectedId?: string | null;
    /** id of the text being edited (typed into) */
    editingId?: string | null;
  }

  let { texts, settings, toolActive, interactive, scale, annotationScale = 1, onTextsChange, onBeforeMutate, selectedId = $bindable(null), editingId = $bindable(null) }: Props = $props();

  let dragging = $state<"move" | "duplicate" | null>(null);
  /** The source to duplicate on Option / Alt+drag (not duplicated until it starts moving) */
  let duplicateSource: TextAnnotation | null = null;
  /** Whether this move has pushed an undo entry. A flag so that a press without movement does not push one */
  let dragMutated = $state(false);
  /** Whether this edit has pushed an undo entry. A flag so that opening and closing without changes does not push one */
  let editMutated = $state(false);
  let dragStart = $state<{ x: number; y: number } | null>(null);
  let dragOrigPos = $state<{ x: number; y: number } | null>(null);
  let hoverCursor = $state<string>("default");

  // Temporary state while creating a new text
  let pendingText = $state<TextAnnotation | null>(null);

  function getSvgCoords(e: MouseEvent): { x: number; y: number } | null {
    const svg = (e.currentTarget as SVGSVGElement) ?? (e.target as Element).closest("svg");
    if (!svg) return null;
    const rect = svg.getBoundingClientRect();
    return { x: (e.clientX - rect.left) / scale, y: (e.clientY - rect.top) / scale };
  }

  // The box and hit testing live in `textHit.ts`. Selection, double-click and the cursor are all decided by this
  // test, so it is written to need neither the DOM nor a mouse and placed where tests can call it
  // directly.
  const getTextBBox = (t: TextAnnotation) => textBBox(t, annotationScale);
  // A text with a background is also hit on its box (the padding reaches left of / above the estimated box)
  const hitTestText = (t: TextAnnotation, px: number, py: number) => {
    if (hitsText(t, px, py, annotationScale)) return true;
    const box = backgroundBox(t);
    return !!box && px >= box.x && px <= box.x + box.width && py >= box.y && py <= box.y + box.height;
  };
  /** The frontmost text at the point (the last drawn is on top), with the background boxes included */
  function topmostAt(px: number, py: number): TextAnnotation | null {
    for (let i = texts.length - 1; i >= 0; i--) {
      if (hitTestText(texts[i], px, py)) return texts[i];
    }
    return null;
  }

  function handleMouseDown(e: MouseEvent) {
    // Clicks on the input being edited pass through
    if ((e.target as Element).closest(".text-edit-input")) return;

    const pt = getSvgCoords(e);
    if (!pt) return;

    // Pressed an annotation while holding Option / Alt: once it starts moving, duplicate it and move the duplicate
    // (CYBERNEURA-DEV-1321). If just pressed and released, only select it without duplicating
    if (e.altKey && !editingId) {
      const source = topmostAt(pt.x, pt.y);
      if (source) {
        duplicateSource = source;
        dragging = "duplicate";
        dragStart = pt;
        dragOrigPos = { x: source.x, y: source.y };
        return;
      }
    }

    // Start moving the selected text
    //
    // **`onBeforeMutate` is not called here.** If just pressing pushed an undo step,
    // every reselection or double-click would put an "unchanged state" into the history.
    // It is pushed on the first actual movement (handleMouseMove).
    if (selectedId && !editingId) {
      const sel = texts.find((t) => t.id === selectedId);
      if (sel && hitTestText(sel, pt.x, pt.y)) {
        dragging = "move";
        dragMutated = false;
        dragStart = pt;
        dragOrigPos = { x: sel.x, y: sel.y };
        return;
      }
    }

    // Click an existing text to select it.
    //
    // Pressing an already selected one returns in the move branch above, so we only get here
    // when "pressing one that is not selected yet". **Re-editing is by double-click**
    // (handleDoubleClick), not by a single click — if a click meant to select and move
    // opened the editor, the keyboard would intrude every time you adjusted the position
    // (CYBERNEURA-DEV-695).
    const hit = topmostAt(pt.x, pt.y);
    if (hit) {
      selectedId = hit.id;
      editingId = null;
      return;
    }

    if (!toolActive) {
      commitEditing();
      selectedId = null;
      editingId = null;
      return;
    }

    // Create a new text
    commitEditing();
    onBeforeMutate?.();
    const id = crypto.randomUUID();
    pendingText = {
      id,
      x: pt.x,
      y: pt.y,
      text: "",
      fontSize: settings.fontSize,
      color: settings.color,
      bold: settings.bold,
      italic: settings.italic,
      whiteStroke: settings.whiteStroke,
      dropShadow: settings.dropShadow,
      background: settings.background,
      backgroundColor: settings.backgroundColor,
    };
    startEditing(id);
    selectedId = id;
  }

  function handleMouseMove(e: MouseEvent) {
    const pt = getSvgCoords(e);
    if (!pt) return;

    if (dragging === "duplicate" && duplicateSource && dragStart && dragOrigPos) {
      const dx = pt.x - dragStart.x;
      const dy = pt.y - dragStart.y;
      if (!exceedsDragSlop(dx, dy, scale)) return;
      // Duplicating is one step. The following move belongs to the same step (set dragMutated and do not push)
      onBeforeMutate?.();
      const copy = { ...duplicateSource, id: crypto.randomUUID(), x: dragOrigPos.x + dx, y: dragOrigPos.y + dy };
      onTextsChange([...texts, copy]);
      selectedId = copy.id;
      duplicateSource = null;
      dragging = "move";
      dragMutated = true;
      return;
    }

    if (dragging === "move" && selectedId && dragStart && dragOrigPos) {
      const dx = pt.x - dragStart.x;
      const dy = pt.y - dragStart.y;
      // Push undo only on the first actual movement. Pushing at press time would make reselection and
      // double-clicks create "no change" history entries.
      //
      // An exact match (dx === 0) is not enough. The second press of a double-click is also the start
      // of a move, so a 1px jiggle would shift the text, and every time editing opened an undo step would
      // be pushed. Separated with the same threshold as CropOverlay.
      if (!dragMutated) {
        if (!exceedsDragSlop(dx, dy, scale)) return;
        dragMutated = true;
        onBeforeMutate?.();
      }
      onTextsChange(
        texts.map((t) =>
          t.id === selectedId
            ? { ...t, x: dragOrigPos!.x + dx, y: dragOrigPos!.y + dy }
            : t
        )
      );
      return;
    }

    if (!dragging) {
      updateHoverCursor(pt);
    }
  }

  function handleMouseUp() {
    // Pressed with Option / Alt and released without dragging: select without duplicating
    if (dragging === "duplicate" && duplicateSource) selectedId = duplicateSource.id;
    duplicateSource = null;
    dragging = null;
    dragMutated = false;
    dragStart = null;
    dragOrigPos = null;
  }

  /**
   * The entry point for fixing written text.
   *
   * A single click "selects" and "moves"; editing is by double-click. If just pressing
   * started editing, every click meant to adjust the position would summon the keyboard
   * (CYBERNEURA-DEV-695).
   *
   * The move started by the preceding mousedown is folded up here. The second press of a double-click is also
   * the start of a move, so entering editing as is would leave the grabbed state behind.
   */
  function handleDoubleClick(e: MouseEvent) {
    if ((e.target as Element).closest(".text-edit-input")) return;

    const pt = getSvgCoords(e);
    if (!pt) return;
    const hit = topmostAt(pt.x, pt.y);
    if (!hit) return;

    e.preventDefault();
    e.stopPropagation();
    handleMouseUp();
    selectedId = hit.id;
    startEditing(hit.id);
  }

  /** Opens editing. The undo flag is cleared here (one per edit) */
  function startEditing(id: string) {
    editingId = id;
    editMutated = false;
  }

  function updateHoverCursor(pt: { x: number; y: number }) {
    if (dragging) return;

    if (selectedId && !editingId) {
      const sel = texts.find((t) => t.id === selectedId);
      if (sel && hitTestText(sel, pt.x, pt.y)) {
        hoverCursor = "move";
        return;
      }
    }

    if (topmostAt(pt.x, pt.y)) {
      hoverCursor = "pointer";
      return;
    }

    hoverCursor = toolActive ? "text" : "default";
  }

  function commitEditing() {
    if (pendingText) {
      if (pendingText.text.trim()) {
        onTextsChange([...texts, pendingText]);
      }
      pendingText = null;
    }
    editingId = null;
    editMutated = false;
  }

  function handleEditInput(e: Event, id: string) {
    const value = (e.target as HTMLTextAreaElement).value;
    if (pendingText && pendingText.id === id) {
      // A new one was already pushed at creation (handleMouseDown). Pushing per character would
      // make undo rewind keystrokes.
      pendingText = { ...pendingText, text: value };
      return;
    }
    // Push only on the first change to an existing annotation. Pushing on the first input rather than on press
    // is for the same reason as moving: so an edit opened and closed without changes is not left in the history.
    // Without this, ⌘Z right after a rewrite would undo **a different operation**
    // (CYBERNEURA-DEV-695).
    if (!editMutated) {
      editMutated = true;
      onBeforeMutate?.();
    }
    onTextsChange(texts.map((t) => (t.id === id ? { ...t, text: value } : t)));
  }

  function handleEditKeyDown(e: KeyboardEvent) {
    // Escape commits the edit and ends it
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      commitEditing();
      return;
    }
    // Cmd+Enter (Ctrl+Enter on Windows) commits
    if (e.key === "Enter" && isModKey(e) && !(e as any).isComposing) {
      e.preventDefault();
      commitEditing();
      return;
    }
    // Save, Copy image and Pin to Screen have no meaning inside the input: let them reach the page, which commits the text first
    const key = e.key.toLowerCase();
    if (isModKey(e) && !e.altKey && (e.shiftKey ? key === "c" || key === "p" : key === "s")) return;
    // A normal Enter inserts a newline as usual (the textarea's default behavior)
    // Keep Backspace/Delete from propagating globally
    e.stopPropagation();
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (editingId) return; // Global shortcuts are disabled while editing
    if ((e.key === "Delete" || e.key === "Backspace") && selectedId) {
      e.preventDefault();
      e.stopPropagation();
      onBeforeMutate?.();
      onTextsChange(texts.filter((t) => t.id !== selectedId));
      selectedId = null;
    }
  }

  // For display: the list of texts (including pending)
  let allTexts = $derived(pendingText ? [...texts, pendingText] : texts);

  // Canvas used only to measure the background box with the same font as the export (renderComposite).
  // Each font + text is measured once (cached below), so mouse moves only redo arithmetic
  let measureCtx: CanvasRenderingContext2D | null = null;
  // Measurements by font + text: moving or hovering only changes x / y, so nothing is measured again
  const measureCache = new Map<string, TextMeasure>();

  function measure(t: TextAnnotation): TextMeasure | null {
    const key = `${textFont(t, annotationScale)}\n${t.text}`;
    const hit = measureCache.get(key);
    if (hit) return hit;
    measureCtx ??= document.createElement("canvas").getContext("2d");
    if (!measureCtx) return null;
    const m = measureTextLines(measureCtx, t, annotationScale);
    if (measureCache.size > 200) measureCache.clear();
    measureCache.set(key, m);
    return m;
  }

  /** The rounded background box (CYBERNEURA-DEV-1481), or null when off / not measurable */
  function backgroundBox(t: TextAnnotation): TextBackgroundBox | null {
    if (!t.background || !t.text) return null;
    const m = measure(t);
    return m ? textBackgroundBox(textLayout(t, annotationScale), m) : null;
  }

  function unionBox(a: { x: number; y: number; width: number; height: number }, b: { x: number; y: number; width: number; height: number }) {
    const x = Math.min(a.x, b.x);
    const y = Math.min(a.y, b.y);
    return { x, y, width: Math.max(a.x + a.width, b.x + b.width) - x, height: Math.max(a.y + a.height, b.y + b.height) - y };
  }

  function focusOnMount(node: HTMLElement) {
    setTimeout(() => node.focus(), 100);
  }

  // Updates the attributes of the text being edited / selected
  export function updateActiveAttribute(key: string, value: unknown) {
    const targetId = editingId ?? selectedId;
    if (!targetId) return;

    if (pendingText && pendingText.id === targetId) {
      pendingText = { ...pendingText, [key]: value };
    } else {
      onTextsChange(texts.map((t) => (t.id === targetId ? { ...t, [key]: value } : t)));
    }
  }

  /** Commits the text being typed, if any, and keeps the selection (the same as Esc in the input) */
  export function commitTyping() {
    // pendingText can outlive editingId: clicking another text while typing a new one only moves the selection
    if (editingId || pendingText) commitEditing();
  }

  export function deselect() {
    commitEditing();
    selectedId = null;
    editingId = null;
  }
</script>

<svelte:window onkeydown={handleKeyDown} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svg
  class="text-overlay"
  onmousedown={handleMouseDown}
  onmousemove={handleMouseMove}
  onmouseup={handleMouseUp}
  ondblclick={handleDoubleClick}
  style:cursor={dragging === "move" ? "move" : hoverCursor}
  style:pointer-events={interactive ? "auto" : "none"}
>
  <defs>
    <filter id="text-shadow" x="-20%" y="-20%" width="140%" height="140%">
      <feDropShadow dx={annotationScale} dy={annotationScale} stdDeviation={1.5 * annotationScale} flood-opacity="0.6" />
    </filter>
    <!-- Shadow of the background box: the same numbers as renderComposite (blur 4 = stdDeviation 2, offset 2) -->
    <!-- Wide region: a one-letter label's box is barely larger than the blur + offset -->
    <filter id="text-bg-shadow" x="-100%" y="-100%" width="300%" height="300%">
      <feDropShadow dx={2 * annotationScale} dy={2 * annotationScale} stdDeviation={2 * annotationScale} flood-opacity="0.5" />
    </filter>
  </defs>

  {#each allTexts as t (t.id)}
    {@const isSelected = t.id === selectedId}
    {@const isEditing = t.id === editingId}
    {@const filterAttr = t.dropShadow ? "url(#text-shadow)" : undefined}
    {@const bbox = getTextBBox(t)}
    {@const fontSize = t.fontSize * annotationScale}
    {@const lineHeight = fontSize * LINE_HEIGHT_RATIO}
    {@const fontWeight = t.bold ? "900" : "normal"}
    {@const fontStyle = t.italic ? "italic" : "normal"}
    {@const bgBox = isEditing ? null : backgroundBox(t)}
    {@const selBox = bgBox ? unionBox(bbox, bgBox) : bbox}

    {#if isEditing}
      <foreignObject
        x={t.x} y={t.y}
        width={Math.max(200 * annotationScale, bbox.width + 40 * annotationScale)}
        height={Math.max(lineHeight + 16 * annotationScale, bbox.height + 16 * annotationScale)}
      >
        <textarea
          xmlns="http://www.w3.org/1999/xhtml"
          class="text-edit-input"
          style="font-size:{fontSize}px;color:{t.color};line-height:{lineHeight}px;min-width:{180 * annotationScale}px;min-height:{lineHeight}px;padding:{2 * annotationScale}px {4 * annotationScale}px;font-weight:{fontWeight};font-style:{fontStyle};"
          value={pendingText && pendingText.id === t.id ? pendingText.text : t.text}
          oninput={(e) => handleEditInput(e, t.id)}
          onkeydown={handleEditKeyDown}
          use:focusOnMount
        ></textarea>
      </foreignObject>
    {:else}
      {#if t.text}
        {#if bgBox}
          <!-- Background box (CYBERNEURA-DEV-1481): shadow on the box, no white border -->
          <rect
            x={bgBox.x} y={bgBox.y} width={bgBox.width} height={bgBox.height}
            rx={bgBox.radius} ry={bgBox.radius}
            fill={t.backgroundColor}
            filter={t.dropShadow ? "url(#text-bg-shadow)" : undefined}
          />
          {@const layout = textLayout(t, annotationScale)}
          {#each layout.lines as line, i}
            <text
              x={layout.textX} y={layout.baselines[i]}
              font-size={fontSize}
              font-family={TEXT_FONT_FAMILY}
              font-weight={fontWeight}
              font-style={fontStyle}
              fill={t.color}
            >{line}</text>
          {/each}
        {:else if t.dropShadow && t.whiteStroke}
          <!-- Apply the shadow only to the white frame -->
          <g filter="url(#text-shadow)">
            {#each t.text.split("\n") as line, i}
              <text
                x={t.x + 4 * annotationScale} y={t.y + fontSize + i * lineHeight}
                font-size={fontSize}
                font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif"
                font-weight={fontWeight}
                font-style={fontStyle}
                fill="none"
                stroke="white"
                stroke-width={3 * annotationScale}
                stroke-linejoin="round"
              >{line}</text>
            {/each}
          </g>
          <!-- Body without shadow -->
          {#each t.text.split("\n") as line, i}
            <text
              x={t.x + 4 * annotationScale} y={t.y + fontSize + i * lineHeight}
              font-size={fontSize}
              font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif"
              font-weight={fontWeight}
              font-style={fontStyle}
              fill={t.color}
            >{line}</text>
          {/each}
        {:else}
          <g filter={filterAttr}>
            {#each t.text.split("\n") as line, i}
              <text
                x={t.x + 4 * annotationScale} y={t.y + fontSize + i * lineHeight}
                font-size={fontSize}
                font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif"
                font-weight={fontWeight}
                font-style={fontStyle}
                fill={t.color}
                stroke={t.whiteStroke ? "white" : "none"}
                stroke-width={t.whiteStroke ? 3 * annotationScale : 0}
                stroke-linejoin="round"
                paint-order="stroke"
              >{line}</text>
            {/each}
          </g>
        {/if}
      {/if}

      {#if isSelected}
        <rect
          x={selBox.x} y={selBox.y} width={selBox.width} height={selBox.height}
          fill="none" stroke="#0066cc" stroke-width={2 / scale} stroke-dasharray="{4 / scale} {2 / scale}"
        />
      {/if}
    {/if}
  {/each}
</svg>

<style>
  @reference "../app.css";

  .text-overlay {
    @apply absolute top-0 left-0 w-full h-full;
  }

  .text-edit-input {
    @apply bg-white/15 border border-[#0066cc] rounded-sm outline-none
      px-1 py-0.5 font-sans resize-none overflow-hidden box-border w-full h-full;
  }
</style>
