// Moving the selected annotation with the arrow keys (CYBERNEURA-DEV-1661)
//
// The DOM-free part used by handleKeydown in +page.svelte: which key moves by how much, and which
// presses belong to the same Undo step. Called directly from tests/nudge.test.mts.

import { isFormControlTarget, type ToolKeyTarget } from "./toolShortcuts.ts";

/** How far one press moves (image px; multiplied by annotationScale for Retina captures) */
export const NUDGE_STEP = 1;
/** With Shift */
export const NUDGE_STEP_LARGE = 10;
/** A press within this time after the last arrow key was pressed or released continues the same Undo step */
export const NUDGE_PAUSE_MS = 800;

const DIRECTIONS: Record<string, { x: number; y: number }> = {
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
  ArrowUp: { x: 0, y: -1 },
  ArrowDown: { x: 0, y: 1 },
};

export function isNudgeKeyName(key: string): boolean {
  return Object.hasOwn(DIRECTIONS, key);
}

export interface NudgeKeyEvent {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  /** IME composition in progress */
  isComposing: boolean;
}

/**
 * How far a key press moves the selected annotation, in image px. null if it is not a nudge.
 *
 * Only the arrow keys, alone or with Shift. Not while a form control has focus (the caret of a text annotation,
 * a slider, a select) or during IME composition (the arrows pick a candidate). Auto-repeat counts: holding the key keeps moving.
 */
export function nudgeForKey(
  e: NudgeKeyEvent,
  target: ToolKeyTarget | null | undefined,
  annotationScale: number,
): { dx: number; dy: number } | null {
  if (e.metaKey || e.ctrlKey || e.altKey) return null;
  if (e.isComposing || !isNudgeKeyName(e.key)) return null;
  if (isFormControlTarget(target)) return null;
  const step = (e.shiftKey ? NUDGE_STEP_LARGE : NUDGE_STEP) * annotationScale;
  const { x, y } = DIRECTIONS[e.key];
  // `|| 0`: no -0 for the axis that does not move
  return { dx: x * step || 0, dy: y * step || 0 };
}

/** The presses that share one Undo step */
export interface NudgeRun {
  /** Which annotation is being moved (kind + id) */
  target: string;
  /** The arrow keys that moved it and are still down */
  held: readonly string[];
  /** When one of them was last pressed or released (ms, any monotonic clock) */
  at: number;
}

/**
 * Whether a move continues the run (= does not push Undo again). It always does while a key is held: the OS's delay
 * before auto-repeat can be set longer than the pause. Any other edit ends the run by dropping it (+page.svelte).
 */
export function continuesNudge(run: NudgeRun | null, target: string, now: number): run is NudgeRun {
  return run !== null && run.target === target && (run.held.length > 0 || now - run.at <= NUDGE_PAUSE_MS);
}

/** The run after `key` moved the annotation */
export function nudgePressed(run: NudgeRun | null, target: string, key: string, now: number): NudgeRun {
  const held = continuesNudge(run, target, now) ? run.held.filter((k) => k !== key) : [];
  return { target, held: [...held, key], at: now };
}

/** The run after `key` was released. The pause counts from here; a key that moved nothing (⌘ + arrow) does not extend it */
export function nudgeReleased(run: NudgeRun | null, key: string, now: number): NudgeRun | null {
  if (!run?.held.includes(key)) return run;
  return { ...run, held: run.held.filter((k) => k !== key), at: now };
}

/** The run once releases can no longer be trusted: macOS sends no keyup for a key released while ⌘ is down, nor after the window lost focus */
export function nudgeHeldLost(run: NudgeRun | null): NudgeRun | null {
  return run && run.held.length > 0 ? { ...run, held: [] } : run;
}
