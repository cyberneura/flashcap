<script lang="ts">
  /**
   * The border along the image's edge (CYBERNEURA-DEV-1662). Above the masks and below the annotations, like renderComposite.
   * Only shown, never selected: the toolbar button turns it on and off.
   *
   * On screen the masks are above the highlighter and the spotlight, so one layer cannot be above the first and below the
   * others. It is placed twice: at the bottom without the mask areas (a blur mask would pick the border up), and above the
   * masks for those areas only.
   */
  import { borderRectsOffMasks, borderRectsOnMasks, imageBorderRects, type ImageBorder } from "$lib/imageBorder";
  import type { MaskRect } from "$lib/types";

  let { border, imageWidth, imageHeight, annotationScale, masks, part }: {
    border: ImageBorder | null;
    imageWidth: number;
    imageHeight: number;
    annotationScale: number;
    masks: MaskRect[];
    part: "off-masks" | "on-masks";
  } = $props();

  let rects = $derived.by(() => {
    if (!border) return [];
    const all = imageBorderRects(imageWidth, imageHeight, annotationScale);
    return part === "on-masks" ? borderRectsOnMasks(all, masks) : borderRectsOffMasks(all, masks);
  });
</script>

{#each rects as r, i (i)}
  <div
    data-image-border
    class="absolute pointer-events-none"
    style:left="{r.x}px"
    style:top="{r.y}px"
    style:width="{r.width}px"
    style:height="{r.height}px"
    style:background-color={border?.color}
  ></div>
{/each}
