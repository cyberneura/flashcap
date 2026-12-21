// Duplicating the selected annotation (CYBERNEURA-DEV-1321)
//
// The DOM-free part used by ⌘D / Ctrl+D (+page.svelte) and Option / Alt+drag (each overlay).
// Called directly from tests/duplicate.test.mts.

import type { Arrow, Step } from "./types";
import { renumber } from "./steps.ts";
import { isFormControlTarget, type ToolKeyTarget } from "./toolShortcuts.ts";

/** How far an annotation duplicated with ⌘D is offset (down-right, in image px; multiplied by annotationScale for Retina captures) */
export const DUPLICATE_OFFSET = 16;

export interface DuplicateKeyEvent {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  /** IME composition in progress */
  isComposing: boolean;
  /** Auto-repeat from holding the key down */
  repeat: boolean;
}

/**
 * Whether this is ⌘D (Ctrl+D on Windows). The only modifier is the OS's primary key (⌘⇧D and Ctrl+Alt+D are different keys).
 * Does not react while typing text, while a form control has focus, during IME composition, or on auto-repeat
 * (the same check as the single-letter tool keys, so holding the key down does not mass-produce duplicates).
 */
export function isDuplicateKey(
  e: DuplicateKeyEvent,
  target: ToolKeyTarget | null | undefined,
  isWindows: boolean,
): boolean {
  const mod = isWindows ? e.ctrlKey && !e.metaKey : e.metaKey && !e.ctrlKey;
  if (!mod || e.altKey || e.shiftKey) return false;
  if (e.isComposing || e.key === "Process" || e.repeat) return false;
  if (isFormControlTarget(target)) return false;
  // With CapsLock on it arrives in uppercase
  return e.key.toLowerCase() === "d";
}

/** Duplicates an annotation positioned by (x, y) (rectangle, ellipse, highlighter, spotlight, mask, text, step) */
export function offsetCopy<T extends { id: string; x: number; y: number }>(
  source: T,
  dx: number,
  dy: number,
  id: string,
): T {
  return { ...source, id, x: source.x + dx, y: source.y + dy };
}

/** Duplicates an arrow (shifts the start and end points, and the bend point if bent, by the same amount). Also used to shift positions after a crop */
export function offsetArrowCopy(source: Arrow, dx: number, dy: number, id: string): Arrow {
  return {
    ...source,
    id,
    startX: source.startX + dx,
    startY: source.startY + dy,
    endX: source.endX + dx,
    endY: source.endY + dy,
    // A bent arrow carries its bend along (CYBERNEURA-DEV-1543)
    ...(source.bend ? { bend: { x: source.bend.x + dx, y: source.bend.y + dy } } : {}),
  };
}

/**
 * The array after duplicating a step. The duplicate is appended at the end and the numbers are reassigned (= it gets the next number).
 * The original badge's number does not change.
 */
export function stepsWithDuplicate(steps: readonly Step[], source: Step, dx: number, dy: number, id: string): Step[] {
  return renumber([...steps, offsetCopy(source, dx, dy, id)]);
}
