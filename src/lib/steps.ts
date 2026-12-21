import type { Step } from "./types";

/**
 * Pure calculations for numbered steps (counters) (CYBERNEURA-DEV-1209). Written to need neither the DOM nor a mouse, so
 * it can be called directly from `tests/steps.test.mts`.
 */

/** Renumbers from 1 in array order. Deleting one in the middle closes the gap */
export function renumber(steps: readonly Step[]): Step[] {
  return steps.map((s, i) => (s.number === i + 1 ? s : { ...s, number: i + 1 }));
}

/** A new step appended at the end. Its number is "current count + 1" */
export function nextStep(
  steps: readonly Step[],
  x: number,
  y: number,
  settings: { color: string; size: number; whiteStroke: boolean; dropShadow: boolean },
  id: string = crypto.randomUUID(),
): Step {
  return {
    id,
    x,
    y,
    number: steps.length + 1,
    color: settings.color,
    size: settings.size,
    whiteStroke: settings.whiteStroke,
    dropShadow: settings.dropShadow,
  };
}

/**
 * Whether the point is on a badge (circle). `slack` is the screen px tolerance converted to image px.
 * `annotationScale` is the factor applied to the size when drawing (2 for Retina captures)
 */
export function hitsStep(step: Step, px: number, py: number, slack = 0, annotationScale = 1): boolean {
  const r = (step.size * annotationScale) / 2 + slack;
  const dx = px - step.x;
  const dy = py - step.y;
  return dx * dx + dy * dy <= r * r;
}

/** The frontmost step (latest in the array) under the point */
export function topmostStepAt(steps: readonly Step[], px: number, py: number, slack = 0, annotationScale = 1): Step | null {
  for (let i = steps.length - 1; i >= 0; i--) {
    if (hitsStep(steps[i], px, py, slack, annotationScale)) return steps[i];
  }
  return null;
}

/**
 * How far to lower from the alphabetic baseline to the center so the digits look centered in the circle (as a ratio of the font size).
 * Digits have no descender and their cap height is about 0.7em, so placing the baseline 0.35em below the center
 * puts the middle of the glyphs at the circle's center. Both SVG (`StepOverlay.svelte`) and canvas (`renderComposite`)
 * use the alphabetic baseline + this offset and do not rely on `central` / `middle`, whose reference differs between engines
 * (so the vertical position does not differ between the screen and the export)
 */
export const STEP_LABEL_BASELINE_RATIO = 0.35;

/** y of the baseline (alphabetic) of the digits inside the badge */
export function stepLabelBaseline(y: number, fontSize: number): number {
  return y + fontSize * STEP_LABEL_BASELINE_RATIO;
}

/** Font size of the digits inside the badge. Two or more digits are shrunk slightly to fit in the circle */
export function stepFontSize(size: number, number: number): number {
  const digits = String(number).length;
  return Math.round(size * (digits >= 3 ? 0.42 : digits === 2 ? 0.5 : 0.58));
}
