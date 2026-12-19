<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { invoke, convertFileSrc } from "@tauri-apps/api/core";
  import { listen, emit } from "@tauri-apps/api/event";
  import { Toaster, toast } from "svelte-sonner";
  import { writeText, writeImage, readImage } from "@tauri-apps/plugin-clipboard-manager";
  import { confirm } from "@tauri-apps/plugin-dialog";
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
  }

  const SUPPORTED_IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tiff", "tif", "heic", "heif"];

  let isCapturing = $state(false);
  // New Image from Clipboard の処理中 (メニューの連打で書き戻しと差し替えが並走しないため)
  let isCreatingFromClipboard = false;
  let timerDelay = $state(5);

  // 撮影後の自動コピー。コピーするのは Rust 側 (auto_copy.rs) で、ここは選択の表示と保存だけ
  const AUTO_COPY_KEY = "auto_copy_on_capture";
  // null = 設定ファイルをまだ読めていない。ツールバーのボタンはその間押せない
  // (押せると、選んだ値が保存されないまま初回の読み込みで保存値に戻される)
  let autoCopyMode = $state<AutoCopyMode | null>(null);
  // 設定ファイルを読み終えたか。読む前にツール設定の既定値を書き戻さないため
  let configLoaded = $state(false);
  let shellCommands = $state<ShellCommand[]>([]);

  // **未設定・知らない値は "none"** (Rust の from_setting と同じ)。
  // この機能より前から使っている人の撮影で、いきなりクリップボードを書き換え始めないため
  function parseAutoCopyMode(value: unknown): AutoCopyMode {
    return value === "path" || value === "image" ? value : "none";
  }

  async function changeAutoCopyMode(mode: AutoCopyMode) {
    const previous = autoCopyMode;
    autoCopyMode = mode;
    try {
      await setConfig(AUTO_COPY_KEY, mode);
    } catch (e) {
      // コピーするかは Rust が設定ファイルから読むので、書けなければ選択は効かない。
      // 表示だけ変わったままにしない
      console.error("Failed to save the auto-copy setting:", e);
      autoCopyMode = previous;
      toast.error("Could not save the setting", { description: String(e) });
    }
  }

  // 共有用の縮小の設定キー (詳細は下の shareScaleDown)
  const SHARE_SCALE_DOWN_KEY = "share_scale_down";
  // Preferences ウインドウが書くキー。変わったら読み直す
  const PREFERENCE_KEYS = ["timer_delay", "blur_radius", "mosaic_block_size", AUTO_COPY_KEY, SHELL_COMMANDS_KEY, SHARE_SCALE_DOWN_KEY, EDITABLE_REOPEN_KEY, AI_CHAT_KEY];

  function applyPreferences(config: ConfigValues) {
    if (typeof config.timer_delay === "number") timerDelay = config.timer_delay;
    shareScaleDown = config[SHARE_SCALE_DOWN_KEY] === true;
    editableReopen = config[EDITABLE_REOPEN_KEY] === true;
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
  let ffmpegAvailable = $state(true);

  // 録画中の状態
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
  // ShapeOverlay で引いている途中の図形。スポットライトは SpotlightLayer が全部まとめて描くので、
  // 引いている途中のものもここから加える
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

  // 共有に回す画像 (画像のコピー / ドラッグ) だけ Retina の 2 倍を等倍に縮める設定 (CYBERNEURA-DEV-1211)。
  // 設定ファイルの `share_scale_down`。Preferences が書き、ここは読むだけ。
  // 縮めるのは撮影で得た画像だけ (貼り付け / ファイルから開いた画像は撮影倍率が分からない)
  let shareScaleDown = $state(false);
  // Keep annotations editable when a saved image is reopened (CYBERNEURA-DEV-1403, `editable_reopen`,
  // default OFF). Preferences writes it; Rust checks it again before writing or restoring a project
  let editableReopen = $state(false);
  // 今の画像が撮影で得たものか (貼り付け / ファイル / サイドバーから開いたものなら false)
  let imageFromCapture = $state(false);
  // 注釈の線の太さ・文字の大きさに掛ける倍率 (CYBERNEURA-DEV-1237)。Retina の撮影なら 2、それ以外は 1。
  // 注釈の座標は画像の自然解像度 px なので、そのままだと Retina の撮影では見た目が半分になる。
  // 太さや font-size の値はツールバーの値のまま持ち、描画する時にだけ掛ける (ツールバーの表示は変えない)
  let annotationScale = $state(1);

  interface ShareImage {
    path: string;
    // 縮めた時だけ入る base64 PNG (クリップボードへ入れる)。縮めなければ null
    data: string | null;
  }

  // 共有用の画像を用意する。設定が OFF、撮影以外の画像、縮める条件を満たさない時は元のパスのまま。
  // 失敗しても共有を止めない (原寸で渡す)。
  // **対象は呼び出し側が始めた時点の画像** (path / captured を引数で固定する): await の間に撮影や
  // 貼り付けで画像が差し替わっても、別の画像を縮めて渡さない。
  // `bytes` (今まさに共有する PNG) を渡せばそれを縮め、無ければファイルを読む。コピーは bytes を渡す —
  // undo の後 (注釈が無くなり書き戻しが飛ばされた時) にファイルを読み直すと古い注釈入りになる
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

  // Crop tool state
  const CROP_SNAP_KEY = "crop_snap";

  // 左のサムネイルブラウザ (CYBERNEURA-DEV-995)。表示 / 非表示は設定ファイルに覚える
  // (Rust の resize_window_for_image も、出している間はその幅ぶんウインドウを広げる)
  let sidebarVisible = $state(false);
  // 一覧を読み直させるための通し番号。画像の書き戻しや保存先の変更で上げる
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
  // サイドバーからドラッグ中のパス。自分のウインドウに落とされた時はクリックと同じ扱いにする
  let sidebarDragPath: string | null = null;
  // 画像と注釈の中身 (と書き出す絵に効く設定) が変わるたびに進む番号。サイドバーで画像を切り替える間に編集されたかを見る。
  // undo の件数では足りない — 選択中のテキストの色・太さの変更などは undo を積まずに書き換える
  let editRevision = 0;
  // メイン画面の画像 (動画) が差し替わるたびに進む番号。サイドバーで切り替える間に撮影・貼り付け等で
  // 別の画像に変わっていないかを見る。パスでは足りない — 同じ秒の撮影・貼り付けは同じ名前になる
  let imageGeneration = 0;
  $effect(() => {
    void imageBase64;
    JSON.stringify([arrows, strokes, masks, shapes, textAnnotations, steps, magnifiers]);
    // 書き出す絵に効く設定 (renderComposite が読むもの)。Preferences から変えられる
    void maskSettings.blurRadius;
    void maskSettings.mosaicBlockSize;
    // スポットライトの暗さはツールバーから変えられ、置いてあるスポットライト全部の書き出しに効く
    void shapeSettings.spotlightDarkness;
    editRevision++;
  });
  let cropToolActive = $state(false);
  let cropRect = $state<CropRect | null>(null);
  // トリミング枠を画像内の境界線に吸着させるか
  let cropSnapEnabled = $state(true);
  let cropSnapLines = $state<EdgeSnapLines | null>(null);
  // cropSnapLines がどの画像から取られたか。画像を差し替えたら取り直す
  let cropSnapLinesRevision = -1;
  // 固定する縦横比 (width / height)。null なら自由。
  // **セッションを跨いで覚えない** — 次の起動でトリミングが勝手に固定されていると驚くため
  let cropAspect = $state<number | null>(null);
  // 土台画像の差し替え回数。MaskOverlay にモザイクの再サンプリング契機として渡す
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
    // トリミングを巻き戻せるように土台画像もスナップショットに含める。
    // 画像データを複製せず同じ base64 文字列を保持するだけなので、
    // 注釈編集のたびに画像がコピーされるわけではない
    image: string | null;
    width: number;
    height: number;
  }
  // Undo / Redo の履歴。積み方・取り出し方は editHistory.ts (テストは tests/edit-history.test.mts)。
  // テンプレートからは読まないので $state にしない (スナップショットを proxy で包まない)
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
      image: imageBase64,
      width: naturalWidth,
      height: naturalHeight,
    };
  }

  /** 編集の直前に呼ぶ。新しい編集なので Redo の履歴は捨てる */
  function pushUndo() {
    recordEdit(editHistory, captureSnapshot());
    // 間に別の編集が入ったので、次の見た目の変更は別の手にする
    styleEditKey = null;
  }

  // --- 選択中の注釈の見た目の変更 (CYBERNEURA-DEV-1320) ---
  //
  // 各オーバーレイの選択 (selectedId) を bind で受け、選択中の注釈があればツールバーにその値を出し、
  // ツールバーの変更はその注釈だけを書き換える (次に描く注釈の設定 = config は変えない)。
  // 選択が無い時は従来どおり設定を変える。選択はオーバーレイをまたいで 1 つだけ (下の $effect)。
  let arrowSelectedId = $state<string | null>(null);
  let strokeSelectedId = $state<string | null>(null);
  let maskSelectedId = $state<string | null>(null);
  let shapeSelectedId = $state<string | null>(null);
  let textSelectedId = $state<string | null>(null);
  let textEditingId = $state<string | null>(null);
  let stepSelectedId = $state<string | null>(null);
  let magnifierSelectedId = $state<string | null>(null);

  type SelectionKind = "arrow" | "stroke" | "shape" | "mask" | "text" | "step" | "magnifier";

  /** `keep` 以外のオーバーレイの選択を外す (Delete やツールバーの変更が 2 つに効かないように) */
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
  // 入力中のテキストは従来どおり (設定と入力中のテキストの両方に効かせる。updateTextSetting)
  let selectedText = $derived(
    textEditingId ? null : (textAnnotations.find((t) => t.id === textSelectedId) ?? null),
  );
  let selectedStep = $derived(steps.find((st) => st.id === stepSelectedId) ?? null);
  let selectedMagnifier = $derived(magnifiers.find((m) => m.id === magnifierSelectedId) ?? null);
  let selectionKind = $derived<SelectionKind | null>(
    selectedArrow ? "arrow" : selectedStroke ? "stroke" : selectedShape ? "shape" : selectedMask ? "mask" : selectedText ? "text" : selectedStep ? "step" : selectedMagnifier ? "magnifier" : null,
  );

  // ツールバーに出す値。選択中の注釈があればその値、無ければ設定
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
          // 蛍光ペンの色はツールバーでは highlightColor の欄に出る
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

  // 色ピッカーのドラッグのように同じ注釈の同じ属性を続けて変える間は、Undo を最初の 1 回だけ積む。
  // 「どの注釈のどの属性か」を持ち、別の属性・別の注釈・別の編集 (pushUndo)・Undo / Redo・
  // ピッカーを閉じた (change) 時に外す。テンプレートから読まないので $state にしない
  let styleEditKey: string | null = null;

  function endStyleEdit() {
    styleEditKey = null;
  }

  /**
   * 選択中の注釈の属性を書き換える。値が変わらなければ何もしない (Undo に空の手を積まない)。
   * 書き換えは `write` が配列ごと差し替える (各オーバーレイの onXxxChange と同じ形)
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
  }

  /**
   * 選択中の注釈を右下にずらして複製し、複製を選ぶ (⌘D / Ctrl+D、CYBERNEURA-DEV-1321)。
   * ずらす量は Retina の撮影では annotationScale 倍 (見た目の距離を揃える)。ステップは末尾に足して
   * 次の番号を振る。選択が無ければ何もしない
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
    // マスクが持つのはモードと塗りの色だけ (ぼかし半径・モザイクの粒度は Preferences の値を全部に使う)
    if (!sel || (key !== "mode" && key !== "color")) {
      maskSettings[key] = value;
      return;
    }
    restyle("mask", sel, { [key]: value } as Partial<MaskRect>, (u) => (masks = masks.map((m) => (m.id === u.id ? u : m))), continuous);
  }

  function updateShapeSetting<K extends keyof ShapeSettings>(key: K, value: ShapeSettings[K], continuous = false) {
    const sel = selectedShape;
    // スポットライトの暗さは全部のスポットライトで 1 つの値なので、選択があっても設定を変える
    if (!sel || key === "type" || key === "spotlightDarkness") {
      shapeSettings[key] = value;
      return;
    }
    // 蛍光ペンの色は highlightColor の欄、枠の色は color の欄から来る。どちらも図形の color に入れる。
    // 種別に合わない欄 (蛍光ペンを選んでいる時の枠の色など) はツールバーに出ないが、念のため弾く
    if (key === "color" && sel.type === "highlight") return;
    if (key === "highlightColor" && sel.type !== "highlight") return;
    const field = key === "highlightColor" ? "color" : key;
    restyle("shape", sel, { [field]: value } as Partial<Shape>, (u) => (shapes = shapes.map((sh) => (sh.id === u.id ? u : sh))), continuous);
  }

  /** Undo / Redo で取り出したスナップショットを画面に反映する */
  function applySnapshot(entry: EditSnapshot) {
    arrows = entry.arrows;
    strokes = entry.strokes;
    masks = entry.masks;
    shapes = entry.shapes;
    textAnnotations = entry.texts;
    steps = entry.steps;
    magnifiers = entry.magnifiers;
    if (entry.image !== imageBase64) {
      imageBase64 = entry.image;
      imageUrl = entry.image ? `data:image/png;base64,${entry.image}` : null;
      naturalWidth = entry.width;
      naturalHeight = entry.height;
      // 土台画像が別物に入れ替わるので、旧画像の座標で作った枠と吸着線は持ち越せない
      // (Cmd+Z / Cmd+Shift+Z は crop ツール表示中でも通るため、閉じないと枠が画像の外にはみ出す)
      if (cropToolActive) cancelCrop();
      bumpImageRevision();
      // ファイルへ書き戻すかは fileState (最後にファイルへ書いた状態) との比較で決まる。
      // トリミング後に書き戻していれば undo で食い違い、書いていなければ元に戻って一致する
    }
  }

  /**
   * 注釈の中身の署名。Undo に積まない編集 (入力中のテキストの色などをツールバーから
   * 変える `updateActiveAttribute`) が Undo / Redo の後に挟まったかを見分けるのに使う。
   * 土台画像は含めない (画像が変わるのはトリミングだけで、必ず pushUndo を通る)
   */
  function annotationSignature(): string {
    return JSON.stringify([arrows, strokes, masks, shapes, textAnnotations, steps, magnifiers]);
  }

  function undo() {
    styleEditKey = null;
    dropStaleRedo(editHistory, annotationSignature());
    const entry = stepUndo(editHistory, captureSnapshot);
    if (!entry) return;
    applySnapshot(entry);
    markApplied(editHistory, annotationSignature());
  }

  function redo() {
    styleEditKey = null;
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

  let hasAnnotations = $derived(
    arrows.length > 0 || strokes.length > 0 || masks.length > 0 || shapes.length > 0 || textAnnotations.length > 0 ||
    steps.length > 0 || magnifiers.length > 0
  );

  // 表示中の <img> が現在の imageBase64 を持つまで待つ。
  // src 差し替えの DOM 反映は次のフレームで、そこからのデコードも非同期なので、
  // 待たずに <img> を読むと直前の画像を掴む
  async function waitForImageDecode() {
    await tick();
    try {
      await imgEl?.decode();
    } catch {
      // デコード失敗時は待たずに進む (次の描画で追いつく)
    }
  }

  // モザイクは <img> からサンプリングするため、画像を差し替えたら
  // デコード完了後に revision を上げて MaskOverlay に取り直させる
  async function bumpImageRevision() {
    // 吸着線は旧画像の座標系なので、差し替えが決まった時点で捨てる。revision の更新は
    // デコード完了後だが、こちらを待たせると「新しい寸法 + 旧画像の線」で吸着する隙ができる。
    //
    // **キャッシュ世代の無効化も同期的に行う。** imageRevision の更新はデコード待ちの
    // 後なので、この await の間に crop ツールを開き直されると
    // 「cropSnapLinesRevision === imageRevision (どちらも旧世代)」が成立してしまい、
    // detectCropSnapLines が中身空のまま早期 return する。その後 revision が上がっても
    // 検出は再スケジュールされないので、吸着が黙って効かないまま残る
    cropSnapLines = null;
    cropSnapLinesRevision = -1;
    await waitForImageDecode();
    // Replacing the image with the same data URL (e.g. reopening the image that is already shown) does
    // not fire the <img> load event, so the dimensions reset by applyScreenshotResult would stay 0
    if (naturalWidth === 0 || naturalHeight === 0) onImageLoad();
    imageRevision++;
  }

  // 蛍光ペンの重ね方 (乗算か半透明か) を決める、画像の明るさの粗い地図 (src/lib/highlight.ts)。
  // 画面 (ShapeOverlay) には表示中の <img> から作ったものを渡し、書き出し (renderComposite) は
  // 自分で読み込んだ画像から同じ関数で作る。元の画素も縮め方も同じなので答えは一致する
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

  // imageRevision はデコード完了後に進むので、その時点の <img> は新しい画像を描ける。
  // 蛍光ペンが 1 つも無い間は作らない (撮影のたびに全画像を縮小して読む必要は無い)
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
   * displayScale の分母になる「画像を置ける実寸」を測る。
   *
   * **clientWidth/Height は padding を含む** (padding box の寸法) ので、そのまま使うと
   * viewport の `p-5` ぶん 40px を余分に使えると見積もる。すると画像が **content box** を
   * 40px はみ出す大きさに拡大され、flex の中央寄せに負の余白が渡る。負の余白を開始側へ
   * 寄せる実装では「左に 20px の余白は残るのに、右は 20px はみ出して `overflow-hidden`
   * で切れる」という非対称なズレになる。content box を測れば余白が負にならないので、
   * 負の余白をどう配る実装でも左右対称の 20px に収まる。
   *
   * **表面化するかは表示スケール次第**なので、直る前も「たまに」に見えていた:
   * - Retina (scale_factor 2) では `naturalWidth` が論理 px の 2 倍あるので
   *   `displayScale` は 0.5 付近になり、`Math.min(..., 1)` の上限に当たらない。
   *   40px ぶんの過大評価がそのまま効くので **常に**はみ出す。
   * - 1x ディスプレイでは希望どおりのサイズで開けた時に比が 1 を超え、上限 1 に
   *   丸められて吸収される。はみ出すのは `resize_window_for_image` が
   *   `.min(max_w/max_h)` で作業領域にクランプされた時 (= 画像が画面より大きい時)。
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
    // システム ffmpeg の有無を確認 (動画書き出しの可否判定)
    invoke<boolean>("check_ffmpeg_available")
      .then((available) => (ffmpegAvailable = available))
      .catch(() => (ffmpegAvailable = false));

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
    // Preferences ウィンドウでの変更を即時反映
    const unlistenConfig = onConfigChange(async (key) => {
      // 保存先が変わったらサムネイルブラウザの一覧も変わる
      if (key === "save_directory") sidebarRefresh++;
      if (!PREFERENCE_KEYS.includes(key)) return;
      try {
        applyPreferences(await loadConfig());
      } catch (e) {
        console.error("Failed to read the config file:", e);
      }
    });
    window.addEventListener("beforeunload", flushConfig);

    // 起動時は自動キャプチャーしない (直接キャプチャーは --capture / do-capture で行う)
    updateViewportSize();

    const resizeObserver = new ResizeObserver(() => updateViewportSize());
    if (viewportEl) resizeObserver.observe(viewportEl);

    // アプリ再アクティブ時にキャプチャーボタンを点滅して目立たせる
    const unlisten = listen("reactivate", () => {
      highlightCapture = true;
      // animationend が発火しない環境(prefers-reduced-motion等)へのフォールバック
      setTimeout(() => { highlightCapture = false; }, 1500);
    });

    // --capture フラグ付きで再起動された場合 / メニューバーのメニューから撮影した場合:
    // 点滅させずに直接キャプチャー。payload は実行するコマンド名 (タイマー付きかどうか)。
    // 知らない値は通常の撮影に倒す (invoke に任意のコマンド名を渡さない)
    const unlistenDoCapture = listen<string | null>("do-capture", (event) => {
      if (isCapturing) return;
      captureScreen(event.payload === "take_screenshot_timer" ? "take_screenshot_timer" : undefined);
    });

    // メニューの「New Image from Clipboard」(macOS の File メニュー / メニューバー常駐のメニュー)。
    // Rust はフロントの描画後にしか送らないので、frontend-ready の預かり対象ではない
    const unlistenNewFromClipboard = listen("new-image-from-clipboard", () => {
      newImageFromClipboard();
    });

    // The menu bar's Record (menu_bar.rs start_recording): write back, then open the selector.
    // payload = the timer's seconds, or null. Anything else is treated as no timer
    const unlistenStartRecording = listen<number | null>("start-recording", (event) => {
      const delay = event.payload;
      captureVideo(typeof delay === "number" && Number.isInteger(delay) && delay > 0 ? delay : null);
    });

    // 範囲選択完了で録画が開始された: アプリ内タイマーを動かす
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

    // ファイル関連付けや Dock ドロップで開かれた場合
    const unlistenOpenFile = listen<string[]>("open-file", (event) => {
      if (event.payload.length > 0) {
        loadImageFile(event.payload[0]);
      }
    });

    // バックエンドへの準備完了通知。コールド起動 (WebView 未ロード) で取りこぼす
    // イベントはバックエンドが frontend-ready まで預かるので、預かり対象の
    // リスナー (do-capture / open-file / reactivate) が **全部** 登録され終わってから一度だけ送る。
    // do-capture の登録だけを待って送ると、open-file の登録が間に合う保証が無い。
    // **預かり対象のイベントを増やしたら、この配列にも足すこと。**
    //
    // allSettled にしているのは、片方の listen が失敗した時に frontend-ready ごと
    // 飛ばなくなるのを避けるため。all だと 1 つの reject でキャプチャー予約まで
    // 巻き添えで座礁し、コールド起動が無反応になる。
    //
    // 逆に allSettled では、失敗した側の預かり分が「届け先が無いまま consume される」。
    // それでも all より被害が小さいので許容する (all は両方失われる)。listen が reject
    // するのは IPC 自体が壊れている時で、その状態では下の emit も届かない
    // reactivate は預からないが、flashcap://capture のコールド起動 (Windows) では
    // frontend-ready の直後に届くので、登録を待ってから送る
    Promise.allSettled([unlistenDoCapture, unlistenOpenFile, unlisten]).then(() => {
      emit("frontend-ready");
    });

    // ウインドウへのファイルドロップ
    const unlistenDragDrop = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "drop" && event.payload.paths.length > 0) {
        const path = event.payload.paths[0];
        // サイドバーのサムネイルを自分のウインドウに落とした: クリックと同じく、
        // 今の画像を書き戻してから開く (素の loadImageFile だと注釈が失われる)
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
          // 録画中の Esc は停止 (アプリを閉じて録画プロセスを孤立させない)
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
      // Shift を押すと Windows の e.key は大文字になる ("C")。小文字に揃えて比べる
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
        // ⌘D / Ctrl+D: 選択中の注釈を右下にずらして複製する。文字入力中などは isDuplicateKey が弾く
        e.preventDefault();
        if (imageUrl != null && !videoMode && !isCapturing && !isRecording) duplicateSelection();
      } else if (isModKey(e) && e.key === "s") {
        e.preventDefault();
        saveImage();
      } else if (historyAction) {
        // 文字入力欄にいる間は入力欄自身の Undo / Redo (WebView / macOS の Edit メニュー) に
        // 任せる。ここで横取りすると、打ち間違いを戻すつもりの ⌘Z で注釈が消える
        if (isTextEntryTarget(e.target as HTMLElement | null)) return;
        e.preventDefault();
        if (historyAction === "undo") undo();
        else redo();
      } else if (isWindows && isModKey(e) && e.key === ",") {
        // macOS はアプリメニューの Preferences... (⌘,) が受ける。Windows には
        // アプリメニューを置かないので (lib.rs の set_app_menu)、ここで開く
        e.preventDefault();
        invoke("open_preferences").catch((err) => console.error("Failed to open Preferences:", err));
      } else {
        // 修飾キー無しの 1 文字でツールを切り替える (A / R / E / H / N / T / M / C)。
        // 入力欄・IME の変換中・撮影中などは toolForKey が弾く (src/lib/toolShortcuts.ts)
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
      if (e.key !== " " || !panArmed) return;
      // The click of a focused button fires on keyup
      e.preventDefault();
      panArmed = false;
    }
    function disarmPan() {
      panArmed = false;
      // A drag whose release never arrives (the window lost focus mid-drag) must not turn the
      // next press on an annotation into a pan
      pan = null;
      panning = false;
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
      unlistenOpenFile.then((fn) => fn());
      unlistenDragDrop.then((fn) => fn());
      stopRecordTimer();
      resizeObserver.disconnect();
    };
  });

  // ツールの設定は設定ファイルから戻す。手で書き換えられうるので、型の合うものだけ拾う
  function applyToolSettings(config: ConfigValues) {
    const pick = <T,>(source: Record<string, unknown>, key: string, fallback: T): T =>
      typeof source[key] === typeof fallback ? (source[key] as T) : fallback;

    const arrow = config[ARROW_SETTINGS_KEY];
    if (isRecord(arrow)) {
      arrowSettings.color = pick(arrow, "color", arrowSettings.color);
      arrowSettings.thickness = pick(arrow, "thickness", arrowSettings.thickness);
      arrowSettings.whiteStroke = pick(arrow, "whiteStroke", arrowSettings.whiteStroke);
      arrowSettings.dropShadow = pick(arrow, "dropShadow", arrowSettings.dropShadow);
      // 形は知らない値を弾く。この項目が入る前の設定ファイルは頭ありのまま
      arrowSettings.head = parseArrowHead(arrow.head);
    }
    const mask = config[MASK_SETTINGS_KEY];
    if (isRecord(mask)) {
      maskSettings.mode = pick(mask, "mode", maskSettings.mode);
      maskSettings.color = pick(mask, "color", maskSettings.color);
    }
    const shape = config[SHAPE_SETTINGS_KEY];
    if (isRecord(shape)) {
      // 種別は typeof だけでは足りない (知らない文字列を弾く)。無ければ今の値のまま
      if ("type" in shape) shapeSettings.type = parseShapeType(shape.type);
      shapeSettings.color = pick(shape, "color", shapeSettings.color);
      shapeSettings.highlightColor = pick(shape, "highlightColor", shapeSettings.highlightColor);
      // 暗さは範囲 (0 より大きく 1 以下) まで検める。無ければ今の値のまま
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

    for (const key of [ARROW_SETTINGS_KEY, MASK_SETTINGS_KEY, SHAPE_SETTINGS_KEY, TEXT_SETTINGS_KEY, STEP_SETTINGS_KEY, MAGNIFIER_SETTINGS_KEY, CROP_SNAP_KEY, THUMBNAIL_SIDEBAR_KEY]) {
      rememberConfig(key, config[key]);
    }
  }

  // ツールの設定は変わるたびに設定ファイルへ (まとめて) 書く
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
    const enabled = cropSnapEnabled;
    if (!configLoaded) return;
    setConfigDebounced(CROP_SNAP_KEY, enabled);
  });

  // サイドバーの表示状態は debounce せずに書く。resize_window_for_image が画像を読み込むたびに
  // 設定ファイルから読むので、出した直後にサムネイルを押すと古い値で幅を決められてしまう
  // (画像を開く側は sidebarConfigWrite を待ってから読み込む)
  let sidebarConfigWrite: Promise<void> = Promise.resolve();
  // 最後に設定ファイルへ書けた値と、最後に頼んだ書き込みの番号
  let sidebarPersisted = false;
  let sidebarWriteSeq = 0;

  // ボタンは設定を読み終えるまで押せない (sidebarToggleReady)。押せると、選んだ値が
  // 保存されないまま初回の読み込みで保存値に戻される (自動コピーのボタンと同じ)
  function toggleSidebar() {
    if (!configLoaded) return;
    const visible = !sidebarVisible;
    sidebarVisible = visible;
    const seq = ++sidebarWriteSeq;
    // 書き込みは順に流す。書けなかった時は、それが最後に頼んだ書き込みなら表示を
    // 最後に書けた値へ戻す (戻さないと Rust が読む値 = ウインドウの幅の計算と画面が食い違う)。
    // 後に別の書き込みが控えている時は、そちらの結果に任せる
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


  // テキストの属性の変更。選んだ (入力中ではない) テキストがあればそれだけを書き換える
  // (restyle、Undo に積む)。入力中は従来どおり設定と入力中のテキストの両方に効かせる
  // (新しく書いている途中のテキストは「次に描く注釈」の続きなので)
  function updateTextSetting<K extends keyof TextSettings>(key: K, value: TextSettings[K], continuous = false) {
    const sel = selectedText;
    if (!sel) {
      textSettings[key] = value;
      textOverlayRef?.updateActiveAttribute(key, value);
      return;
    }
    restyle("text", sel, { [key]: value } as Partial<TextAnnotation>, (u) => (textAnnotations = textAnnotations.map((t) => (t.id === u.id ? u : t))), continuous);
  }

  // ステップの属性の変更。選択中のバッジがあればそれだけを書き換える (restyle、Undo に積む)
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

  // ScreenshotResult を画面に反映し、注釈・履歴・寸法キャッシュをリセットする
  // `restored`: the editable project of a reopened image (CYBERNEURA-DEV-1403). The base image and the
  // annotations come from it instead of the flat file
  // Empty the editor ("No image"): the image, its annotations, undo history and tools. Bumps
  // imageGeneration, so a write-back that is still waiting gives up instead of writing the old
  // image (stopRecording before the video view; Move to Trash of the open image)
  function clearImageState() {
    imageUrl = null;
    imageBase64 = null;
    filePath = null;
    arrows = [];
    strokes = [];
    masks = [];
    shapes = [];
    textAnnotations = [];
    steps = [];
    magnifiers = [];
    clearEditHistory(editHistory);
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
    // 画像を表示する際は動画モードを解除する
    videoMode = false;
    videoUrl = null;
    videoPath = null;
    const base = restored ? restored.data : result.data;
    imageBase64 = base;
    imageUrl = `data:image/png;base64,${base}`;
    filePath = result.file_path;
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
    clearEditHistory(editHistory);
    naturalWidth = 0;
    naturalHeight = 0;
    cropToolActive = false;
    cropRect = null;
    // The file holds exactly this: the plain image, or for a restored project the composite of the
    // restored base + annotations (the file has them burned in)
    fileState = currentFileSyncState();
    bumpImageRevision();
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

  function writeImageFile(path: string, dataBase64: string, project: ProjectInput | null): Promise<string | null> {
    // Checked when the write runs, not when it is queued: a write queued before a Move to Trash
    // started must not recreate the file while (or after) it goes to the Trash
    const run = writeTail.then(() => {
      if (trashingPaths.has(path)) throw new Error("The image is being moved to the Trash");
      return invoke<string | null>("write_image_to_file", { path, dataBase64, project });
    });
    writeTail = run.then(
      () => {},
      () => {
        // The writer truncates the file before it writes, so a failed write (disk full ...) may have
        // destroyed what was there. Forget what the file was known to hold -- before the queue is
        // released -- so the next write-back writes again instead of trusting a damaged file
        if (filePath === path) fileState = null;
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
    });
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
      // 今の画像の注釈・トリミングを先にファイルへ書き戻す (CYBERNEURA-DEV-1541。サイドバーと同じ:
      // 書き戻せなければ開かない — 開くと失われる)。書き戻しと読み込みの間にも編集や撮影は
      // できるので、その間に何も変わらなくなるまで「書き戻す → 読み込む」を繰り返す
      // (同じファイルを開き直す場合も、読み込むのは必ず書き戻した後の中身になる)。
      // 最後の確認から applyScreenshotResult までは await を挟まない
      for (let round = 0; ; round++) {
        if (round >= 5) {
          toast.error("The image kept changing; the file was not opened");
          return;
        }
        // 入力中のテキストは確定させてから書き戻す (pasteImage と同じ理由)
        textOverlayRef?.deselect();
        await tick();
        const generation = imageGeneration;
        const edits = editRevision;
        if (!(await writeBackBeforeSwitching())) return;
        const result = await invoke<ScreenshotResult>("load_image_file", { path });
        const restored = await loadEditableProject(result);
        // 待っている間に打ち始めたテキストは TextOverlay の中にしか無く、editRevision に出ない。
        // 確定させてから比べる (確定すれば番号が進み、もう 1 周して書き戻す)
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

  // メニューの「New Image from Clipboard」(CYBERNEURA-DEV-1295。Rust の menu_bar.rs が
  // new-image-from-clipboard を送る)。「Flashcap を新しく起動して貼り付ける」のと同じ結果にする:
  // 今の画像は注釈・トリミングを書き戻してから捨て、確認ダイアログは出さない。
  // ウインドウは Rust (menu_bar.rs の run) が撮影・録画・範囲選択中でないことを確かめてから出す。
  // ここで出すと、その間に始まったメニューバーからの OCR や録画の範囲選択に写り込む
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
    // 書き戻しに失敗したら差し替えない (差し替えると注釈が失われる)。
    // 書き戻し・保存の間にも編集はできるので、openOneFromSidebar と同じく
    // **書き戻しを始める前に editRevision を控え**、差し替える直前に変わっていたら書き戻し直す。
    // 間に撮影・貼り付け等で画像が変わっていたら、そちらを優先して何もしない
    // 入力中で未確定のテキストは TextOverlay の中にしか無く、注釈にも editRevision にも
    // 入っていない。確定させてから (effect が editRevision を進めるのを待ってから) 書き戻す。
    // 確定させないと書き戻しから漏れ、しかも差し替え後の画像に乗ってしまう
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
    // 最後の確認から applyScreenshotResult までは await を挟まない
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

  // クリップボードの画像を PNG にして保存先へ書く (表示中の画像は差し替えない)
  async function storeClipboardImage(
    clipboardImage: Awaited<ReturnType<typeof readImage>>
  ): Promise<ScreenshotResult> {
    const [rgba, size] = await Promise.all([
      clipboardImage.rgba(),
      clipboardImage.size(),
    ]);

    // RGBA → PNG (Canvas 経由)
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
    // 今の画像の注釈・トリミングを先にファイルへ書き戻す (CYBERNEURA-DEV-1541)。撮影結果は注釈と
    // 履歴を空にして差し替えるので、書かないと付けた注釈が失われる。書き戻せなければ撮影しない。
    // ウィンドウを隠す前に行い (隠した後は描画が止まりうる)、入力中のテキストは確定させてから書く。
    // 書き戻しの間の編集も拾うまで繰り返す (isCapturing の間も画面は操作できる)
    if (!(await writeBackUntilSettled("The image kept changing; the capture was not started"))) {
      isCapturing = false;
      return;
    }
    // キャプチャ完了までウィンドウを非表示にする
    const appWindow = getCurrentWindow();
    try {
      await appWindow.hide();
      const result = await invoke<ScreenshotResult>(command);
      applyScreenshotResult(result, "capture");
    } catch (e) {
      const errorStr = String(e);
      if (!errorStr.includes("cancelled")) {
        console.error("Capture failed:", e);
      }
    } finally {
      // キャプチャ完了・キャンセル後にウィンドウを再表示する。
      // show 直後に setFocus して最前面化する (--capture / single-instance /
      // flashcap://capture いずれの経路でも結果ウィンドウを前面に出すため。
      // Rust 側は do-capture を送るだけで show/focus しない)。
      // isCapturing は show/setFocus 完了後に false へ戻す。先に戻すと、
      // ウィンドウ復元の await 中に届いた do-capture が新キャプチャーを開始し、
      // 旧 show() と新 hide() がインターリーブして撮影に写り込む恐れがある。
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

  // 動画録画開始: 範囲選択オーバーレイを開く
  // (Rust が範囲選択ウィンドウを出し、選択完了で recording-started イベントが届く)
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

  // 録画停止 → finalize された動画をトリム画面へ。
  // finalize 完了までは isRecording を立てたままにして UI をビジー維持し、
  // 停止処理中に別キャプチャーで状態が上書きされる race を防ぐ
  async function stopRecording() {
    if (!isRecording || isStopping) return;
    isStopping = true;
    stopRecordTimer();
    try {
      const result = await invoke<{ file_path: string }>("stop_video_recording");
      // 画像状態をクリアして動画モードへ
      clearImageState();
      videoPath = result.file_path;
      videoUrl = convertFileSrc(result.file_path);
      videoMode = true;
    } catch (e) {
      console.error("Failed to stop recording:", e);
      notify("Flashcap", `Recording failed: ${e}`);
    } finally {
      isRecording = false;
      isStopping = false;
    }
  }

  // 動画書き出し完了: Finder で表示して通知
  async function onVideoExported(outputPath: string) {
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
    await saveCompositeToFile();
    await writeText(filePath);
    copyPathSuccess = true;
    setTimeout(() => (copyPathSuccess = false), 3000);
  }

  /** Box blur を1回適用（水平→垂直の分離フィルタ） */
  function boxBlurPass(data: Uint8ClampedArray, w: number, h: number, radius: number) {
    const size = radius * 2 + 1;
    const inv = 1 / size;
    const tmp = new Uint8ClampedArray(data.length);

    // 水平パス
    for (let y = 0; y < h; y++) {
      let ri = y * w * 4;
      let sumR = 0, sumG = 0, sumB = 0, sumA = 0;
      // 初期ウィンドウ: [-radius, radius]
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
        // スライディングウィンドウ: 右端を追加、左端を除去
        const addIdx = (y * w + Math.min(x + radius + 1, w - 1)) * 4;
        const remIdx = (y * w + Math.max(x - radius, 0)) * 4;
        sumR += data[addIdx] - data[remIdx];
        sumG += data[addIdx + 1] - data[remIdx + 1];
        sumB += data[addIdx + 2] - data[remIdx + 2];
        sumA += data[addIdx + 3] - data[remIdx + 3];
      }
    }

    // 垂直パス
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

  /** Box blur を複数回適用して Gaussian blur を近似 */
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
        // WebKit (Tauri WKWebView) は ctx.filter 非対応のため、
        // box blur 3回適用で Gaussian blur を近似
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

        // 蛍光ペンは画像のすぐ上 (他の注釈より下) に重ねる。矢印や文字を覆わないため。
        // 乗算か半透明かは画面と同じ highlightPaint で決める (地図も同じ作り方)。
        // **マスクの範囲には描かない** (画面でも HighlightLayer がマスクの範囲をくり抜く)。
        // ここで描いてしまうと、後のモザイク / ぼかしが蛍光ペンの色を拾う。蛍光ペン 1 つごとに小さなレイヤーへ描き、
        // マスクの矩形をくり抜いてから重ねる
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
              // 下のマスクの描画と同じ丸め。画面 (HighlightLayer の clip-path) も同じ矩形をくり抜く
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

        // スポットライト: 外側を半透明の黒で暗くする。蛍光ペンの上・他の注釈の下 (画面の
        // SpotlightLayer と同じ重ね順)。暗くする範囲は画面と同じ spotlightDarkRects で、
        // 互いに重ならない整数の矩形なので、塗り重ねで濃くなる所も継ぎ目も出ない。
        // マスクの範囲は暗くしない (画面と同じくマスクを優先する)
        const darkRects = spotlightDarkRects(canvas.width, canvas.height, shapes, masks);
        if (darkRects.length > 0) {
          ctx.save();
          ctx.fillStyle = `rgba(0, 0, 0, ${shapeSettings.spotlightDarkness})`;
          for (const r of darkRects) ctx.fillRect(r.x, r.y, r.width, r.height);
          ctx.restore();
        }

        // Coords are already in natural pixels, no scale conversion needed.
        // 太さ・文字・影は Retina の撮影なら 2 倍で描く (オーバーレイと同じ倍率)
        const k = annotationScale;

        // 影付き描画用の共有オフスクリーンキャンバス
        // 各描画を1レイヤーにまとめることで、影のシームや二重影を防ぐ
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

        // オフスクリーンに描画 → 影付きで main canvas に転写するヘルパー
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

        applyMasks(ctx, masks);

        // Shapes (rect / ellipse)。蛍光ペンとスポットライトは上で描いてある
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
            // 白枠をオフスクリーンに描画 → 影付きで転写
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
            // 本体は影なしで直接描画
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
          // 軸と頭の形は画面 (ArrowOverlay.svelte) と同じ arrowGeometry から取る。曲げた矢印
          // (CYBERNEURA-DEV-1543) も直線も、画面と同じ path 文字列をそのまま描く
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

          // 描画ヘルパー: 白枠を指定コンテキストに描画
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

          // 描画ヘルパー: 矢印本体を指定コンテキストに描画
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

  // 合成画像をファイルに書き出す (画面の状態がファイルの中身と食い違う場合のみ。fileState を参照)
  // メモリ上の元画像 (imageBase64) はそのまま保持する
  // compositeBytes が渡された場合は再レンダリングをスキップする
  // `rendered`: the state compositeBytes was drawn from (renderedState() taken before rendering).
  // Without it, passed bytes are written without a project
  async function saveCompositeToFile(compositeBytes?: Uint8Array, rendered?: RenderedState) {
    if (!filePath || !imageBase64) return;
    // 待つ間に撮影・貼り付け等で画像が差し替わると、filePath は新しい画像を指すのに、描いた
    // (または渡された) のは古い画像になる。どの await よりも前にパスと世代を控え、変わっていたら書かない
    const path = filePath;
    const generation = imageGeneration;
    // Let writes in flight finish (and note what they wrote) before comparing
    await writeTail;
    await tick();
    if (imageGeneration !== generation || !imageBase64) return;
    if (fileIsCurrent()) return;
    const state = rendered ?? renderedState();
    // 注釈が無ければ imageBase64 をそのまま渡し、base64 → bytes → base64 の往復を避ける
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

  async function copyImage() {
    if (!imageBase64) return;
    // 始めた時点の画像を対象にする。描画・書き戻し・縮小を待つ間に撮影や貼り付けで画像が
    // 差し替わったら、古い bytes と新しい filePath が混ざらないよう何も入れない
    const generation = imageGeneration;
    const path = filePath;
    const captured = imageFromCapture;
    const rendered = renderedState();

    const bytes = hasAnnotations
      ? await renderComposite()
      : base64ToUint8(imageBase64);
    if (imageGeneration !== generation) return;

    await saveCompositeToFile(bytes, rendered);
    if (imageGeneration !== generation) return;
    // 設定が ON で Retina の 2 倍の撮影なら、クリップボードには等倍に縮めたものを入れる
    // (ファイルは上で原寸を書いた)。縮める元は今の bytes で、ファイルは読み直さない
    const share = path ? await prepareShareImage(path, captured, bytes) : null;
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
    textOverlayRef?.deselect();
    // Note the image now: if a capture / paste replaces it while the composite is drawn, do not pin a mix
    const generation = imageGeneration;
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

  // 注釈をラスタライズして保存フォルダ(元ファイルパス)に書き出す
  async function saveImage() {
    if (!filePath || !imageBase64) return;
    // Pin the target: if a capture / open replaces the image while rendering, do not write the old
    // picture (or its project) over the new file
    const path = filePath;
    const generation = imageGeneration;
    const state = renderedState();
    // 注釈がある場合のみ再レンダリング。無ければ元の base64 をそのまま渡し、
    // base64 → Uint8Array → base64 の無駄な往復を避ける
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
      // 保存先ディレクトリ外のファイル等で write が reject される場合がある。
      // 無音だと「保存されたか不明」になるため、失敗理由を通知する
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
        // ファイルを指定することでフォルダ内のファイル一覧が表示される
        await revealItemInDir(filePath);
      } else {
        // 未キャプチャ時は保存先フォルダを開く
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

  // 縦横比を固定している時は、画像いっぱいではなくその比で取れる最大の枠を初期値にする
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

  /** 縦横比ボタン。同じ比を押し直すと解除、別の比を押すと乗り換える (排他) */
  function toggleCropAspect(ratio: number) {
    cropAspect = cropAspect === ratio ? null : ratio;
    // 押した瞬間に今の枠を新しい比へ合わせ直す。解除時は今の枠をそのまま残す
    if (cropAspect !== null && cropRect && naturalWidth > 0 && naturalHeight > 0) {
      cropRect = refitToAspect(cropRect, cropAspect, {
        width: naturalWidth,
        height: naturalHeight,
      });
    }
  }

  function toggleCropSnap() {
    cropSnapEnabled = !cropSnapEnabled;
    // 吸着を後から ON にした時、まだ検出していなければここで走らせる
    if (cropSnapEnabled && cropToolActive) detectCropSnapLines();
  }

  /**
   * トリミングの吸着先になる境界線を検出する (画像 1 枚につき 1 回)。
   *
   * **検出そのものはメインスレッドを止める同期処理。** ワーカーには逃がしていない。
   * 数千万画素のキャンバス確保と getImageData を crop ツールを開くクリックと同じ
   * フレームで走らせるとツールバーの反応が引っかかって見えるので、ツールが開いた
   * 見た目を先に描かせてから走らせている (吸着が要るのは最初のドラッグからなので、
   * 数フレーム遅れても操作には間に合う)。
   */
  async function detectCropSnapLines() {
    // 世代が一致していても中身が無いなら計算し直す (検出が canvas を読めずに null を
    // 返した場合も、次に開いた時にやり直す)
    if (cropSnapLines && cropSnapLinesRevision === imageRevision) return;
    await waitForImageDecode();
    // ツールを開いた見た目が 1 フレーム描かれるまで待つ (rAF 2 回で描画後になる)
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
   * 選択範囲で土台画像を切り出す。注釈は焼き込まず、切り出した原点ぶん平行移動して
   * 編集可能なまま残す (mask だけは新しい画像領域へクランプする)
   */
  async function applyCrop() {
    if (!cropToolActive || !cropRect) return;
    // 直前に画像を差し替えていると <img> がまだ古い画を持っている
    await waitForImageDecode();
    // await の間に Esc でのキャンセルや 2 回目の適用が入りうるので状態を取り直す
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
    // offsetArrowCopy は曲がりの点 (bend) も一緒にずらす
    arrows = arrows.map((a) => offsetArrowCopy(a, -cropX, -cropY, a.id));
    strokes = strokes.map((st) => offsetStrokeCopy(st, -cropX, -cropY, st.id));
    // mask は画像の外へはみ出したままにできない。renderComposite() の getImageData は
    // キャンバス外を transparent black で返すため、blur はアルファごと putImageData で
    // 焼き付き、mosaic は端のブロックが半透明になって隠したはずの元画像が透ける。
    // 切り落とされたぶんは undo で元の mask ごと戻る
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
   * 1 文字キー A / L: 矢印ツールを形 (頭あり / 直線) を決めて選ぶ。同じ形で選ばれていればもう一度押すと解除
   * (toggleShapeTool と同じ)。選択は deactivateAllTools で外れるので、形は次に描く注釈の設定に入る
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

  /** 1 文字のキーからの切り替え。ツールバーのボタンと同じトグルを呼ぶ */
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

  // 「Redact sensitive text」(CYBERNEURA-DEV-1210、macOS のみ): 画像全体を OCR し、メール / IP /
  // トークン / JWT / 長い英数字の秘密 / カード番号らしい行 (`sensitiveText.ts`) の箱にマスクを置く。
  // 置くのは普通のマスク注釈なので、誤検出は Delete で外せ、検出漏れは手で足せる。
  // OCR は注釈の無い土台画像 (imageBase64) に対して行う (既にマスクで隠した文字も拾って
  // マスクが重なりうるが、隠れている分には害は無い)
  let redactBusy = $state(false);
  // マスクは OCR の箱より上下左右に 2px 広げる (字面の縁が覗かないように)
  const REDACT_PAD = 2;

  async function redactSensitiveText() {
    if (!imageBase64 || redactBusy) return;
    redactBusy = true;
    // OCR を待つ間に土台画像が変わったら、古い画像の座標の箱を新しい画像に置かない。
    // 撮影・貼り付け (imageGeneration が進む) だけでなく、トリミングとその undo は
    // imageBase64 を差し替えても imageGeneration を進めないので、OCR に渡した base64 そのものと
    // 突き合わせる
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
          // 常に塗りつぶし (モザイク / ぼかしは復元されうる。sensitiveText.ts の redactMaskStyle)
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
      // OCR はクリップボードへのコピーが主目的でウィンドウ操作を伴わないため、
      // captureScreen() と異なり setFocus() でフォーカスを奪わず show のみ行う。
      await appWindow.show();
    }
  }

  async function handleDragFile() {
    if (filePath) {
      // 始めた時点の画像を対象にする (copyImage と同じ理由)
      const generation = imageGeneration;
      const path = filePath;
      const captured = imageFromCapture;
      await saveCompositeToFile();
      if (imageGeneration !== generation) return;
      // 設定が ON で Retina の 2 倍の撮影なら、渡すファイルは縮めたコピー (保存ファイルは原寸のまま)
      const share = await prepareShareImage(path, captured);
      if (imageGeneration !== generation) return;
      const dragPath = share?.path ?? path;
      startDrag({ item: [dragPath], icon: dragPath });
    }
  }

  // サムネイルブラウザで選んだ画像をメイン画面に開く。
  // 今の画像の注釈・トリミングは先にファイルへ書き戻す (書き戻せなければ開かない — 開くと失われる)。
  // **続けてクリックされても 1 つずつ処理する。** 並行させると遅い方の読み込みが後から
  // 最後に選んだ画像を上書きする。処理中に選ばれたものは最後の 1 つだけ覚えておき、後で開く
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
  async function writeBackUntilSettled(keptChangingMessage: string): Promise<boolean> {
    try {
      for (let round = 0; ; round++) {
        textOverlayRef?.deselect();
        await tick();
        const edits = editRevision;
        if (!(await writeBackBeforeSwitching())) return false;
        textOverlayRef?.deselect();
        await tick();
        if (editRevision === edits) return true;
        if (round >= 5) {
          // Edits keep landing during each write-back; going on would lose the last one
          toast.error(keptChangingMessage);
          return false;
        }
      }
    } catch (e) {
      console.error("Failed to write back the current image:", e);
      return false;
    }
  }

  async function writeBackBeforeSwitching(): Promise<boolean> {
    if (!imageUrl || videoMode) return true;
    try {
      await saveCompositeToFile();
      return true;
    } catch (e) {
      toast.error("Could not save the current image", { description: String(e), duration: 15000 });
      return false;
    }
  }

  async function openOneFromSidebar(path: string) {
    if (isCapturing || isRecording) return;
    if (path === filePath && !videoMode) return;
    if (refuseTrashingPath(path)) return;
    const generation = imageGeneration;
    // 書き戻しや読み込みの間にも編集はできるので、その後に変わったかを見る目印。
    // **書き戻しを始める前に取る** — 書き戻しは途中で描画した絵を書くので、
    // その最中の編集はこの書き戻しに入っていない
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
      // 消されていた等。一覧を今の中身に合わせる
      sidebarRefresh++;
      return;
    }
    // 読み込みの間に撮影・貼り付け等で別の画像に変わっていたら、それを差し替えない
    // (書き戻し直しの後にも見る。その間に変わっていれば、書き戻したのは新しい画像の方)
    if (imageGeneration !== generation) return;
    // 書き戻し・読み込みの間に足された注釈も書き戻してから差し替える。書き戻しの最中にも
    // 編集されうるので、書き戻しの間に何も変わらなくなるまで繰り返す (最後の確認から
    // applyScreenshotResult までは await を挟まないので、そこで割り込まれることはない)
    // editRevision は $effect が進めるので、await の後 (= effect が流れた後) に比べる
    for (let round = 0; editRevision !== edits; round++) {
      if (round >= 5) {
        toast.error("The image kept changing while switching; it was not replaced");
        return;
      }
      edits = editRevision;
      if (!(await writeBackBeforeSwitching())) return;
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

  // サムネイルをドラッグした: Finder からファイルをドラッグするのと同じく、ファイルそのものを渡す
  async function dragFromSidebar(path: string) {
    sidebarDragPath = path;
    try {
      // メイン画面に出ている画像なら、ツールバーのドラッグと同じく注釈を焼き込んでから渡す
      if (path === filePath && !videoMode) await saveCompositeToFile();
      await startDrag({ item: [path], icon: path }, () => {
        // 自分のウインドウに落とされた時の onDragDropEvent と、この通知のどちらが先に来るかは
        // 決まっていないので、少し待ってから忘れる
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
    const imagePath = filePath;
    const label = shellCommandLabel(command);
    const toastId = toast.loading(`Running "${label}"...`);
    try {
      // 注釈やトリミングを焼き込んだものをコマンドに渡す (パスのコピーと同じ)
      await saveCompositeToFile();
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
    try {
      if (!imageBase64 || videoMode || isCapturing || isRecording) {
        throw new AgentToolError("No image is open in the editor right now.");
      }
      const generation = imageGeneration;
      // Right after an image was opened its size is not known until it has decoded
      if (naturalWidth <= 0 || naturalHeight <= 0) await waitForImageDecode();
      if (imageGeneration !== generation) throw new AgentToolError("The image was replaced. Look at the new one with view_image first.");
      if (!imageBase64 || naturalWidth <= 0 || naturalHeight <= 0) {
        throw new AgentToolError("The image is still loading. Try again.");
      }
      settleAgentMasks();
      const image = agentImageKey();
      const sameImage = () => {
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
    {arrowToolActive}
    {penToolActive}
    {maskToolActive}
    {shapeToolActive}
    {textToolActive}
    {stepToolActive}
    {magnifierToolActive}
    {magnifierPanel}
    onToggleMagnifierTool={toggleMagnifierTool}
    onPinToScreen={pinToScreen}
    onUpdateMagnifierSetting={updateMagnifierSetting}
    {cropToolActive}
    {cropRect}
    {cropSnapEnabled}
    {cropAspect}
    hasImage={imageUrl != null}
    onToggleCropTool={toggleCropTool}
    onToggleCropSnap={toggleCropSnap}
    onToggleCropAspect={toggleCropAspect}
    onApplyCrop={applyCrop}
    onResetCrop={resetCropRect}
    onCancelCrop={cancelCrop}
    arrowSettings={arrowPanel}
    maskSettings={maskPanel}
    shapeSettings={shapePanel}
    textSettings={textPanel}
    stepSettings={stepPanel}
    {selectionKind}
    selectedShapeType={selectedShape?.type ?? null}
    {filePath}
    {copyPathSuccess}
    {copyImageSuccess}
    isCapturing={isCapturing || isRecording}
    {timerDelay}
    onToggleArrowTool={toggleArrowTool}
    onTogglePenTool={togglePenTool}
    onToggleMaskTool={toggleMaskTool}
    onRedactSensitiveText={redactSensitiveText}
    {redactBusy}
    onToggleShapeTool={toggleShapeTool}
    onToggleTextTool={toggleTextTool}
    onToggleStepTool={toggleStepTool}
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
    onUpdateArrowSetting={updateArrowSetting}
    onUpdateShapeSetting={updateShapeSetting}
    onUpdateMaskSetting={updateMaskSetting}
    onUpdateTextSetting={updateTextSetting}
    onUpdateStepSetting={updateStepSetting}
    onEndStyleEdit={endStyleEdit}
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

  <!-- Fitted (the default): centered, nothing to scroll. Zoomed: a scroll container; centering is
       left to the content's auto margins, because justify / align center would push the left and
       top of a larger image out of the scrollable area -->
  <div
    bind:this={viewportEl}
    class="flex-1 min-w-0 flex p-5 {zoomedLayout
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
        class="relative m-auto shrink-0 overflow-hidden rounded shadow-[0_4px_20px_rgba(0,0,0,0.5)]"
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
            // バッジを選んだら他のオーバーレイの選択を外す (Delete が両方に効かないように)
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
