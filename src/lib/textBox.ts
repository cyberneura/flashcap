// Background fill of text annotations (CYBERNEURA-DEV-1481).
//
// The screen (TextOverlay.svelte) and the export (renderComposite in +page.svelte) both draw the rounded
// box from `textBackgroundBox()`, with the line widths and the font ascent / descent measured by a canvas
// 2D context set to the same `textFont()` string. Same font + same numbers = the same box in both paths.
// Pure functions (no DOM) so tests can call them directly (tests/text-box.test.mts).
import type { TextAnnotation } from "./types.ts";
import { LINE_HEIGHT_RATIO } from "./textHit.ts";

/** Default fill when the background is turned on */
export const DEFAULT_TEXT_BACKGROUND_COLOR = "#FFFFFF";

/** The font family used by both drawing paths */
export const TEXT_FONT_FAMILY = "-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif";

/** Horizontal space between a line's start and the annotation's x (natural px before annotationScale) */
export const TEXT_INSET_X = 4;

/** Padding and corner radius as a fraction of the drawn font size (they grow with the text) */
const PAD_X_RATIO = 0.3;
const PAD_Y_RATIO = 0.15;
const RADIUS_RATIO = 0.25;

/** Fallbacks when the canvas does not report font metrics (older engines) */
const FALLBACK_ASCENT_RATIO = 0.8;
const FALLBACK_DESCENT_RATIO = 0.2;

export interface TextLayout {
  /** Drawn font size (fontSize x annotationScale) */
  fontPx: number;
  lineHeight: number;
  /** x where every line starts */
  textX: number;
  /** Alphabetic baseline of each line */
  baselines: number[];
  lines: string[];
}

/**
 * Where the lines go. Both paths draw with the alphabetic baseline at `y + fontPx + i * lineHeight`
 * (SVG `<text y>` is the baseline; the canvas uses `textBaseline = "alphabetic"` for the same reason)
 */
export function textLayout(
  t: Pick<TextAnnotation, "x" | "y" | "text" | "fontSize">,
  annotationScale = 1,
): TextLayout {
  const fontPx = t.fontSize * annotationScale;
  const lineHeight = fontPx * LINE_HEIGHT_RATIO;
  const lines = t.text.split("\n");
  return {
    fontPx,
    lineHeight,
    textX: t.x + TEXT_INSET_X * annotationScale,
    baselines: lines.map((_, i) => t.y + fontPx + i * lineHeight),
    lines,
  };
}

/** CSS font shorthand shared by the SVG attributes and the canvas */
export function textFont(t: Pick<TextAnnotation, "fontSize" | "bold" | "italic">, annotationScale = 1): string {
  const style = t.italic ? "italic " : "";
  const weight = t.bold ? "900" : "normal";
  return `${style}${weight} ${t.fontSize * annotationScale}px ${TEXT_FONT_FAMILY}`;
}

export interface TextMeasure {
  /** Advance width of each line */
  widths: number[];
  /** Font ascent / descent above / below the alphabetic baseline (positive numbers) */
  ascent: number;
  descent: number;
}

/** The subset of CanvasRenderingContext2D the measurement needs (tests pass a fake) */
export interface TextMeasurer {
  font: string;
  textBaseline: string;
  measureText(text: string): {
    width: number;
    fontBoundingBoxAscent?: number;
    fontBoundingBoxDescent?: number;
  };
}

/**
 * Measure the lines with a canvas context. Ascent / descent are the font's (not the glyphs'), so the box does
 * not jump in height while typing "a" → "ag". The context's font / baseline are left changed; callers set
 * their own before drawing
 */
export function measureTextLines(
  ctx: TextMeasurer,
  t: Pick<TextAnnotation, "text" | "fontSize" | "bold" | "italic">,
  annotationScale = 1,
): TextMeasure {
  ctx.font = textFont(t, annotationScale);
  ctx.textBaseline = "alphabetic";
  const fontPx = t.fontSize * annotationScale;
  const lines = t.text.split("\n");
  let ascent = 0;
  let descent = 0;
  const widths = lines.map((line) => {
    const m = ctx.measureText(line);
    ascent = Math.max(ascent, m.fontBoundingBoxAscent ?? 0);
    descent = Math.max(descent, m.fontBoundingBoxDescent ?? 0);
    return m.width;
  });
  return {
    widths,
    ascent: ascent > 0 ? ascent : fontPx * FALLBACK_ASCENT_RATIO,
    descent: descent > 0 ? descent : fontPx * FALLBACK_DESCENT_RATIO,
  };
}

export interface TextBackgroundBox {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
}

/**
 * One rounded box around all the lines: the widest line x the lines' height, plus padding.
 * Padding and radius scale with the drawn font size (and so with annotationScale).
 * An empty line still has the font's height, so a trailing blank line keeps its room
 */
export function textBackgroundBox(layout: TextLayout, measure: TextMeasure): TextBackgroundBox {
  const padX = layout.fontPx * PAD_X_RATIO;
  const padY = layout.fontPx * PAD_Y_RATIO;
  const maxWidth = Math.max(0, ...measure.widths);
  const firstBaseline = layout.baselines[0];
  const lastBaseline = layout.baselines[layout.baselines.length - 1];
  const top = firstBaseline - measure.ascent - padY;
  const bottom = lastBaseline + measure.descent + padY;
  return {
    x: layout.textX - padX,
    y: top,
    width: maxWidth + padX * 2,
    height: bottom - top,
    // Already clamped, so the SVG <rect rx> on screen and the canvas arcTo path give the same corners
    radius: Math.min(layout.fontPx * RADIUS_RATIO, (maxWidth + padX * 2) / 2, (bottom - top) / 2),
  };
}

/** The subset of the canvas / Path2D API `roundedRectPath` draws with */
export interface PathSink {
  moveTo(x: number, y: number): void;
  arcTo(x1: number, y1: number, x2: number, y2: number, r: number): void;
  closePath(): void;
}

/** Add the rounded box to a canvas path (arcTo instead of roundRect, which older WebKit lacks). The screen draws the same box as `<rect rx>` */
export function roundedRectPath(p: PathSink, box: TextBackgroundBox): void {
  const r = Math.max(0, box.radius);
  const { x, y, width: w, height: h } = box;
  p.moveTo(x + r, y);
  p.arcTo(x + w, y, x + w, y + h, r);
  p.arcTo(x + w, y + h, x, y + h, r);
  p.arcTo(x, y + h, x, y, r);
  p.arcTo(x, y, x + w, y, r);
  p.closePath();
}

/**
 * Only the `#rgb` / `#rrggbb` the color picker produces. Anything else (hand-edited config.json, a project from
 * elsewhere) falls back to the default: SVG and canvas disagree on invalid colors (SVG draws nothing, the canvas
 * ignores the assignment and keeps the previous fillStyle), so the screen and the export would differ
 */
export function parseTextBackgroundColor(value: unknown): string {
  return typeof value === "string" && /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(value) ? value : DEFAULT_TEXT_BACKGROUND_COLOR;
}

/** Missing (annotations saved before the field existed) reads as OFF / the default color */
export function withTextBackgroundDefaults<T extends Partial<Pick<TextAnnotation, "background" | "backgroundColor">>>(
  t: T,
): T & Pick<TextAnnotation, "background" | "backgroundColor"> {
  return {
    ...t,
    background: t.background === true,
    backgroundColor: parseTextBackgroundColor(t.backgroundColor),
  };
}
