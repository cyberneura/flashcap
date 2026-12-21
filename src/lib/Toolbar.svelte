<script lang="ts">
  import type {
    ArrowSettings,
    AutoCopyMode,
    MagnifierSettings,
    CropRect,
    MaskSettings,
    ShapeSettings,
    ShapeType,
    StepSettings,
    TextSettings,
  } from "$lib/types";
  import { ASPECT_SQUARE, ASPECT_WIDESCREEN } from "$lib/cropAspect";
  import { isWindows, shortcutLabel } from "$lib/platform";
  import { toolShortcutLabel } from "$lib/toolShortcuts";
  import type { ZoomAction } from "$lib/viewZoom";
  import { SPOTLIGHT_DARKNESS_OPTIONS } from "$lib/spotlight";
  import { MAGNIFIER_ZOOMS } from "$lib/magnify";

  /** The magnifier's own settings plus the frame's (the rectangle tool's values, or the selected magnifier's) */
  type MagnifierPanel = MagnifierSettings & Pick<ShapeSettings, "color" | "thickness" | "whiteStroke" | "dropShadow">;
  import ShellCommandMenu from "$lib/ShellCommandMenu.svelte";
  import type { ShellCommand } from "$lib/shellCommands";

  let {
    arrowToolActive,
    penToolActive,
    maskToolActive,
    shapeToolActive,
    textToolActive,
    stepToolActive,
    magnifierToolActive,
    magnifierPanel,
    onToggleMagnifierTool,
    onUpdateMagnifierSetting,
    cropToolActive,
    cropRect,
    cropSnapEnabled,
    cropAspect,
    hasImage,
    onToggleCropTool,
    onToggleCropSnap,
    onToggleCropAspect,
    onApplyCrop,
    onResetCrop,
    onCancelCrop,
    arrowSettings,
    maskSettings,
    shapeSettings,
    textSettings,
    stepSettings,
    filePath,
    copyPathSuccess,
    copyImageSuccess,
    isCapturing,
    timerDelay,
    onToggleArrowTool,
    onTogglePenTool,
    onToggleMaskTool,
    onRedactSensitiveText,
    redactBusy,
    onToggleShapeTool,
    onToggleTextTool,
    onToggleStepTool,
    onCopyPath,
    onCopyImage,
    onPinToScreen,
    onOpenFolder,
    onCapture,
    onCaptureVideo,
    videoMode,
    ocrSuccessButton,
    ocrSelectionActive,
    onOcrFullImage,
    onOcrRegionSelect,
    onOcrCaptureRegion,
    onDragFile,
    onUpdateArrowSetting,
    onUpdateShapeSetting,
    onUpdateMaskSetting,
    onUpdateTextSetting,
    onUpdateStepSetting,
    onEndStyleEdit,
    selectionKind,
    selectedShapeType,
    highlightCapture,
    onHighlightEnd,
    autoCopyMode,
    onChangeAutoCopyMode,
    shellCommands,
    onRunShellCommand,
    onOpenShellLogs,
    sidebarVisible,
    viewZoomLabel,
    viewZoomFitted,
    onZoomView,
    sidebarToggleReady,
    onToggleSidebar,
    chatAvailable,
    chatVisible,
    chatBusy,
    onToggleChat,
  }: {
    arrowToolActive: boolean;
    penToolActive: boolean;
    maskToolActive: boolean;
    shapeToolActive: boolean;
    textToolActive: boolean;
    stepToolActive: boolean;
    magnifierToolActive: boolean;
    magnifierPanel: MagnifierPanel;
    onToggleMagnifierTool: () => void;
    onUpdateMagnifierSetting: <K extends keyof MagnifierPanel>(key: K, value: MagnifierPanel[K], continuous?: boolean) => void;
    cropToolActive: boolean;
    cropRect: CropRect | null;
    cropSnapEnabled: boolean;
    cropAspect: number | null;
    hasImage: boolean;
    onToggleCropTool: () => void;
    onToggleCropSnap: () => void;
    onToggleCropAspect: (ratio: number) => void;
    onApplyCrop: () => void;
    onResetCrop: () => void;
    onCancelCrop: () => void;
    arrowSettings: ArrowSettings;
    maskSettings: MaskSettings;
    shapeSettings: ShapeSettings;
    textSettings: TextSettings;
    stepSettings: StepSettings;
    filePath: string | null;
    copyPathSuccess: boolean;
    copyImageSuccess: boolean;
    isCapturing: boolean;
    timerDelay: number;
    onToggleArrowTool: () => void;
    onTogglePenTool: () => void;
    onToggleMaskTool: () => void;
    /** Finds emails / IPs / tokens etc. with OCR and places masks automatically (macOS only) */
    onRedactSensitiveText: () => void;
    redactBusy: boolean;
    onToggleShapeTool: (type: ShapeType) => void;
    onToggleTextTool: () => void;
    onToggleStepTool: () => void;
    onCopyPath: () => void;
    onCopyImage: () => void;
    onPinToScreen: () => void;
    onOpenFolder: () => void;
    ocrSuccessButton: "full" | "region" | "capture" | null;
    ocrSelectionActive: boolean;
    onOcrFullImage: () => void;
    onOcrRegionSelect: () => void;
    onOcrCaptureRegion: () => void;
    onCapture: (command?: string) => void;
    onCaptureVideo: () => void;
    videoMode: boolean;
    onDragFile: () => void;
    // Setting changes. If an annotation is selected only that annotation is rewritten; otherwise the settings for the next annotation drawn change
    // (+page.svelte). `continuous` is continuous input such as a color picker drag, merged into one Undo step
    onUpdateArrowSetting: <K extends keyof ArrowSettings>(key: K, value: ArrowSettings[K], continuous?: boolean) => void;
    onUpdateShapeSetting: <K extends keyof ShapeSettings>(key: K, value: ShapeSettings[K], continuous?: boolean) => void;
    onUpdateMaskSetting: <K extends keyof MaskSettings>(key: K, value: MaskSettings[K], continuous?: boolean) => void;
    onUpdateTextSetting: <K extends keyof TextSettings>(key: K, value: TextSettings[K], continuous?: boolean) => void;
    onUpdateStepSetting: <K extends keyof StepSettings>(key: K, value: StepSettings[K], continuous?: boolean) => void;
    /** Continuous input (color picker) has ended. The next change becomes a separate Undo step */
    onEndStyleEdit: () => void;
    /**
     * Type of the selected annotation. If present, that type's settings are shown even if its tool is not active, with the selected annotation's values
     * (+page.svelte replaces `arrowSettings` etc. with the selected annotation's values before passing them)
     */
    selectionKind: "arrow" | "stroke" | "shape" | "mask" | "text" | "step" | "magnifier" | null;
    /** Kind of the selected shape (rectangle, ellipse, highlighter and spotlight show different settings) */
    selectedShapeType: ShapeType | null;
    highlightCapture: boolean;
    onHighlightEnd: () => void;
    /** null = settings not loaded yet (the button cannot be pressed) */
    autoCopyMode: AutoCopyMode | null;
    onChangeAutoCopyMode: (mode: AutoCopyMode) => void;
    /** Only the runnable ones. If empty, the button is not shown */
    shellCommands: ShellCommand[];
    onRunShellCommand: (command: ShellCommand) => void;
    onOpenShellLogs: () => void;
    /** Whether the thumbnail browser on the left is shown */
    sidebarVisible: boolean;
    /** The current view scale, e.g. "50%" (CYBERNEURA-DEV-1542). */
    viewZoomLabel: string;
    /** Whether the view is fitted to the window (no view zoom set). */
    viewZoomFitted: boolean;
    onZoomView: (action: ZoomAction) => void;
    /** Whether the config file has been loaded (cannot be pressed before then) */
    sidebarToggleReady: boolean;
    onToggleSidebar: () => void;
    /** AI chat is turned on in Preferences (the button is not shown otherwise) */
    chatAvailable: boolean;
    chatVisible: boolean;
    /** The agent is answering (shown on the button while the pane is hidden) */
    chatBusy: boolean;
    onToggleChat: () => void;
  } = $props();

  // The kind whose shape settings are shown. The selected shape's kind if one is selected (even if the tool is a different kind), otherwise the active tool's kind
  let shapePanelType = $derived<ShapeType | null>(
    selectedShapeType ?? (shapeToolActive ? shapeSettings.type : null),
  );

  const colorOf = (e: Event) => (e.target as HTMLInputElement).value;
  const numberOf = (e: Event) => Number((e.target as HTMLSelectElement).value);

  const AUTO_COPY_OPTIONS: { mode: AutoCopyMode; label: string }[] = [
    { mode: "none", label: "Don't copy" },
    { mode: "path", label: "Copy the image file path" },
    { mode: "image", label: "Copy the image data" },
  ];

  let autoCopyOpen = $state(false);
  let autoCopyEl = $state<HTMLDivElement | null>(null);
  // Whether to align the popover to the button's right edge or left edge. Normally the button sits toward the right of the toolbar,
  // so it is right-aligned, but in video mode the path field (flex-1) is gone and the button moves to the left edge,
  // so right alignment would overflow the left of the window
  let autoCopyAlignLeft = $state(false);
  const AUTO_COPY_POPOVER_WIDTH = 240;

  function toggleAutoCopy() {
    if (!autoCopyOpen && autoCopyEl) {
      autoCopyAlignLeft = autoCopyEl.getBoundingClientRect().right < AUTO_COPY_POPOVER_WIDTH;
    }
    autoCopyOpen = !autoCopyOpen;
  }

  let autoCopyLabel = $derived(
    AUTO_COPY_OPTIONS.find((o) => o.mode === autoCopyMode)?.label ?? "Don't copy"
  );

  function selectAutoCopyMode(mode: AutoCopyMode) {
    onChangeAutoCopyMode(mode);
    autoCopyOpen = false;
  }

  // Only while open, close on an outside click and on Esc
  $effect(() => {
    if (!autoCopyOpen) return;

    function onPointerDown(e: PointerEvent) {
      if (autoCopyEl && !autoCopyEl.contains(e.target as Node)) autoCopyOpen = false;
    }
    // **Catch it in the capture phase and stop propagation.** +page.svelte assigns Esc to "close the window"
    // via a window keydown, so without stopping it here an Esc meant to close the popover
    // would quit the whole app
    function onKeydown(e: KeyboardEvent) {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      autoCopyOpen = false;
    }
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeydown, true);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeydown, true);
    };
  });
</script>

<div class="flex items-center gap-2 px-3 py-2 bg-neutral-800 border-b border-neutral-700 min-h-[40px]">
  <!-- The thumbnail browser toggle is leftmost (CYBERNEURA-DEV-995). Shown in video mode too -->
  <button
    class="tool-btn tooltip-start"
    class:active={sidebarVisible}
    onclick={onToggleSidebar}
    disabled={!sidebarToggleReady}
    aria-label={sidebarVisible ? "Hide saved images" : "Show saved images"}
    aria-pressed={sidebarVisible}
    data-tooltip={sidebarVisible ? "Hide saved images" : "Show saved images"}
  >
    <i class="bi bi-images"></i>
  </button>
  <div class="toolbar-divider"></div>

  {#if !videoMode}
  <button
    class="tool-btn"
    class:active={arrowToolActive}
    onclick={onToggleArrowTool}
    aria-label="Arrow tool"
    data-tooltip="Arrow tool ({toolShortcutLabel('arrow')})"
  >
    <i class="bi bi-arrow-up-right"></i>
  </button>

  <!-- Freehand pen (CYBERNEURA-DEV-1401). It uses the arrow tool's color / thickness / white border / shadow -->
  <button
    class="tool-btn"
    class:active={penToolActive}
    onclick={onTogglePenTool}
    aria-label="Pen tool"
    data-tooltip="Pen tool ({toolShortcutLabel('pen')})"
  >
    <i class="bi bi-pencil"></i>
  </button>

  {#if arrowToolActive || penToolActive || selectionKind === "arrow" || selectionKind === "stroke"}
    {@const isPen = selectionKind === "stroke" || (penToolActive && selectionKind !== "arrow")}
    <div class="tool-settings">
      {#if !isPen}
        <!-- Shape: arrow (with head) / double-headed / straight line (no head). For a selected arrow only its shape changes (CYBERNEURA-DEV-1402) -->
        <button
          class="tool-btn"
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
    </div>
  {/if}

  {#snippet shapeSettingsPanel()}
    <div class="tool-settings">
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
    </div>
  {/snippet}

  <button
    class="tool-btn"
    class:active={shapeToolActive && shapeSettings.type === "rect"}
    onclick={() => onToggleShapeTool("rect")}
    aria-label="Rectangle tool"
    data-tooltip="Rectangle tool ({toolShortcutLabel('rect')})"
  >
    <i class="bi bi-square"></i>
  </button>

  {#if shapePanelType === "rect"}
    {@render shapeSettingsPanel()}
  {/if}

  <button
    class="tool-btn"
    class:active={shapeToolActive && shapeSettings.type === "ellipse"}
    onclick={() => onToggleShapeTool("ellipse")}
    aria-label="Ellipse tool"
    data-tooltip="Ellipse tool ({toolShortcutLabel('ellipse')})"
  >
    <i class="bi bi-circle"></i>
  </button>

  {#if shapePanelType === "ellipse"}
    {@render shapeSettingsPanel()}
  {/if}

  <button
    class="tool-btn"
    class:active={shapeToolActive && shapeSettings.type === "highlight"}
    onclick={() => onToggleShapeTool("highlight")}
    aria-label="Highlighter tool"
    data-tooltip="Highlighter tool ({toolShortcutLabel('highlight')})"
  >
    <i class="bi bi-highlighter"></i>
  </button>

  {#if shapePanelType === "highlight"}
    <!-- The highlighter is fill only, so width, white edge and shadow are not shown -->
    <div class="tool-settings">
      <input
        type="color"
        class="color-picker"
        value={shapeSettings.highlightColor}
        oninput={(e) => onUpdateShapeSetting("highlightColor", colorOf(e), true)}
        onchange={onEndStyleEdit}
        data-tooltip="Highlighter color"
      />
    </div>
  {/if}

  <button
    class="tool-btn"
    class:active={shapeToolActive && shapeSettings.type === "spotlight"}
    onclick={() => onToggleShapeTool("spotlight")}
    aria-label="Spotlight tool"
    data-tooltip="Spotlight tool: dim everything outside ({toolShortcutLabel('spotlight')})"
  >
    <i class="bi bi-brightness-high"></i>
  </button>

  {#if shapePanelType === "spotlight"}
    <!-- The darkness is a single value that applies to all placed spotlights -->
    <div class="tool-settings">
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
    </div>
  {/if}

  <button
    class="tool-btn"
    class:active={stepToolActive}
    onclick={onToggleStepTool}
    aria-label="Step tool"
    data-tooltip="Step tool (numbered markers) ({toolShortcutLabel('step')})"
  >
    <i class="bi bi-1-circle-fill"></i>
  </button>

  {#if stepToolActive || selectionKind === "step"}
    <div class="tool-settings">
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
    </div>
  {/if}

  <button
    class="tool-btn"
    class:active={magnifierToolActive}
    onclick={onToggleMagnifierTool}
    aria-label="Magnify tool"
    data-tooltip="Magnify tool (enlarged callout) ({toolShortcutLabel('magnifier')})"
  >
    <i class="bi bi-zoom-in"></i>
  </button>

  {#if magnifierToolActive || selectionKind === "magnifier"}
    <div class="tool-settings">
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
    </div>
  {/if}

  <button
    class="tool-btn"
    class:active={textToolActive}
    onclick={onToggleTextTool}
    aria-label="Text tool"
    data-tooltip="Text tool ({toolShortcutLabel('text')})"
  >
    <i class="bi bi-fonts" style="font-size: 125%"></i>
  </button>

  {#if textToolActive || selectionKind === "text"}
    <div class="tool-settings">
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
    </div>
  {/if}

  <button
    class="tool-btn"
    class:active={maskToolActive}
    onclick={onToggleMaskTool}
    aria-label="Mask tool"
    data-tooltip="Mask tool ({toolShortcutLabel('mask')})"
  >
    <i class="bi bi-eye-slash"></i>
  </button>

  {#if maskToolActive || selectionKind === "mask"}
    <div class="tool-settings">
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
  {#if !isWindows && !videoMode && filePath}
    <button
      class="tool-btn"
      onclick={onRedactSensitiveText}
      disabled={redactBusy}
      aria-label="Redact sensitive text"
      data-tooltip="Redact sensitive text (emails, IPs, tokens, card numbers)"
    >
      {#if redactBusy}
        <i class="bi bi-arrow-repeat animate-spin"></i>
      {:else}
        <i class="bi bi-incognito"></i>
      {/if}
    </button>
  {/if}
    </div>
  {/if}

  <button
    class="tool-btn"
    class:active={cropToolActive}
    onclick={onToggleCropTool}
    disabled={!hasImage}
    aria-label="Crop tool"
    data-tooltip="Crop tool ({toolShortcutLabel('crop')})"
  >
    <i class="bi bi-crop"></i>
  </button>

  {#if cropToolActive}
    <div class="tool-settings">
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
    </div>
  {/if}
  {/if}

  {#if hasImage && !videoMode}
    <div class="toolbar-divider"></div>

    <!-- View zoom: how large the image is shown. It never changes the saved image -->
    <div class="flex items-center">
      <button
        class="tool-btn"
        onclick={() => onZoomView("out")}
        aria-label="Zoom out"
        data-tooltip="Zoom out ({shortcutLabel('-')})"
      >
        <i class="bi bi-dash-lg"></i>
      </button>
      <button
        class="zoom-level"
        class:zoomed={!viewZoomFitted}
        onclick={() => onZoomView("fit")}
        aria-label="View zoom {viewZoomLabel}. Fit to window"
        data-tooltip="Fit to window ({shortcutLabel('0')}) · 100% ({shortcutLabel('1')})"
      >
        {viewZoomLabel}
      </button>
      <button
        class="tool-btn"
        onclick={() => onZoomView("in")}
        aria-label="Zoom in"
        data-tooltip="Zoom in ({shortcutLabel('+')})"
      >
        <i class="bi bi-plus-lg"></i>
      </button>
    </div>
  {/if}

  <div class="toolbar-divider"></div>

  <button
    class="tool-btn"
    onclick={onOpenFolder}
    aria-label="Open save folder"
    data-tooltip="Open save folder"
  >
    <i class="bi bi-folder2-open"></i>
  </button>

  {#if filePath}
    <button
      class="tool-btn cursor-grab active:cursor-grabbing"
      aria-label="Drag to share file"
      data-tooltip="Drag to share file"
      onmousedown={onDragFile}
    >
      <i class="bi bi-box-arrow-up"></i>
    </button>
    <input
      type="text"
      class="flex-1 min-w-0 text-[13px] text-neutral-400 bg-transparent border-none outline-none"
      value={filePath}
      readonly
      title={filePath}
    />
    <button
      class="tool-btn"
      onclick={onCopyPath}
      aria-label="Copy file path"
      data-tooltip="Copy file path ({shortcutLabel('C')})"
    >
      {#if copyPathSuccess}
        <i class="bi bi-check-lg"></i>
      {:else}
        <i class="bi bi-link-45deg"></i>
      {/if}
    </button>
    <button
      class="tool-btn"
      onclick={onCopyImage}
      aria-label="Copy image"
      data-tooltip="Copy image ({shortcutLabel('C', { shift: true })})"
    >
      {#if copyImageSuccess}
        <i class="bi bi-check-lg"></i>
      {:else}
        <i class="bi bi-clipboard"></i>
      {/if}
    </button>
    <button
      class="tool-btn"
      onclick={onPinToScreen}
      aria-label="Pin to screen"
      data-tooltip="Pin to screen: keep this image on top of all windows ({shortcutLabel('P', { shift: true })})"
    >
      <i class="bi bi-pin-angle"></i>
    </button>
  {/if}

  <div class="toolbar-divider"></div>

  <!-- OCR relies on macOS' Vision Framework, which Windows does not have -->
  {#if !videoMode && !isWindows}
  {#if filePath}
    <button
      class="tool-btn"
      onclick={onOcrFullImage}
      aria-label="Copy text (OCR)"
      data-tooltip="Copy text (OCR)"
    >
      {#if ocrSuccessButton === "full"}
        <i class="bi bi-check-lg"></i>
      {:else}
        <i class="bi bi-body-text"></i>
      {/if}
    </button>
    <button
      class="tool-btn"
      class:active={ocrSelectionActive}
      onclick={onOcrRegionSelect}
      aria-label="Select region & copy text"
      data-tooltip="Select region & copy text"
    >
      {#if ocrSuccessButton === "region"}
        <i class="bi bi-check-lg"></i>
      {:else}
        <i class="bi bi-textarea-t"></i>
      {/if}
    </button>
  {/if}
  <button
    class="tool-btn"
    onclick={onOcrCaptureRegion}
    aria-label="Capture region & copy text"
    data-tooltip="Capture region & copy text"
  >
    {#if ocrSuccessButton === "capture"}
      <i class="bi bi-check-lg"></i>
    {:else}
      <i class="bi bi-bounding-box"></i>
    {/if}
  </button>
  {/if}

  <!-- Windows does not show the OCR button, so this would double up with the preceding divider -->
  {#if !isWindows}
  <div class="toolbar-divider"></div>
  {/if}

  <!-- Auto copy after capture. The icon is "the four corners of a region selection + what is copied" and changes with the selection -->
  <div class="relative" bind:this={autoCopyEl}>
    <button
      class="tool-btn"
      class:active={autoCopyOpen}
      onclick={toggleAutoCopy}
      disabled={autoCopyMode === null}
      aria-label="Auto-copy after capture"
      aria-haspopup="dialog"
      aria-expanded={autoCopyOpen}
      data-tooltip={autoCopyOpen ? null : `Auto-copy after capture: ${autoCopyLabel}`}
    >
      <svg
        class="auto-copy-icon"
        viewBox="0 0 36 36"
        fill="none"
        stroke="currentColor"
        stroke-linecap="round"
        stroke-linejoin="round"
        aria-hidden="true"
      >
        <path
          d="M3.5 12.5V3.5H12.5M23.5 3.5H32.5V12.5M32.5 23.5V32.5H23.5M12.5 32.5H3.5V23.5"
          stroke-width="3"
        />
        {#if autoCopyMode === "path"}
          <path d="M11.5 13H24.5M11.5 18H24.5M11.5 23H19.5" stroke-width="2.6" />
        {:else if autoCopyMode === "image"}
          <path
            d="M9.5 25.5L15.5 15.5L19.8 21.8L22.3 18.6L26.5 25.5Z"
            fill="currentColor"
            stroke="none"
          />
          <circle cx="23" cy="12" r="2.7" fill="currentColor" stroke="none" />
        {/if}
      </svg>
    </button>

    {#if autoCopyOpen}
      <div
        class="auto-copy-popover"
        class:align-left={autoCopyAlignLeft}
        role="dialog"
        aria-label="Auto-copy after capture"
      >
        <div class="text-[11px] font-semibold text-neutral-400 px-2 pt-1 pb-1.5">
          Auto-copy after capture
        </div>
        {#each AUTO_COPY_OPTIONS as option (option.mode)}
          <label class="auto-copy-option">
            <input
              type="radio"
              name="auto-copy-mode"
              value={option.mode}
              checked={autoCopyMode === option.mode}
              onchange={() => selectAutoCopyMode(option.mode)}
              class="accent-blue-600"
            />
            {option.label}
          </label>
        {/each}
      </div>
    {/if}
  </div>

  <button
    class="tool-btn"
    onclick={() => onCapture("take_screenshot_timer")}
    disabled={isCapturing}
    aria-label="Timer capture"
    data-tooltip="Timer capture ({timerDelay}s)"
  >
    <i class="bi bi-stopwatch"></i>
  </button>
  <button
    class="tool-btn"
    class:blink={highlightCapture}
    onclick={() => onCapture()}
    onanimationend={onHighlightEnd}
    disabled={isCapturing}
    aria-label="Capture new area"
    data-tooltip={isWindows ? "Capture the screen under the cursor" : "Capture new area"}
  >
    <i class="bi bi-camera"></i>
  </button>
  <!-- Recording relies on screencapture -v, which Windows does not have -->
  {#if !isWindows}
  <button
    class="tool-btn"
    onclick={onCaptureVideo}
    disabled={isCapturing}
    aria-label="Record video"
    data-tooltip="Record video"
  >
    <i class="bi bi-record-circle"></i>
  </button>
  {/if}

  <!-- Running shell commands is macOS only (src-tauri/src/shell_command.rs) -->
  {#if !isWindows && !videoMode && filePath && shellCommands.length > 0}
    <div class="toolbar-divider"></div>
    <ShellCommandMenu commands={shellCommands} onRun={onRunShellCommand} onOpenLogs={onOpenShellLogs} />
  {/if}

  <!-- AI chat (src/lib/ChatPane.svelte): at the right end, next to the pane it opens. Only while it is turned on in Preferences -->
  {#if chatAvailable}
    <div class="toolbar-divider"></div>
    <button
      class="tool-btn tooltip-end"
      class:active={chatVisible}
      onclick={onToggleChat}
      disabled={!sidebarToggleReady}
      aria-label={chatVisible ? "Hide the AI chat" : "Show the AI chat"}
      aria-pressed={chatVisible}
      data-tooltip={chatVisible ? "Hide the AI chat" : "Show the AI chat"}
    >
      <i class="bi {chatBusy && !chatVisible ? 'bi-chat-dots-fill' : 'bi-chat-dots'}"></i>
    </button>
  {/if}
</div>

<style>
  @reference "../app.css";

  .tool-settings {
    @apply flex items-center gap-2 bg-neutral-700
      -my-2 px-2 py-2 border-l border-neutral-600;
  }

  .tool-btn {
    @apply flex items-center justify-center w-8 h-8
      border-none rounded-md bg-transparent text-neutral-300
      cursor-pointer transition-[background,color] duration-150 text-base;
  }

  .tool-btn:hover:not(:disabled) {
    @apply bg-neutral-700 text-white;
  }

  .tool-btn:disabled {
    @apply opacity-50 cursor-not-allowed;
  }

  .tool-btn.active {
    @apply bg-blue-600 text-white;
  }

  .tool-btn.active:hover:not(:disabled) {
    @apply bg-blue-500;
  }

  .tool-btn.blink {
    animation: capture-blink 1.2s ease-in-out;
  }

  @keyframes capture-blink {
    0%   { background: transparent; }
    10%  { background: #3b82f6; color: #fff; }
    23%  { background: transparent; color: #d4d4d4; }
    36%  { background: #3b82f6; color: #fff; }
    49%  { background: transparent; color: #d4d4d4; }
    62%  { background: #3b82f6; color: #fff; }
    75%  { background: transparent; color: #d4d4d4; }
    100% { background: transparent; }
  }

  .zoom-level {
    @apply h-8 min-w-[3.25rem] px-1 border-none rounded-md bg-transparent text-neutral-300
      text-xs tabular-nums cursor-pointer transition-[background,color] duration-150;
  }

  .zoom-level:hover {
    @apply bg-neutral-700 text-white;
  }

  /* A view zoom is set (not fitted): the label is what brings it back */
  .zoom-level.zoomed {
    @apply text-blue-300;
  }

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

  .auto-copy-icon {
    @apply w-[18px] h-[18px];
  }

  .auto-copy-popover {
    @apply absolute top-[calc(100%+6px)] right-0 z-100 min-w-max
      p-1.5 rounded-lg bg-neutral-800 border border-neutral-600
      shadow-[0_8px_24px_rgba(0,0,0,0.5)];
  }

  .auto-copy-popover.align-left {
    @apply left-0 right-auto;
  }

  .auto-copy-option {
    @apply flex items-center gap-2 px-2 py-1.5 rounded-md
      text-[13px] text-neutral-200 cursor-pointer whitespace-nowrap;
  }

  .auto-copy-option:hover {
    @apply bg-neutral-700;
  }

  .toolbar-divider {
    @apply w-px h-6 bg-neutral-700;
  }

  /* Instant tooltip via data-tooltip attribute + ::after */
  [data-tooltip] {
    @apply relative;
  }

  [data-tooltip]::after {
    content: attr(data-tooltip);
    @apply absolute top-[calc(100%+6px)] left-1/2 -translate-x-1/2
      px-2 py-1 bg-black text-neutral-200 text-[11px] leading-tight
      rounded whitespace-nowrap pointer-events-none opacity-0
      transition-opacity duration-100 z-100;
  }

  [data-tooltip]:hover::after {
    @apply opacity-100;
  }

  /* For buttons at the window's left edge the tooltip is aligned to the button's left edge, since a centered one would overflow to the left */
  [data-tooltip].tooltip-start::after {
    @apply left-0 translate-x-0;
  }

  /* The last button before a pane at the right edge: centered, its tooltip would be cut off */
  [data-tooltip].tooltip-end::after {
    @apply left-auto right-0 translate-x-0;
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
