<script lang="ts">
  import "./toolbar.css";
  import type { ShapeType } from "$lib/types";
  import { toolShortcutLabel } from "$lib/toolShortcuts";

  let {
    arrowToolActive,
    penToolActive,
    shapeToolActive,
    shapeType,
    stepToolActive,
    magnifierToolActive,
    textToolActive,
    maskToolActive,
    cropToolActive,
    imageBorderOn,
    hasImage,
    onToggleArrowTool,
    onTogglePenTool,
    onToggleShapeTool,
    onToggleStepTool,
    onToggleMagnifierTool,
    onToggleTextTool,
    onToggleMaskTool,
    onToggleCropTool,
    onToggleImageBorder,
  }: {
    arrowToolActive: boolean;
    penToolActive: boolean;
    shapeToolActive: boolean;
    /** The kind the shape tool draws (rectangle, ellipse, highlighter and spotlight are one tool) */
    shapeType: ShapeType;
    stepToolActive: boolean;
    magnifierToolActive: boolean;
    textToolActive: boolean;
    maskToolActive: boolean;
    cropToolActive: boolean;
    /** Not a tool: the border of the current image is on (CYBERNEURA-DEV-1662) */
    imageBorderOn: boolean;
    hasImage: boolean;
    onToggleArrowTool: () => void;
    onTogglePenTool: () => void;
    onToggleShapeTool: (type: ShapeType) => void;
    onToggleStepTool: () => void;
    onToggleMagnifierTool: () => void;
    onToggleTextTool: () => void;
    onToggleMaskTool: () => void;
    onToggleCropTool: () => void;
    onToggleImageBorder: () => void;
  } = $props();
</script>

{#snippet tool(label: string, tooltip: string, icon: string, active: boolean, onclick: () => void, disabled = false)}
  <button
    class="tool-btn tooltip-right"
    class:active
    {onclick}
    {disabled}
    aria-label={label}
    aria-pressed={active}
    data-tooltip={tooltip}
  >
    <i class="bi {icon}"></i>
  </button>
{/snippet}

<!-- No scrolling when the window is too low: overflow would clip the tooltips. The window's minHeight
     (tauri.conf.json) leaves room for every tool instead -->
<div class="toolbar-ui flex flex-col shrink-0 items-center gap-1 w-12 py-2 bg-neutral-800 border-r border-neutral-700">
  {@render tool("Arrow tool", `Arrow tool (${toolShortcutLabel("arrow")})`, "bi-arrow-up-right", arrowToolActive, onToggleArrowTool)}
  <!-- The pen uses the arrow tool's color / thickness / white border / shadow (CYBERNEURA-DEV-1401) -->
  {@render tool("Pen tool", `Pen tool (${toolShortcutLabel("pen")})`, "bi-pencil", penToolActive, onTogglePenTool)}
  {@render tool("Rectangle tool", `Rectangle tool (${toolShortcutLabel("rect")})`, "bi-square", shapeToolActive && shapeType === "rect", () => onToggleShapeTool("rect"))}
  {@render tool("Ellipse tool", `Ellipse tool (${toolShortcutLabel("ellipse")})`, "bi-circle", shapeToolActive && shapeType === "ellipse", () => onToggleShapeTool("ellipse"))}
  {@render tool("Highlighter tool", `Highlighter tool (${toolShortcutLabel("highlight")})`, "bi-highlighter", shapeToolActive && shapeType === "highlight", () => onToggleShapeTool("highlight"))}
  {@render tool("Spotlight tool", `Spotlight tool: dim everything outside (${toolShortcutLabel("spotlight")})`, "bi-brightness-high", shapeToolActive && shapeType === "spotlight", () => onToggleShapeTool("spotlight"))}
  {@render tool("Step tool", `Step tool (numbered markers) (${toolShortcutLabel("step")})`, "bi-1-circle-fill", stepToolActive, onToggleStepTool)}
  {@render tool("Magnify tool", `Magnify tool (enlarged callout) (${toolShortcutLabel("magnifier")})`, "bi-zoom-in", magnifierToolActive, onToggleMagnifierTool)}
  {@render tool("Text tool", `Text tool (${toolShortcutLabel("text")})`, "bi-fonts text-xl", textToolActive, onToggleTextTool)}
  {@render tool("Mask tool", `Mask tool (${toolShortcutLabel("mask")})`, "bi-eye-slash", maskToolActive, onToggleMaskTool)}
  {@render tool("Crop tool", `Crop tool (${toolShortcutLabel("crop")})`, "bi-crop", cropToolActive, onToggleCropTool, !hasImage)}
  {@render tool("Image border", "Image border (a thin line along the edge)", "bi-aspect-ratio", imageBorderOn, onToggleImageBorder, !hasImage)}
</div>
