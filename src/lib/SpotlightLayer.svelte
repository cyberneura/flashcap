<script lang="ts">
  // The dark part of the spotlight (CYBERNEURA-DEV-1322). Only renders; ShapeOverlay handles the interaction.
  //
  // Paints a div the same size as the image in semi-transparent black and keeps only the "area to darken" with clip-path.
  // The area (union of the spotlights, with masks cut out) is computed by spotlightDarkRects in spotlight.ts,
  // and the export (renderComposite) paints the same rectangles with the same function.
  //
  // Placed in +page.svelte right above HighlightLayer and below MaskOverlay. Arrows, frames, text and steps
  // sit further above, so they are not darkened (annotations placed outside stay visible too).
  import type { MaskRect, Shape } from "./types";
  import { spotlightClipPath, spotlightDarkRects } from "./spotlight";

  interface Props {
    shapes: Shape[];
    masks: MaskRect[];
    imageWidth: number;
    imageHeight: number;
    /** Opacity of the black laid over the outside */
    darkness: number;
  }

  let { shapes, masks, imageWidth, imageHeight, darkness }: Props = $props();

  let hasSpotlight = $derived(shapes.some((s) => s.type === "spotlight"));
  let clipPath = $derived(
    hasSpotlight ? spotlightClipPath(spotlightDarkRects(imageWidth, imageHeight, shapes, masks)) : null,
  );
</script>

{#if clipPath}
  <div
    class="spotlight-dim"
    style:background-color="rgba(0, 0, 0, {darkness})"
    style:clip-path={clipPath}
  ></div>
{/if}

<style>
  @reference "../app.css";

  .spotlight-dim {
    @apply absolute top-0 left-0 w-full h-full pointer-events-none;
  }
</style>
