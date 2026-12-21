// Switching annotation tools with single-letter keys (CYBERNEURA-DEV-1265)
//
// The key → tool mapping and the check for "may we react to this key now". Written not to touch the DOM and
// called directly from tests/tool-shortcuts.test.mts. The actual switching is done by +page.svelte, which calls
// the same toggle…Tool as the toolbar buttons (still a toggle: pressing again turns it off).

export type ShortcutTool = "arrow" | "line" | "pen" | "rect" | "ellipse" | "highlight" | "spotlight" | "step" | "magnifier" | "text" | "mask" | "crop";

/** Key (lowercase) → tool. In toolbar order */
export const TOOL_SHORTCUTS: readonly { key: string; tool: ShortcutTool }[] = [
  { key: "a", tool: "arrow" },
  { key: "l", tool: "line" },
  { key: "p", tool: "pen" },
  { key: "r", tool: "rect" },
  { key: "e", tool: "ellipse" },
  { key: "h", tool: "highlight" },
  { key: "s", tool: "spotlight" },
  { key: "n", tool: "step" },
  { key: "z", tool: "magnifier" },
  { key: "t", tool: "text" },
  { key: "m", tool: "mask" },
  { key: "c", tool: "crop" },
];

/** How the key is written next to the tooltip (e.g. "A"). No modifier key, so it does not vary by OS */
export function toolShortcutLabel(tool: ShortcutTool): string {
  const entry = TOOL_SHORTCUTS.find((s) => s.tool === tool);
  return entry ? entry.key.toUpperCase() : "";
}

export interface ToolKeyEvent {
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

export interface ToolKeyTarget {
  tagName?: string;
  isContentEditable?: boolean;
}

/**
 * Whether focus is on a form control. Not only text fields (the text annotation's textarea, the path field) but also
 * `<select>` (letter keys jump to options) and other `<input>`s are included. Reacting here would make
 * a "T" pressed while the width select has focus both move the option and switch the tool.
 */
export function isFormControlTarget(target: ToolKeyTarget | null | undefined): boolean {
  if (!target) return false;
  if (target.isContentEditable) return true;
  const tag = (target.tagName ?? "").toUpperCase();
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
}

export interface ToolKeyContext {
  /** An image is open (not video mode) */
  hasImage: boolean;
  /** Capturing or recording */
  busy: boolean;
}

/**
 * Which tool switch a key press corresponds to. null if none.
 *
 * It does not react when: a modifier key (⌘ / Ctrl / Alt / Shift) is pressed (to pass through existing shortcuts
 * such as ⌘C), focus is on a form control, IME composition is in progress,
 * the key is auto-repeating (holding it would make the toggle flicker), no image is open, or capturing / recording is in progress.
 */
export function toolForKey(
  e: ToolKeyEvent,
  target: ToolKeyTarget | null | undefined,
  context: ToolKeyContext,
): ShortcutTool | null {
  if (!context.hasImage || context.busy) return null;
  if (e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return null;
  // A keydown during composition has isComposing set, or its key is "Process" (WebView2)
  if (e.isComposing || e.key === "Process" || e.repeat) return null;
  if (isFormControlTarget(target)) return null;
  // With CapsLock on it arrives in uppercase even without Shift
  const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  return TOOL_SHORTCUTS.find((s) => s.key === key)?.tool ?? null;
}
