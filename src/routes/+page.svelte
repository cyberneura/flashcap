<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { invoke, convertFileSrc } from "@tauri-apps/api/core";
  import { listen, emit } from "@tauri-apps/api/event";
  import { Toaster, toast } from "svelte-sonner";
  import { writeText, writeImage, readImage } from "@tauri-apps/plugin-clipboard-manager";
  import { confirm, message } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { startDrag } from "@crabnebula/tauri-plugin-drag";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import ArrowOverlay from "$lib/ArrowOverlay.svelte";
  import StrokeOverlay from "$lib/StrokeOverlay.svelte";
  import MagnifierOverlay from "$lib/MagnifierOverlay.svelte";
  import MaskOverlay from "$lib/MaskOverlay.svelte";
  import ShapeOverlay from "$lib/ShapeOverlay.svelte";
  import HighlightLayer from "$lib/HighlightLayer.svelte";
  import ImageBorderLayer from "$lib/ImageBorderLayer.svelte";
  import SpotlightLayer from "$lib/SpotlightLayer.svelte";
  import TextOverlay from "$lib/TextOverlay.svelte";
  import StepOverlay from "$lib/StepOverlay.svelte";
  import { stepFontSize, stepLabelBaseline } from "$lib/steps";
  import { findSensitive, maskRectFor, redactMaskStyle, type OcrLine } from "$lib/sensitiveText";
  import OcrSelectionOverlay from "$lib/OcrSelectionOverlay.svelte";
  import CropOverlay from "$lib/CropOverlay.svelte";
  import { detectEdgeSnapLines, type EdgeSnapLines } from "$lib/edgeSnap";
  import { largestAspectRect, refitToAspect } from "$lib/cropAspect";
  import Toolbar from "$lib/Toolbar.svelte";
  import ToolPalette from "$lib/ToolPalette.svelte";
  import ToolSettingsBar from "$lib/ToolSettingsBar.svelte";
  import VideoTrimmer from "$lib/VideoTrimmer.svelte";
  import ThumbnailSidebar from "$lib/ThumbnailSidebar.svelte";
  import ChatPane from "$lib/ChatPane.svelte";
  import { chat, closeChat, configureChat, initChatAgent, setChatAgent } from "$lib/chat.svelte";
  import { AI_CHAT_AGENT_KEY, AI_CHAT_KEY, AI_CHAT_PANE_KEY, parseChatAgent, type ChatAgent } from "$lib/chatSettings";
  import {
    AGENT_TOOLS,
    AGENT_TOOLS_DESCRIPTION,
    AGENT_TOOLS_NAME,
    AgentToolError,
    addAnnotations,
    assertTurnImage,
    chatPrompt,
    cropArea,
    hiddenImageRects,
    hiddenInView,
    listAnnotations,
    AgentMaskLedger,
    planView,
    removeAnnotations,
    updateAnnotations,
    viewCaption,
    visibleTextLines,
    type AgentToolContext,
  } from "$lib/agentTools";
  import { blankedBase, renderAgentView } from "$lib/agentView";
  import type { HostToolResult } from "$ai-chat/types.ts";
  import { THUMBNAIL_SIDEBAR_KEY, type TrashOutcome } from "$lib/thumbnailBrowser";
  import { isModKey, isWindows } from "$lib/platform";
  import {
    anchorScrollDelta,
    clampZoom,
    fitScale,
    stepZoom,
    wheelZoom,
    zoomActionForKey,
    zoomLabel,
    type ZoomAction,
  } from "$lib/viewZoom";
  import { toolForKey, type ShortcutTool } from "$lib/toolShortcuts";
  import { DUPLICATE_OFFSET, isDuplicateKey, offsetArrowCopy, offsetCopy, stepsWithDuplicate } from "$lib/duplicate";
  import {
    DEFAULT_IMAGE_BORDER_COLOR,
    IMAGE_BORDER_ALWAYS_KEY,
    IMAGE_BORDER_KEY,
    imageBorderRects,
    parseImageBorderColor,
    type ImageBorder,
  } from "$lib/imageBorder";
  import { continuesNudge, isNudgeKeyName, nudgeForKey, nudgeHeldLost, nudgePressed, nudgeReleased, type NudgeRun } from "$lib/nudge";
  import { offsetStrokeCopy, strokePath } from "$lib/stroke";
  import {
    DEFAULT_MAGNIFIER_SETTINGS,
    connectorSegment,
    framePath,
    lensRect,
    offsetMagnifierCopy,
    parseMagnifierShape,
    parseMagnifierZoom,
    sourceRect,
  } from "$lib/magnify";
  import { DEFAULT_TEXT_BACKGROUND_COLOR, measureTextLines, parseTextBackgroundColor, roundedRectPath, textBackgroundBox, textFont, textLayout } from "$lib/textBox";
  import {
    DEFAULT_HIGHLIGHT_COLOR,
    highlightPaint,
    lumaMapFromRgba,
    lumaMapSize,
    parseShapeType,
    roundedMaskRect,
    type LumaMap,
  } from "$lib/highlight";
  import { DEFAULT_SPOTLIGHT_DARKNESS, parseSpotlightDarkness, spotlightDarkRects } from "$lib/spotlight";
  import {
    clearEditHistory,
    createEditHistory,
    dropStaleRedo,
    historyActionForKey,
    isTextEntryTarget,
    markApplied,
    recordEdit,
    stepRedo,
    stepUndo,
  } from "$lib/editHistory";
  import { fileHoldsState, type FileSyncState } from "$lib/fileSync";
  import {
    flushConfig,
    isRecord,
    loadConfig,
    onConfigChange,
    rememberConfig,
    setConfig,
    setConfigDebounced,
    type ConfigValues,
  } from "$lib/config";
  import {
    SHELL_COMMANDS_KEY,
    parseShellCommands,
    runnableShellCommands,
    shellCommandLabel,
    type ShellCommand,
    type ShellRunResult,
  } from "$lib/shellCommands";

  let arrowOverlayRef = $state<ReturnType<typeof ArrowOverlay> | null>(null);
  let strokeOverlayRef = $state<ReturnType<typeof StrokeOverlay> | null>(null);
  let maskOverlayRef = $state<ReturnType<typeof MaskOverlay> | null>(null);
  let shapeOverlayRef = $state<ReturnType<typeof ShapeOverlay> | null>(null);
  let textOverlayRef = $state<ReturnType<typeof TextOverlay> | null>(null);
  let stepOverlayRef = $state<ReturnType<typeof StepOverlay> | null>(null);
  let magnifierOverlayRef = $state<ReturnType<typeof MagnifierOverlay> | null>(null);
  import { DEFAULT_ARROW_HEAD, arrowGeometry, arrowHeads, parseArrowHead } from "$lib/arrowShape";
  import {
    EDITABLE_REOPEN_KEY,
    buildProjectInput,
    restoreProject,
    type ImageProject,
    type ProjectAnnotations,
    type ProjectInput,
    type RestoredProject,
  } from "$lib/editableProject";
  import type { Arrow, ArrowHead, ArrowSettings, AutoCopyMode, Magnifier, MagnifierSettings, Stroke, CropRect, MaskRect, MaskSettings, Shape, ShapeSettings, ShapeType, Step, StepSettings, TextAnnotation, TextSettings } from "$lib/types";

  interface ScreenshotResult {
    width: number;
    height: number;
    data: string;
    file_path: string;
    annotation_scale: number;
    /** This capture gets a border, and the auto-copy is left to the page (`finishBorderedImage`) */
    add_border: boolean;
    /** The file holds several frames or pages: `data` is one of them, and writes go to a PNG of its own (`stillCopy`) */
    several_images: boolean;
  }

  const SUPPORTED_IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tiff", "tif", "heic", "heif"];

  let isCapturing = $state(false);
  // New Image from Clipboard in progress (so that repeated menu presses do not run write-back and replacement in parallel)
  let isCreatingFromClipboard = false;
  let timerDelay = $state(5);

  // Auto-copy after capture. The copying is done by Rust (auto_copy.rs); this only shows and saves the choice
  const AUTO_COPY_KEY = "auto_copy_on_capture";
  // null = the config file has not been read yet. The toolbar button cannot be pressed meanwhile
  // (if it could, the chosen value would not be saved and the first load would revert it to the saved value)
  let autoCopyMode = $state<AutoCopyMode | null>(null);
  // Whether the config file has been read. So that the tool settings' defaults are not written back before reading
  let configLoaded = $state(false);
  let shellCommands = $state<ShellCommand[]>([]);

  // **Unset and unknown values are "none"** (same as Rust's from_setting).
  // So that captures by people who used the app before this feature existed do not suddenly start overwriting the clipboard
  function parseAutoCopyMode(value: unknown): AutoCopyMode {
    return value === "path" || value === "image" ? value : "none";
  }

  async function changeAutoCopyMode(mode: AutoCopyMode) {
    const previous = autoCopyMode;
    autoCopyMode = mode;
    try {
      await setConfig(AUTO_COPY_KEY, mode);
    } catch (e) {
      // Rust reads from the config file whether to copy, so if it cannot be written the choice has no effect.
      // Do not leave only the display changed
      console.error("Failed to save the auto-copy setting:", e);
      autoCopyMode = previous;
      toast.error("Could not save the setting", { description: String(e) });
    }
  }

  // Config key for downscaling for sharing (see shareScaleDown below for details)
  const SHARE_SCALE_DOWN_KEY = "share_scale_down";
  // Keys written by the Preferences window. Reload when they change
  const PREFERENCE_KEYS = ["timer_delay", "blur_radius", "mosaic_block_size", AUTO_COPY_KEY, SHELL_COMMANDS_KEY, SHARE_SCALE_DOWN_KEY, EDITABLE_REOPEN_KEY, IMAGE_BORDER_ALWAYS_KEY, AI_CHAT_KEY];

  function applyPreferences(config: ConfigValues) {
    if (typeof config.timer_delay === "number") timerDelay = config.timer_delay;
    shareScaleDown = config[SHARE_SCALE_DOWN_KEY] === true;
    editableReopen = config[EDITABLE_REOPEN_KEY] === true;
    imageBorderAlways = config[IMAGE_BORDER_ALWAYS_KEY] === true;
    if (typeof config.blur_radius === "number") maskSettings.blurRadius = config.blur_radius;
    if (typeof config.mosaic_block_size === "number") maskSettings.mosaicBlockSize = config.mosaic_block_size;
    autoCopyMode = parseAutoCopyMode(config[AUTO_COPY_KEY]);
    shellCommands = runnableShellCommands(parseShellCommands(config[SHELL_COMMANDS_KEY]));
    const chatWasEnabled = chatEnabled;
    // Not on Windows: starting the CLIs there is unverified (Rust refuses it too)
    chatEnabled = !isWindows && config[AI_CHAT_KEY] === true;
    // Turned off in Preferences: end the agent with it, not only hide the pane
    if (chatWasEnabled && !chatEnabled) void closeChat();
  }
  let imageUrl = $state<string | null>(null);
  let imageBase64 = $state<string | null>(null);
  let filePath = $state<string | null>(null);
  let copyPathSuccess = $state(false);
  let copyImageSuccess = $state(false);
  let ocrSuccessButton = $state<"full" | "region" | "capture" | null>(null);
  let ocrSelectionActive = $state(false);
  let highlightCapture = $state(false);

  // Video capture state
  let videoMode = $state(false);
  let videoUrl = $state<string | null>(null);
  let videoPath = $state<string | null>(null);
  // The recording on screen was exported, saved or given up, so replacing it loses nothing (releaseRecording)
  let recordingSettled = true;
  let ffmpegAvailable = $state(true);

  // Recording state
  let isRecording = $state(false);
  let isStopping = $state(false);
  let recordElapsedMs = $state(0);
  let recordTimer: ReturnType<typeof setInterval> | null = null;

  let recordElapsedLabel = $derived.by(() => {
    const total = Math.floor(recordElapsedMs / 1000);
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${m}:${s.toString().padStart(2, "0")}`;
  });

  // Arrow tool state
  let arrowToolActive = $state(false);
  let arrows = $state<Arrow[]>([]);
  const ARROW_SETTINGS_KEY = "arrow_settings";
  let arrowSettings = $state<ArrowSettings>({
    color: "#FF0000",
    thickness: 4,
    whiteStroke: true,
    dropShadow: true,
    head: DEFAULT_ARROW_HEAD,
  });

  // Freehand pen (CYBERNEURA-DEV-1401). Color / thickness / white border / shadow are the arrow tool's settings
  let penToolActive = $state(false);
  let strokes = $state<Stroke[]>([]);

  // Mask tool state
  let maskToolActive = $state(false);
  let masks = $state<MaskRect[]>([]);
  const MASK_SETTINGS_KEY = "mask_settings";
  let maskSettings = $state<MaskSettings>({
    mode: "mosaic",
    color: "#000000",
    blurRadius: 5,
    mosaicBlockSize: 7,
  });

  // Shape tool state (rect / ellipse / highlight)
  let shapeToolActive = $state(false);
  let shapes = $state<Shape[]>([]);
  const SHAPE_SETTINGS_KEY = "shape_settings";
  // The shape being drawn in ShapeOverlay. SpotlightLayer draws all spotlights together, so
  // the one being drawn is added from here too
  let shapeDraft = $state.raw<Shape | null>(null);
  let shapeSettings = $state<ShapeSettings>({
    type: "rect",
    color: "#FF0000",
    highlightColor: DEFAULT_HIGHLIGHT_COLOR,
    spotlightDarkness: DEFAULT_SPOTLIGHT_DARKNESS,
    thickness: 4,
    whiteStroke: true,
    dropShadow: true,
  });

  // Text tool state
  let textToolActive = $state(false);
  let textAnnotations = $state<TextAnnotation[]>([]);
  const TEXT_SETTINGS_KEY = "text_settings";
  let textSettings = $state<TextSettings>({
    fontSize: 24,
    color: "#FF0000",
    bold: true,
    italic: false,
    whiteStroke: true,
    dropShadow: true,
    background: false,
    backgroundColor: DEFAULT_TEXT_BACKGROUND_COLOR,
  });

  // Setting that scales down from Retina 2x to 1x only the images handed off for sharing (image copy / drag) (CYBERNEURA-DEV-1211).
  // `share_scale_down` in the config file. Preferences writes it; this only reads it.
  // Only images obtained by capture are scaled down (for pasted / file-opened images the capture scale is unknown)
  let shareScaleDown = $state(false);
  // Keep annotations editable when a saved image is reopened (CYBERNEURA-DEV-1403, `editable_reopen`,
  // default OFF). Preferences writes it; Rust checks it again before writing or restoring a project
  let editableReopen = $state(false);
  // Whether the current image came from a capture (false if opened by paste / from a file / from the sidebar)
  let imageFromCapture = $state(false);
  // Factor applied to annotation line thickness and text size (CYBERNEURA-DEV-1237). 2 for Retina captures, 1 otherwise.
  // Annotation coordinates are in the image's natural-resolution px, so as is they would look half-size on Retina captures.
  // Thickness and font-size values are kept as the toolbar values and multiplied only when drawing (the toolbar display does not change)
  let annotationScale = $state(1);

  interface ShareImage {
    path: string;
    // base64 PNG present only when scaled down (put on the clipboard). null when not scaled down
    data: string | null;
  }

  // Prepare the image for sharing. If the setting is OFF, the image is not from a capture, or the downscale conditions are not met, the original path is kept.
  // Even on failure, sharing is not stopped (handed over at full size).
  // **The target is the image at the moment the caller started** (path / captured are fixed via arguments): even if a capture or
  // paste replaces the image during the await, a different image is not scaled down and handed over.
  // If `bytes` (the PNG being shared right now) is passed it is scaled down; otherwise the file is read. Copy passes bytes —
  // re-reading the file after an undo (when the annotations are gone and the write-back was skipped) would give the old annotated version
  async function prepareShareImage(path: string, captured: boolean, bytes?: Uint8Array): Promise<ShareImage | null> {
    if (!shareScaleDown) return null;
    try {
      return await invoke<ShareImage>("make_share_image", {
        path,
        captured,
        dataBase64: bytes ? uint8ToBase64(bytes) : null,
      });
    } catch (e) {
      console.error("Failed to prepare the share image:", e);
      return null;
    }
  }

  // Step (numbered counter) tool state (CYBERNEURA-DEV-1209)
  let stepToolActive = $state(false);
  let steps = $state<Step[]>([]);
  const STEP_SETTINGS_KEY = "step_settings";
  let stepSettings = $state<StepSettings>({
    color: "#FF0000",
    size: 32,
    whiteStroke: true,
    dropShadow: true,
  });

  // Magnifier tool state (CYBERNEURA-DEV-1482). The frame's color / thickness / white border / shadow are the
  // rectangle tool's settings (shapeSettings); zoom / lens shape / connector are its own
  let magnifierToolActive = $state(false);
  let magnifiers = $state<Magnifier[]>([]);
  const MAGNIFIER_SETTINGS_KEY = "magnifier_settings";
  let magnifierSettings = $state<MagnifierSettings>({ ...DEFAULT_MAGNIFIER_SETTINGS });

  // Border along the image's edge (CYBERNEURA-DEV-1662, src/lib/imageBorder.ts). Part of the document like the annotations
  // (undo, write-back, project), but there is only one and it has no position: it always follows the current image size
  let imageBorder = $state.raw<ImageBorder | null>(null);
  /** The color of the next border */
  let imageBorderColor = $state(DEFAULT_IMAGE_BORDER_COLOR);
  // Preferences: captures and pasted images start with a border
  let imageBorderAlways = $state(false);

  // Crop tool state
  const CROP_SNAP_KEY = "crop_snap";

  // Thumbnail browser on the left (CYBERNEURA-DEV-995). Visibility is remembered in the config file
  // (Rust's resize_window_for_image also widens the window by its width while it is shown)
  let sidebarVisible = $state(false);
  // Sequence number for making the list reload. Bumped on image write-back and save location changes
  let sidebarRefresh = $state(0);
  // AI chat (src/lib/chat.svelte.ts). `chatEnabled` is the Preferences switch (`ai_chat`, OFF unless set);
  // `chatPaneVisible` is whether the pane is open (`ai_chat_pane`; Rust's resize_window_for_image makes room for it)
  let chatEnabled = $state(false);
  let chatPaneVisible = $state(false);
  let chatPanePersisted = false;
  let chatPaneWriteSeq = 0;
  // The pane was opened with the toolbar button in this run (its input then takes the focus). A pane that
  // is open because it was left open must not take the keys away from the editor at startup
  let chatPaneOpenedByUser = $state(false);
  // Path being dragged from the sidebar. A drop onto our own window is treated the same as a click
  let sidebarDragPath: string | null = null;
  // Number that advances whenever the image and annotation contents (and the settings that affect the exported picture) change. Used to see whether edits happened while switching images in the sidebar.
  // The undo count is not enough — changes like the color / weight of the selected text are rewritten without pushing undo
  let editRevision = 0;
  // Number that advances whenever the main view's image (video) is replaced. Used to see whether, while switching in the sidebar, a capture / paste etc.
  // changed it to a different image. The path is not enough — captures / pastes in the same second get the same name
  let imageGeneration = 0;
  $effect(() => {
    void imageBase64;
    JSON.stringify([arrows, strokes, masks, shapes, textAnnotations, steps, magnifiers]);
    void imageBorder;
    // Settings that affect the exported picture (what renderComposite reads). Can be changed from Preferences
    void maskSettings.blurRadius;
    void maskSettings.mosaicBlockSize;
    // Spotlight darkness can be changed from the toolbar and affects the export of every placed spotlight
    void shapeSettings.spotlightDarkness;
    editRevision++;
  });
  let cropToolActive = $state(false);
  let cropRect = $state<CropRect | null>(null);
  // Whether to snap the crop frame to boundary lines in the image
  let cropSnapEnabled = $state(true);
  let cropSnapLines = $state<EdgeSnapLines | null>(null);
  // Which image cropSnapLines was taken from. Re-detect when the image is replaced
  let cropSnapLinesRevision = -1;
  // Locked aspect ratio (width / height). null means free.
  // **Not remembered across sessions** — it would be surprising if cropping were locked on its own at the next launch
  let cropAspect = $state<number | null>(null);
  // Number of times the base image has been replaced. Passed to MaskOverlay as the trigger to resample the mosaic
  let imageRevision = $state(0);

  // Undo history
  interface EditSnapshot {
    arrows: Arrow[];
    strokes: Stroke[];
    masks: MaskRect[];
    shapes: Shape[];
    texts: TextAnnotation[];
    steps: Step[];
    magnifiers: Magnifier[];
    border: ImageBorder | null;
    // Include the base image in the snapshot too so cropping can be undone.
    // It does not duplicate the image data, only holds the same base64 string, so
    // the image is not copied on every annotation edit
    image: string | null;
    width: number;
    height: number;
  }
  // Undo / Redo history. How it is pushed and popped is in editHistory.ts (tests in tests/edit-history.test.mts).
  // Not read from the template, so not $state (do not wrap the snapshots in proxies)
  const editHistory = createEditHistory<EditSnapshot>();

  function captureSnapshot(): EditSnapshot {
    return {
      arrows: structuredClone($state.snapshot(arrows)),
      strokes: structuredClone($state.snapshot(strokes)),
      masks: structuredClone($state.snapshot(masks)),
      shapes: structuredClone($state.snapshot(shapes)),
      texts: structuredClone($state.snapshot(textAnnotations)),
      steps: structuredClone($state.snapshot(steps)),
      magnifiers: structuredClone($state.snapshot(magnifiers)),
      border: imageBorder,
      image: imageBase64,
      width: naturalWidth,
      height: naturalHeight,
    };
  }

  /** Call right before an edit. It is a new edit, so the Redo history is discarded */
  function pushUndo() {
    recordEdit(editHistory, captureSnapshot());
    // Another edit came in between, so the next look change or arrow-key move is a separate step
    styleEditKey = null;
    nudgeRun = null;
  }

  // --- Changing the look of the selected annotation (CYBERNEURA-DEV-1320) ---
  //
  // Receives each overlay's selection (selectedId) via bind; if an annotation is selected, the toolbar shows its values,
  // and toolbar changes rewrite only that annotation (the settings for the next annotation drawn = config are not changed).
  // With no selection, the settings change as before. There is only one selection across all overlays (the $effect below).
  let arrowSelectedId = $state<string | null>(null);
  let strokeSelectedId = $state<string | null>(null);
  let maskSelectedId = $state<string | null>(null);
  let shapeSelectedId = $state<string | null>(null);
  let textSelectedId = $state<string | null>(null);
  let textEditingId = $state<string | null>(null);
  let stepSelectedId = $state<string | null>(null);
  let magnifierSelectedId = $state<string | null>(null);

  type SelectionKind = "arrow" | "stroke" | "shape" | "mask" | "text" | "step" | "magnifier";

  /** Clear the selection of every overlay except `keep` (so Delete and toolbar changes do not apply to two) */
  function deselectOthers(keep: SelectionKind) {
    if (keep !== "arrow") arrowOverlayRef?.deselect();
    if (keep !== "stroke") strokeOverlayRef?.deselect();
    if (keep !== "mask") maskOverlayRef?.deselect();
    if (keep !== "shape") shapeOverlayRef?.deselect();
    if (keep !== "text" && textSelectedId) textOverlayRef?.deselect();
    if (keep !== "step") stepOverlayRef?.deselect();
    if (keep !== "magnifier") magnifierOverlayRef?.deselect();
  }
  $effect(() => { if (arrowSelectedId) untrack(() => deselectOthers("arrow")); });
  $effect(() => { if (strokeSelectedId) untrack(() => deselectOthers("stroke")); });
  $effect(() => { if (maskSelectedId) untrack(() => deselectOthers("mask")); });
  $effect(() => { if (shapeSelectedId) untrack(() => deselectOthers("shape")); });
  $effect(() => { if (textSelectedId) untrack(() => deselectOthers("text")); });
  $effect(() => { if (stepSelectedId) untrack(() => deselectOthers("step")); });
  $effect(() => { if (magnifierSelectedId) untrack(() => deselectOthers("magnifier")); });

  let selectedArrow = $derived(arrows.find((a) => a.id === arrowSelectedId) ?? null);
  let selectedStroke = $derived(strokes.find((st) => st.id === strokeSelectedId) ?? null);
  let selectedMask = $derived(masks.find((m) => m.id === maskSelectedId) ?? null);
  let selectedShape = $derived(shapes.find((sh) => sh.id === shapeSelectedId) ?? null);
  // Text being typed works as before (affects both the settings and the text being typed. updateTextSetting)
  let selectedText = $derived(
    textEditingId ? null : (textAnnotations.find((t) => t.id === textSelectedId) ?? null),
  );
  let selectedStep = $derived(steps.find((st) => st.id === stepSelectedId) ?? null);
  let selectedMagnifier = $derived(magnifiers.find((m) => m.id === magnifierSelectedId) ?? null);
  let selectionKind = $derived<SelectionKind | null>(
    selectedArrow ? "arrow" : selectedStroke ? "stroke" : selectedShape ? "shape" : selectedMask ? "mask" : selectedText ? "text" : selectedStep ? "step" : selectedMagnifier ? "magnifier" : null,
  );

  // Values shown in the toolbar. The selected annotation's values if there is one, otherwise the settings
  // A selected pen stroke shows its values in the arrow settings (the pen has no settings of its own)
  let arrowPanel = $derived<ArrowSettings>(
    selectedArrow ??
      (selectedStroke
        ? {
            ...arrowSettings,
            color: selectedStroke.color,
            thickness: selectedStroke.thickness,
            whiteStroke: selectedStroke.whiteStroke,
            dropShadow: selectedStroke.dropShadow,
          }
        : arrowSettings),
  );
  let maskPanel = $derived<MaskSettings>(
    selectedMask ? { ...maskSettings, mode: selectedMask.mode, color: selectedMask.color } : maskSettings,
  );
  let shapePanel = $derived<ShapeSettings>(
    selectedShape
      ? {
          ...shapeSettings,
          // The highlighter color is shown in the highlightColor field of the toolbar
          ...(selectedShape.type === "highlight"
            ? { highlightColor: selectedShape.color }
            : { color: selectedShape.color }),
          thickness: selectedShape.thickness,
          whiteStroke: selectedShape.whiteStroke,
          dropShadow: selectedShape.dropShadow,
        }
      : shapeSettings,
  );
  let textPanel = $derived<TextSettings>(selectedText ?? textSettings);
  let stepPanel = $derived<StepSettings>(selectedStep ?? stepSettings);

  // While the same attribute of the same annotation keeps changing, as with dragging the color picker, Undo is pushed only the first time.
  // Holds "which attribute of which annotation", and is cleared on a different attribute / annotation, a different edit (pushUndo), Undo / Redo,
  // or when the picker is closed (change). Not read from the template, so not $state
  let styleEditKey: string | null = null;

  function endStyleEdit() {
    styleEditKey = null;
  }

  /**
   * Rewrite an attribute of the selected annotation. Does nothing if the value does not change (does not push an empty step onto Undo).
   * `write` replaces the whole array (the same form as each overlay's onXxxChange)
   */
  function restyle<T extends { id: string }>(
    kind: SelectionKind,
    target: T,
    patch: Partial<T>,
    write: (updated: T) => void,
    continuous: boolean,
  ) {
    const changed = (Object.keys(patch) as (keyof T)[]).some((k) => target[k] !== patch[k]);
    if (!changed) return;
    const key = `${kind}:${target.id}:${Object.keys(patch).join(",")}`;
    if (styleEditKey !== key) {
      recordEdit(editHistory, captureSnapshot());
    }
    write({ ...target, ...patch });
    styleEditKey = continuous ? key : null;
    nudgeRun = null;
  }

  /**
   * Duplicate the selected annotation shifted down-right and select the copy (⌘D / Ctrl+D, CYBERNEURA-DEV-1321).
   * On Retina captures the offset is multiplied by annotationScale (to keep the visual distance the same). A step is appended and
   * gets the next number. Does nothing if nothing is selected
   */
  function duplicateSelection() {
    const d = DUPLICATE_OFFSET * annotationScale;
    const id = crypto.randomUUID();
    if (selectedArrow) {
      pushUndo();
      arrows = [...arrows, offsetArrowCopy(selectedArrow, d, d, id)];
      arrowSelectedId = id;
    } else if (selectedStroke) {
      pushUndo();
      strokes = [...strokes, offsetStrokeCopy(selectedStroke, d, d, id)];
      strokeSelectedId = id;
    } else if (selectedShape) {
      pushUndo();
      shapes = [...shapes, offsetCopy(selectedShape, d, d, id)];
      shapeSelectedId = id;
    } else if (selectedMask) {
      pushUndo();
      masks = [...masks, offsetCopy(selectedMask, d, d, id)];
      maskSelectedId = id;
    } else if (selectedText) {
      pushUndo();
      textAnnotations = [...textAnnotations, offsetCopy(selectedText, d, d, id)];
      textSelectedId = id;
    } else if (selectedStep) {
      pushUndo();
      steps = stepsWithDuplicate(steps, selectedStep, d, d, id);
      stepSelectedId = id;
    } else if (selectedMagnifier) {
      pushUndo();
      magnifiers = [...magnifiers, offsetMagnifierCopy(selectedMagnifier, d, d, id)];
      magnifierSelectedId = id;
    }
  }

  // Arrow-key moves in a row are one Undo step (src/lib/nudge.ts). Dropped by any other edit. Not read from the template, so not $state
  let nudgeRun: NudgeRun | null = null;
  /** A pointer button is down. A drag computes the position from where it started, so a move in between would be lost */
  let pointerHeld = false;

  /**
   * Move the selected annotation by (dx, dy) image px (arrow keys, CYBERNEURA-DEV-1661). The same movement as a drag:
   * a magnifier moves only its lens, everything else as a whole. Returns false if nothing is selected
   */
  function nudgeSelection(dx: number, dy: number, key: string): boolean {
    const sel = selectedArrow ?? selectedStroke ?? selectedShape ?? selectedMask ?? selectedText ?? selectedStep ?? selectedMagnifier;
    if (!sel) return false;
    const target = `${selectionKind}:${sel.id}`;
    const now = performance.now();
    // pushUndo drops the run, so the new one is set after it
    if (!continuesNudge(nudgeRun, target, now)) pushUndo();
    nudgeRun = nudgePressed(nudgeRun, target, key, now);

    const replace = <T extends { id: string }>(items: T[], moved: T): T[] => items.map((i) => (i.id === moved.id ? moved : i));
    if (selectedArrow) arrows = replace(arrows, offsetArrowCopy(selectedArrow, dx, dy, sel.id));
    else if (selectedStroke) strokes = replace(strokes, offsetStrokeCopy(selectedStroke, dx, dy, sel.id));
    else if (selectedShape) shapes = replace(shapes, offsetCopy(selectedShape, dx, dy, sel.id));
    else if (selectedMask) masks = replace(masks, offsetCopy(selectedMask, dx, dy, sel.id));
    else if (selectedText) textAnnotations = replace(textAnnotations, offsetCopy(selectedText, dx, dy, sel.id));
    else if (selectedStep) steps = replace(steps, offsetCopy(selectedStep, dx, dy, sel.id));
    else if (selectedMagnifier) {
      magnifiers = replace(magnifiers, { ...selectedMagnifier, tx: selectedMagnifier.tx + dx, ty: selectedMagnifier.ty + dy });
    }
    return true;
  }

  /** Whether the arrow keys may move the selection now. The sidebar and the chat keep their own arrow keys while they have focus */
  function canNudge(target: HTMLElement | null): boolean {
    return (
      imageUrl != null && !videoMode && !isCapturing && !isRecording && !pointerHeld &&
      !cropToolActive && !ocrSelectionActive && !textEditingId &&
      !target?.closest?.("[data-thumbnail-sidebar], [data-sidebar-menu], [data-chat-pane]")
    );
  }

  function updateArrowSetting<K extends keyof ArrowSettings>(key: K, value: ArrowSettings[K], continuous = false) {
    const stroke = selectedStroke;
    if (stroke) {
      // A stroke has no head (the shape buttons are not shown for the pen)
      if (key === "head") return;
      restyle("stroke", stroke, { [key]: value } as Partial<Stroke>, (u) => (strokes = strokes.map((st) => (st.id === u.id ? u : st))), continuous);
      return;
    }
    const sel = selectedArrow;
    if (!sel) {
      arrowSettings[key] = value;
      return;
    }
    restyle("arrow", sel, { [key]: value } as Partial<Arrow>, (u) => (arrows = arrows.map((a) => (a.id === u.id ? u : a))), continuous);
  }

  function updateMaskSetting<K extends keyof MaskSettings>(key: K, value: MaskSettings[K], continuous = false) {
    const sel = selectedMask;
    // A mask only holds its mode and fill color (the blur radius and mosaic granularity use the Preferences values for all)
    if (!sel || (key !== "mode" && key !== "color")) {
      maskSettings[key] = value;
      return;
    }
    restyle("mask", sel, { [key]: value } as Partial<MaskRect>, (u) => (masks = masks.map((m) => (m.id === u.id ? u : m))), continuous);
  }

  function updateShapeSetting<K extends keyof ShapeSettings>(key: K, value: ShapeSettings[K], continuous = false) {
    const sel = selectedShape;
    // Spotlight darkness is one value for all spotlights, so it changes the setting even while something is selected
    if (!sel || key === "type" || key === "spotlightDarkness") {
      shapeSettings[key] = value;
      return;
    }
    // The highlighter color comes from the highlightColor field, the frame color from the color field. Both go into the shape's color.
    // Fields that do not fit the type (the frame color while a highlighter is selected, etc.) are not shown in the toolbar, but reject them just in case
    if (key === "color" && sel.type === "highlight") return;
    if (key === "highlightColor" && sel.type !== "highlight") return;
    const field = key === "highlightColor" ? "color" : key;
    restyle("shape", sel, { [field]: value } as Partial<Shape>, (u) => (shapes = shapes.map((sh) => (sh.id === u.id ? u : sh))), continuous);
  }

  /** Toolbar button. Turning it on leaves the current tool, so that the settings row shows the border's color */
  function toggleImageBorder() {
    if (!imageBase64) return;
    // Also commits text being typed, which is its own Undo step
    if (!imageBorder) deactivateAllTools();
    pushUndo();
    imageBorder = imageBorder ? null : { color: imageBorderColor };
  }

  /** The color of the current border, kept for the next one. One Undo step while the picker is dragged (like restyle) */
  function updateImageBorderColor(color: string) {
    imageBorderColor = color;
    if (!imageBorder || imageBorder.color === color) return;
    const key = "border:color";
    if (styleEditKey !== key) recordEdit(editHistory, captureSnapshot());
    imageBorder = { color };
    styleEditKey = key;
    nudgeRun = null;
  }

  /** Apply a snapshot popped by Undo / Redo to the screen */
  function applySnapshot(entry: EditSnapshot) {
    arrows = entry.arrows;
    strokes = entry.strokes;
    masks = entry.masks;
    shapes = entry.shapes;
    textAnnotations = entry.texts;
    steps = entry.steps;
    magnifiers = entry.magnifiers;
    imageBorder = entry.border;
    if (entry.image !== imageBase64) {
      imageBase64 = entry.image;
      imageUrl = entry.image ? `data:image/png;base64,${entry.image}` : null;
      naturalWidth = entry.width;
      naturalHeight = entry.height;
      // The base image is replaced by a different one, so the frame and snap lines made in the old image's coordinates cannot be carried over
      // (Cmd+Z / Cmd+Shift+Z go through even while the crop tool is shown, so without closing it the frame would stick out of the image)
      if (cropToolActive) cancelCrop();
      bumpImageRevision();
      // Whether to write back to the file is decided by comparing with fileState (the state last written to the file).
      // If it was written back after cropping, undo makes them differ; if not, it goes back and they match
    }
  }

  /**
   * Signature of the annotation contents. Used to tell whether an edit not pushed onto Undo (`updateActiveAttribute`, which changes
   * e.g. the color of the text being typed from the toolbar) came in after an Undo / Redo.
   * The base image is not included (the image only changes by cropping, which always goes through pushUndo)
   */
  function annotationSignature(): string {
    return JSON.stringify([arrows, strokes, masks, shapes, textAnnotations, steps, magnifiers, imageBorder]);
  }

  function undo() {
    styleEditKey = null;
    nudgeRun = null;
    dropStaleRedo(editHistory, annotationSignature());
    const entry = stepUndo(editHistory, captureSnapshot);
    if (!entry) return;
    applySnapshot(entry);
    markApplied(editHistory, annotationSignature());
  }

  function redo() {
    styleEditKey = null;
    nudgeRun = null;
    dropStaleRedo(editHistory, annotationSignature());
    const entry = stepRedo(editHistory, captureSnapshot);
    if (!entry) return;
    applySnapshot(entry);
    markApplied(editHistory, annotationSignature());
  }

  // Image element reference for composite rendering
  let imgEl = $state<HTMLImageElement | null>(null);

  // Natural image dimensions and display scale
  let naturalWidth = $state(0);
  let naturalHeight = $state(0);
  let viewportEl = $state<HTMLDivElement | null>(null);
  let viewportWidth = $state(0);
  let viewportHeight = $state(0);

  let noToolActive = $derived(
    !arrowToolActive && !penToolActive && !maskToolActive && !shapeToolActive && !textToolActive &&
    !stepToolActive && !magnifierToolActive && !ocrSelectionActive && !cropToolActive
  );

  // Whether something is drawn on the base image (the border counts): the export has to be rendered then
  let hasAnnotations = $derived(
    arrows.length > 0 || strokes.length > 0 || masks.length > 0 || shapes.length > 0 || textAnnotations.length > 0 ||
    steps.length > 0 || magnifiers.length > 0 || imageBorder !== null
  );

  // Wait until the displayed <img> holds the current imageBase64.
  // The DOM update for the src replacement happens on the next frame, and decoding after that is also asynchronous, so
  // reading the <img> without waiting would grab the previous image
  async function waitForImageDecode() {
    await tick();
    try {
      await imgEl?.decode();
    } catch {
      // On decode failure, continue without waiting (the next render catches up)
    }
  }

  // The mosaic samples from the <img>, so after replacing the image,
  // bump the revision once decoding finishes to make MaskOverlay resample
  async function bumpImageRevision() {
    // The snap lines are in the old image's coordinate system, so discard them as soon as the replacement is decided. The revision is updated
    // after decoding finishes, but making this wait would leave a gap where snapping uses "new dimensions + old image's lines".
    //
    // **Invalidate the cache generation synchronously too.** imageRevision is updated after waiting for
    // the decode, so if the crop tool is reopened during this await,
    // "cropSnapLinesRevision === imageRevision (both old generation)" holds, and
    // detectCropSnapLines returns early with nothing. Even if the revision goes up afterwards,
    // detection is not rescheduled, so snapping silently stays broken
    cropSnapLines = null;
    cropSnapLinesRevision = -1;
    await waitForImageDecode();
    // Replacing the image with the same data URL (e.g. reopening the image that is already shown) does
    // not fire the <img> load event, so the dimensions reset by applyScreenshotResult would stay 0
    if (naturalWidth === 0 || naturalHeight === 0) onImageLoad();
    imageRevision++;
  }

  // Coarse map of the image's brightness that decides how the highlighter is composited (multiply or semi-transparent) (src/lib/highlight.ts).
  // The screen (ShapeOverlay) gets one made from the displayed <img>, and the export (renderComposite)
  // makes one with the same function from the image it loaded itself. The source pixels and the shrinking are the same, so the answers match
  let lumaMap = $state.raw<LumaMap | null>(null);

  function buildLumaMap(source: HTMLImageElement): LumaMap | null {
    const imageWidth = source.naturalWidth;
    const imageHeight = source.naturalHeight;
    if (imageWidth <= 0 || imageHeight <= 0) return null;
    const { width, height } = lumaMapSize(imageWidth, imageHeight);
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) return null;
    ctx.drawImage(source, 0, 0, width, height);
    return lumaMapFromRgba(ctx.getImageData(0, 0, width, height).data, width, height, imageWidth, imageHeight);
  }

  // imageRevision advances after decoding finishes, so at that point the <img> can draw the new image.
  // Not built while there is no highlighter (no need to shrink and read the whole image on every capture)
  let hasHighlight = $derived(shapes.some((s) => s.type === "highlight"));
  let highlightToolActive = $derived(shapeToolActive && shapeSettings.type === "highlight");
  $effect(() => {
    imageRevision;
    if (!imgEl || !imageUrl || !(hasHighlight || highlightToolActive)) {
      lumaMap = null;
      return;
    }
    lumaMap = untrack(() => buildLumaMap(imgEl!));
  });

  // CSS scale of the natural-size wrapper. Without a view zoom it fits the viewport (never above
  // 100%); with one (CYBERNEURA-DEV-1542) it is that scale and the viewport scrolls. The overlays
  // get this as `scale`, so drawing and hit testing follow; the export never reads it
  let fitDisplayScale = $derived(fitScale(naturalWidth, naturalHeight, viewportWidth, viewportHeight));
  // null = fit the window (the default, and what every new image starts with)
  let viewZoom = $state<number | null>(null);
  let displayScale = $derived(viewZoom ?? fitDisplayScale);
  let viewZoomLabel = $derived(zoomLabel(displayScale));
  // The element laid out at the scaled size (the scroll content); the image point under the
  // pointer is measured against it
  let canvasEl = $state<HTMLDivElement | null>(null);
  // Space held while zoomed: the next drag scrolls the view instead of reaching the tools
  let panArmed = $state(false);
  let panning = $state(false);
  // The scrolling layout only while a zoomed still image is shown (the recording / video views
  // share the viewport and stay centered)
  let zoomedLayout = $derived(viewZoom !== null && imageUrl != null && !videoMode && !isRecording);

  // Controls that Space operates themselves (checkbox / radio / select); text entry is checked
  // separately. Buttons are not here: Space pans even when a toolbar button still has focus
  function spaceOperates(target: HTMLElement | null): boolean {
    const tag = target?.tagName;
    if (tag === "SELECT") return true;
    if (tag !== "INPUT") return false;
    const type = (target as HTMLInputElement).type;
    return type === "checkbox" || type === "radio";
  }

  function canZoomView(): boolean {
    return imageUrl != null && !videoMode && !isRecording && !isCapturing;
  }

  /**
   * Set the view zoom (null = fit). `anchor` is a screen point whose image pixel stays under it —
   * the pointer for the wheel, the middle of the viewport for keys and buttons.
   */
  async function setViewZoom(next: number | null, anchor?: { x: number; y: number }) {
    const before = displayScale;
    const target = next === null ? null : clampZoom(next, fitDisplayScale);
    const after = target ?? fitDisplayScale;
    if (target === viewZoom && after === before) return;
    let imageX = 0;
    let imageY = 0;
    let at = anchor;
    if (canvasEl && viewportEl && target !== null) {
      const view = viewportEl.getBoundingClientRect();
      at ??= { x: view.left + view.width / 2, y: view.top + view.height / 2 };
      const rect = canvasEl.getBoundingClientRect();
      imageX = (at.x - rect.left) / before;
      imageY = (at.y - rect.top) / before;
    }
    viewZoom = target;
    if (target === null) panArmed = false;
    if (!canvasEl || !viewportEl || target === null || !at) return;
    // The scroll range only exists once the new size is laid out
    await tick();
    if (!canvasEl || !viewportEl || viewZoom !== target) return;
    const rect = canvasEl.getBoundingClientRect();
    viewportEl.scrollLeft += anchorScrollDelta(rect.left, imageX, target, at.x);
    viewportEl.scrollTop += anchorScrollDelta(rect.top, imageY, target, at.y);
  }

  function applyZoomAction(action: ZoomAction) {
    if (!canZoomView()) return;
    if (action === "fit") void setViewZoom(null);
    else if (action === "actual") void setViewZoom(1);
    else {
      const next = stepZoom(displayScale, action, fitDisplayScale);
      // At either end: leave the view as it is (a fitted view must stay fitted, not become a
      // fixed scale of the same size that no longer follows the window)
      if (Math.abs(next - displayScale) < 1e-9) return;
      void setViewZoom(next);
    }
  }

  function onImageLoad() {
    if (imgEl) {
      naturalWidth = imgEl.naturalWidth;
      naturalHeight = imgEl.naturalHeight;
    }
  }

  /**
   * Measures the "actual size available for the image", the denominator of displayScale.
   *
   * **clientWidth/Height include padding** (padding-box dimensions), so using them as is
   * estimates 40px more available space for the viewport's `p-5`. The image is then enlarged to
   * overflow the **content box** by 40px, and flex centering gets a negative margin. With an implementation that pushes
   * the negative margin to the start side, this becomes an asymmetric shift: "a 20px margin remains on the left, but the right overflows by 20px and is cut
   * by `overflow-hidden`". Measuring the content box keeps the margin from going negative, so
   * whatever the implementation does with negative margins, it fits in a symmetric 20px on both sides.
   *
   * **Whether it surfaces depends on the display scale**, so before the fix it looked like it happened "sometimes":
   * - On Retina (scale_factor 2), `naturalWidth` is twice the logical px, so
   *   `displayScale` ends up around 0.5 and does not hit the `Math.min(..., 1)` cap.
   *   The 40px overestimate takes full effect, so it **always** overflows.
   * - On a 1x display, when it opens at the desired size the ratio exceeds 1 and is rounded
   *   to the cap of 1 and absorbed. It overflows when `resize_window_for_image` has
   *   clamped it to the work area with `.min(max_w/max_h)` (= when the image is larger than the screen).
   */
  function updateViewportSize() {
    if (!viewportEl) return;
    const style = getComputedStyle(viewportEl);
    const paddingX = parseFloat(style.paddingLeft) + parseFloat(style.paddingRight);
    const paddingY = parseFloat(style.paddingTop) + parseFloat(style.paddingBottom);
    viewportWidth = Math.max(0, viewportEl.clientWidth - paddingX);
    viewportHeight = Math.max(0, viewportEl.clientHeight - paddingY);
  }

  onMount(() => {
    // Check whether system ffmpeg is available (decides whether video export is possible)
    void checkFfmpeg();

    loadConfig()
      .then((config) => {
        applyPreferences(config);
        applyToolSettings(config);
        configLoaded = true;
      })
      .catch((e) => {
        console.error("Failed to read the config file:", e);
        toast.error("Could not read the config file", { description: String(e), duration: 15000 });
      });
    // Apply changes made in the Preferences window immediately
    const unlistenConfig = onConfigChange(async (key) => {
      // When the save location changes, the thumbnail browser's list changes too
      if (key === "save_directory") sidebarRefresh++;
      if (!PREFERENCE_KEYS.includes(key)) return;
      try {
        applyPreferences(await loadConfig());
      } catch (e) {
        console.error("Failed to read the config file:", e);
      }
    });
    window.addEventListener("beforeunload", flushConfig);

    // Do not auto-capture at startup (direct capture is done with --capture / do-capture)
    updateViewportSize();

    const resizeObserver = new ResizeObserver(() => updateViewportSize());
    if (viewportEl) resizeObserver.observe(viewportEl);

    // When the app is reactivated, flash the capture button to make it stand out
    const unlisten = listen("reactivate", () => {
      highlightCapture = true;
      // Fallback for environments where animationend does not fire (prefers-reduced-motion etc.)
      setTimeout(() => { highlightCapture = false; }, 1500);
    });

    // When relaunched with the --capture flag / when capturing from the menu bar menu:
    // capture directly without flashing. The payload is the command name to run (with or without timer).
    // Unknown values fall back to a normal capture (do not pass an arbitrary command name to invoke)
    const unlistenDoCapture = listen<string | null>("do-capture", (event) => {
      if (isCapturing) return;
      captureScreen(event.payload === "take_screenshot_timer" ? "take_screenshot_timer" : undefined);
    });

    // "New Image from Clipboard" in the menu (the macOS File menu / the menu-bar resident menu).
    // Rust only sends it after the frontend has painted, so it is not something frontend-ready holds
    const unlistenNewFromClipboard = listen("new-image-from-clipboard", () => {
      newImageFromClipboard();
    });

    // The menu bar's Record (menu_bar.rs start_recording): write back, then open the selector.
    // payload = the timer's seconds, or null. Anything else is treated as no timer
    const unlistenStartRecording = listen<number | null>("start-recording", (event) => {
      const delay = event.payload;
      captureVideo(typeof delay === "number" && Number.isInteger(delay) && delay > 0 ? delay : null);
    });

    // The window is about to close or the app to end (leave.rs): write the image back, then answer
    const unlistenLeave = listen<LeaveRequest>("leave-requested", (event) => {
      void saveBeforeLeaving(event.payload);
    });

    // Recording started after the area selection finished: start the in-app timer
    const unlistenRecStart = listen("recording-started", async () => {
      const start = performance.now();
      // Annotations can still change while the region is selected (a redaction finishing, an edit
      // during the countdown). The recording view below unmounts the overlays and stopping clears
      // them, so write back once more while the image is still shown (CYBERNEURA-DEV-1589;
      // nothing is written when the file is already current). If that fails, stop the recording
      // rather than lose the annotations
      // isCapturing keeps the toolbar from starting another capture / recording meanwhile (a second
      // region selection would replace this recording) while the image and its overlays stay shown
      isCapturing = true;
      try {
        if (!(await writeBackUntilSettled("The image kept changing; the recording was stopped"))) {
          try {
            await invoke("stop_video_recording");
          } catch (e) {
            console.error("Failed to stop the recording:", e);
          }
          notify("Flashcap", "Recording stopped: the current image could not be saved");
          return;
        }
      } finally {
        isCapturing = false;
      }
      isRecording = true;
      recordElapsedMs = performance.now() - start;
      stopRecordTimer();
      recordTimer = setInterval(() => {
        recordElapsedMs = performance.now() - start;
      }, 100);
    });

    // When opened via file association or a Dock drop
    const unlistenOpenFile = listen<string[]>("open-file", (event) => {
      if (event.payload.length > 0) {
        loadImageFile(event.payload[0]);
      }
    });

    // Ready notification to the backend. Events that would be dropped on a cold start (WebView not loaded)
    // are held by the backend until frontend-ready, so this is sent exactly once, after **all** the listeners
    // for held work (do-capture / open-file / reactivate) have been registered.
    // Sending after waiting only for do-capture's registration gives no guarantee that open-file is registered in time.
    // **If you add an event to be held, add it to this array too.**
    //
    // allSettled is used so that when one listen fails, frontend-ready is not
    // skipped altogether. With all, a single reject would strand even the capture reservation
    // along with it, and a cold start would do nothing.
    //
    // Conversely, with allSettled the work held for the failed side is "consumed with nowhere to deliver it".
    // Still, the damage is smaller than with all, so it is accepted (with all both are lost). listen rejects
    // only when IPC itself is broken, and in that state the emit below does not arrive either
    // reactivate is not held, but on a cold start via flashcap://capture (Windows)
    // it arrives right after frontend-ready, so send only after its registration.
    // leave-requested is not held either: Rust takes frontend-ready to mean that this page answers it
    Promise.allSettled([unlistenDoCapture, unlistenOpenFile, unlisten, unlistenLeave]).then(() => {
      emit("frontend-ready");
    });

    // File drop onto the window
    const unlistenDragDrop = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "drop" && event.payload.paths.length > 0) {
        const path = event.payload.paths[0];
        // A sidebar thumbnail was dropped onto our own window: like a click,
        // write back the current image before opening (a plain loadImageFile would lose the annotations)
        if (path === sidebarDragPath) {
          sidebarDragPath = null;
          openFromSidebar(path);
          return;
        }
        const ext = path.split(".").pop()?.toLowerCase() ?? "";
        if (SUPPORTED_IMAGE_EXTENSIONS.includes(ext)) {
          loadImageFile(path);
        }
      }
    });

    function handleKeydown(e: KeyboardEvent) {
      if (e.metaKey) nudgeRun = nudgeHeldLost(nudgeRun);
      const historyAction = historyActionForKey(
        { key: e.key, mod: isModKey(e), shift: e.shiftKey, alt: e.altKey },
        isWindows,
      );
      const zoomAction = canZoomView()
        ? zoomActionForKey({ key: e.key, mod: isModKey(e), alt: e.altKey })
        : null;
      // Space while zoomed arms panning (Space + drag). Not while typing; and it is swallowed, so
      // a focused toolbar button is not pressed by it (Enter still presses it)
      if (
        e.key === " " &&
        viewZoom !== null &&
        canZoomView() &&
        !isModKey(e) &&
        !e.altKey &&
        !e.isComposing &&
        !isTextEntryTarget(e.target as HTMLElement | null) &&
        !spaceOperates(e.target as HTMLElement | null) &&
        !(e.target as HTMLElement | null)?.closest?.("[data-thumbnail-sidebar]")
      ) {
        e.preventDefault();
        panArmed = true;
        return;
      }
      if (e.key === "Escape") {
        // Already handled (the sidebar's context menu closes on Escape)
        if (e.defaultPrevented) return;
        e.preventDefault();
        if (isRecording) {
          // Esc while recording stops it (do not close the app and orphan the recording process)
          stopRecording();
          return;
        }
        if (ocrSelectionActive) {
          ocrSelectionActive = false;
          return;
        }
        if (cropToolActive) {
          cancelCrop();
          return;
        }
        getCurrentWindow().close();
      } else if (e.key === "Enter" && cropToolActive) {
        e.preventDefault();
        applyCrop();
      } else if (zoomAction) {
        // ⌘+ / ⌘- / ⌘0 / ⌘1 (Ctrl on Windows): the view zoom. All need the modifier, so they do
        // not collide with the one-letter tool keys or with typing
        e.preventDefault();
        applyZoomAction(zoomAction);
      // With Shift held, e.key on Windows is uppercase ("C"). Compare after lowercasing
      } else if (isModKey(e) && e.shiftKey && e.key.toLowerCase() === "c") {
        e.preventDefault();
        copyImage();
      } else if (isModKey(e) && e.shiftKey && !e.altKey && e.key.toLowerCase() === "p") {
        // ⌘⇧P / Ctrl+Shift+P: Pin to Screen (CYBERNEURA-DEV-1483)
        e.preventDefault();
        if (imageUrl != null && !videoMode && !isCapturing && !isRecording) void pinToScreen();
      } else if (isModKey(e) && e.key === "v") {
        const tag = (e.target as HTMLElement)?.tagName;
        const isEditable = (e.target as HTMLElement)?.isContentEditable;
        if (tag === "INPUT" || tag === "TEXTAREA" || isEditable) return;
        e.preventDefault();
        pasteImage();
      } else if (isModKey(e) && e.key === "c") {
        e.preventDefault();
        copyPath();
      } else if (isDuplicateKey(e, e.target as HTMLElement | null, isWindows)) {
        // ⌘D / Ctrl+D: duplicate the selected annotation shifted down-right. isDuplicateKey rejects it while typing etc.
        e.preventDefault();
        if (imageUrl != null && !videoMode && !isCapturing && !isRecording) duplicateSelection();
      } else if (isModKey(e) && e.key === "s") {
        e.preventDefault();
        saveImage();
      } else if (historyAction) {
        // While in a text-entry field, leave it to the field's own Undo / Redo (WebView / the macOS Edit menu).
        // Intercepting here would make ⌘Z, meant to undo a typo, remove an annotation
        if (isTextEntryTarget(e.target as HTMLElement | null)) return;
        e.preventDefault();
        if (historyAction === "undo") undo();
        else redo();
      } else if (isWindows && isModKey(e) && e.key === ",") {
        // On macOS, Preferences... (⌘,) in the app menu handles it. Windows has
        // no app menu (set_app_menu in lib.rs), so open it here
        e.preventDefault();
        invoke("open_preferences").catch((err) => console.error("Failed to open Preferences:", err));
      } else if (isNudgeKeyName(e.key)) {
        // Arrow keys move the selected annotation by 1 px, 10 px with Shift. With nothing selected they are left alone
        // (they scroll a zoomed view)
        const target = e.target as HTMLElement | null;
        const move = canNudge(target) ? nudgeForKey(e, target, annotationScale) : null;
        if (move && nudgeSelection(move.dx, move.dy, e.key)) e.preventDefault();
      } else {
        // A single letter with no modifier switches the tool (A / R / E / H / N / T / M / C).
        // toolForKey rejects it in input fields, during IME composition, while capturing, etc. (src/lib/toolShortcuts.ts)
        const tool = toolForKey(e, e.target as HTMLElement | null, {
          hasImage: imageUrl != null && !videoMode,
          busy: isCapturing || isRecording,
        });
        if (tool) {
          e.preventDefault();
          toggleToolByShortcut(tool);
        }
      }
    }
    window.addEventListener("keydown", handleKeydown);

    // --- View zoom: Space + drag pans, ⌘ / Ctrl + wheel and pinch zoom at the pointer ---
    function handleKeyup(e: KeyboardEvent) {
      // The pause that splits Undo steps counts from the release
      nudgeRun = nudgeReleased(nudgeRun, e.key, performance.now());
      if (e.key !== " " || !panArmed) return;
      // The click of a focused button fires on keyup
      e.preventDefault();
      panArmed = false;
    }
    // Any press is another operation, so the arrow-key moves after it are a separate Undo step
    function handleAnyPress() {
      pointerHeld = true;
      nudgeRun = null;
    }
    function handleAnyRelease() {
      pointerHeld = false;
    }
    function handleBlur() {
      pointerHeld = false;
      nudgeRun = nudgeHeldLost(nudgeRun);
    }
    function disarmPan() {
      panArmed = false;
      // A drag whose release never arrives (the window lost focus mid-drag) must not turn the
      // next press on an annotation into a pan
      pan = null;
      panning = false;
    }
    // The overlays cancel mousedown, so a press on the image does not take the focus by itself. Without this, keys pressed
    // after selecting an annotation would still go to the sidebar thumbnail, the toolbar field or the chat used before it
    function releaseFocus(e: Event) {
      const active = document.activeElement;
      if (!(active instanceof HTMLElement) || active === document.body) return;
      if (e.currentTarget instanceof Node && e.currentTarget.contains(active)) return;
      active.blur();
    }
    let pan: { id: number; x: number; y: number; left: number; top: number } | null = null;
    // Capture phase: the press must not reach the overlays (Svelte delegates their handlers to
    // the root, which this stops before)
    function handlePanPress(e: Event) {
      if (!panArmed && !pan) return;
      e.stopPropagation();
      e.preventDefault();
      if (!(e instanceof PointerEvent) || e.type !== "pointerdown" || e.button !== 0 || !viewportEl) return;
      pan = { id: e.pointerId, x: e.clientX, y: e.clientY, left: viewportEl.scrollLeft, top: viewportEl.scrollTop };
      panning = true;
      viewportEl.setPointerCapture(e.pointerId);
    }
    function handlePanMove(e: PointerEvent) {
      if (!pan || e.pointerId !== pan.id || !viewportEl) return;
      viewportEl.scrollLeft = pan.left - (e.clientX - pan.x);
      viewportEl.scrollTop = pan.top - (e.clientY - pan.y);
    }
    function handlePanEnd(e: PointerEvent) {
      if (!pan || e.pointerId !== pan.id) return;
      pan = null;
      panning = false;
    }
    function handlePanLost() {
      pan = null;
      panning = false;
    }
    function handleZoomWheel(e: WheelEvent) {
      // A pinch on a trackpad arrives as a wheel event with ctrlKey in Chromium-based WebViews
      if (!(e.ctrlKey || e.metaKey) || !canZoomView()) return;
      e.preventDefault();
      // Lines / pages (a mouse wheel on some systems) to roughly pixels
      const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 100 : 1;
      void setViewZoom(wheelZoom(displayScale, e.deltaY * unit, fitDisplayScale), { x: e.clientX, y: e.clientY });
    }
    // WKWebView reports a pinch as gesture events with a cumulative scale instead
    let gestureBase = 1;
    function handleGestureStart(e: Event) {
      if (!canZoomView()) return;
      e.preventDefault();
      gestureBase = displayScale;
    }
    function handleGestureChange(e: Event) {
      if (!canZoomView()) return;
      e.preventDefault();
      const g = e as Event & { scale?: number; clientX?: number; clientY?: number };
      if (typeof g.scale !== "number" || !(g.scale > 0)) return;
      const anchor =
        typeof g.clientX === "number" && typeof g.clientY === "number" ? { x: g.clientX, y: g.clientY } : undefined;
      void setViewZoom(gestureBase * g.scale, anchor);
    }
    const zoomTarget = viewportEl;
    window.addEventListener("keyup", handleKeyup);
    window.addEventListener("blur", disarmPan);
    window.addEventListener("blur", handleBlur);
    window.addEventListener("pointerdown", handleAnyPress, { capture: true });
    window.addEventListener("pointerup", handleAnyRelease, { capture: true });
    window.addEventListener("pointercancel", handleAnyRelease, { capture: true });
    zoomTarget?.addEventListener("pointerdown", releaseFocus, { capture: true });
    zoomTarget?.addEventListener("pointerdown", handlePanPress, { capture: true });
    zoomTarget?.addEventListener("mousedown", handlePanPress, { capture: true });
    zoomTarget?.addEventListener("pointermove", handlePanMove);
    zoomTarget?.addEventListener("pointerup", handlePanEnd);
    zoomTarget?.addEventListener("pointercancel", handlePanEnd);
    zoomTarget?.addEventListener("lostpointercapture", handlePanLost);
    zoomTarget?.addEventListener("wheel", handleZoomWheel, { passive: false });
    zoomTarget?.addEventListener("gesturestart", handleGestureStart);
    zoomTarget?.addEventListener("gesturechange", handleGestureChange);
    return () => {
      window.removeEventListener("keydown", handleKeydown);
      window.removeEventListener("keyup", handleKeyup);
      window.removeEventListener("blur", disarmPan);
      window.removeEventListener("blur", handleBlur);
      window.removeEventListener("pointerdown", handleAnyPress, { capture: true });
      window.removeEventListener("pointerup", handleAnyRelease, { capture: true });
      window.removeEventListener("pointercancel", handleAnyRelease, { capture: true });
      zoomTarget?.removeEventListener("pointerdown", releaseFocus, { capture: true });
      zoomTarget?.removeEventListener("pointerdown", handlePanPress, { capture: true });
      zoomTarget?.removeEventListener("mousedown", handlePanPress, { capture: true });
      zoomTarget?.removeEventListener("pointermove", handlePanMove);
      zoomTarget?.removeEventListener("pointerup", handlePanEnd);
      zoomTarget?.removeEventListener("pointercancel", handlePanEnd);
      zoomTarget?.removeEventListener("lostpointercapture", handlePanLost);
      zoomTarget?.removeEventListener("wheel", handleZoomWheel);
      zoomTarget?.removeEventListener("gesturestart", handleGestureStart);
      zoomTarget?.removeEventListener("gesturechange", handleGestureChange);
      window.removeEventListener("beforeunload", flushConfig);
      unlistenConfig.then((fn) => fn());
      unlisten.then((fn) => fn());
      unlistenDoCapture.then((fn) => fn());
      unlistenRecStart.then((fn) => fn());
      unlistenNewFromClipboard.then((fn) => fn());
      unlistenStartRecording.then((fn) => fn());
      unlistenLeave.then((fn) => fn());
      unlistenOpenFile.then((fn) => fn());
      unlistenDragDrop.then((fn) => fn());
      stopRecordTimer();
      resizeObserver.disconnect();
    };
  });

  // Restore the tool settings from the config file. It can be hand-edited, so only pick values of the right type
  function applyToolSettings(config: ConfigValues) {
    const pick = <T,>(source: Record<string, unknown>, key: string, fallback: T): T =>
      typeof source[key] === typeof fallback ? (source[key] as T) : fallback;

    const arrow = config[ARROW_SETTINGS_KEY];
    if (isRecord(arrow)) {
      arrowSettings.color = pick(arrow, "color", arrowSettings.color);
      arrowSettings.thickness = pick(arrow, "thickness", arrowSettings.thickness);
      arrowSettings.whiteStroke = pick(arrow, "whiteStroke", arrowSettings.whiteStroke);
      arrowSettings.dropShadow = pick(arrow, "dropShadow", arrowSettings.dropShadow);
      // Reject unknown shape values. Config files from before this item existed keep the head
      arrowSettings.head = parseArrowHead(arrow.head);
    }
    const mask = config[MASK_SETTINGS_KEY];
    if (isRecord(mask)) {
      maskSettings.mode = pick(mask, "mode", maskSettings.mode);
      maskSettings.color = pick(mask, "color", maskSettings.color);
    }
    const shape = config[SHAPE_SETTINGS_KEY];
    if (isRecord(shape)) {
      // typeof alone is not enough for the type (reject unknown strings). If missing, keep the current value
      if ("type" in shape) shapeSettings.type = parseShapeType(shape.type);
      shapeSettings.color = pick(shape, "color", shapeSettings.color);
      shapeSettings.highlightColor = pick(shape, "highlightColor", shapeSettings.highlightColor);
      // Check the darkness is within range (greater than 0 and at most 1). If missing, keep the current value
      if ("spotlightDarkness" in shape) shapeSettings.spotlightDarkness = parseSpotlightDarkness(shape.spotlightDarkness);
      shapeSettings.thickness = pick(shape, "thickness", shapeSettings.thickness);
      shapeSettings.whiteStroke = pick(shape, "whiteStroke", shapeSettings.whiteStroke);
      shapeSettings.dropShadow = pick(shape, "dropShadow", shapeSettings.dropShadow);
    }
    const text = config[TEXT_SETTINGS_KEY];
    if (isRecord(text)) {
      textSettings.fontSize = pick(text, "fontSize", textSettings.fontSize);
      textSettings.color = pick(text, "color", textSettings.color);
      textSettings.bold = pick(text, "bold", textSettings.bold);
      textSettings.italic = pick(text, "italic", textSettings.italic);
      textSettings.whiteStroke = pick(text, "whiteStroke", textSettings.whiteStroke);
      textSettings.dropShadow = pick(text, "dropShadow", textSettings.dropShadow);
      textSettings.background = pick(text, "background", textSettings.background);
      if ("backgroundColor" in text) textSettings.backgroundColor = parseTextBackgroundColor(text.backgroundColor);
    }
    const step = config[STEP_SETTINGS_KEY];
    if (isRecord(step)) {
      stepSettings.color = pick(step, "color", stepSettings.color);
      stepSettings.size = pick(step, "size", stepSettings.size);
      stepSettings.whiteStroke = pick(step, "whiteStroke", stepSettings.whiteStroke);
      stepSettings.dropShadow = pick(step, "dropShadow", stepSettings.dropShadow);
    }
    const magnifier = config[MAGNIFIER_SETTINGS_KEY];
    if (isRecord(magnifier)) {
      if ("zoom" in magnifier) magnifierSettings.zoom = parseMagnifierZoom(magnifier.zoom);
      if ("shape" in magnifier) magnifierSettings.shape = parseMagnifierShape(magnifier.shape);
      magnifierSettings.connector = pick(magnifier, "connector", magnifierSettings.connector);
    }
    cropSnapEnabled = pick(config, CROP_SNAP_KEY, cropSnapEnabled);
    sidebarVisible = pick(config, THUMBNAIL_SIDEBAR_KEY, sidebarVisible);
    sidebarPersisted = sidebarVisible;
    chatPaneVisible = pick(config, AI_CHAT_PANE_KEY, chatPaneVisible);
    chatPanePersisted = chatPaneVisible;
    initChatAgent(parseChatAgent(config[AI_CHAT_AGENT_KEY]));

    const border = config[IMAGE_BORDER_KEY];
    if (isRecord(border)) imageBorderColor = parseImageBorderColor(border.color) ?? imageBorderColor;

    for (const key of [ARROW_SETTINGS_KEY, MASK_SETTINGS_KEY, SHAPE_SETTINGS_KEY, TEXT_SETTINGS_KEY, STEP_SETTINGS_KEY, MAGNIFIER_SETTINGS_KEY, IMAGE_BORDER_KEY, CROP_SNAP_KEY, THUMBNAIL_SIDEBAR_KEY]) {
      rememberConfig(key, config[key]);
    }
  }

  // Tool settings are written to the config file (batched) whenever they change
  $effect(() => {
    const { color, thickness, whiteStroke, dropShadow, head } = arrowSettings;
    if (!configLoaded) return;
    setConfigDebounced(ARROW_SETTINGS_KEY, { color, thickness, whiteStroke, dropShadow, head });
  });

  $effect(() => {
    const { mode, color } = maskSettings;
    if (!configLoaded) return;
    setConfigDebounced(MASK_SETTINGS_KEY, { mode, color });
  });

  $effect(() => {
    const { type, color, highlightColor, spotlightDarkness, thickness, whiteStroke, dropShadow } = shapeSettings;
    if (!configLoaded) return;
    setConfigDebounced(SHAPE_SETTINGS_KEY, { type, color, highlightColor, spotlightDarkness, thickness, whiteStroke, dropShadow });
  });

  $effect(() => {
    const { fontSize, color, bold, italic, whiteStroke, dropShadow, background, backgroundColor } = textSettings;
    if (!configLoaded) return;
    setConfigDebounced(TEXT_SETTINGS_KEY, { fontSize, color, bold, italic, whiteStroke, dropShadow, background, backgroundColor });
  });

  $effect(() => {
    const { color, size, whiteStroke, dropShadow } = stepSettings;
    if (!configLoaded) return;
    setConfigDebounced(STEP_SETTINGS_KEY, { color, size, whiteStroke, dropShadow });
  });

  $effect(() => {
    const { zoom, shape, connector } = magnifierSettings;
    if (!configLoaded) return;
    setConfigDebounced(MAGNIFIER_SETTINGS_KEY, { zoom, shape, connector });
  });

  $effect(() => {
    const color = imageBorderColor;
    if (!configLoaded) return;
    setConfigDebounced(IMAGE_BORDER_KEY, { color });
  });

  $effect(() => {
    const enabled = cropSnapEnabled;
    if (!configLoaded) return;
    setConfigDebounced(CROP_SNAP_KEY, enabled);
  });

  // The sidebar visibility is written without debouncing. resize_window_for_image reads it from the config file
  // every time it loads an image, so pressing a thumbnail right after showing the sidebar would decide the width from the old value
  // (the side that opens the image waits for sidebarConfigWrite before loading)
  let sidebarConfigWrite: Promise<void> = Promise.resolve();
  // The value last successfully written to the config file, and the number of the last requested write
  let sidebarPersisted = false;
  let sidebarWriteSeq = 0;

  // The button cannot be pressed until the settings have been read (sidebarToggleReady). If it could, the chosen value
  // would not be saved and the first load would revert it to the saved value (same as the auto-copy button)
  function toggleSidebar() {
    if (!configLoaded) return;
    const visible = !sidebarVisible;
    sidebarVisible = visible;
    const seq = ++sidebarWriteSeq;
    // Writes run in order. If a write fails and it was the last requested write, revert the display
    // to the last successfully written value (otherwise the value Rust reads = the window width calculation and the screen disagree).
    // When another write is still pending after it, leave it to that one's result
    sidebarConfigWrite = sidebarConfigWrite
      .then(() => setConfig(THUMBNAIL_SIDEBAR_KEY, visible))
      .then(
        () => {
          sidebarPersisted = visible;
        },
        (e) => {
          if (seq === sidebarWriteSeq) sidebarVisible = sidebarPersisted;
          toast.error("Could not save the sidebar setting", { description: String(e), duration: 15000 });
        }
      );
  }

  // The chat pane is written like the sidebar, and on the same chain: resize_window_for_image reads
  // both from the config file when an image is loaded, and opening an image waits for this chain
  function toggleChatPane() {
    if (!configLoaded || !chatEnabled) return;
    const visible = !chatPaneVisible;
    chatPaneVisible = visible;
    chatPaneOpenedByUser = visible;
    const seq = ++chatPaneWriteSeq;
    sidebarConfigWrite = sidebarConfigWrite
      .then(() => setConfig(AI_CHAT_PANE_KEY, visible))
      .then(
        () => {
          chatPanePersisted = visible;
        },
        (e) => {
          if (seq === chatPaneWriteSeq) chatPaneVisible = chatPanePersisted;
          toast.error("Could not save the chat setting", { description: String(e), duration: 15000 });
        }
      );
  }

  function changeChatAgent(agent: ChatAgent) {
    void setChatAgent(agent);
    // Only which agent the next chat starts with; the chat itself already switched
    setConfig(AI_CHAT_AGENT_KEY, agent).catch((e) => console.error("Failed to save the chat agent:", e));
  }


  // Changing a text attribute. If a selected text (not being typed) exists, only that one is rewritten
  // (restyle, pushed onto Undo). While typing, it affects both the settings and the text being typed, as before
  // (text in the middle of being written is a continuation of "the next annotation drawn")
  function updateTextSetting<K extends keyof TextSettings>(key: K, value: TextSettings[K], continuous = false) {
    const sel = selectedText;
    if (!sel) {
      textSettings[key] = value;
      textOverlayRef?.updateActiveAttribute(key, value);
      return;
    }
    restyle("text", sel, { [key]: value } as Partial<TextAnnotation>, (u) => (textAnnotations = textAnnotations.map((t) => (t.id === u.id ? u : t))), continuous);
  }

  // Changing a step attribute. If a badge is selected, only that one is rewritten (restyle, pushed onto Undo)
  function updateStepSetting<K extends keyof StepSettings>(key: K, value: StepSettings[K], continuous = false) {
    const sel = selectedStep;
    if (!sel) {
      stepSettings[key] = value;
      return;
    }
    restyle("step", sel, { [key]: value } as Partial<Step>, (u) => (steps = steps.map((st) => (st.id === u.id ? u : st))), continuous);
  }

  // Magnifier settings. A selected magnifier is restyled (one Undo step); otherwise the settings change.
  // Color / thickness / white border / shadow are the rectangle tool's settings when nothing is selected
  type MagnifierPanel = MagnifierSettings & Pick<ShapeSettings, "color" | "thickness" | "whiteStroke" | "dropShadow">;
  let magnifierPanel = $derived<MagnifierPanel>(
    selectedMagnifier
      ? {
          zoom: selectedMagnifier.zoom,
          shape: selectedMagnifier.shape,
          connector: selectedMagnifier.connector,
          color: selectedMagnifier.color,
          thickness: selectedMagnifier.thickness,
          whiteStroke: selectedMagnifier.whiteStroke,
          dropShadow: selectedMagnifier.dropShadow,
        }
      : {
          ...magnifierSettings,
          color: shapeSettings.color,
          thickness: shapeSettings.thickness,
          whiteStroke: shapeSettings.whiteStroke,
          dropShadow: shapeSettings.dropShadow,
        },
  );

  function updateMagnifierSetting<K extends keyof MagnifierPanel>(key: K, value: MagnifierPanel[K], continuous = false) {
    const sel = selectedMagnifier;
    if (sel) {
      restyle("magnifier", sel, { [key]: value } as Partial<Magnifier>, (u) => (magnifiers = magnifiers.map((m) => (m.id === u.id ? u : m))), continuous);
      return;
    }
    if (key === "zoom" || key === "shape" || key === "connector") {
      (magnifierSettings as unknown as Record<string, unknown>)[key] = value;
    } else {
      (shapeSettings as unknown as Record<string, unknown>)[key] = value;
    }
  }

  // Apply a ScreenshotResult to the screen and reset the annotations, history and dimension cache
  // `restored`: the editable project of a reopened image (CYBERNEURA-DEV-1403). The base image and the
  // annotations come from it instead of the flat file
  // Empty the editor ("No image"): the image, its annotations, undo history and tools. Bumps
  // imageGeneration, so a write-back that is still waiting gives up instead of writing the old
  // image (stopRecording before the video view; Move to Trash of the open image)
  function clearImageState() {
    imageUrl = null;
    imageBase64 = null;
    filePath = null;
    stillCopy = null;
    arrows = [];
    strokes = [];
    masks = [];
    shapes = [];
    textAnnotations = [];
    steps = [];
    magnifiers = [];
    imageBorder = null;
    clearEditHistory(editHistory);
    styleEditKey = null;
    nudgeRun = null;
    deactivateAllTools();
    cropToolActive = false;
    cropRect = null;
    imageGeneration++;
  }

  function applyScreenshotResult(
    result: ScreenshotResult,
    source: "capture" | "paste" | "file",
    restored: RestoredProject | null = null,
  ) {
    imageGeneration++;
    imageFromCapture = source === "capture";
    annotationScale = restored ? restored.annotationScale : result.annotation_scale;
    // Leave video mode when showing an image
    videoMode = false;
    videoUrl = null;
    videoPath = null;
    const base = restored ? restored.data : result.data;
    imageBase64 = base;
    imageUrl = `data:image/png;base64,${base}`;
    filePath = result.file_path;
    stillCopy = result.several_images ? { path: null } : null;
    if (stillCopy) {
      toast.info("This file has several frames or pages, and only one is shown. Edits are saved to a new PNG, not over it.", { duration: 8000 });
    }
    // A new image starts fitted to the window
    viewZoom = null;
    panArmed = false;
    // A line being drawn on the previous image must not be committed onto this one on mouseup
    strokeOverlayRef?.cancelGesture();
    magnifierOverlayRef?.cancelGesture();
    maskOverlayRef?.cancelGesture();
    arrows = restored ? restored.annotations.arrows : [];
    strokes = restored ? restored.annotations.strokes : [];
    masks = restored ? restored.annotations.masks : [];
    shapes = restored ? restored.annotations.shapes : [];
    textAnnotations = restored ? restored.annotations.texts : [];
    steps = restored ? restored.annotations.steps : [];
    magnifiers = restored ? restored.annotations.magnifiers : [];
    imageBorder = restored ? restored.border : null;
    clearEditHistory(editHistory);
    styleEditKey = null;
    nudgeRun = null;
    naturalWidth = 0;
    naturalHeight = 0;
    cropToolActive = false;
    cropRect = null;
    // The file holds exactly this: the plain image, or for a restored project the composite of the
    // restored base + annotations (the file has them burned in)
    fileState = currentFileSyncState();
    // After fileState: the file does not have this border yet. **Not for opened files** — looking at one must not change it
    if (source === "capture" ? result.add_border : source === "paste" && imageBorderAlways) {
      imageBorder = { color: imageBorderColor };
      void finishBorderedImage(imageGeneration, source === "capture" ? autoCopyMode : null);
    }
    bumpImageRevision();
  }

  /**
   * A new image that got its border from "Add a border to new images": write it to the file at once, so that whoever reads the file
   * finds the border, then do the auto-copy. Rust leaves that to here (`auto_copy.rs`), because the path must not be
   * on the clipboard before the file is complete, and the copied image has to have the border
   */
  async function finishBorderedImage(generation: number, copy: AutoCopyMode | null) {
    try {
      // The project kept with the write needs the image's size, which is known once it is decoded
      await waitForImageDecode();
      if (imageGeneration !== generation) return;
      const path = filePath;
      const rendered = renderedState();
      const bytes = await renderComposite();
      if (imageGeneration !== generation) return;
      // Edited meanwhile (the border turned off again, say): these bytes are outdated, and the edit is written back like any other
      if (editRevision === rendered.revision) await saveCompositeToFile(bytes, rendered);
      if (imageGeneration !== generation || !path) return;
      if (copy === "path") {
        await saveCompositeToFile();
        if (imageGeneration !== generation) return;
        await writeText(path);
      } else if (copy === "image") {
        await copyImage();
        if (imageGeneration !== generation) return;
      } else {
        return;
      }
      const body = copy === "path" ? "Copied the image path to the clipboard" : "Copied the image to the clipboard";
      invoke("show_notification", { title: "Flashcap", body }).catch(() => {});
    } catch (e) {
      toastWriteBackFailure("Could not finish the new image", String(e));
    }
  }

  // The state the file on disk holds (CYBERNEURA-DEV-1541, src/lib/fileSync.ts): what was loaded, or
  // what the last successful write wrote. Write-backs (switching images, capturing, copy, drag) are
  // skipped while the editor still shows this state, and happen whenever it differs -- including after
  // every annotation was removed again, when the file still has them burned in.
  // For a restored editable project (CYBERNEURA-DEV-1403) this also keeps an untouched image from being
  // rewritten, which would re-bake blur / mosaic with the current Preferences and could overwrite an
  // edit another app made in the meantime. An explicit ⌘S always writes.
  // null = unknown, the next write-back writes
  let fileState: FileSyncState | null = null;

  function currentFileSyncState(): FileSyncState {
    return {
      generation: imageGeneration,
      base: imageBase64,
      signature: annotationSignature(),
      settings: exportSettingsSignature(),
    };
  }

  // Settings that change the exported picture without touching the annotation arrays
  // (the same ones editRevision watches)
  function exportSettingsSignature(): string {
    return JSON.stringify([maskSettings.blurRadius, maskSettings.mosaicBlockSize, shapeSettings.spotlightDarkness]);
  }

  function fileIsCurrent(): boolean {
    return fileHoldsState(fileState, currentFileSyncState(), hasAnnotations);
  }

  // What a composite is drawn from. A project is only sent when the state did not change between
  // starting the render and writing, so the PNG and the project always describe the same edit
  interface RenderedState {
    base: string | null;
    signature: string;
    // Export settings at that moment. Not part of the project check; noted as what the file holds
    settings: string;
    // editRevision at that moment. renderComposite reads the live annotations after an async decode,
    // so an edit made (and even undone again) while rendering can end up in the picture without
    // showing in the signature. If the revision moved at all, what the file holds is unknown
    revision: number;
  }

  function renderedState(): RenderedState {
    return {
      base: imageBase64,
      signature: annotationSignature(),
      settings: exportSettingsSignature(),
      revision: editRevision,
    };
  }

  // What to note as the file's contents after `state` was rendered and written. null (= unknown, the
  // next write-back writes) unless the editor stood still from before the render until now
  function writtenFileState(generation: number, state: RenderedState): FileSyncState | null {
    if (editRevision !== state.revision) return null;
    return { generation, base: state.base, signature: state.signature, settings: state.settings };
  }

  // Writes to the image file run one at a time, and a write-back waits for the ones in flight before it
  // decides whether the file is current. Otherwise: ⌘S starts a write, Undo returns to the state the file
  // was last known to hold, a capture skips its write-back -- and then the pending ⌘S lands the undone edit
  let writeTail: Promise<void> = Promise.resolve();

  // Set while the image comes from a file that holds several: an animation (GIF / WebP / PNG, CYBERNEURA-DEV-1766) or a
  // TIFF with several pages (CYBERNEURA-DEV-1778). Its file is never written: the first write makes a PNG in the save
  // folder, and from then on that PNG is the image's file (`filePath`).
  // Made on the first write, so that only looking at such a file leaves no file behind
  let stillCopy: { path: string | null } | null = null;

  function writeImageFile(path: string, dataBase64: string, project: ProjectInput | null): Promise<string | null> {
    // Noted now: when the write runs, another image may be open
    const copy = stillCopy;
    // Checked when the write runs, not when it is queued: a write queued before a Move to Trash
    // started must not recreate the file while (or after) it goes to the Trash
    const run = writeTail.then(async () => {
      if (copy && copy.path === null) {
        if (trashingPaths.has(path)) throw new Error("The image is being moved to the Trash");
        const made = await invoke<{ file_path: string; warning: string | null }>("save_still_copy", { dataBase64, project });
        copy.path = made.file_path;
        if (stillCopy === copy) filePath = made.file_path;
        return made.warning;
      }
      // Two writes can be queued before the copy exists; the second one still names the original
      const target = copy?.path ?? path;
      if (trashingPaths.has(target)) throw new Error("The image is being moved to the Trash");
      return invoke<string | null>("write_image_to_file", { path: target, dataBase64, project });
    });
    writeTail = run.then(
      () => {},
      () => {
        // The writer truncates the file before it writes, so a failed write (disk full ...) may have
        // destroyed what was there. Forget what the file was known to hold -- before the queue is
        // released -- so the next write-back writes again instead of trusting a damaged file
        if (filePath === (copy?.path ?? path)) fileState = null;
      },
    );
    return run;
  }

  function projectFor(state: RenderedState): ProjectInput | null {
    if (state.base !== imageBase64 || state.signature !== annotationSignature()) return null;
    return currentProjectInput();
  }

  // The editable project of a just-loaded image, if the setting is ON and the file is still what
  // Flashcap wrote (Rust checks size + mtime). Any failure opens the image flat as before
  async function loadEditableProject(result: ScreenshotResult): Promise<RestoredProject | null> {
    if (!editableReopen) return null;
    try {
      const project = await invoke<ImageProject | null>("load_image_project", { path: result.file_path });
      return restoreProject(project, result.width, result.height);
    } catch (e) {
      console.error("Failed to read the editable project:", e);
      return null;
    }
  }

  // The project to keep with the next write (null = none; Rust then removes any old one)
  function currentProjectInput(): ProjectInput | null {
    return buildProjectInput(editableReopen, imageBase64, naturalWidth, naturalHeight, annotationScale, {
      arrows: $state.snapshot(arrows),
      strokes: $state.snapshot(strokes),
      masks: $state.snapshot(masks),
      shapes: $state.snapshot(shapes),
      texts: $state.snapshot(textAnnotations),
      steps: $state.snapshot(steps),
      magnifiers: $state.snapshot(magnifiers),
    }, imageBorder);
  }

  function warnProjectNotKept(warning: string | null) {
    if (warning) toast.warning("Saved, but the annotations will not be editable later", { description: warning, duration: 10000 });
  }

  // Open With / argv / drop: when several opens overlap, only the last one requested replaces the image
  let fileOpenSeq = 0;

  async function loadImageFile(path: string) {
    const seq = ++fileOpenSeq;
    if (refuseTrashingPath(path)) return;
    try {
      // Write the current image's annotations and cropping back to the file first (CYBERNEURA-DEV-1541. Same as the sidebar:
      // if it cannot be written back, do not open — opening would lose them). Edits and captures are still possible between
      // the write-back and the load, so repeat "write back → load" until nothing changes in between
      // (even when reopening the same file, what is loaded is always the content after the write-back).
      // No await between the last check and applyScreenshotResult
      for (let round = 0; ; round++) {
        if (round >= 5) {
          toast.error("The image kept changing; the file was not opened");
          return;
        }
        // Commit the text being typed before writing back (same reason as pasteImage)
        textOverlayRef?.deselect();
        await tick();
        const generation = imageGeneration;
        const edits = editRevision;
        if (!(await writeBackBeforeSwitching())) return;
        const result = await invoke<ScreenshotResult>("load_image_file", { path });
        const restored = await loadEditableProject(result);
        // Text the user started typing while waiting exists only inside TextOverlay and does not show in editRevision.
        // Commit it before comparing (committing advances the number, so it goes around once more and writes back)
        textOverlayRef?.deselect();
        await tick();
        if (seq !== fileOpenSeq) return;
        if (imageGeneration !== generation || editRevision !== edits) continue;
        if (trashedWhileLoading(path)) return;
        applyScreenshotResult(result, "file", restored);
        return;
      }
    } catch (e) {
      console.error("Failed to load image:", e);
    }
  }

  async function pasteImage() {
    let clipboardImage;
    try {
      clipboardImage = await readImage();
    } catch {
      return;
    }

    if (imageUrl) {
      const confirmed = await confirm(
        "Replace the current image with the one on the clipboard?",
        { title: "Paste Image", kind: "warning" }
      );
      if (!confirmed) return;
    }

    // Write the current image back first, the same as New Image from Clipboard (CYBERNEURA-DEV-1589)
    if (isCapturing || isRecording || isCreatingFromClipboard) return;
    isCreatingFromClipboard = true;
    try {
      await replaceWithClipboardImage(clipboardImage);
    } finally {
      isCreatingFromClipboard = false;
    }
  }

  // "New Image from Clipboard" in the menu (CYBERNEURA-DEV-1295. Rust's menu_bar.rs sends
  // new-image-from-clipboard). Gives the same result as "launch Flashcap fresh and paste":
  // the current image is discarded after writing back its annotations and cropping, and no confirmation dialog is shown.
  // The window is shown by Rust (run in menu_bar.rs) after confirming no capture, recording or area selection is in progress.
  // Showing it here would get it captured in an OCR or recording area selection started from the menu bar in the meantime
  async function newImageFromClipboard() {
    if (isCapturing || isRecording || isCreatingFromClipboard) return;
    isCreatingFromClipboard = true;
    try {
      let clipboardImage;
      try {
        clipboardImage = await readImage();
      } catch {
        toast.error("There is no image on the clipboard");
        return;
      }

      await replaceWithClipboardImage(clipboardImage);
    } finally {
      isCreatingFromClipboard = false;
    }
  }

  // Replace the current image with a clipboard image after writing the current one back.
  // Shared by ⌘V (pasteImage) and New Image from Clipboard; the caller holds isCreatingFromClipboard
  async function replaceWithClipboardImage(
    clipboardImage: Awaited<ReturnType<typeof readImage>>
  ) {
    // If the write-back fails, do not replace (replacing would lose the annotations).
    // Editing is still possible during write-back and saving, so as in openOneFromSidebar,
    // **note editRevision before starting the write-back**, and if it has changed just before replacing, write back again.
    // If the image was changed in between by a capture, paste, etc., that takes priority and nothing is done
    // Uncommitted text being typed exists only inside TextOverlay, and is in neither the annotations nor
    // editRevision. Commit it (wait for the effect to advance editRevision) before writing back.
    // Without committing, it is left out of the write-back and also ends up on the replacement image
    textOverlayRef?.deselect();
    await tick();
    const generation = imageGeneration;
    let edits = editRevision;
    if (!(await writeBackBeforeSwitching())) return;
    if (imageGeneration !== generation) return;

    let result: ScreenshotResult;
    try {
      result = await storeClipboardImage(clipboardImage);
    } catch (e) {
      console.error("Failed to create an image from the clipboard:", e);
      toast.error("Could not read the image on the clipboard", { description: String(e) });
      return;
    }
    if (imageGeneration !== generation) return;
    // Text typed while waiting is only in TextOverlay until committed; commit it before each
    // comparison so it is written back instead of staying on the pasted image
    textOverlayRef?.deselect();
    await tick();
    // No await between the last check and applyScreenshotResult
    for (let round = 0; editRevision !== edits; round++) {
      if (round >= 5) {
        toast.error("The image kept changing; it was not replaced");
        return;
      }
      edits = editRevision;
      if (!(await writeBackBeforeSwitching())) return;
      if (imageGeneration !== generation) return;
      textOverlayRef?.deselect();
      await tick();
    }
    applyScreenshotResult(result, "paste");
  }

  // Convert the clipboard image to PNG and write it to the save location (the displayed image is not replaced)
  async function storeClipboardImage(
    clipboardImage: Awaited<ReturnType<typeof readImage>>
  ): Promise<ScreenshotResult> {
    const [rgba, size] = await Promise.all([
      clipboardImage.rgba(),
      clipboardImage.size(),
    ]);

    // RGBA → PNG (via Canvas)
    const canvas = document.createElement("canvas");
    canvas.width = size.width;
    canvas.height = size.height;
    const ctx = canvas.getContext("2d")!;
    const imageData = new ImageData(
      new Uint8ClampedArray(rgba.buffer, rgba.byteOffset, rgba.byteLength),
      size.width,
      size.height
    );
    ctx.putImageData(imageData, 0, 0);

    const blob = await new Promise<Blob>((resolve) => {
      canvas.toBlob((b) => resolve(b!), "image/png");
    });
    const pngBytes = new Uint8Array(await blob.arrayBuffer());
    const base64 = uint8ToBase64(pngBytes);

    return await invoke<ScreenshotResult>("save_pasted_image", {
      dataBase64: base64,
      width: size.width,
      height: size.height,
    });
  }

  async function captureScreen(command: string = "take_screenshot_interactive") {
    isCapturing = true;
    // Write the current image's annotations and cropping back to the file first (CYBERNEURA-DEV-1541). The capture result replaces
    // the image with empty annotations and history, so without writing, the annotations would be lost. If it cannot be written back, do not capture.
    // Done before hiding the window (rendering may stop after hiding), and text being typed is committed before writing.
    // Repeat until edits made during the write-back are also picked up (the screen can be operated even while isCapturing)
    if (!(await writeBackUntilSettled("The image kept changing; the capture was not started"))) {
      isCapturing = false;
      return;
    }
    // Hide the window until the capture completes
    const appWindow = getCurrentWindow();
    try {
      await appWindow.hide();
      const result = await invoke<ScreenshotResult>(command);
      if (recordingAtRisk()) {
        // `flashcap --capture` while a recording was being stopped: the recording arrived meanwhile.
        // The capture is in the save folder; the recording exists only here
        toast.info("Saved the capture. The recording is still open.", { description: result.file_path });
        sidebarRefresh++;
        return;
      }
      applyScreenshotResult(result, "capture");
    } catch (e) {
      const errorStr = String(e);
      if (!errorStr.includes("cancelled")) {
        console.error("Capture failed:", e);
      }
    } finally {
      // Show the window again after the capture completes or is cancelled.
      // setFocus right after show to bring it to the front (so the result window comes to the front on every route:
      // --capture / single-instance / flashcap://capture.
      // The Rust side only sends do-capture and does not show/focus).
      // isCapturing is set back to false after show/setFocus finish. Resetting it earlier risks
      // a do-capture arriving during the window-restore await starting a new capture,
      // with the old show() and the new hide() interleaving and getting captured.
      try {
        await appWindow.show();
        await appWindow.setFocus();
      } catch (e) {
        console.error("Failed to restore window after capture:", e);
      } finally {
        isCapturing = false;
      }
    }
  }

  // Start video recording: open the area-selection overlay
  // (Rust shows the area-selection windows, and the recording-started event arrives when the selection is done)
  //
  // The recording view replaces the image (its annotation overlays unmount) and stopping drops the
  // annotations, so the current image is written back first; if that fails, nothing is recorded
  // (CYBERNEURA-DEV-1589). The menu bar's Record comes here too, through start-recording.
  // isCapturing is held meanwhile so a capture / paste cannot start in between
  async function captureVideo(delaySeconds: number | null = null) {
    if (isCapturing || isRecording || isCreatingFromClipboard) return;
    isCapturing = true;
    try {
      if (!(await writeBackUntilSettled("The image kept changing; the recording was not started"))) {
        // Started from the menu bar the window may be hidden; show it so the toast is seen
        await getCurrentWindow().show().catch(() => {});
        return;
      }
      await invoke("open_region_selector", { delaySeconds });
    } catch (e) {
      console.error("Failed to open region selector:", e);
      notify("Flashcap", `Failed to start recording: ${e}`);
    } finally {
      isCapturing = false;
    }
  }

  function stopRecordTimer() {
    if (recordTimer != null) {
      clearInterval(recordTimer);
      recordTimer = null;
    }
  }

  // Stop recording → the finalized video goes to the trim view.
  // isRecording stays set until finalize completes to keep the UI busy,
  // preventing a race where another capture overwrites the state during the stop
  let stopping: Promise<void> | null = null;

  function stopRecording() {
    if (!isRecording || isStopping) return;
    stopping = finishRecording().finally(() => (stopping = null));
  }

  async function finishRecording() {
    isStopping = true;
    stopRecordTimer();
    try {
      const result = await invoke<{ file_path: string }>("stop_video_recording");
      // Clear the image state and switch to video mode
      clearImageState();
      videoPath = result.file_path;
      videoUrl = convertFileSrc(result.file_path);
      videoMode = true;
      recordingSettled = false;
    } catch (e) {
      console.error("Failed to stop recording:", e);
      notify("Flashcap", `Recording failed: ${e}`);
    } finally {
      isRecording = false;
      isStopping = false;
    }
  }

  // Also behind the trim view's Check Again: ffmpeg may have been installed since
  async function checkFfmpeg(): Promise<boolean> {
    ffmpegAvailable = await invoke<boolean>("check_ffmpeg_available").catch(() => false);
    return ffmpegAvailable;
  }

  let savingOriginal: Promise<string> | null = null;

  // Copy the raw .mov into the save folder, without ffmpeg. Returns the path of the copy.
  // While a copy is running the same one is returned (the button and the question below)
  function saveOriginalRecording(input: string): Promise<string> {
    savingOriginal ??= invoke<string>("save_original_recording", { input })
      .then((saved) => {
        if (videoPath === input) recordingSettled = true;
        return saved;
      })
      .finally(() => (savingOriginal = null));
    return savingOriginal;
  }

  function recordingAtRisk() {
    return videoMode && videoPath !== null && !recordingSettled;
  }

  let releasing: Promise<boolean> | null = null;

  // Before the recording on screen is replaced or the app ends: if it was neither exported nor saved,
  // ask whether to save the original, discard it or stay (CYBERNEURA-DEV-1768). Nothing else leads
  // back to it: the next recording deletes the file. false = stay.
  // Asked once at a time: whatever else wants to replace it meanwhile gets the same answer
  function releaseRecording(onFailure: WriteBackFailure = toastWriteBackFailure): Promise<boolean> {
    releasing ??= askAboutRecording(onFailure).finally(() => (releasing = null));
    return releasing;
  }

  async function askAboutRecording(onFailure: WriteBackFailure): Promise<boolean> {
    // Not in the middle of a copy: the app could end with half a file. If it fails, the question follows
    await savingOriginal?.catch(() => {});
    const input = videoPath;
    if (!recordingAtRisk() || input === null) return true;
    const save = "Save Original (.mov)";
    const discard = "Discard";
    try {
      // The dialog belongs to this window, which may be hidden (menu bar icon)
      await getCurrentWindow().show();
      const choice: string = await message(
        "It has not been exported yet. Save the original .mov to the save folder, or discard it?",
        {
          title: "Save the Recording?",
          kind: "warning",
          buttons: { yes: save, no: discard, cancel: "Cancel" },
        },
      );
      if (choice !== save && choice !== discard) return false;
      // Exported or saved while the question was open
      if (!recordingAtRisk()) return true;
      if (choice === save) {
        const saved = await saveOriginalRecording(input);
        toast.success("Saved the recording", { description: saved });
        return true;
      }
      // The view stays until something replaces it, e.g. when the capture is cancelled
      recordingSettled = true;
      return true;
    } catch (e) {
      onFailure("Could not save the recording", String(e));
      return false;
    }
  }

  // Video export finished: reveal in Finder and notify
  async function onVideoExported(outputPath: string, input: string) {
    if (videoPath === input) recordingSettled = true;
    try {
      await revealItemInDir(outputPath);
    } catch (e) {
      console.error("Failed to reveal exported video:", e);
    }
    invoke("show_notification", {
      title: "Flashcap",
      body: "Video exported",
    }).catch(() => {});
  }

  function notify(title: string, body: string) {
    invoke("show_notification", { title, body }).catch(() => {});
  }

  async function copyPath() {
    if (!filePath) return;
    const generation = imageGeneration;
    await saveCompositeToFile();
    if (imageGeneration !== generation) return;
    await writeText(filePath);
    copyPathSuccess = true;
    setTimeout(() => (copyPathSuccess = false), 3000);
  }

  /** Apply a box blur once (separable filter: horizontal → vertical) */
  function boxBlurPass(data: Uint8ClampedArray, w: number, h: number, radius: number) {
    const size = radius * 2 + 1;
    const inv = 1 / size;
    const tmp = new Uint8ClampedArray(data.length);

    // Horizontal pass
    for (let y = 0; y < h; y++) {
      let ri = y * w * 4;
      let sumR = 0, sumG = 0, sumB = 0, sumA = 0;
      // Initial window: [-radius, radius]
      for (let x = -radius; x <= radius; x++) {
        const idx = (y * w + Math.min(Math.max(x, 0), w - 1)) * 4;
        sumR += data[idx]; sumG += data[idx + 1]; sumB += data[idx + 2]; sumA += data[idx + 3];
      }
      for (let x = 0; x < w; x++) {
        tmp[ri] = (sumR * inv + 0.5) | 0;
        tmp[ri + 1] = (sumG * inv + 0.5) | 0;
        tmp[ri + 2] = (sumB * inv + 0.5) | 0;
        tmp[ri + 3] = (sumA * inv + 0.5) | 0;
        ri += 4;
        // Sliding window: add the right end, remove the left end
        const addIdx = (y * w + Math.min(x + radius + 1, w - 1)) * 4;
        const remIdx = (y * w + Math.max(x - radius, 0)) * 4;
        sumR += data[addIdx] - data[remIdx];
        sumG += data[addIdx + 1] - data[remIdx + 1];
        sumB += data[addIdx + 2] - data[remIdx + 2];
        sumA += data[addIdx + 3] - data[remIdx + 3];
      }
    }

    // Vertical pass
    for (let x = 0; x < w; x++) {
      let sumR = 0, sumG = 0, sumB = 0, sumA = 0;
      for (let y = -radius; y <= radius; y++) {
        const idx = (Math.min(Math.max(y, 0), h - 1) * w + x) * 4;
        sumR += tmp[idx]; sumG += tmp[idx + 1]; sumB += tmp[idx + 2]; sumA += tmp[idx + 3];
      }
      for (let y = 0; y < h; y++) {
        const wi = (y * w + x) * 4;
        data[wi] = (sumR * inv + 0.5) | 0;
        data[wi + 1] = (sumG * inv + 0.5) | 0;
        data[wi + 2] = (sumB * inv + 0.5) | 0;
        data[wi + 3] = (sumA * inv + 0.5) | 0;
        const addIdx = (Math.min(y + radius + 1, h - 1) * w + x) * 4;
        const remIdx = (Math.max(y - radius, 0) * w + x) * 4;
        sumR += tmp[addIdx] - tmp[remIdx];
        sumG += tmp[addIdx + 1] - tmp[remIdx + 1];
        sumB += tmp[addIdx + 2] - tmp[remIdx + 2];
        sumA += tmp[addIdx + 3] - tmp[remIdx + 3];
      }
    }
  }

  /** Approximate a Gaussian blur by applying a box blur several times */
  function boxBlur(imageData: ImageData, radius: number, passes: number = 3) {
    for (let i = 0; i < passes; i++) {
      boxBlurPass(imageData.data, imageData.width, imageData.height, radius);
    }
  }

  /**
   * Masks burned into a canvas that already holds the base image. Shared by the export and the magnifier's
   * masked base (`buildMaskedBase`), so the lens shows exactly what the exported masks show
   */
  function applyMasks(ctx: CanvasRenderingContext2D, masks: MaskRect[]) {
    for (const mask of masks) {
      // Clamp to the canvas: getImageData returns transparent black outside it, so a blur / mosaic over the
      // edge would burn semi-transparent pixels in and let the original show through the mask
      const x0 = Math.max(0, Math.round(mask.x));
      const y0 = Math.max(0, Math.round(mask.y));
      const x1 = Math.min(ctx.canvas.width, Math.round(mask.x) + Math.round(mask.width));
      const y1 = Math.min(ctx.canvas.height, Math.round(mask.y) + Math.round(mask.height));
      const mx = x0;
      const my = y0;
      const mw = x1 - x0;
      const mh = y1 - y0;
      if (mw <= 0 || mh <= 0) continue;

      if (mask.mode === "fill") {
        ctx.fillStyle = mask.color;
        ctx.fillRect(mx, my, mw, mh);
      } else if (mask.mode === "blur") {
        // WebKit (Tauri WKWebView) does not support ctx.filter, so
        // approximate a Gaussian blur by applying a box blur 3 times
        const regionData = ctx.getImageData(mx, my, mw, mh);
        boxBlur(regionData, maskSettings.blurRadius, 3);
        ctx.putImageData(regionData, mx, my);
      } else if (mask.mode === "mosaic") {
        // Pixelate: scale down then scale up
        const blockSize = maskSettings.mosaicBlockSize;
        const regionData = ctx.getImageData(mx, my, mw, mh);
        const small = document.createElement("canvas");
        const sw = Math.max(1, Math.ceil(mw / blockSize));
        const sh = Math.max(1, Math.ceil(mh / blockSize));
        small.width = sw;
        small.height = sh;
        const sCtx = small.getContext("2d")!;
        // Draw original at small size
        const tmpCanvas = document.createElement("canvas");
        tmpCanvas.width = mw;
        tmpCanvas.height = mh;
        const tmpCtx = tmpCanvas.getContext("2d")!;
        tmpCtx.putImageData(regionData, 0, 0);
        sCtx.drawImage(tmpCanvas, 0, 0, sw, sh);
        // Scale back up with nearest-neighbor
        ctx.imageSmoothingEnabled = false;
        ctx.drawImage(small, 0, 0, sw, sh, mx, my, mw, mh);
        ctx.imageSmoothingEnabled = true;
      }
    }
  }

  /**
   * The base image with the masks applied (CYBERNEURA-DEV-1482): what a magnifier enlarges. Highlighters,
   * spotlights and other annotations are not in it — the lens shows the image, not the annotations on it
   */
  function buildMaskedBase(img: HTMLImageElement): HTMLCanvasElement {
    const canvas = document.createElement("canvas");
    canvas.width = img.naturalWidth;
    canvas.height = img.naturalHeight;
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(img, 0, 0);
    applyMasks(ctx, masks);
    return canvas;
  }

  // What the magnifier lenses show on screen (CYBERNEURA-DEV-1482): the image itself when there are no masks,
  // otherwise the masked base as a blob URL, rebuilt (debounced) when the image, the masks or the mask settings
  // change. While it is being rebuilt the lenses are drawn gray — never the unmasked image
  let magnifierImageHref = $state<string | null>(null);
  let maskedBaseSeq = 0;
  // A boolean, so moving a lens (a new magnifiers array) does not rebuild the masked base
  let hasMagnifiers = $derived(magnifiers.length > 0);
  // A mask being drawn is not in `masks` yet: the lenses are gray until it is committed
  let maskDrafting = $state(false);

  $effect(() => {
    const url = imageUrl;
    const needed = hasMagnifiers;
    const drafting = maskDrafting;
    const maskList = $state.snapshot(masks) as MaskRect[];
    void maskSettings.blurRadius;
    void maskSettings.mosaicBlockSize;
    const seq = ++maskedBaseSeq;
    untrack(() => {
      magnifierImageHref = url && needed && !drafting && maskList.length === 0 ? url : null;
    });
    if (!url || !needed || drafting || maskList.length === 0) return;
    const timer = setTimeout(() => {
      const img = new Image();
      img.onload = () => {
        if (seq !== maskedBaseSeq) return;
        // A data URL, not a blob: URL — the CSP's img-src allows data: only
        buildMaskedBase(img).toBlob((blob) => {
          if (seq !== maskedBaseSeq || !blob) return;
          const reader = new FileReader();
          reader.onload = () => {
            if (seq === maskedBaseSeq && typeof reader.result === "string") magnifierImageHref = reader.result;
          };
          reader.readAsDataURL(blob);
        }, "image/png");
      };
      img.src = url;
    }, 150);
    return () => clearTimeout(timer);
  });

  // Render arrows onto a canvas and return PNG bytes
  // `baseUrl`: another base image to compose on, of the same size (the chat agent's picture is composed
  // on a base with the user's masked areas blanked, see hiddenImageRects). Everything else passes nothing
  function renderComposite(baseUrl?: string): Promise<Uint8Array> {
    return new Promise((resolve) => {
      const img = new Image();
      img.onload = () => {
        const canvas = document.createElement("canvas");
        canvas.width = img.naturalWidth;
        canvas.height = img.naturalHeight;
        const ctx = canvas.getContext("2d")!;
        ctx.drawImage(img, 0, 0);

        // Masks first: they hide the image itself. The highlighter and the spotlight below leave the mask areas out, so they do not
        // cover them (on screen those layers sit under MaskOverlay, with the same areas cut out)
        applyMasks(ctx, masks);

        // The border along the image's edge: above the masks, below every annotation (the same rectangles as ImageBorderLayer)
        if (imageBorder) {
          ctx.fillStyle = imageBorder.color;
          for (const r of imageBorderRects(canvas.width, canvas.height, annotationScale)) ctx.fillRect(r.x, r.y, r.width, r.height);
        }

        // The highlighter is layered right above the image (below the other annotations), so it does not cover arrows or text.
        // Whether to multiply or use semi-transparency is decided by highlightPaint, the same as on screen (the map is built the same way too).
        // **Do not draw inside mask areas** (on screen too, HighlightLayer cuts out the mask areas).
        // Each highlighter is drawn onto a small layer,
        // the mask rectangles are cut out, and then it is composited
        const highlightShapes = shapes.filter((s) => s.type === "highlight");
        if (highlightShapes.length > 0) {
          const map = buildLumaMap(img);
          for (const shape of highlightShapes) {
            const bx = Math.floor(shape.x);
            const by = Math.floor(shape.y);
            const bw = Math.ceil(shape.x + shape.width) - bx;
            const bh = Math.ceil(shape.y + shape.height) - by;
            if (bw <= 0 || bh <= 0) continue;
            const layer = document.createElement("canvas");
            layer.width = bw;
            layer.height = bh;
            const layerCtx = layer.getContext("2d")!;
            layerCtx.fillStyle = shape.color;
            layerCtx.fillRect(shape.x - bx, shape.y - by, shape.width, shape.height);
            for (const mask of masks) {
              // Same rounding as the mask drawing below. The screen (HighlightLayer's clip-path) cuts out the same rectangles too
              const hole = roundedMaskRect(mask);
              if (hole) layerCtx.clearRect(hole.x - bx, hole.y - by, hole.width, hole.height);
            }
            const paint = highlightPaint(map, shape);
            ctx.save();
            ctx.globalCompositeOperation = paint.blend === "multiply" ? "multiply" : "source-over";
            ctx.globalAlpha = paint.opacity;
            ctx.drawImage(layer, bx, by);
            ctx.restore();
          }
        }

        // Spotlight: darken the outside with semi-transparent black. Above the highlighter and below the other annotations (the same
        // stacking order as the screen's SpotlightLayer). The area to darken is the same spotlightDarkRects as on screen,
        // non-overlapping integer rectangles, so there are neither darker overlaps nor seams.
        // Mask areas are not darkened (masks take priority, as on screen)
        const darkRects = spotlightDarkRects(canvas.width, canvas.height, shapes, masks);
        if (darkRects.length > 0) {
          ctx.save();
          ctx.fillStyle = `rgba(0, 0, 0, ${shapeSettings.spotlightDarkness})`;
          for (const r of darkRects) ctx.fillRect(r.x, r.y, r.width, r.height);
          ctx.restore();
        }

        // Coords are already in natural pixels, no scale conversion needed.
        // Thickness, text and shadows are drawn at 2x for Retina captures (the same factor as the overlays)
        const k = annotationScale;

        // Shared offscreen canvas for drawing with shadows
        // Merging each drawing into one layer prevents shadow seams and double shadows
        let offCanvas: HTMLCanvasElement | null = null;
        let offCtx: CanvasRenderingContext2D | null = null;
        const needsOffscreen =
          arrows.some((a) => a.dropShadow) ||
          strokes.some((st) => st.dropShadow) ||
          shapes.some((s) => s.dropShadow) ||
          textAnnotations.some((t) => t.dropShadow && t.whiteStroke && !t.background) ||
          steps.some((s) => s.dropShadow);
        if (needsOffscreen) {
          offCanvas = document.createElement("canvas");
          offCanvas.width = canvas.width;
          offCanvas.height = canvas.height;
          offCtx = offCanvas.getContext("2d")!;
        }

        // Helper: draw offscreen → transfer to the main canvas with a shadow
        function transferWithShadow(
          color: string, blur: number, dx: number, dy: number,
        ) {
          ctx.shadowColor = color;
          ctx.shadowBlur = blur * k;
          ctx.shadowOffsetX = dx * k;
          ctx.shadowOffsetY = dy * k;
          ctx.drawImage(offCanvas!, 0, 0);
          ctx.shadowColor = "transparent";
          ctx.shadowBlur = 0;
          ctx.shadowOffsetX = 0;
          ctx.shadowOffsetY = 0;
        }

        // Shapes (rect / ellipse). The highlighter and spotlight are drawn above
        for (const shape of shapes) {
          if (shape.type === "highlight" || shape.type === "spotlight") continue;
          function drawShapeWhiteStroke(c: CanvasRenderingContext2D) {
            if (shape.type === "rect") {
              c.strokeStyle = "white";
              c.lineWidth = (shape.thickness + 4) * k;
              c.lineJoin = "round";
              c.strokeRect(shape.x, shape.y, shape.width, shape.height);
            } else {
              const cx = shape.x + shape.width / 2;
              const cy = shape.y + shape.height / 2;
              c.strokeStyle = "white";
              c.lineWidth = (shape.thickness + 4) * k;
              c.beginPath();
              c.ellipse(cx, cy, shape.width / 2, shape.height / 2, 0, 0, Math.PI * 2);
              c.stroke();
            }
          }

          function drawShapeBody(c: CanvasRenderingContext2D) {
            if (shape.type === "rect") {
              c.strokeStyle = shape.color;
              c.lineWidth = shape.thickness * k;
              c.lineJoin = "round";
              c.strokeRect(shape.x, shape.y, shape.width, shape.height);
            } else {
              const cx = shape.x + shape.width / 2;
              const cy = shape.y + shape.height / 2;
              c.strokeStyle = shape.color;
              c.lineWidth = shape.thickness * k;
              c.beginPath();
              c.ellipse(cx, cy, shape.width / 2, shape.height / 2, 0, 0, Math.PI * 2);
              c.stroke();
            }
          }

          if (shape.dropShadow && offCtx) {
            offCtx.clearRect(0, 0, offCanvas!.width, offCanvas!.height);
            if (shape.whiteStroke) {
              drawShapeWhiteStroke(offCtx);
              transferWithShadow("rgba(0,0,0,0.5)", 4, 2, 2);
              drawShapeBody(ctx);
            } else {
              drawShapeBody(offCtx);
              transferWithShadow("rgba(0,0,0,0.5)", 4, 2, 2);
            }
          } else {
            if (shape.whiteStroke) drawShapeWhiteStroke(ctx);
            drawShapeBody(ctx);
          }
        }

        // Text annotations. Lines sit on the alphabetic baseline from `textLayout` (the same y as the SVG <text>
        // in TextOverlay), and the background box comes from `textBackgroundBox` measured with the same font
        for (const t of textAnnotations) {
          if (!t.text) continue;
          const layout = textLayout(t, k);
          const fontStr = textFont(t, k);
          const { lines, textX, baselines } = layout;

          if (t.background) {
            // Background box (CYBERNEURA-DEV-1481): the shadow goes on the box, no white border
            const box = textBackgroundBox(layout, measureTextLines(ctx, t, k));
            ctx.save();
            if (t.dropShadow) {
              ctx.shadowColor = "rgba(0,0,0,0.5)";
              ctx.shadowBlur = 4 * k;
              ctx.shadowOffsetX = 2 * k;
              ctx.shadowOffsetY = 2 * k;
            }
            ctx.beginPath();
            roundedRectPath(ctx, box);
            ctx.fillStyle = t.backgroundColor;
            ctx.fill();
            ctx.restore();
            ctx.font = fontStr;
            ctx.textBaseline = "alphabetic";
            ctx.fillStyle = t.color;
            for (let i = 0; i < lines.length; i++) {
              ctx.fillText(lines[i], textX, baselines[i]);
            }
          } else if (t.dropShadow && t.whiteStroke && offCtx) {
            // Draw the white outline offscreen → transfer with a shadow
            offCtx.clearRect(0, 0, offCanvas!.width, offCanvas!.height);
            offCtx.font = fontStr;
            offCtx.textBaseline = "alphabetic";
            offCtx.strokeStyle = "white";
            offCtx.lineWidth = 3 * k;
            offCtx.lineJoin = "round";
            for (let i = 0; i < lines.length; i++) {
              offCtx.strokeText(lines[i], textX, baselines[i]);
            }
            transferWithShadow("rgba(0,0,0,0.6)", 3, 1, 1);
            // The body is drawn directly without a shadow
            ctx.font = fontStr;
            ctx.textBaseline = "alphabetic";
            ctx.fillStyle = t.color;
            for (let i = 0; i < lines.length; i++) {
              ctx.fillText(lines[i], textX, baselines[i]);
            }
          } else {
            ctx.save();
            if (t.dropShadow) {
              ctx.shadowColor = "rgba(0,0,0,0.6)";
              ctx.shadowBlur = 3 * k;
              ctx.shadowOffsetX = k;
              ctx.shadowOffsetY = k;
            }
            ctx.font = fontStr;
            ctx.textBaseline = "alphabetic";
            for (let i = 0; i < lines.length; i++) {
              const ly = baselines[i];
              if (t.whiteStroke) {
                ctx.strokeStyle = "white";
                ctx.lineWidth = 3 * k;
                ctx.lineJoin = "round";
                ctx.strokeText(lines[i], textX, ly);
              }
              ctx.fillStyle = t.color;
              ctx.fillText(lines[i], textX, ly);
            }
            ctx.restore();
          }
        }

        // Arrows: after masks, shapes and text — the same stacking as on screen (ArrowOverlay sits above
        // MaskOverlay / ShapeOverlay / TextOverlay). Until 0.25.0 they were drawn first, so a mask blurred / covered
        // an arrow in the export while it stayed on top on screen, and a text background box would have hidden it
        for (const arrow of arrows) {
          const t = arrow.thickness * k;
          // The shaft and head shapes come from arrowGeometry, the same as on screen (ArrowOverlay.svelte). Bent arrows
          // (CYBERNEURA-DEV-1543) and straight ones alike draw the same path string as the screen
          const geo = arrowGeometry(arrow, t * 4);
          if (!geo) continue;
          const shaft = new Path2D(geo.shaft);
          // One head, two for a double-headed arrow (CYBERNEURA-DEV-1591), none for a line
          const heads = arrowHeads(geo);
          const head = heads.length > 0;

          // Both triangles in one path: filled and stroked together, as the screen draws them
          function traceHead(c: CanvasRenderingContext2D) {
            c.beginPath();
            for (const h of heads) {
              c.moveTo(h[0].x, h[0].y);
              c.lineTo(h[1].x, h[1].y);
              c.lineTo(h[2].x, h[2].y);
              c.closePath();
            }
          }

          // Drawing helper: draw the white outline onto the given context
          function drawWhiteStroke(c: CanvasRenderingContext2D) {
            c.strokeStyle = "white";
            c.lineWidth = t + 4 * k;
            c.lineCap = "round";
            c.stroke(shaft);
            if (!head) return;

            c.fillStyle = "white";
            c.lineJoin = "round";
            traceHead(c);
            c.fill();
            c.lineWidth = 4 * k;
            c.stroke();
          }

          // Drawing helper: draw the arrow body onto the given context
          function drawArrowBody(c: CanvasRenderingContext2D) {
            c.strokeStyle = arrow.color;
            c.lineWidth = t;
            c.lineCap = "round";
            c.stroke(shaft);
            if (!head) return;

            c.fillStyle = arrow.color;
            traceHead(c);
            c.fill();
          }

          if (arrow.dropShadow && offCtx) {
            offCtx.clearRect(0, 0, offCanvas!.width, offCanvas!.height);
            if (arrow.whiteStroke) {
              drawWhiteStroke(offCtx);
              transferWithShadow("rgba(0,0,0,0.5)", 4, 2, 2);
              drawArrowBody(ctx);
            } else {
              drawArrowBody(offCtx);
              transferWithShadow("rgba(0,0,0,0.5)", 4, 2, 2);
            }
          } else {
            if (arrow.whiteStroke) drawWhiteStroke(ctx);
            drawArrowBody(ctx);
          }
        }

        // Pen strokes (CYBERNEURA-DEV-1401): the same path string as StrokeOverlay.svelte (strokePath).
        // Drawn after masks, shapes and text and before the step badges — the same stacking as on screen
        // (StrokeOverlay sits above MaskOverlay / ShapeOverlay / TextOverlay / ArrowOverlay and below StepOverlay),
        // so a line crossing a fill mask is not cut in the export. White border and shadow follow the arrow's rules
        for (const stroke of strokes) {
          if (stroke.points.length === 0) continue;
          const path = new Path2D(strokePath(stroke.points));
          const t = stroke.thickness * k;
          const drawPath = (c: CanvasRenderingContext2D, color: string, width: number) => {
            c.strokeStyle = color;
            c.lineWidth = width;
            c.lineCap = "round";
            c.lineJoin = "round";
            c.stroke(path);
          };
          if (stroke.dropShadow && offCtx) {
            offCtx.clearRect(0, 0, offCanvas!.width, offCanvas!.height);
            if (stroke.whiteStroke) {
              drawPath(offCtx, "white", t + 4 * k);
              transferWithShadow("rgba(0,0,0,0.5)", 4, 2, 2);
              drawPath(ctx, stroke.color, t);
            } else {
              drawPath(offCtx, stroke.color, t);
              transferWithShadow("rgba(0,0,0,0.5)", 4, 2, 2);
            }
          } else {
            if (stroke.whiteStroke) drawPath(ctx, "white", t + 4 * k);
            drawPath(ctx, stroke.color, t);
          }
        }

        // Magnifiers (CYBERNEURA-DEV-1482): after the pen strokes and before the step badges — the same stacking
        // as on screen (MagnifierOverlay sits between StrokeOverlay and StepOverlay). The lens enlarges the
        // masked base (`buildMaskedBase`), so a mask's hidden pixels never show in it. drawImage(source → lens)
        // is the same mapping as the SVG <image> transform (`lensImageTransform`). Retina images are enlarged
        // from their own resolution
        const maskedBase: CanvasImageSource | null =
          magnifiers.length === 0 ? null : masks.length === 0 ? img : buildMaskedBase(img);
        for (const m of magnifiers) {
          if (!maskedBase) break;
          const t = m.thickness * k;
          const white = (m.thickness + 4) * k;
          const src = sourceRect(m);
          const lens = lensRect(m);
          const strokeFrame = (r: typeof src, color: string, width: number) => {
            ctx.beginPath();
            framePath(ctx, m.shape, r, k);
            ctx.strokeStyle = color;
            ctx.lineWidth = width;
            ctx.lineJoin = "round";
            ctx.stroke();
          };
          const seg = m.connector ? connectorSegment(m) : null;
          if (seg) {
            const line = (color: string, width: number) => {
              ctx.beginPath();
              ctx.moveTo(seg.x1, seg.y1);
              ctx.lineTo(seg.x2, seg.y2);
              ctx.strokeStyle = color;
              ctx.lineWidth = width;
              ctx.lineCap = "round";
              ctx.stroke();
            };
            if (m.whiteStroke) line("white", white);
            line(m.color, t);
          }
          if (m.whiteStroke) strokeFrame(src, "white", white);
          strokeFrame(src, m.color, t);
          // The filled lens carries the shadow (same numbers as the screen's #magnifier-shadow)
          ctx.save();
          if (m.dropShadow) {
            ctx.shadowColor = "rgba(0,0,0,0.5)";
            ctx.shadowBlur = 4 * k;
            ctx.shadowOffsetX = 2 * k;
            ctx.shadowOffsetY = 2 * k;
          }
          ctx.beginPath();
          framePath(ctx, m.shape, lens, k);
          ctx.fillStyle = "white";
          ctx.fill();
          ctx.restore();
          ctx.save();
          ctx.beginPath();
          framePath(ctx, m.shape, lens, k);
          ctx.clip();
          ctx.drawImage(maskedBase, m.sx, m.sy, m.sw, m.sh, lens.x, lens.y, lens.width, lens.height);
          ctx.restore();
          if (m.whiteStroke) strokeFrame(lens, "white", white);
          strokeFrame(lens, m.color, t);
        }

        // Step (numbered counter) badges: a filled circle (white rim when whiteStroke, shadow on
        // the outermost layer via the shared offscreen path) and the number centered in white.
        // Same geometry as StepOverlay.svelte (rim = 2px x k outside the circle)
        for (const s of steps) {
          const size = s.size * k;
          const r = size / 2;
          const fontSize = stepFontSize(size, s.number);
          function drawStepRim(c: CanvasRenderingContext2D) {
            c.fillStyle = "white";
            c.beginPath();
            c.arc(s.x, s.y, r + 2 * k, 0, Math.PI * 2);
            c.fill();
          }
          function drawStepBody(c: CanvasRenderingContext2D) {
            c.fillStyle = s.color;
            c.beginPath();
            c.arc(s.x, s.y, r, 0, Math.PI * 2);
            c.fill();
          }
          if (s.dropShadow && offCtx) {
            offCtx.clearRect(0, 0, offCanvas!.width, offCanvas!.height);
            if (s.whiteStroke) {
              drawStepRim(offCtx);
              transferWithShadow("rgba(0,0,0,0.5)", 4, 2, 2);
              drawStepBody(ctx);
            } else {
              drawStepBody(offCtx);
              transferWithShadow("rgba(0,0,0,0.5)", 4, 2, 2);
            }
          } else {
            if (s.whiteStroke) drawStepRim(ctx);
            drawStepBody(ctx);
          }
          ctx.font = `700 ${fontSize}px -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif`;
          ctx.textAlign = "center";
          // alphabetic baseline + the same offset as the SVG (steps.ts), not "middle"
          ctx.textBaseline = "alphabetic";
          ctx.fillStyle = "white";
          ctx.fillText(String(s.number), s.x, stepLabelBaseline(s.y, fontSize));
          ctx.textAlign = "start";
        }

        canvas.toBlob((blob) => {
          blob!.arrayBuffer().then((buf) => resolve(new Uint8Array(buf)));
        }, "image/png");
      };
      img.src = baseUrl ?? `data:image/png;base64,${imageBase64}`;
    });
  }

  function uint8ToBase64(bytes: Uint8Array): string {
    const chunks: string[] = [];
    for (let i = 0; i < bytes.length; i += 8192) {
      chunks.push(String.fromCharCode(...bytes.subarray(i, i + 8192)));
    }
    return btoa(chunks.join(""));
  }

  function base64ToUint8(base64: string): Uint8Array {
    const binary = atob(base64);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {
      bytes[i] = binary.charCodeAt(i);
    }
    return bytes;
  }

  // Write the composite image to the file (only when the screen's state differs from the file's contents; see fileState)
  // The original image in memory (imageBase64) is kept as is
  // When compositeBytes is passed, re-rendering is skipped
  // `rendered`: the state compositeBytes was drawn from (renderedState() taken before rendering).
  // Without it, passed bytes are written without a project
  async function saveCompositeToFile(compositeBytes?: Uint8Array, rendered?: RenderedState) {
    if (!filePath || !imageBase64) return;
    // If a capture / paste etc. replaces the image while waiting, filePath points to the new image while what was drawn
    // (or passed) is the old image. Note the path and generation before any await, and do not write if they changed
    const path = filePath;
    const generation = imageGeneration;
    // Let writes in flight finish (and note what they wrote) before comparing
    await writeTail;
    if (imageGeneration !== generation) return;
    // Every write-back includes the text being typed (see commitTypedText), also what was typed during the wait above.
    // Not with passed bytes: they are drawn already
    if (!compositeBytes) textOverlayRef?.commitTyping();
    await tick();
    if (imageGeneration !== generation || !imageBase64) return;
    if (fileIsCurrent()) return;
    const state = rendered ?? renderedState();
    // With no annotations, pass imageBase64 as is to avoid the base64 → bytes → base64 round trip
    const dataBase64 = compositeBytes
      ? uint8ToBase64(compositeBytes)
      : hasAnnotations
        ? uint8ToBase64(await renderComposite())
        : imageBase64;
    if (imageGeneration !== generation) return;
    const project = compositeBytes && !rendered ? null : projectFor(state);
    const warning = await writeImageFile(path, dataBase64, project);
    // Bytes passed without the state they were drawn from: what the file holds is unknown
    if (imageGeneration === generation) {
      fileState = compositeBytes && !rendered ? null : writtenFileState(generation, state);
    }
    sidebarRefresh++;
    warnProjectNotKept(warning);
  }

  /**
   * Commit the text being typed, so that it is in the picture about to be drawn (CYBERNEURA-DEV-1767). Until then it exists
   * only inside TextOverlay, in neither the annotations nor `editRevision`. **Call it before `renderedState()` /
   * `renderComposite()` on every path that hands the picture out** (`saveCompositeToFile` without bytes does it itself)
   */
  async function commitTypedText() {
    textOverlayRef?.commitTyping();
    await tick();
  }

  async function copyImage() {
    if (!imageBase64) return;
    // Target the image at the moment this started. If a capture or paste replaces the image while waiting for rendering, write-back or downscaling,
    // put nothing in, so that old bytes and a new filePath are not mixed
    const generation = imageGeneration;
    await commitTypedText();
    if (imageGeneration !== generation) return;
    const captured = imageFromCapture;
    const rendered = renderedState();

    const bytes = hasAnnotations
      ? await renderComposite()
      : base64ToUint8(imageBase64);
    if (imageGeneration !== generation) return;

    await saveCompositeToFile(bytes, rendered);
    if (imageGeneration !== generation) return;
    // If the setting is ON and it is a Retina 2x capture, put a copy scaled down to 1x on the clipboard
    // (the file was written at full size above). The source for downscaling is the current bytes; the file is not re-read
    // filePath, not one noted before the write: the first write of an animation's frame changes it (`stillCopy`)
    const share = filePath ? await prepareShareImage(filePath, captured, bytes) : null;
    if (imageGeneration !== generation) return;
    await writeImage(share?.data ? base64ToUint8(share.data) : bytes);
    copyImageSuccess = true;
    setTimeout(() => (copyImageSuccess = false), 3000);
  }

  /**
   * Pin to Screen (CYBERNEURA-DEV-1483): open the current composite (annotations burned in) in a frameless,
   * always-on-top window (src-tauri/src/pin.rs). The pin keeps this picture; later edits do not change it.
   * Text being typed is committed first so it is part of the picture
   */
  async function pinToScreen() {
    if (!imageBase64 || !naturalWidth || !naturalHeight) return;
    // Note the image now: if a capture / paste replaces it while the composite is drawn, do not pin a mix
    const generation = imageGeneration;
    await commitTypedText();
    if (imageGeneration !== generation) return;
    const width = naturalWidth;
    const height = naturalHeight;
    const scale = annotationScale;
    try {
      const dataBase64 = hasAnnotations ? uint8ToBase64(await renderComposite()) : imageBase64;
      if (imageGeneration !== generation) return;
      await invoke("open_pin_window", { dataBase64, width, height, scale });
    } catch (e) {
      toast.error("Could not pin the image", { description: String(e), duration: 10000 });
    }
  }

  // Rasterize the annotations and write to the save folder (the original file path)
  async function saveImage() {
    if (!filePath || !imageBase64) return;
    // Pin the target: if a capture / open replaces the image while rendering, do not write the old
    // picture (or its project) over the new file
    const generation = imageGeneration;
    await commitTypedText();
    if (imageGeneration !== generation) return;
    const path = filePath;
    const state = renderedState();
    // Re-render only when there are annotations. Otherwise pass the original base64 as is,
    // avoiding a pointless base64 → Uint8Array → base64 round trip
    const dataBase64 = hasAnnotations ? uint8ToBase64(await renderComposite()) : imageBase64;
    if (imageGeneration !== generation) return;
    const project = projectFor(state);
    try {
      const warning = await writeImageFile(path, dataBase64, project);
      if (imageGeneration === generation) fileState = writtenFileState(generation, state);
      sidebarRefresh++;
      warnProjectNotKept(warning);
      invoke("show_notification", {
        title: "Flashcap",
        body: "Saved",
      }).catch(() => {});
    } catch (e) {
      // The write can be rejected, e.g. for a file outside the save directory.
      // Failing silently would leave it "unclear whether it was saved", so report the reason for the failure
      console.error("Failed to save image:", e);
      invoke("show_notification", {
        title: "Flashcap",
        body: `Save failed: ${e}`,
      }).catch(() => {});
    }
  }

  async function openFolder() {
    try {
      if (filePath) {
        // Specifying the file shows the list of files in the folder
        await revealItemInDir(filePath);
      } else {
        // When nothing has been captured, open the save folder
        await invoke("open_save_directory");
      }
    } catch (e) {
      console.error("Failed to open folder:", e);
    }
  }

  function deactivateAllTools() {
    arrowToolActive = false;
    penToolActive = false;
    maskToolActive = false;
    shapeToolActive = false;
    textToolActive = false;
    stepToolActive = false;
    magnifierToolActive = false;
    ocrSelectionActive = false;
    cropToolActive = false;
    cropRect = null;
    arrowOverlayRef?.deselect();
    strokeOverlayRef?.deselect();
    maskOverlayRef?.deselect();
    shapeOverlayRef?.deselect();
    textOverlayRef?.deselect();
    stepOverlayRef?.deselect();
    magnifierOverlayRef?.deselect();
  }

  // When the aspect ratio is locked, the initial frame is the largest one with that ratio, not the whole image
  function fullImageCropRect(): CropRect {
    const bounds = { width: naturalWidth, height: naturalHeight };
    if (cropAspect !== null) return largestAspectRect(cropAspect, bounds);
    return { x: 0, y: 0, width: naturalWidth, height: naturalHeight };
  }

  function toggleCropTool() {
    const wasActive = cropToolActive;
    deactivateAllTools();
    if (wasActive || naturalWidth <= 0 || naturalHeight <= 0) return;
    cropToolActive = true;
    cropRect = fullImageCropRect();
    if (cropSnapEnabled) detectCropSnapLines();
  }

  /** Aspect ratio buttons. Pressing the same ratio again releases it; pressing another ratio switches (mutually exclusive) */
  function toggleCropAspect(ratio: number) {
    cropAspect = cropAspect === ratio ? null : ratio;
    // Refit the current frame to the new ratio the moment it is pressed. On release, the current frame is kept as is
    if (cropAspect !== null && cropRect && naturalWidth > 0 && naturalHeight > 0) {
      cropRect = refitToAspect(cropRect, cropAspect, {
        width: naturalWidth,
        height: naturalHeight,
      });
    }
  }

  function toggleCropSnap() {
    cropSnapEnabled = !cropSnapEnabled;
    // When snapping is turned ON later and detection has not run yet, run it here
    if (cropSnapEnabled && cropToolActive) detectCropSnapLines();
  }

  /**
   * Detect the boundary lines the crop snaps to (once per image).
   *
   * **The detection itself is synchronous and blocks the main thread.** It is not offloaded to a worker.
   * Allocating a canvas of tens of millions of pixels and running getImageData in the same
   * frame as the click that opens the crop tool makes the toolbar response look sluggish, so the opened
   * tool is painted first and then this runs (snapping is only needed from the first drag,
   * so a delay of a few frames is still in time for the interaction).
   */
  async function detectCropSnapLines() {
    // Even if the generations match, recompute if there is no content (if detection could not read the canvas and returned
    // null, retry the next time it is opened)
    if (cropSnapLines && cropSnapLinesRevision === imageRevision) return;
    await waitForImageDecode();
    // Wait until the opened tool has been painted for one frame (after two rAFs it is past the paint)
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    if (!cropToolActive || !imgEl) return;
    if (cropSnapLines && cropSnapLinesRevision === imageRevision) return;
    cropSnapLinesRevision = imageRevision;
    cropSnapLines = detectEdgeSnapLines(imgEl);
  }

  function resetCropRect() {
    if (cropToolActive && naturalWidth > 0) cropRect = fullImageCropRect();
  }

  function cancelCrop() {
    cropToolActive = false;
    cropRect = null;
  }

  /**
   * Crop the base image to the selection. The annotations are not burned in but translated by the crop origin
   * and kept editable (only masks are clamped to the new image area)
   */
  async function applyCrop() {
    if (!cropToolActive || !cropRect) return;
    // If the image was just replaced, the <img> may still hold the old picture
    await waitForImageDecode();
    // A cancel with Esc or a second apply can come in during the await, so re-read the state
    if (!cropToolActive || !cropRect || !imageBase64 || !imgEl) return;
    if (cropImageTo(cropRect) === "whole") cancelCrop();
  }

  // The crop itself (the crop tool's Apply, and the chat agent's crop): the base image becomes the
  // area and the annotations move along, as one undo step. `imgEl` must already show the current
  // image (waitForImageDecode). "whole" / "empty": nothing was cropped
  function cropImageTo(rect: CropRect): "cropped" | "whole" | "empty" {
    if (!imageBase64 || !imgEl) return "empty";
    const cropX = Math.max(0, Math.round(rect.x));
    const cropY = Math.max(0, Math.round(rect.y));
    const cropW = Math.min(Math.round(rect.width), naturalWidth - cropX);
    const cropH = Math.min(Math.round(rect.height), naturalHeight - cropY);
    if (cropW < 1 || cropH < 1) return "empty";
    if (cropX === 0 && cropY === 0 && cropW === naturalWidth && cropH === naturalHeight) return "whole";

    pushUndo();

    const canvas = document.createElement("canvas");
    canvas.width = cropW;
    canvas.height = cropH;
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(imgEl, cropX, cropY, cropW, cropH, 0, 0, cropW, cropH);
    const dataUrl = canvas.toDataURL("image/png");

    imageBase64 = dataUrl.slice(dataUrl.indexOf(",") + 1);
    imageUrl = dataUrl;
    naturalWidth = cropW;
    naturalHeight = cropH;
    // offsetArrowCopy shifts the bend point (bend) too
    arrows = arrows.map((a) => offsetArrowCopy(a, -cropX, -cropY, a.id));
    strokes = strokes.map((st) => offsetStrokeCopy(st, -cropX, -cropY, st.id));
    // A mask cannot be left sticking out of the image. getImageData in renderComposite() returns
    // transparent black outside the canvas, so blur burns the alpha in too via putImageData,
    // and mosaic makes the edge blocks semi-transparent, so the original image meant to be hidden shows through.
    // The part cut off comes back with the original mask on undo
    masks = masks
      .map((m) => {
        const left = Math.max(0, m.x - cropX);
        const top = Math.max(0, m.y - cropY);
        return {
          ...m,
          x: left,
          y: top,
          width: Math.min(m.x - cropX + m.width, cropW) - left,
          height: Math.min(m.y - cropY + m.height, cropH) - top,
        };
      })
      .filter((m) => m.width > 0 && m.height > 0);
    shapes = shapes.map((s) => ({ ...s, x: s.x - cropX, y: s.y - cropY }));
    textAnnotations = textAnnotations.map((t) => ({ ...t, x: t.x - cropX, y: t.y - cropY }));
    steps = steps.map((s) => ({ ...s, x: s.x - cropX, y: s.y - cropY }));
    magnifiers = magnifiers.map((m) => offsetMagnifierCopy(m, -cropX, -cropY, m.id));
    cropToolActive = false;
    cropRect = null;
    bumpImageRevision();
    return "cropped";
  }

  function toggleArrowTool() {
    const wasActive = arrowToolActive;
    deactivateAllTools();
    arrowToolActive = !wasActive;
  }

  /**
   * Single-letter keys A / L: select the arrow tool with a given shape (with head / straight line). Pressing again while it is selected with the same shape releases it
   * (same as toggleShapeTool). The selection is cleared by deactivateAllTools, so the shape goes into the settings for the next annotation drawn
   */
  function toggleArrowToolWithHead(head: ArrowHead) {
    const wasActive = arrowToolActive && arrowSettings.head === head;
    deactivateAllTools();
    if (!wasActive) {
      arrowToolActive = true;
      arrowSettings.head = head;
    }
  }

  function togglePenTool() {
    const wasActive = penToolActive;
    deactivateAllTools();
    penToolActive = !wasActive;
  }

  function toggleMaskTool() {
    const wasActive = maskToolActive;
    deactivateAllTools();
    maskToolActive = !wasActive;
  }

  function toggleShapeTool(type: ShapeType) {
    const wasActive = shapeToolActive && shapeSettings.type === type;
    deactivateAllTools();
    if (!wasActive) {
      shapeToolActive = true;
      shapeSettings.type = type;
    }
  }

  /** Switching from a single-letter key. Calls the same toggle as the toolbar button */
  function toggleToolByShortcut(tool: ShortcutTool) {
    switch (tool) {
      case "arrow": toggleArrowToolWithHead("start"); break;
      case "line": toggleArrowToolWithHead("none"); break;
      case "pen": togglePenTool(); break;
      case "rect":
      case "ellipse":
      case "highlight":
      case "spotlight": toggleShapeTool(tool); break;
      case "step": toggleStepTool(); break;
      case "magnifier": toggleMagnifierTool(); break;
      case "text": toggleTextTool(); break;
      case "mask": toggleMaskTool(); break;
      case "crop": toggleCropTool(); break;
    }
  }

  function toggleTextTool() {
    const wasActive = textToolActive;
    deactivateAllTools();
    textToolActive = !wasActive;
  }

  function toggleStepTool() {
    const wasActive = stepToolActive;
    deactivateAllTools();
    stepToolActive = !wasActive;
  }

  function toggleMagnifierTool() {
    const wasActive = magnifierToolActive;
    deactivateAllTools();
    magnifierToolActive = !wasActive;
  }

  async function ocrCopyAndNotify(text: string, button: "full" | "region" | "capture") {
    await writeText(text);
    ocrSuccessButton = button;
    setTimeout(() => (ocrSuccessButton = null), 3000);
    const charCount = [...text].length;
    invoke("show_notification", {
      title: "Flashcap",
      body: `Copied ${charCount} characters`,
    }).catch(() => {});
  }

  // "Redact sensitive text" (CYBERNEURA-DEV-1210, macOS only): OCR the whole image and put masks on the boxes of lines that look like
  // emails / IPs / tokens / JWTs / long alphanumeric secrets / card numbers (`sensitiveText.ts`).
  // What it places are ordinary mask annotations, so false positives can be removed with Delete and misses can be added by hand.
  // OCR runs on the base image without annotations (imageBase64) (it also picks up text already hidden by masks, so
  // masks can overlap, but that is harmless as long as it stays hidden)
  let redactBusy = $state(false);
  // Masks are expanded by 2px on every side beyond the OCR box (so the edges of the glyphs do not peek out)
  const REDACT_PAD = 2;

  async function redactSensitiveText() {
    if (!imageBase64 || redactBusy) return;
    redactBusy = true;
    // If the base image changes while waiting for OCR, do not put boxes in the old image's coordinates on the new image.
    // Not only captures / pastes (which advance imageGeneration): cropping and its undo replace
    // imageBase64 without advancing imageGeneration, so compare against the very base64 passed to OCR
    // itself
    const generation = imageGeneration;
    const source = imageBase64;
    try {
      const lines = await invoke<OcrLine[]>("ocr_image_boxes", { dataBase64: source });
      if (imageGeneration !== generation || imageBase64 !== source) return;
      const hits = findSensitive(lines);
      if (hits.length === 0) {
        toast.info("No sensitive text found");
        return;
      }
      const added: MaskRect[] = hits
        .map((line) => maskRectFor(line, REDACT_PAD, naturalWidth, naturalHeight))
        .filter((r) => r.width > 0 && r.height > 0)
        .map((r) => ({
          id: crypto.randomUUID(),
          ...r,
          // Always fill (mosaic / blur can be reversed; redactMaskStyle in sensitiveText.ts)
          ...redactMaskStyle(maskSettings.color),
        }));
      if (added.length === 0) {
        toast.info("No sensitive text found");
        return;
      }
      pushUndo();
      masks = [...masks, ...added];
      toast.success(`Masked ${added.length} line${added.length === 1 ? "" : "s"} of sensitive text`);
    } catch (e) {
      console.error("Redact failed:", e);
      toast.error("Could not detect sensitive text", { description: String(e) });
    } finally {
      redactBusy = false;
    }
  }

  async function ocrFullImage() {
    if (!imageBase64) return;
    try {
      const result = await invoke<string>("ocr_image", { dataBase64: imageBase64 });
      if (result) await ocrCopyAndNotify(result, "full");
    } catch (e) {
      console.error("OCR failed:", e);
    }
  }

  function ocrRegionSelect() {
    deactivateAllTools();
    ocrSelectionActive = true;
  }

  async function onOcrRegionSelected(region: { x: number; y: number; width: number; height: number }) {
    ocrSelectionActive = false;
    if (!imageBase64) return;
    try {
      const result = await invoke<string>("ocr_image", { dataBase64: imageBase64, region });
      if (result) await ocrCopyAndNotify(result, "region");
    } catch (e) {
      console.error("OCR region failed:", e);
    }
  }

  async function ocrCaptureRegion() {
    const appWindow = getCurrentWindow();
    try {
      await appWindow.hide();
      const result = await invoke<string>("ocr_capture_region");
      if (result) await ocrCopyAndNotify(result, "capture");
    } catch (e) {
      const errorStr = String(e);
      if (!errorStr.includes("cancelled")) {
        console.error("OCR capture failed:", e);
      }
    } finally {
      // OCR is mainly for copying to the clipboard and involves no window interaction, so
      // unlike captureScreen() it only shows the window, without stealing focus via setFocus().
      await appWindow.show();
    }
  }

  async function handleDragFile() {
    if (filePath) {
      // Target the image at the moment this started (same reason as copyImage)
      const generation = imageGeneration;
      const captured = imageFromCapture;
      await saveCompositeToFile();
      if (imageGeneration !== generation) return;
      // Read after the write: the first write of an animation's frame changes it (`stillCopy`)
      const path = filePath;
      // If the setting is ON and it is a Retina 2x capture, the file handed over is a downscaled copy (the saved file stays full size)
      const share = await prepareShareImage(path, captured);
      if (imageGeneration !== generation) return;
      const dragPath = share?.path ?? path;
      startDrag({ item: [dragPath], icon: dragPath });
    }
  }

  // Open the image chosen in the thumbnail browser in the main view.
  // The current image's annotations and cropping are written back to the file first (if it cannot be written back, do not open — opening would lose them).
  // **Even with repeated clicks, process one at a time.** Running in parallel would let the slower load
  // overwrite the last chosen image afterwards. Of those chosen during processing, only the last one is remembered and opened later
  let sidebarOpening = false;
  let sidebarOpenNext: string | null = null;

  async function openFromSidebar(path: string) {
    if (sidebarOpening) {
      sidebarOpenNext = path;
      return;
    }
    sidebarOpening = true;
    try {
      let next: string | null = path;
      while (next) {
        sidebarOpenNext = null;
        await openOneFromSidebar(next);
        next = sidebarOpenNext;
      }
    } finally {
      sidebarOpening = false;
    }
  }

  // Write the current image back, repeating until no edit arrived meanwhile (captureScreen,
  // captureVideo). Text being typed is committed first; it only reaches editRevision once
  // committed, so it is committed again before comparing (otherwise those characters would end up
  // on the next image). false = not written back (a toast says why), so do not replace the image
  // `onFailure` shows the reason instead of the plain toast
  async function writeBackUntilSettled(
    keptChangingMessage: string,
    onFailure: WriteBackFailure = toastWriteBackFailure,
  ): Promise<boolean> {
    try {
      for (let round = 0; ; round++) {
        textOverlayRef?.deselect();
        await tick();
        const edits = editRevision;
        if (!(await writeBackBeforeSwitching(onFailure))) return false;
        textOverlayRef?.deselect();
        await tick();
        if (editRevision === edits) return true;
        if (round >= 5) {
          // Edits keep landing during each write-back; going on would lose the last one
          onFailure(keptChangingMessage);
          return false;
        }
      }
    } catch (e) {
      console.error("Failed to write back the current image:", e);
      onFailure("Could not save the current image", String(e));
      return false;
    }
  }

  type WriteBackFailure = (title: string, description?: string) => void;

  function toastWriteBackFailure(title: string, description?: string) {
    toast.error(title, { description, duration: 15000 });
  }

  async function writeBackBeforeSwitching(onFailure: WriteBackFailure = toastWriteBackFailure): Promise<boolean> {
    if (videoMode) return releaseRecording(onFailure);
    if (!imageUrl) return true;
    try {
      await saveCompositeToFile();
      return true;
    } catch (e) {
      onFailure("Could not save the current image", String(e));
      return false;
    }
  }

  // Closing the main window, quitting and the restart after an update (CYBERNEURA-DEV-1660). Rust
  // (leave.rs) waits for the answer: "saved" lets it go on; "not-saved" keeps the app open, and the
  // toast's button leaves anyway. Rust answers false when the request is no longer open (replaced by
  // another one, or its own dialog is already asking); then only the reason is shown
  interface LeaveRequest {
    id: number;
    discardLabel: string;
  }
  // One toast for all requests: a new request takes the place of the previous one's
  const LEAVE_TOAST_ID = "leave-not-saved";

  async function saveBeforeLeaving({ id, discardLabel }: LeaveRequest) {
    const answer = (value: "saved" | "not-saved" | "discard" | "cancel") =>
      invoke<boolean>("answer_leave_request", { id, answer: value });
    toast.dismiss(LEAVE_TOAST_ID);
    // A recording being finalized is not on screen yet; it has to be asked about too
    await stopping;
    if (recordingAtRisk()) {
      // "not-saved" first: Rust shows the window and stops its timeout, as the user may take long to answer
      try {
        if (!(await answer("not-saved"))) return;
        const leave =
          (await releaseRecording()) &&
          (await writeBackUntilSettled("The image kept changing; it was not saved"));
        await answer(leave ? "discard" : "cancel");
      } catch (e) {
        console.error("Failed to answer the leave request:", e);
      }
      return;
    }
    let title = "";
    let description: string | undefined;
    const saved = await writeBackUntilSettled("The image kept changing; it was not saved", (t, d) => {
      title = t;
      description = d;
    });
    try {
      if (saved) {
        await answer("saved");
        return;
      }
      if (!(await answer("not-saved"))) {
        toastWriteBackFailure(title, description);
        return;
      }
      const stay = () => void answer("cancel");
      toast.error(title, {
        id: LEAVE_TOAST_ID,
        description,
        duration: 15000,
        action: { label: discardLabel, onClick: () => void answer("discard") },
        onDismiss: stay,
        onAutoClose: stay,
      });
    } catch (e) {
      console.error("Failed to answer the leave request:", e);
    }
  }

  async function openOneFromSidebar(path: string) {
    if (isCapturing || isRecording) return;
    if (path === filePath && !videoMode) return;
    if (refuseTrashingPath(path)) return;
    // Commit the text being typed before writing back and before each comparison (same reason as pasteImage)
    textOverlayRef?.deselect();
    await tick();
    const generation = imageGeneration;
    // Editing is still possible during write-back and loading, so this is the marker for seeing whether things changed afterwards.
    // **Take it before starting the write-back** — the write-back writes the picture rendered partway through, so
    // edits made during it are not included in this write-back
    let edits = editRevision;
    if (!(await writeBackBeforeSwitching())) return;
    let result: ScreenshotResult;
    let restored: RestoredProject | null;
    try {
      await sidebarConfigWrite;
      result = await invoke<ScreenshotResult>("load_image_file", { path, deferResize: true });
      restored = await loadEditableProject(result);
    } catch (e) {
      toast.error("Could not open the image", { description: String(e), duration: 15000 });
      // It was deleted, etc. Bring the list in line with the current contents
      sidebarRefresh++;
      return;
    }
    if (imageGeneration !== generation) return;
    textOverlayRef?.deselect();
    await tick();
    // If a capture / paste etc. changed it to a different image during loading, do not replace that one
    // (also checked after the re-write-back. If it changed in between, what was written back is the new image)
    if (imageGeneration !== generation) return;
    // Annotations added during write-back / loading are also written back before replacing. Edits can happen during
    // the write-back too, so repeat until nothing changes during the write-back (there is no await between the last check
    // and applyScreenshotResult, so nothing can cut in there)
    // editRevision is advanced by an $effect, so compare after the await (= after the effect has run)
    for (let round = 0; editRevision !== edits; round++) {
      if (round >= 5) {
        toast.error("The image kept changing while switching; it was not replaced");
        return;
      }
      edits = editRevision;
      if (!(await writeBackBeforeSwitching())) return;
      if (imageGeneration !== generation) return;
      textOverlayRef?.deselect();
      await tick();
      if (imageGeneration !== generation) return;
    }
    if (trashedWhileLoading(path)) return;
    applyScreenshotResult(result, "file", restored);
    invoke("fit_window_to_image", { width: result.width, height: result.height }).catch((e) =>
      console.error("Failed to resize the window:", e)
    );
  }

  // Move to Trash from the sidebar (CYBERNEURA-DEV-1590). The OS Trash is the undo; nothing goes
  // on the app's undo stack.
  // **While the paths are moved, nothing is written to them** (writeImageFile checks
  // `trashingPaths` when the write runs): a write-back after the move would create the file again in
  // the save folder. The write already running is waited for, so the Trash gets that version.
  // **The open image leaves the editor only if it really went to the Trash** — if the move fails,
  // its unsaved edits stay and the next write-back writes them.
  // Loads of these paths are refused meanwhile, and a load that started before is not applied
  // afterwards (`trashedWhileLoading`), so a trashed image cannot be reopened and saved back
  let sidebarTrashing = false;
  const trashingPaths = new Set<string>();
  const trashedPaths = new Set<string>();

  // A load of `path` is starting. false = go on. A path trashed earlier may load again (Put Back)
  function refuseTrashingPath(path: string): boolean {
    if (trashingPaths.has(path)) {
      toast.error("The image is being moved to the Trash");
      return true;
    }
    trashedPaths.delete(path);
    return false;
  }

  function trashedWhileLoading(path: string): boolean {
    return trashingPaths.has(path) || trashedPaths.has(path);
  }

  async function trashFromSidebar(paths: string[]) {
    if (sidebarTrashing || paths.length === 0) return;
    if (isCapturing || isRecording || sidebarOpening) {
      toast.error("Try again once the current capture or image has finished loading");
      return;
    }
    sidebarTrashing = true;
    for (const path of paths) trashingPaths.add(path);
    try {
      await writeTail;
      const outcome = await invoke<TrashOutcome>("trash_saved_images", { paths });
      for (const path of outcome.trashed) trashedPaths.add(path);
      if (!videoMode && filePath !== null && outcome.trashed.includes(filePath)) {
        clearImageState();
      }
      const moved = outcome.trashed.length;
      if (outcome.errors.length > 0) {
        toast.error(
          moved > 0
            ? `Moved ${moved} of ${paths.length} images to the Trash`
            : "Could not move to the Trash",
          { description: outcome.errors.join("\n"), duration: 15000 }
        );
      } else {
        toast.success(moved === 1 ? "Moved to the Trash" : `Moved ${moved} images to the Trash`, {
          duration: 3000,
        });
      }
      for (const warning of outcome.warnings) {
        toast.warning("The editable copy was not removed", { description: warning, duration: 15000 });
      }
    } catch (e) {
      toast.error("Could not move to the Trash", { description: String(e), duration: 15000 });
    } finally {
      for (const path of paths) trashingPaths.delete(path);
      sidebarTrashing = false;
      sidebarRefresh++;
    }
  }

  // A thumbnail was dragged: hand over the file itself, the same as dragging a file from Finder
  async function dragFromSidebar(path: string) {
    sidebarDragPath = path;
    try {
      // If it is the image shown in the main view, burn in the annotations before handing it over, the same as the toolbar drag
      // An animation that is open is handed over as it is: its annotations go to another file
      if (path === filePath && !videoMode && stillCopy?.path !== null) await saveCompositeToFile();
      await startDrag({ item: [path], icon: path }, () => {
        // Whether onDragDropEvent for a drop onto our own window or this notification comes first
        // is not determined, so forget it after a short wait
        setTimeout(() => {
          if (sidebarDragPath === path) sidebarDragPath = null;
        }, 1000);
      });
    } catch (e) {
      sidebarDragPath = null;
      console.error("Failed to start dragging:", e);
    }
  }

  async function runShellCommand(command: ShellCommand) {
    if (!filePath) return;
    let imagePath = filePath;
    const generation = imageGeneration;
    const label = shellCommandLabel(command);
    const toastId = toast.loading(`Running "${label}"...`);
    try {
      // Pass the version with annotations and cropping burned in to the command (same as copying the path)
      await saveCompositeToFile();
      // Nothing was written for the image the command was started on
      if (imageGeneration !== generation) throw new Error("Another image was opened meanwhile");
      // The first write of an animation's frame changes the path (`stillCopy`)
      imagePath = filePath;
      const result = await invoke<ShellRunResult>("run_shell_command", { id: command.id, imagePath });
      const action = { label: "View log", onClick: () => openShellLog(result.log_path) };
      if (result.success) {
        toast.success(`"${label}" finished`, { id: toastId, action, duration: 5000 });
      } else {
        const code = result.exit_code != null ? ` (exit code ${result.exit_code})` : "";
        toast.error(`"${label}" failed${code}`, { id: toastId, action, duration: 15000 });
      }
    } catch (e) {
      toast.error(`Could not run "${label}"`, { id: toastId, description: String(e), duration: 15000 });
    }
  }

  function openShellLog(path: string) {
    invoke("open_shell_log", { path }).catch((e) => toast.error("Could not open the log", { description: String(e) }));
  }

  function openShellLogDir() {
    invoke("open_shell_log_dir").catch((e) => toast.error("Could not open the logs folder", { description: String(e) }));
  }

  // --- AI chat: the tools the agent calls ---
  //
  // What the agent may send and how it becomes annotations is pure and tested (src/lib/agentTools.ts).
  // This half touches the editor. Every edit goes through pushUndo, so ⌘Z takes back one tool call.

  function annotationState(): ProjectAnnotations {
    return {
      arrows: $state.snapshot(arrows),
      strokes: $state.snapshot(strokes),
      masks: $state.snapshot(masks),
      shapes: $state.snapshot(shapes),
      texts: $state.snapshot(textAnnotations),
      steps: $state.snapshot(steps),
      magnifiers: $state.snapshot(magnifiers),
    };
  }

  // New annotations look like ones drawn by hand: the styles the agent does not give come from the toolbar's settings
  function agentToolContext(): AgentToolContext {
    return {
      imageWidth: naturalWidth,
      imageHeight: naturalHeight,
      annotationScale,
      arrow: $state.snapshot(arrowSettings),
      mask: { color: maskSettings.color },
      shape: $state.snapshot(shapeSettings),
      text: $state.snapshot(textSettings),
      step: $state.snapshot(stepSettings),
      magnifier: $state.snapshot(magnifierSettings),
      newId: () => crypto.randomUUID(),
    };
  }

  function annotationCount(): number {
    return arrows.length + strokes.length + masks.length + shapes.length + textAnnotations.length + steps.length + magnifiers.length;
  }

  // One undo step. Only the lists that changed are assigned (the others keep their objects)
  function applyAgentAnnotations(before: ProjectAnnotations, next: ProjectAnnotations) {
    pushUndo();
    if (next.arrows !== before.arrows) arrows = next.arrows;
    if (next.strokes !== before.strokes) strokes = next.strokes;
    if (next.masks !== before.masks) masks = next.masks;
    if (next.shapes !== before.shapes) shapes = next.shapes;
    if (next.texts !== before.texts) textAnnotations = next.texts;
    if (next.steps !== before.steps) steps = next.steps;
    if (next.magnifiers !== before.magnifiers) magnifiers = next.magnifiers;
  }

  // Text being typed lives only in TextOverlay until it is committed: commit it, so that an edit
  // by the agent neither loses it nor is built on a list that is about to change
  async function settleEditorForAgent() {
    textOverlayRef?.deselect();
    await tick();
  }

  function deselectAllAnnotations() {
    arrowOverlayRef?.deselect();
    strokeOverlayRef?.deselect();
    maskOverlayRef?.deselect();
    shapeOverlayRef?.deselect();
    textOverlayRef?.deselect();
    stepOverlayRef?.deselect();
    magnifierOverlayRef?.deselect();
  }

  // The masks the agent placed in this chat and nobody has touched since (AgentMaskLedger). The agent may
  // change or remove only these. Any other mask hides something from the agent: if the agent could move
  // or remove it, its next view_image / read_text would show what is under it
  const agentMasks = new AgentMaskLedger();
  let agentMasksSession = -1;
  // The base image, as a number that advances whenever it is another one (a crop, its undo, a new image)
  let agentMasksBase: string | null = null;
  let agentMasksBaseEpoch = 0;

  function agentBaseEpoch(): number {
    if (imageBase64 !== agentMasksBase) {
      agentMasksBase = imageBase64;
      agentMasksBaseEpoch++;
    }
    return agentMasksBaseEpoch;
  }

  // At the start of every tool call: a new chat (or another agent) owns nothing, and a mask the user
  // has changed since the agent placed it is the user's from now on
  function settleAgentMasks() {
    if (agentMasksSession !== chat.session) {
      agentMasks.clear();
      agentMasksSession = chat.session;
    }
    agentMasks.prune($state.snapshot(masks), agentBaseEpoch());
  }

  // Whenever the masks or the base image change, by whoever: a mask that is no longer as the agent left
  // it is the user's from that moment, not from the agent's next tool call — a move that is undone
  // again before the agent does anything has still been the user's decision about that mask.
  // (The agent's own edits record their masks right after applying them, before this runs.)
  $effect(() => {
    void imageBase64;
    const current = $state.snapshot(masks);
    untrack(() => agentMasks.prune(current, agentBaseEpoch()));
  });

  const agentMayEditMask = (mask: MaskRect): boolean => agentMasks.owns(mask, agentBaseEpoch());

  // After a tool call: the masks it added or changed are the agent's, in the state they are in now
  function recordAgentMasks(ids: readonly (string | undefined)[], state: readonly MaskRect[]) {
    agentMasks.record(ids, state, agentBaseEpoch());
  }

  const agentText = (text: string): HostToolResult => ({ content: [{ type: "text", text }] });

  // What a tool call must not outlive: the image it was asked about. A step that waited (a decode, OCR,
  // rendering) checks this before it goes on, so that an edit meant for one image does not land on the next
  function agentImageKey(): string {
    return `${imageGeneration}:${imageBase64?.length ?? 0}:${naturalWidth}x${naturalHeight}`;
  }

  // A mask on its way is not in `masks` yet: one being drawn until the button is released (MaskOverlay's
  // draft), and the ones "Redact sensitive text" will add while its OCR runs. What they are about to
  // cover is not blanked yet, so the agent is not shown the image, nor given its text, meanwhile.
  // Call after `await tick()` (the drawing flag is set by an effect)
  function refuseWhileMaskIsDrawn() {
    if (maskDrafting || redactBusy) throw new AgentToolError("The user is masking part of the image right now. Try again in a moment.");
  }

  async function runAgentTool(tool: string, args: Record<string, unknown>): Promise<HostToolResult> {
    // Taken once: a message sent while this call waits must not let it go on with another image
    const turnImage = chat.turnImage;
    const sameTurnImage = () => assertTurnImage(turnImage, imageGeneration);
    try {
      sameTurnImage();
      if (!imageBase64 || videoMode || isCapturing || isRecording) {
        throw new AgentToolError("No image is open in the editor right now.");
      }
      // Right after an image was opened its size is not known until it has decoded
      if (naturalWidth <= 0 || naturalHeight <= 0) await waitForImageDecode();
      sameTurnImage();
      if (!imageBase64 || naturalWidth <= 0 || naturalHeight <= 0) {
        throw new AgentToolError("The image is still loading. Try again.");
      }
      settleAgentMasks();
      const image = agentImageKey();
      const sameImage = () => {
        sameTurnImage();
        if (agentImageKey() !== image) throw new AgentToolError("The image changed while this was being done. Look at it again with view_image.");
      };
      switch (tool) {
        case "view_image": {
          const grid = args.grid === true;
          const plan = planView(naturalWidth, naturalHeight, args.region);
          // Rendering waits several times (decodes), and the composite is drawn from the annotations as
          // they are in the middle of that. The hidden areas are worked out here, before: if anything at
          // all changes meanwhile — the user adds a mask, or drags one and back — the picture and the
          // blanked areas may not belong together, and it is not sent. `editRevision` counts every
          // change, also one that is undone again (comparing the annotations before and after would miss that)
          await tick();
          refuseWhileMaskIsDrawn();
          const revision = editRevision;
          const base = imageBase64;
          const hidden = hiddenImageRects($state.snapshot(masks), agentMayEditMask);
          const count = annotationCount();
          // What the user masked is blanked in the base image before anything is drawn on it
          const png = await renderComposite(hidden.length > 0 ? await blankedBase(base, hidden) : undefined);
          const data = await renderAgentView(png, plan, grid, hidden);
          await tick();
          sameTurnImage();
          refuseWhileMaskIsDrawn();
          if (agentImageKey() !== image || imageBase64 !== base || editRevision !== revision) {
            throw new AgentToolError("The image changed while it was being drawn. Call view_image again.");
          }
          return {
            content: [
              { type: "text", text: viewCaption(plan, naturalWidth, naturalHeight, grid, count, hiddenInView(plan, hidden)) },
              { type: "image", data, mimeType: "image/jpeg" },
            ],
          };
        }
        case "list_annotations":
          return agentText(
            JSON.stringify({ image: { width: naturalWidth, height: naturalHeight }, annotations: listAnnotations(annotationState()) }),
          );
        case "add_annotations": {
          // A call that will be refused must not commit the text the user is typing: check it first
          addAnnotations(annotationState(), args.annotations, agentToolContext());
          await settleEditorForAgent();
          sameImage();
          const before = annotationState();
          const { next, changed } = addAnnotations(before, args.annotations, agentToolContext());
          applyAgentAnnotations(before, next);
          recordAgentMasks(changed.map((a) => a.id), next.masks);
          return agentText(`Added ${changed.length} annotation${changed.length === 1 ? "" : "s"}:\n${JSON.stringify(changed)}`);
        }
        case "update_annotations": {
          updateAnnotations(annotationState(), args.changes, agentToolContext(), agentMayEditMask);
          await settleEditorForAgent();
          sameImage();
          const before = annotationState();
          const { next, changed } = updateAnnotations(before, args.changes, agentToolContext(), agentMayEditMask);
          applyAgentAnnotations(before, next);
          recordAgentMasks(changed.map((a) => a.id), next.masks);
          return agentText(`Changed ${changed.length} annotation${changed.length === 1 ? "" : "s"}. They are now:\n${JSON.stringify(changed)}`);
        }
        case "remove_annotations": {
          removeAnnotations(annotationState(), args, agentMayEditMask);
          await settleEditorForAgent();
          sameImage();
          const before = annotationState();
          const { next, removed, kept } = removeAnnotations(before, args, agentMayEditMask);
          if (removed > 0) {
            // A removed annotation may be the selected one
            deselectAllAnnotations();
            applyAgentAnnotations(before, next);
          }
          const left =
            kept.length > 0
              ? ` ${kept.length} mask${kept.length === 1 ? " was" : "s were"} left in place: the user placed or changed ${kept.length === 1 ? "it" : "them"}, and only the user can remove ${kept.length === 1 ? "it" : "them"}.`
              : "";
          return agentText(`Removed ${removed} annotation${removed === 1 ? "" : "s"}.${left}`);
        }
        case "read_text": {
          if (isWindows) throw new AgentToolError("Reading text is available on macOS only.");
          await tick();
          refuseWhileMaskIsDrawn();
          const base = imageBase64;
          // OCR reads the base image, which still has what is masked. What the user masked is blanked
          // before OCR sees it; lines under any mask are also dropped below
          const hidden = hiddenImageRects($state.snapshot(masks), agentMayEditMask);
          const readable = hidden.length > 0 ? (await blankedBase(base, hidden)).replace(/^data:image\/png;base64,/, "") : base;
          const lines = await invoke<OcrLine[]>("ocr_image_boxes", { dataBase64: readable });
          await tick();
          sameTurnImage();
          refuseWhileMaskIsDrawn();
          if (agentImageKey() !== image || imageBase64 !== base) {
            throw new AgentToolError("The image changed while it was being read. Call read_text again.");
          }
          // The masks are read after the wait: one the user added meanwhile counts
          const visible = visibleTextLines(lines, $state.snapshot(masks));
          return agentText(JSON.stringify({ image: { width: naturalWidth, height: naturalHeight }, lines: visible }));
        }
        case "crop": {
          const area = cropArea(args, naturalWidth, naturalHeight);
          if (!area) return agentText(`That is the whole image (${naturalWidth} x ${naturalHeight}). Nothing was cropped.`);
          await settleEditorForAgent();
          // The displayed <img> is what the crop is cut from
          await waitForImageDecode();
          sameImage();
          deactivateAllTools();
          // The crop moves and clamps the masks: the agent's own stay the agent's
          const ownMasks = agentMasks.owned($state.snapshot(masks), agentBaseEpoch());
          // The crop tool's own code: it moves the annotations, clamps the masks and pushes the undo step
          if (cropImageTo(area) !== "cropped") throw new AgentToolError("The image could not be cropped.");
          recordAgentMasks(ownMasks, $state.snapshot(masks));
          return agentText(
            `Cropped. The image is now ${naturalWidth} x ${naturalHeight} px, and every position moved by (-${area.x}, -${area.y}).`,
          );
        }
        default:
          throw new AgentToolError(`Unknown tool: ${tool}`);
      }
    } catch (e) {
      // A problem with what the agent sent goes back to it as the tool's error, so that it can correct itself
      if (e instanceof AgentToolError) return { content: [{ type: "text", text: e.message }], isError: true };
      console.error(`Chat tool ${tool} failed:`, e);
      return { content: [{ type: "text", text: `Flashcap could not do that: ${String(e)}` }], isError: true };
    }
  }

  configureChat({
    tools: {
      name: AGENT_TOOLS_NAME,
      description: AGENT_TOOLS_DESCRIPTION,
      tools: AGENT_TOOLS,
      call: runAgentTool,
    },
    image: () => imageGeneration,
    // The agent cannot see the editor: every message says what is open right now
    prompt: (text) =>
      chatPrompt(
        text,
        imageBase64 && !videoMode && naturalWidth > 0
          ? { width: naturalWidth, height: naturalHeight, annotations: annotationCount() }
          : null,
      ),
  });
</script>

<div class="flex flex-col h-screen bg-neutral-900 text-white font-[-apple-system,BlinkMacSystemFont,'Segoe_UI',Roboto,sans-serif]">
  <Toaster theme="dark" position="bottom-center" richColors closeButton />
  <Toolbar
    onPinToScreen={pinToScreen}
    hasImage={imageUrl != null}
    {filePath}
    {copyPathSuccess}
    {copyImageSuccess}
    isCapturing={isCapturing || isRecording}
    {timerDelay}
    onCopyPath={copyPath}
    onCopyImage={copyImage}
    onOpenFolder={openFolder}
    {ocrSuccessButton}
    {ocrSelectionActive}
    onOcrFullImage={ocrFullImage}
    onOcrRegionSelect={ocrRegionSelect}
    onOcrCaptureRegion={ocrCaptureRegion}
    onCapture={captureScreen}
    onCaptureVideo={() => captureVideo()}
    {videoMode}
    onDragFile={handleDragFile}
    {highlightCapture}
    onHighlightEnd={() => highlightCapture = false}
    {autoCopyMode}
    onChangeAutoCopyMode={changeAutoCopyMode}
    {shellCommands}
    onRunShellCommand={runShellCommand}
    onOpenShellLogs={openShellLogDir}
    {sidebarVisible}
    {viewZoomLabel}
    viewZoomFitted={viewZoom === null}
    onZoomView={applyZoomAction}
    sidebarToggleReady={configLoaded}
    onToggleSidebar={toggleSidebar}
    chatAvailable={chatEnabled}
    chatVisible={chatPaneVisible}
    chatBusy={chat.busy}
    onToggleChat={toggleChatPane}
  />

  <div class="flex-1 flex min-h-0">
  {#if sidebarVisible}
    <ThumbnailSidebar
      currentPath={filePath}
      refreshToken={`${filePath}|${imageRevision}|${sidebarRefresh}`}
      onSelect={openFromSidebar}
      onDragOut={dragFromSidebar}
      onTrash={trashFromSidebar}
    />
  {/if}

  <!-- The editor pane, right of the saved images: the settings row on top of the tool palette, the image and the chat -->
  <div class="flex-1 flex flex-col min-w-0">
  {#if !videoMode}
    <ToolSettingsBar
      {arrowToolActive}
      {penToolActive}
      {maskToolActive}
      {shapeToolActive}
      {textToolActive}
      {stepToolActive}
      {magnifierToolActive}
      {cropToolActive}
      {cropRect}
      {cropSnapEnabled}
      {cropAspect}
      {filePath}
      arrowSettings={arrowPanel}
      shapeSettings={shapePanel}
      maskSettings={maskPanel}
      textSettings={textPanel}
      stepSettings={stepPanel}
      {magnifierPanel}
      {selectionKind}
      selectedShapeType={selectedShape?.type ?? null}
      {redactBusy}
      onRedactSensitiveText={redactSensitiveText}
      onToggleCropSnap={toggleCropSnap}
      onToggleCropAspect={toggleCropAspect}
      onApplyCrop={applyCrop}
      onResetCrop={resetCropRect}
      onCancelCrop={cancelCrop}
      onUpdateArrowSetting={updateArrowSetting}
      onUpdateShapeSetting={updateShapeSetting}
      onUpdateMaskSetting={updateMaskSetting}
      onUpdateTextSetting={updateTextSetting}
      onUpdateStepSetting={updateStepSetting}
      onUpdateMagnifierSetting={updateMagnifierSetting}
      onEndStyleEdit={endStyleEdit}
      imageBorderColor={imageBorder?.color ?? null}
      onUpdateImageBorderColor={updateImageBorderColor}
    />
  {/if}
  <div class="flex-1 flex min-h-0">
  {#if !videoMode}
    <ToolPalette
      shapeType={shapeSettings.type}
      {arrowToolActive}
      {penToolActive}
      {shapeToolActive}
      {stepToolActive}
      {magnifierToolActive}
      {textToolActive}
      {maskToolActive}
      {cropToolActive}
      hasImage={imageUrl != null}
      onToggleArrowTool={toggleArrowTool}
      onTogglePenTool={togglePenTool}
      onToggleShapeTool={toggleShapeTool}
      onToggleStepTool={toggleStepTool}
      onToggleMagnifierTool={toggleMagnifierTool}
      onToggleTextTool={toggleTextTool}
      onToggleMaskTool={toggleMaskTool}
      onToggleCropTool={toggleCropTool}
      imageBorderOn={imageBorder !== null}
      onToggleImageBorder={toggleImageBorder}
    />
  {/if}

  <!-- Fitted (the default): centered, nothing to scroll. Zoomed: a scroll container; centering is
       left to the content's auto margins, because justify / align center would push the left and
       top of a larger image out of the scrollable area -->
  <div
    bind:this={viewportEl}
    class="flex-1 min-w-28 flex p-5 {zoomedLayout
      ? 'overflow-auto'
      : 'items-center justify-center overflow-hidden'}"
    class:pan-armed={panArmed}
    class:panning
  >
    {#if isRecording}
      <div class="flex flex-col items-center gap-5">
        <div class="flex items-center gap-3">
          <span class="w-3.5 h-3.5 rounded-full bg-red-500 animate-pulse"></span>
          <span class="text-3xl font-semibold tabular-nums text-white">{recordElapsedLabel}</span>
        </div>
        <button
          class="flex items-center gap-2 px-5 py-2.5 rounded-lg bg-red-600 hover:bg-red-500 text-white text-sm border-none cursor-pointer transition-colors disabled:opacity-60 disabled:cursor-not-allowed"
          onclick={stopRecording}
          disabled={isStopping}
        >
          {#if isStopping}
            <i class="bi bi-arrow-repeat animate-spin text-lg"></i> Stopping…
          {:else}
            <i class="bi bi-stop-fill text-lg"></i> Stop and export
          {/if}
        </button>
        <div class="text-neutral-500 text-xs">You can also press Esc to stop</div>
      </div>
    {:else if videoMode && videoUrl && videoPath}
      <VideoTrimmer
        {videoUrl}
        {videoPath}
        {ffmpegAvailable}
        onExported={onVideoExported}
        onSaveOriginal={saveOriginalRecording}
        onCheckFfmpeg={checkFfmpeg}
        onNotify={notify}
      />
    {:else if imageUrl}
      <!-- The outer box has the scaled size (what the viewport lays out and scrolls); the inner one
           keeps the natural size and is scaled into it. The outer box clips: a transform does not
           shrink the scrollable overflow, so below 100% the inner box's natural size would
           otherwise extend the scroll range past the image. The shadow is the outer box's own,
           which its overflow does not clip. -->
      <div
        bind:this={canvasEl}
        class="relative m-auto shrink-0 overflow-hidden shadow-[0_4px_20px_rgba(0,0,0,0.5)]"
        class:rounded={!imageBorder}
        style="width:{naturalWidth * displayScale}px;height:{naturalHeight * displayScale}px;"
      >
      <div
        class="absolute left-0 top-0 overflow-hidden"
        style="width:{naturalWidth}px;height:{naturalHeight}px;transform:scale({displayScale});transform-origin:top left;"
      >
        <img
          bind:this={imgEl}
          src={imageUrl}
          alt="Screenshot"
          class="block w-full h-full select-none pointer-events-none"
          draggable="false"
          onload={onImageLoad}
        />
        <ImageBorderLayer border={imageBorder} imageWidth={naturalWidth} imageHeight={naturalHeight} {annotationScale} {masks} part="off-masks" />
        <HighlightLayer {shapes} {masks} {lumaMap} />
        <SpotlightLayer
          shapes={shapeDraft?.type === "spotlight" ? [...shapes, shapeDraft] : shapes}
          {masks}
          imageWidth={naturalWidth}
          imageHeight={naturalHeight}
          darkness={shapeSettings.spotlightDarkness}
        />
        <MaskOverlay
          bind:this={maskOverlayRef}
          bind:selectedId={maskSelectedId}
          {masks}
          settings={maskSettings}
          toolActive={maskToolActive}
          interactive={maskToolActive || (noToolActive && masks.length > 0)}
          scale={displayScale}
          {imageRevision}
          onBeforeMutate={pushUndo}
          onMasksChange={(newMasks) => (masks = newMasks)}
          onDraftingChange={(drafting) => (maskDrafting = drafting)}
        />
        <!-- The mask areas, which the lower layer leaves out: masks go below the border -->
        <ImageBorderLayer border={imageBorder} imageWidth={naturalWidth} imageHeight={naturalHeight} {annotationScale} {masks} part="on-masks" />
        <ShapeOverlay
          bind:this={shapeOverlayRef}
          bind:selectedId={shapeSelectedId}
          {shapes}
          settings={shapeSettings}
          toolActive={shapeToolActive}
          interactive={shapeToolActive || (noToolActive && shapes.length > 0)}
          scale={displayScale}
          {annotationScale}
          {lumaMap}
          onBeforeMutate={pushUndo}
          onShapesChange={(newShapes) => (shapes = newShapes)}
          onDraftChange={(shape) => (shapeDraft = shape)}
        />
        <TextOverlay
          bind:this={textOverlayRef}
          bind:selectedId={textSelectedId}
          bind:editingId={textEditingId}
          texts={textAnnotations}
          settings={textSettings}
          toolActive={textToolActive}
          interactive={textToolActive || (noToolActive && textAnnotations.length > 0)}
          scale={displayScale}
          {annotationScale}
          onBeforeMutate={pushUndo}
          onTextsChange={(newTexts) => (textAnnotations = newTexts)}
        />
        <ArrowOverlay
          bind:this={arrowOverlayRef}
          bind:selectedId={arrowSelectedId}
          {arrows}
          settings={arrowSettings}
          toolActive={arrowToolActive}
          interactive={arrowToolActive || noToolActive}
          scale={displayScale}
          {annotationScale}
          onBeforeMutate={pushUndo}
          onArrowsChange={(newArrows) => (arrows = newArrows)}
        />
        <!-- Pen strokes sit above the arrows (and masks, shapes, text) and below the steps, the same order renderComposite draws them -->
        <StrokeOverlay
          bind:this={strokeOverlayRef}
          bind:selectedId={strokeSelectedId}
          {strokes}
          settings={arrowSettings}
          toolActive={penToolActive}
          interactive={penToolActive || (noToolActive && strokes.length > 0)}
          scale={displayScale}
          {annotationScale}
          onBeforeMutate={pushUndo}
          onStrokesChange={(newStrokes) => (strokes = newStrokes)}
        />
        <!-- Magnifiers sit above the pen lines and below the steps, the same order renderComposite draws them -->
        <MagnifierOverlay
          bind:this={magnifierOverlayRef}
          bind:selectedId={magnifierSelectedId}
          {magnifiers}
          settings={magnifierSettings}
          frameSettings={shapeSettings}
          toolActive={magnifierToolActive}
          interactive={magnifierToolActive || (noToolActive && magnifiers.length > 0)}
          scale={displayScale}
          {annotationScale}
          imageWidth={naturalWidth}
          imageHeight={naturalHeight}
          imageHref={magnifierImageHref}
          onBeforeMutate={pushUndo}
          onMagnifiersChange={(next) => (magnifiers = next)}
        />
        <!-- Steps sit above the arrows in the preview, the same order renderComposite draws them
             (arrows first, step badges last), so the export matches what was composed -->
        <StepOverlay
          bind:this={stepOverlayRef}
          bind:selectedId={stepSelectedId}
          {steps}
          settings={stepSettings}
          toolActive={stepToolActive}
          interactive={stepToolActive || (noToolActive && steps.length > 0)}
          scale={displayScale}
          {annotationScale}
          onBeforeMutate={pushUndo}
          onStepsChange={(newSteps) => (steps = newSteps)}
          onSelect={() => {
            // When a badge is selected, clear the selection of the other overlays (so Delete does not apply to both)
            arrowOverlayRef?.deselect();
            strokeOverlayRef?.deselect();
            maskOverlayRef?.deselect();
            shapeOverlayRef?.deselect();
            textOverlayRef?.deselect();
            magnifierOverlayRef?.deselect();
          }}
        />
        <OcrSelectionOverlay
          active={ocrSelectionActive}
          scale={displayScale}
          onRegionSelected={onOcrRegionSelected}
        />
        {#if cropToolActive && cropRect}
          <CropOverlay
            rect={cropRect}
            imageWidth={naturalWidth}
            imageHeight={naturalHeight}
            scale={displayScale}
            snapEnabled={cropSnapEnabled}
            snapLines={cropSnapLines}
            aspect={cropAspect}
            onRectChange={(rect) => (cropRect = rect)}
          />
        {/if}
      </div>
      </div>
    {:else if isCapturing}
      <div class="text-neutral-500 text-sm">Capturing...</div>
    {:else}
      <div class="text-neutral-500 text-sm">No image</div>
    {/if}
  </div>
  {#if chatEnabled && chatPaneVisible}
    <ChatPane
      hasImage={imageUrl != null && !videoMode}
      autofocus={chatPaneOpenedByUser}
      onChangeAgent={changeChatAgent}
      onHistory={(action) => (action === "undo" ? undo() : redo())}
      onClose={toggleChatPane}
    />
  {/if}
  </div>
  </div>
  </div>
</div>

<style>
  @reference "../app.css";

  :global(body) {
    @apply m-0 p-0 overflow-hidden;
  }

  /* Space held while zoomed: the hand, over whatever cursor the active tool sets */
  .pan-armed,
  .pan-armed :global(*) {
    cursor: grab !important;
  }

  .pan-armed.panning,
  .pan-armed.panning :global(*) {
    cursor: grabbing !important;
  }
</style>
