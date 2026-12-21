// Undo / Redo history of the annotation editor (CYBERNEURA-DEV-1263)
//
// Snapshot approach: push the state just before an edit onto `undo`; when Undo takes it out,
// push "the current state" onto `redo`. Redo is the reverse. A new edit discards `redo`
// (if you start a different edit after undoing, you cannot return to the original continuation).
//
// The snapshot contents (annotation arrays, base image) are not inspected here. Only how they are pushed and
// taken out is separated from Svelte and tested in tests/edit-history.test.mts.

export interface EditHistory<T> {
  /** Oldest first. The last one is the previous state */
  undo: T[];
  /** States passed through by Undo. The last one is the state Redo returns to next */
  redo: T[];
  /**
   * Signature of the state right after the last Undo / Redo was applied (`markApplied`). The "continuation" `redo` points to
   * starts from this state, so if the current state's signature differs from it, `redo` cannot be used.
   */
  appliedSignature: string | null;
}

export function createEditHistory<T>(): EditHistory<T> {
  return { undo: [], redo: [], appliedSignature: null };
}

/** Call right before a new edit. `before` is the state before the edit */
export function recordEdit<T>(history: EditHistory<T>, before: T): void {
  history.undo.push(before);
  history.redo.length = 0;
  history.appliedSignature = null;
}

/** Right after applying a snapshot taken out by Undo / Redo, records that state's signature */
export function markApplied<T>(history: EditHistory<T>, signature: string): void {
  history.appliedSignature = signature;
}

/**
 * Call before Undo / Redo. If the state has changed since the last Undo / Redo through an edit that does not go through `recordEdit`
 * (such as changing the selected annotation's color from the toolbar, which is not pushed to Undo),
 * discards the Redo history. Otherwise Redo would silently erase that edit and move on to the old continuation.
 */
export function dropStaleRedo<T>(history: EditHistory<T>, signature: string): void {
  if (history.redo.length > 0 && history.appliedSignature !== signature) {
    history.redo.length = 0;
  }
}

/**
 * Undo. Returns the snapshot to go back to (null if the history is empty).
 * `current` is the state at call time and is pushed so Redo can come back to it.
 * When the history is empty `current` is not called (so no snapshot copy is made needlessly).
 */
export function stepUndo<T>(history: EditHistory<T>, current: () => T): T | null {
  const entry = history.undo.pop();
  if (entry === undefined) return null;
  history.redo.push(current());
  return entry;
}

/** Redo. The reverse of Undo */
export function stepRedo<T>(history: EditHistory<T>, current: () => T): T | null {
  const entry = history.redo.pop();
  if (entry === undefined) return null;
  history.undo.push(current());
  return entry;
}

/** Call when the history cannot be carried over, such as when another image is opened */
export function clearEditHistory<T>(history: EditHistory<T>): void {
  history.undo.length = 0;
  history.redo.length = 0;
  history.appliedSignature = null;
}

export type HistoryAction = "undo" | "redo";

export interface HistoryKeyEvent {
  key: string;
  /** Shortcut modifier key (⌘ on macOS, Ctrl on Windows) */
  mod: boolean;
  shift: boolean;
  alt: boolean;
}

/**
 * Whether a key press corresponds to Undo or Redo.
 *
 * - mod+Z = Undo, mod+Shift+Z = Redo. Holding Shift makes Windows' `e.key` uppercase,
 *   so it is lowercased before comparing
 * - On Windows Ctrl+Y is also Redo (macOS' ⌘Y is used for something else, so it is not assigned)
 * - Anything with Alt is passed through as a different shortcut
 */
export function historyActionForKey(e: HistoryKeyEvent, windows: boolean): HistoryAction | null {
  if (!e.mod || e.alt) return null;
  const key = e.key.toLowerCase();
  if (key === "z") return e.shift ? "redo" : "undo";
  if (windows && key === "y" && !e.shift) return "redo";
  return null;
}

/** `<input>` types used for typing text. range / color / checkbox etc. are not included */
const TEXT_INPUT_TYPES = new Set([
  "", "text", "search", "url", "tel", "email", "password", "number",
]);

export interface EditableTarget {
  tagName?: string;
  isContentEditable?: boolean;
  type?: string;
}

/**
 * Whether focus is in a text input field. While it is, ⌘Z / ⌘⇧Z are left to the field's own
 * Undo / Redo (the WebView's / native Edit menu) and the annotation history is not touched.
 *
 * Slider and color-picker `<input>`s are not text input, so this returns false. They
 * keep focus after being operated, so returning true would break ⌘Z right after changing the width.
 */
export function isTextEntryTarget(target: EditableTarget | null | undefined): boolean {
  if (!target) return false;
  if (target.isContentEditable) return true;
  const tag = (target.tagName ?? "").toUpperCase();
  if (tag === "TEXTAREA") return true;
  if (tag === "INPUT") return TEXT_INPUT_TYPES.has((target.type ?? "").toLowerCase());
  return false;
}
