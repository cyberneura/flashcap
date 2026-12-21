/** Arrow shape. `start` = head at the start point (Skitch style), `none` = straight line without a head (CYBERNEURA-DEV-1402) */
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

// `highlight` is the highlighter (a rectangle with no border and a semi-transparent fill. src/lib/highlight.ts),
// `spotlight` is the spotlight (darkens the outside of the area. src/lib/spotlight.ts)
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
  /** Highlighter color. Kept separately from the border color (`color`) (so the highlighter does not turn red while set up for red frames) */
  highlightColor: string;
  /** Opacity (0–1) of the black laid over the outside of spotlights. One value for all spotlights */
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

/** Crop region. Coordinates and dimensions are in the image's natural-resolution pixels */
export interface CropRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

// --- Video capture / export ---

export type VideoExportFormat = "mp4" | "gif";

// Original size / 1/2 / HD(1920x1080) / 720p(1280x720) / 512x512
export type VideoSizePreset = "original" | "half" | "hd" | "720p" | "square512";

// fill: cut off what sticks out (crop) / fit: resize to fit (pad)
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
 * What is put on the clipboard automatically after a capture. `auto_copy_on_capture` in the config file (`~/.config/flashcap/config.json`).
 * It is read by Rust (`src-tauri/src/auto_copy.rs`); keep the value spellings in sync with it
 */
export type AutoCopyMode = "none" | "path" | "image";

/**
 * Numbered step (counter) annotation (CYBERNEURA-DEV-1209). Places round badges numbered 1, 2, 3… where you click.
 * Coordinates are in the image's natural-resolution pixels like other annotations, and (x, y) is the badge's center.
 * `number` is reassigned from the array order by `renumber()` (src/lib/steps.ts)
 */
export interface Step {
  id: string;
  x: number;
  y: number;
  number: number;
  color: string;
  /** Badge diameter (px) */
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
