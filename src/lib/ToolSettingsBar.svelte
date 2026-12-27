<script lang="ts">
  import "./toolbar.css";
  import type {
    ArrowSettings,
    CropRect,
    MagnifierSettings,
    MaskSettings,
    ShapeSettings,
    ShapeType,
    StepSettings,
    TextSettings,
  } from "$lib/types";
  import { ASPECT_SQUARE, ASPECT_WIDESCREEN } from "$lib/cropAspect";
  import { MAGNIFIER_ZOOMS } from "$lib/magnify";
  import { isWindows } from "$lib/platform";
  import { SPOTLIGHT_DARKNESS_OPTIONS } from "$lib/spotlight";
  import { toolShortcutLabel } from "$lib/toolShortcuts";

  /** The magnifier's own settings plus the frame's (the rectangle tool's values, or the selected magnifier's) */
  type MagnifierPanel = MagnifierSettings & Pick<ShapeSettings, "color" | "thickness" | "whiteStroke" | "dropShadow">;

  let {
    arrowToolActive,
    penToolActive,
    maskToolActive,
    shapeToolActive,
    textToolActive,
    stepToolActive,
    magnifierToolActive,
    cropToolActive,
    cropRect,
    cropSnapEnabled,
    cropAspect,
    filePath,
    arrowSettings,
    shapeSettings,
    maskSettings,
    textSettings,
    stepSettings,
    magnifierPanel,
    selectionKind,
    selectedShapeType,
    redactBusy,
    onRedactSensitiveText,
    onToggleCropSnap,
    onToggleCropAspect,
    onApplyCrop,
    onResetCrop,
    onCancelCrop,
    onUpdateArrowSetting,
    onUpdateShapeSetting,
    onUpdateMaskSetting,
    onUpdateTextSetting,
    onUpdateStepSetting,
    onUpdateMagnifierSetting,
    onEndStyleEdit,
    imageBorderColor,
    onUpdateImageBorderColor,
  }: {
    arrowToolActive: boolean;
    penToolActive: boolean;
    maskToolActive: boolean;
    shapeToolActive: boolean;
    textToolActive: boolean;
    stepToolActive: boolean;
    magnifierToolActive: boolean;
    cropToolActive: boolean;
    cropRect: CropRect | null;
    cropSnapEnabled: boolean;
    cropAspect: number | null;
    filePath: string | null;
    arrowSettings: ArrowSettings;
    shapeSettings: ShapeSettings;
    maskSettings: MaskSettings;
    textSettings: TextSettings;
    stepSettings: StepSettings;
    magnifierPanel: MagnifierPanel;
    /**
     * Type of the selected annotation. If present, that type's settings are shown even if its tool is not active, with the selected annotation's values
     * (+page.svelte replaces `arrowSettings` etc. with the selected annotation's values before passing them)
     */
    selectionKind: "arrow" | "stroke" | "shape" | "mask" | "text" | "step" | "magnifier" | null;
    /** Kind of the selected shape (rectangle, ellipse, highlighter and spotlight show different settings) */
    selectedShapeType: ShapeType | null;
    redactBusy: boolean;
    /** Finds emails / IPs / tokens etc. with OCR and places masks automatically (macOS only) */
    onRedactSensitiveText: () => void;
    onToggleCropSnap: () => void;
    onToggleCropAspect: (ratio: number) => void;
    onApplyCrop: () => void;
    onResetCrop: () => void;
    onCancelCrop: () => void;
    // Setting changes. If an annotation is selected only that annotation is rewritten; otherwise the settings for the next annotation drawn change
    // (+page.svelte). `continuous` is continuous input such as a color picker drag, merged into one Undo step
    onUpdateArrowSetting: <K extends keyof ArrowSettings>(key: K, value: ArrowSettings[K], continuous?: boolean) => void;
    onUpdateShapeSetting: <K extends keyof ShapeSettings>(key: K, value: ShapeSettings[K], continuous?: boolean) => void;
    onUpdateMaskSetting: <K extends keyof MaskSettings>(key: K, value: MaskSettings[K], continuous?: boolean) => void;
    onUpdateTextSetting: <K extends keyof TextSettings>(key: K, value: TextSettings[K], continuous?: boolean) => void;
    onUpdateStepSetting: <K extends keyof StepSettings>(key: K, value: StepSettings[K], continuous?: boolean) => void;
    onUpdateMagnifierSetting: <K extends keyof MagnifierPanel>(key: K, value: MagnifierPanel[K], continuous?: boolean) => void;
    /** Continuous input (color picker) has ended. The next change becomes a separate Undo step */
    onEndStyleEdit: () => void;
    /** The color of the image's border, null while it has none (CYBERNEURA-DEV-1662) */
    imageBorderColor: string | null;
    onUpdateImageBorderColor: (color: string) => void;
  } = $props();

  type Panel = "arrow" | "pen" | "step" | "magnifier" | "text" | "mask" | "crop" | ShapeType;

  // One bar shows one kind: the selected annotation's if there is one, otherwise the active tool's
  let panel = $derived.by<Panel | null>(() => {
    if (cropToolActive) return "crop";
    if (selectionKind === "stroke") return "pen";
    if (selectionKind === "shape") return selectedShapeType;
    if (selectionKind) return selectionKind;
    if (arrowToolActive) return "arrow";
    if (penToolActive) return "pen";
    if (shapeToolActive) return shapeSettings.type;
    if (stepToolActive) return "step";
    if (magnifierToolActive) return "magnifier";
    if (textToolActive) return "text";
    if (maskToolActive) return "mask";
    return null;
  });

  const colorOf = (e: Event) => (e.target as HTMLInputElement).value;
  const numberOf = (e: Event) => Number((e.target as HTMLSelectElement).value);
</script>

<!-- Always shown, also without settings: if it came and went, the image would jump on every tool change. -->
<div class="toolbar-ui flex shrink-0 items-center gap-2 h-10 px-3 bg-neutral-800 border-b border-neutral-700">
  {#if panel === "arrow" || panel === "pen"}
    {@const isPen = panel === "pen"}
    {#if !isPen}
      <!-- Shape: arrow (with head) / double-headed / straight line (no head). For a selected arrow only its shape changes (CYBERNEURA-DEV-1402) -->
      <button
        class="tool-btn tooltip-start"
        class:active={arrowSettings.head !== "none" && arrowSettings.head !== "both"}
        onclick={() => onUpdateArrowSetting("head", "start")}
        aria-label="Arrow shape"
        data-tooltip="Arrow ({toolShortcutLabel('arrow')})"
      >
        <i class="bi bi-arrow-up-right"></i>
      </button>
      <!-- Heads at both ends, for dimension lines and ranges (CYBERNEURA-DEV-1591) -->
      <button
        class="tool-btn"
        class:active={arrowSettings.head === "both"}
        onclick={() => onUpdateArrowSetting("head", "both")}
        aria-label="Double-headed arrow shape"
        data-tooltip="Double-headed arrow"
      >
        <i class="bi bi-arrows"></i>
      </button>
      <button
        class="tool-btn"
        class:active={arrowSettings.head === "none"}
        onclick={() => onUpdateArrowSetting("head", "none")}
        aria-label="Line shape"
        data-tooltip="Line ({toolShortcutLabel('line')})"
      >
        <i class="bi bi-slash-lg"></i>
      </button>
    {/if}

    <input
      type="color"
      class="color-picker"
      value={arrowSettings.color}
      oninput={(e) => onUpdateArrowSetting("color", colorOf(e), true)}
      onchange={onEndStyleEdit}
      data-tooltip={isPen ? "Pen color" : "Arrow color"}
    />

    <select
      class="bg-neutral-700 text-neutral-300 border border-neutral-600 rounded px-1.5 py-1 text-xs cursor-pointer"
      value={arrowSettings.thickness}
      onchange={(e) => onUpdateArrowSetting("thickness", numberOf(e))}
      data-tooltip={isPen ? "Pen thickness" : "Arrow thickness"}
    >
      <option value={2}>Thin</option>
      <option value={4}>Medium</option>
      <option value={6}>Thick</option>
      <option value={8}>Extra thick</option>
    </select>

    <button
      class="tool-btn"
      class:active={arrowSettings.whiteStroke}
      onclick={() => onUpdateArrowSetting("whiteStroke", !arrowSettings.whiteStroke)}
      aria-label="White border"
      data-tooltip="White border"
    >
      <i class="bi bi-border-outer"></i>
    </button>

    <button
      class="tool-btn"
      class:active={arrowSettings.dropShadow}
      onclick={() => onUpdateArrowSetting("dropShadow", !arrowSettings.dropShadow)}
      aria-label="Drop shadow"
      data-tooltip="Drop shadow"
    >
      <i class="bi bi-shadows"></i>
    </button>
  {:else if panel === "rect" || panel === "ellipse"}
    <input
      type="color"
      class="color-picker"
      value={shapeSettings.color}
      oninput={(e) => onUpdateShapeSetting("color", colorOf(e), true)}
      onchange={onEndStyleEdit}
      data-tooltip="Shape color"
    />

    <i class="bi bi-border-width text-neutral-400 text-xs"></i>
    <select
      class="bg-neutral-700 text-neutral-300 border border-neutral-600 rounded px-1.5 py-1 text-xs cursor-pointer"
      value={shapeSettings.thickness}
      onchange={(e) => onUpdateShapeSetting("thickness", numberOf(e))}
      data-tooltip="Shape thickness"
    >
      <option value={2}>Thin</option>
      <option value={4}>Medium</option>
      <option value={6}>Thick</option>
      <option value={8}>Extra thick</option>
    </select>

    <button
      class="tool-btn"
      class:active={shapeSettings.whiteStroke}
      onclick={() => onUpdateShapeSetting("whiteStroke", !shapeSettings.whiteStroke)}
      aria-label="White border"
      data-tooltip="White border"
    >
      <i class="bi bi-border-outer"></i>
    </button>

    <button
      class="tool-btn"
      class:active={shapeSettings.dropShadow}
      onclick={() => onUpdateShapeSetting("dropShadow", !shapeSettings.dropShadow)}
      aria-label="Drop shadow"
      data-tooltip="Drop shadow"
    >
      <i class="bi bi-shadows"></i>
    </button>
  {:else if panel === "highlight"}
    <!-- The highlighter is fill only, so width, white edge and shadow are not shown -->
    <input
      type="color"
      class="color-picker"
      value={shapeSettings.highlightColor}
      oninput={(e) => onUpdateShapeSetting("highlightColor", colorOf(e), true)}
      onchange={onEndStyleEdit}
      data-tooltip="Highlighter color"
    />
  {:else if panel === "spotlight"}
    <!-- The darkness is a single value that applies to all placed spotlights -->
    <i class="bi bi-moon text-neutral-400 text-xs"></i>
    <select
      class="bg-neutral-700 text-neutral-300 border border-neutral-600 rounded px-1.5 py-1 text-xs cursor-pointer"
      value={shapeSettings.spotlightDarkness}
      onchange={(e) => onUpdateShapeSetting("spotlightDarkness", numberOf(e))}
      data-tooltip="Darkness outside the spotlight"
    >
      {#each SPOTLIGHT_DARKNESS_OPTIONS as option (option)}
        <option value={option}>{Math.round(option * 100)}%</option>
      {/each}
      {#if !SPOTLIGHT_DARKNESS_OPTIONS.includes(shapeSettings.spotlightDarkness)}
        <!-- A value written into config.json by hand. Show the current value even if it is not among the options -->
        <option value={shapeSettings.spotlightDarkness}>{Math.round(shapeSettings.spotlightDarkness * 100)}%</option>
      {/if}
    </select>
  {:else if panel === "step"}
    <input
      type="color"
      class="color-picker"
      value={stepSettings.color}
      oninput={(e) => onUpdateStepSetting("color", colorOf(e), true)}
      onchange={onEndStyleEdit}
      data-tooltip="Marker color"
    />

    <select
      class="bg-neutral-700 text-neutral-300 border border-neutral-600 rounded px-1.5 py-1 text-xs cursor-pointer"
      value={stepSettings.size}
      onchange={(e) => onUpdateStepSetting("size", numberOf(e))}
      data-tooltip="Marker size"
    >
      <option value={24}>24px</option>
      <option value={32}>32px</option>
      <option value={40}>40px</option>
      <option value={48}>48px</option>
      <option value={64}>64px</option>
    </select>

    <button
      class="tool-btn"
      class:active={stepSettings.whiteStroke}
      onclick={() => onUpdateStepSetting("whiteStroke", !stepSettings.whiteStroke)}
      aria-label="White border"
      data-tooltip="White border"
    >
      <i class="bi bi-border-outer"></i>
    </button>

    <button
      class="tool-btn"
      class:active={stepSettings.dropShadow}
      onclick={() => onUpdateStepSetting("dropShadow", !stepSettings.dropShadow)}
      aria-label="Drop shadow"
      data-tooltip="Drop shadow"
    >
      <i class="bi bi-shadows"></i>
    </button>
  {:else if panel === "magnifier"}
    <input
      type="color"
      class="color-picker"
      value={magnifierPanel.color}
      oninput={(e) => onUpdateMagnifierSetting("color", colorOf(e), true)}
      onchange={onEndStyleEdit}
      data-tooltip="Frame color"
    />

    <i class="bi bi-border-width text-neutral-400 text-xs"></i>
    <select
      class="bg-neutral-700 text-neutral-300 border border-neutral-600 rounded px-1.5 py-1 text-xs cursor-pointer"
      value={magnifierPanel.thickness}
      onchange={(e) => onUpdateMagnifierSetting("thickness", numberOf(e))}
      data-tooltip="Frame thickness"
    >
      <option value={2}>Thin</option>
      <option value={4}>Medium</option>
      <option value={6}>Thick</option>
      <option value={8}>Extra thick</option>
    </select>

    <select
      class="bg-neutral-700 text-neutral-300 border border-neutral-600 rounded px-1.5 py-1 text-xs cursor-pointer"
      value={magnifierPanel.zoom}
      onchange={(e) => onUpdateMagnifierSetting("zoom", numberOf(e))}
      data-tooltip="Zoom"
    >
      {#each MAGNIFIER_ZOOMS as z}
        <option value={z}>{z}x</option>
      {/each}
      {#if !MAGNIFIER_ZOOMS.includes(magnifierPanel.zoom)}
        <!-- A lens resized with its handle has a zoom that is not one of the choices -->
        <option value={magnifierPanel.zoom}>{Math.round(magnifierPanel.zoom * 10) / 10}x</option>
      {/if}
    </select>

    <select
      class="bg-neutral-700 text-neutral-300 border border-neutral-600 rounded px-1.5 py-1 text-xs cursor-pointer"
      value={magnifierPanel.shape}
      onchange={(e) => onUpdateMagnifierSetting("shape", (e.target as HTMLSelectElement).value === "circle" ? "circle" : "rect")}
      data-tooltip="Lens shape"
    >
      <option value="rect">Rounded</option>
      <option value="circle">Circle</option>
    </select>

    <button
      class="tool-btn"
      class:active={magnifierPanel.connector}
      onclick={() => onUpdateMagnifierSetting("connector", !magnifierPanel.connector)}
      aria-label="Connector line"
      data-tooltip="Connector line (from the area to the lens)"
    >
      <i class="bi bi-bezier2"></i>
    </button>

    <button
      class="tool-btn"
      class:active={magnifierPanel.whiteStroke}
      onclick={() => onUpdateMagnifierSetting("whiteStroke", !magnifierPanel.whiteStroke)}
      aria-label="White border"
      data-tooltip="White border"
    >
      <i class="bi bi-border-outer"></i>
    </button>

    <button
      class="tool-btn"
      class:active={magnifierPanel.dropShadow}
      onclick={() => onUpdateMagnifierSetting("dropShadow", !magnifierPanel.dropShadow)}
      aria-label="Drop shadow"
      data-tooltip="Drop shadow"
    >
      <i class="bi bi-shadows"></i>
    </button>
  {:else if panel === "text"}
    <input
      type="color"
      class="color-picker"
      value={textSettings.color}
      oninput={(e) => onUpdateTextSetting("color", colorOf(e), true)}
      onchange={onEndStyleEdit}
      data-tooltip="Text color"
    />

    <select
      class="bg-neutral-700 text-neutral-300 border border-neutral-600 rounded px-1.5 py-1 text-xs cursor-pointer"
      value={textSettings.fontSize}
      onchange={(e) => onUpdateTextSetting("fontSize", numberOf(e))}
      data-tooltip="Font size"
    >
      <option value={16}>16px</option>
      <option value={20}>20px</option>
      <option value={24}>24px</option>
      <option value={32}>32px</option>
      <option value={48}>48px</option>
    </select>

    <button
      class="tool-btn"
      class:active={textSettings.bold}
      onclick={() => onUpdateTextSetting("bold", !textSettings.bold)}
      aria-label="Bold"
      data-tooltip="Bold"
    >
      <i class="bi bi-type-bold"></i>
    </button>

    <button
      class="tool-btn"
      class:active={textSettings.italic}
      onclick={() => onUpdateTextSetting("italic", !textSettings.italic)}
      aria-label="Italic"
      data-tooltip="Italic"
    >
      <i class="bi bi-type-italic"></i>
    </button>

    <button
      class="tool-btn"
      class:active={textSettings.whiteStroke}
      onclick={() => onUpdateTextSetting("whiteStroke", !textSettings.whiteStroke)}
      aria-label="White border"
      data-tooltip="White border"
    >
      <i class="bi bi-border-outer"></i>
    </button>

    <button
      class="tool-btn"
      class:active={textSettings.dropShadow}
      onclick={() => onUpdateTextSetting("dropShadow", !textSettings.dropShadow)}
      aria-label="Drop shadow"
      data-tooltip="Drop shadow"
    >
      <i class="bi bi-shadows"></i>
    </button>

    <button
      class="tool-btn"
      class:active={textSettings.background}
      onclick={() => onUpdateTextSetting("background", !textSettings.background)}
      aria-label="Background"
      data-tooltip="Background (a rounded box behind the text)"
    >
      <i class="bi bi-card-text"></i>
    </button>

    {#if textSettings.background}
      <input
        type="color"
        class="color-picker"
        value={textSettings.backgroundColor}
        oninput={(e) => onUpdateTextSetting("backgroundColor", colorOf(e), true)}
        onchange={onEndStyleEdit}
        data-tooltip="Background color"
      />
    {/if}
  {:else if panel === "mask"}
    <button
      class="tool-btn text-xs"
      class:active={maskSettings.mode === "mosaic"}
      onclick={() => onUpdateMaskSetting("mode", "mosaic")}
      aria-label="Mosaic"
      data-tooltip="Mosaic"
    ><i class="bi bi-grid-3x3-gap-fill"></i></button>
    <button
      class="tool-btn text-xs"
      class:active={maskSettings.mode === "blur"}
      onclick={() => onUpdateMaskSetting("mode", "blur")}
      aria-label="Blur"
      data-tooltip="Blur"
    >
      <i class="bi bi-droplet-half"></i>
    </button>
    <button
      class="tool-btn text-xs"
      class:active={maskSettings.mode === "fill"}
      onclick={() => onUpdateMaskSetting("mode", "fill")}
      aria-label="Fill"
      data-tooltip="Fill"
    >
      <i class="bi bi-paint-bucket"></i>
    </button>

    {#if maskSettings.mode === "fill"}
      <input
        type="color"
        class="color-picker"
        value={maskSettings.color}
        oninput={(e) => onUpdateMaskSetting("color", colorOf(e), true)}
        onchange={onEndStyleEdit}
        data-tooltip="Fill color"
      />
    {/if}

    <!-- Places masks on secrets found by OCR (emails / IPs / tokens etc.). macOS only, like OCR -->
    {#if !isWindows && filePath}
      <button
        class="tool-btn"
        onclick={onRedactSensitiveText}
        disabled={redactBusy}
        aria-label="Redact sensitive text"
        data-tooltip="Redact sensitive text (emails, tokens, cards…)"
      >
        {#if redactBusy}
          <i class="bi bi-arrow-repeat animate-spin"></i>
        {:else}
          <i class="bi bi-incognito"></i>
        {/if}
      </button>
    {/if}
  {:else if panel === "crop"}
    <span class="text-xs text-neutral-200 tabular-nums text-center min-w-[5.5rem]">
      {cropRect ? `${Math.round(cropRect.width)} × ${Math.round(cropRect.height)}` : "—"}
    </span>
    <button
      class="crop-action crop-ratio"
      class:active={cropAspect === ASPECT_SQUARE}
      onclick={() => onToggleCropAspect(ASPECT_SQUARE)}
      aria-pressed={cropAspect === ASPECT_SQUARE}
      data-tooltip="Lock the aspect ratio to a square"
    >
      1:1
    </button>
    <button
      class="crop-action crop-ratio"
      class:active={cropAspect === ASPECT_WIDESCREEN}
      onclick={() => onToggleCropAspect(ASPECT_WIDESCREEN)}
      aria-pressed={cropAspect === ASPECT_WIDESCREEN}
      data-tooltip="Lock the aspect ratio to 16:9"
    >
      16:9
    </button>
    <button
      class="crop-action crop-snap"
      class:active={cropSnapEnabled}
      onclick={onToggleCropSnap}
      aria-pressed={cropSnapEnabled}
      aria-label="Snap to edges"
      data-tooltip="Snap to edges in the image"
    >
      <i class="bi bi-magnet"></i>
    </button>
    <button
      class="crop-action"
      onclick={onResetCrop}
      data-tooltip={cropAspect === null
        ? "Select the whole image"
        : "Select the largest area with this ratio"}
    >
      Reset
    </button>
    <button class="crop-action" onclick={onCancelCrop} data-tooltip="Cancel (Esc)">
      Cancel
    </button>
    <button class="crop-action crop-apply" onclick={onApplyCrop} data-tooltip="Crop (Enter)">
      Apply
    </button>
  {:else if imageBorderColor}
    <!-- The border is not a tool: its color is shown while nothing else has the row -->
    <input
      type="color"
      class="color-picker"
      value={imageBorderColor}
      oninput={(e) => onUpdateImageBorderColor(colorOf(e))}
      onchange={onEndStyleEdit}
      aria-label="Image border color"
    />
    <span class="text-xs text-neutral-300">Image border color</span>
  {:else}
    <span class="text-xs text-neutral-500">Select a tool or an annotation to see its settings</span>
  {/if}
</div>

<style>
  @reference "../app.css";

  .crop-action {
    @apply px-2 py-1 rounded border-none bg-neutral-600 text-neutral-100
      text-xs cursor-pointer transition-colors duration-150;
  }

  .crop-action:hover {
    @apply bg-neutral-500;
  }

  .crop-snap {
    @apply px-2 text-sm leading-none;
  }

  .crop-ratio {
    @apply px-2 tabular-nums;
  }

  .crop-snap.active,
  .crop-ratio.active {
    @apply bg-blue-600 text-white;
  }

  .crop-snap.active:hover,
  .crop-ratio.active:hover {
    @apply bg-blue-500;
  }

  .crop-apply {
    @apply bg-blue-600 text-white;
  }

  .crop-apply:hover {
    @apply bg-blue-500;
  }

  .color-picker {
    @apply w-7 h-7 border-none rounded p-0 cursor-pointer bg-transparent;
  }

  .color-picker::-webkit-color-swatch-wrapper {
    @apply p-0.5;
  }

  .color-picker::-webkit-color-swatch {
    @apply border border-neutral-600 rounded-sm;
  }
</style>
