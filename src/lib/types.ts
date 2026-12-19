/** 矢印の形。`start` = 始点側に頭 (Skitch 式)、`none` = 頭なしの直線 (CYBERNEURA-DEV-1402) */
/** start = head at the start point (Skitch style), none = a line, both = heads at both ends (CYBERNEURA-DEV-1591) */
export type ArrowHead = "start" | "none" | "both";

export interface Arrow {
  id: string;
  startX: number;
  startY: number;
  endX: number;
  endY: number;
  color: string;
  thickness: number;
  whiteStroke: boolean;
  dropShadow: boolean;
  head: ArrowHead;
  /**
   * Curved arrow / line (CYBERNEURA-DEV-1543): the point the curve passes through at its middle
   * (t = 0.5 of a quadratic Bezier), in image natural-resolution px. Missing = straight.
   * Geometry lives in arrowShape.ts
   */
  bend?: { x: number; y: number };
}

export interface ArrowSettings {
  color: string;
  thickness: number;
  whiteStroke: boolean;
  dropShadow: boolean;
  head: ArrowHead;
}

export interface StrokePoint {
  x: number;
  y: number;
}

/**
 * Freehand pen stroke (CYBERNEURA-DEV-1401). `points` are in image natural-resolution px.
 * Color, thickness, white border and shadow come from the arrow tool's settings (`ArrowSettings`)
 * at the time it is drawn; there are no pen-specific settings.
 */
export interface Stroke {
  id: string;
  points: StrokePoint[];
  color: string;
  thickness: number;
  whiteStroke: boolean;
  dropShadow: boolean;
}

export type MaskMode = "mosaic" | "blur" | "fill";

export interface MaskRect {
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  mode: MaskMode;
  color: string;
}

export interface MaskSettings {
  mode: MaskMode;
  color: string;
  blurRadius: number;
  mosaicBlockSize: number;
}

// `highlight` は蛍光ペン (枠線なし・半透明の塗りの矩形。src/lib/highlight.ts)、
// `spotlight` はスポットライト (範囲の外側を暗くする。src/lib/spotlight.ts)
export type ShapeType = "rect" | "ellipse" | "highlight" | "spotlight";

export interface Shape {
  id: string;
  type: ShapeType;
  x: number;
  y: number;
  width: number;
  height: number;
  color: string;
  thickness: number;
  whiteStroke: boolean;
  dropShadow: boolean;
}

export interface ShapeSettings {
  type: ShapeType;
  color: string;
  /** 蛍光ペンの色。枠線の色 (`color`) とは別に持つ (赤い枠の設定のまま蛍光ペンが赤くならないように) */
  highlightColor: string;
  /** スポットライトの外側に重ねる黒の不透明度 (0〜1)。全部のスポットライトで 1 つの値 */
  spotlightDarkness: number;
  thickness: number;
  whiteStroke: boolean;
  dropShadow: boolean;
}

export interface TextAnnotation {
  id: string;
  x: number;
  y: number;
  text: string;
  fontSize: number;
  color: string;
  bold: boolean;
  italic: boolean;
  whiteStroke: boolean;
  dropShadow: boolean;
  /** Rounded box behind the text (CYBERNEURA-DEV-1481, src/lib/textBox.ts). Older saved annotations without it read as false */
  background: boolean;
  backgroundColor: string;
}

export interface TextSettings {
  fontSize: number;
  color: string;
  bold: boolean;
  italic: boolean;
  whiteStroke: boolean;
  dropShadow: boolean;
  background: boolean;
  backgroundColor: string;
}

/** トリミング範囲。座標・寸法は画像の自然解像度ピクセル */
export interface CropRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

// --- Video capture / export ---

export type VideoExportFormat = "mp4" | "gif";

// 等倍 / 1/2 / HD(1920x1080) / 720p(1280x720) / 512x512
export type VideoSizePreset = "original" | "half" | "hd" | "720p" | "square512";

// fill: はみ出しを切り落とす (crop) / fit: 収まるようにリサイズ (pad)
export type VideoResizeMode = "fill" | "fit";

export interface VideoExportSettings {
  format: VideoExportFormat;
  sizePreset: VideoSizePreset;
  resizeMode: VideoResizeMode;
  pad: boolean;
  padColor: string;
  fps: number;
}

/**
 * 撮影後にクリップボードへ自動で入れるもの。設定ファイル (`~/.config/flashcap/config.json`) の `auto_copy_on_capture`。
 * 読むのは Rust (`src-tauri/src/auto_copy.rs`) で、値の綴りはそちらと揃えること
 */
export type AutoCopyMode = "none" | "path" | "image";

/**
 * 番号付きステップ (カウンター) の注釈 (CYBERNEURA-DEV-1209)。クリックした位置に 1, 2, 3… の
 * 丸いバッジを置く。座標は他の注釈と同じ画像の自然解像度ピクセルで、(x, y) はバッジの中心。
 * `number` は配列の並び順から `renumber()` (src/lib/steps.ts) が振り直す
 */
export interface Step {
  id: string;
  x: number;
  y: number;
  number: number;
  color: string;
  /** バッジの直径 (px) */
  size: number;
  whiteStroke: boolean;
  dropShadow: boolean;
}

export interface StepSettings {
  color: string;
  size: number;
  whiteStroke: boolean;
  dropShadow: boolean;
}

/** Lens shape of a magnifier: an ellipse or a rounded rectangle */
export type MagnifierShape = "circle" | "rect";

/**
 * Magnifier (CYBERNEURA-DEV-1482, src/lib/magnify.ts). (sx, sy, sw, sh) is the source area of the image; the
 * lens shows it `zoom` times larger with its top-left at (tx, ty). All in image natural-resolution px.
 * The frame color / thickness / white border / shadow come from the rectangle tool's settings when placed
 */
export interface Magnifier {
  id: string;
  sx: number;
  sy: number;
  sw: number;
  sh: number;
  tx: number;
  ty: number;
  zoom: number;
  shape: MagnifierShape;
  /** Line from the source frame to the lens */
  connector: boolean;
  color: string;
  thickness: number;
  whiteStroke: boolean;
  dropShadow: boolean;
}

export interface MagnifierSettings {
  zoom: number;
  shape: MagnifierShape;
  connector: boolean;
}
