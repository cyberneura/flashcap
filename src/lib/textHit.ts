import type { TextAnnotation } from "./types";

/**
 * Hit testing for text annotations.
 *
 * The test uses a box **estimated** from the character count and font-size, not the glyphs actually drawn.
 * The real width of an SVG `<text>` is unknown without measuring, and measuring needs
 * `getBBox()` after rendering — calling it on every mouse move would trigger layout recalculation
 * several times per frame. An estimate is enough because what is grabbed is "the text roughly around here",
 * and being off is not far enough to grab the neighboring annotation.
 *
 * It lives here because this test **decides all of TextOverlay's interaction**.
 * Which one is selected, which one is edited on double-click, and what the cursor becomes
 * are all decided by this box. It is a pure calculation needing neither the DOM nor a mouse, so
 * like `edgeSnap.ts` / `cropAspect.ts` it is placed where tests can call it directly.
 */

/** Line height, as a multiple of font-size */
export const LINE_HEIGHT_RATIO = 1.3;

/** Estimated width of one character, as a multiple of font-size */
const CHAR_WIDTH_RATIO = 0.6;

/** Padding added to the box (natural-resolution pixels) */
const PADDING = 8;

export interface TextBBox {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * The box surrounding the annotation.
 *
 * Even an empty string has a width of `fontSize * 2`. If an annotation you just started typing could not be grabbed
 * (= could not be selected or deleted), there would be something there while nothing is on screen.
 *
 * `annotationScale` is the factor applied to text when drawing (2 for Retina captures). `fontSize` is
 * kept as the toolbar value, so without multiplying here the box would be half the glyphs.
 */
export function textBBox(
  t: Pick<TextAnnotation, "x" | "y" | "text" | "fontSize">,
  annotationScale = 1,
): TextBBox {
  const fontSize = t.fontSize * annotationScale;
  const padding = PADDING * annotationScale;
  const lines = t.text.split("\n");
  const lineHeight = fontSize * LINE_HEIGHT_RATIO;
  const width = Math.max(
    ...lines.map((line) => line.length * fontSize * CHAR_WIDTH_RATIO),
    fontSize * 2,
  );
  return {
    x: t.x,
    y: t.y,
    width: width + padding,
    height: lineHeight * lines.length + padding,
  };
}

export function hitsText(
  t: Pick<TextAnnotation, "x" | "y" | "text" | "fontSize">,
  px: number,
  py: number,
  annotationScale = 1,
): boolean {
  const bbox = textBBox(t, annotationScale);
  return px >= bbox.x && px <= bbox.x + bbox.width && py >= bbox.y && py <= bbox.y + bbox.height;
}

/**
 * The frontmost of the annotations at that point.
 *
 * Ones added later are drawn in front, so search from the end. If the visible one of two overlapping
 * annotations could not be grabbed, it could not be fixed until the hidden one was deleted.
 */
export function topmostTextAt<T extends Pick<TextAnnotation, "x" | "y" | "text" | "fontSize">>(
  texts: readonly T[],
  px: number,
  py: number,
  annotationScale = 1,
): T | null {
  for (let i = texts.length - 1; i >= 0; i--) {
    if (hitsText(texts[i], px, py, annotationScale)) return texts[i];
  }
  return null;
}

/**
 * Distance (screen pixels) separating tiny jitter on press from a drag.
 *
 * Same role and same value as `CLICK_SLOP` in `CropOverlay`. The second press of a double-click
 * is also the start of a move, so if a 1px jiggle counted as "moved", every time editing
 * opened the text would shift slightly and an undo step would be pushed.
 */
export const DRAG_SLOP_PX = 2;

/**
 * Whether that movement may be treated as grabbing and moving.
 *
 * It divides by `scale` because dx / dy are natural-resolution coordinates. Without judging by the visual distance on screen,
 * the threshold would effectively grow only when zoomed out.
 */
export function exceedsDragSlop(dx: number, dy: number, scale: number): boolean {
  const slop = DRAG_SLOP_PX / (scale || 1);
  return Math.abs(dx) >= slop || Math.abs(dy) >= slop;
}
