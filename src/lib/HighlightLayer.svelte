<script lang="ts">
  // Highlighter fill (CYBERNEURA-DEV-1264). Only renders; ShapeOverlay handles the interaction.
  //
  // Placed in +page.svelte right above the <img> and below MaskOverlay. Masks "hide" things, so they
  // sit above the highlighter. In addition, mask areas are cut out with clip-path — a blur mask
  // blurs the picture below it as-is via backdrop-filter, so a highlighter left underneath would mix in its color.
  // The export (renderComposite) cuts out the same rectangles, so no highlighter shows inside a mask.
  import type { MaskRect, Shape } from "./types";
  import { highlightClipPath, highlightPaint, type LumaMap } from "./highlight";

  interface Props {
    shapes: Shape[];
    /** Mask areas cut out the highlighter (highlightClipPath) */
    masks: MaskRect[];
    /** Brightness map of the image. Used to decide between multiply and semi-transparent blending (highlight.ts) */
    lumaMap: LumaMap | null;
  }

  let { shapes, masks, lumaMap }: Props = $props();

  let highlights = $derived(shapes.filter((s) => s.type === "highlight"));
</script>

<!--
  Apply mix-blend-mode to a div, not an svg, so it blends with the <img> below. Whether a mix-blend-mode applied
  to elements inside an svg blends with elements outside the svg depends on the rendering engine, so we do not rely on it
  (sibling HTML elements blend straightforwardly).
-->
{#each highlights as shape (shape.id)}
  {@const paint = highlightPaint(lumaMap, shape)}
  <div
    class="highlight-fill"
    style:left="{shape.x}px"
    style:top="{shape.y}px"
    style:width="{shape.width}px"
    style:height="{shape.height}px"
    style:background-color={shape.color}
    style:mix-blend-mode={paint.blend}
    style:opacity={paint.opacity}
    style:clip-path={highlightClipPath(shape, masks)}
  ></div>
{/each}

<style>
  @reference "../app.css";

  .highlight-fill {
    @apply absolute pointer-events-none;
  }
</style>
