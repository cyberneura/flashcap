// Which buttons of the action bar (Toolbar.svelte) move into the "…" menu in a narrow window.
// Computed from fixed widths instead of measuring the DOM: measuring needs the hidden buttons laid out once more
// on every resize, and they would flicker.

/** In the order they are hidden. Capture, copy and the menus that hold a setting always stay on the bar */
export const OVERFLOW_ORDER = ["folder", "pin", "ocr", "record", "timer"] as const;
export type OverflowItem = (typeof OVERFLOW_ORDER)[number];

// The same numbers as the CSS: px-3 of the bar, gap-2, .tool-btn (w-8), .toolbar-divider (w-px),
// and the zoom group (two .tool-btn + the label's w-13)
const PADDING = 24;
const GAP = 8;
const BUTTON = 32;
const DIVIDER = 1;
const ZOOM = 116;

export interface ToolbarContents {
  /** Buttons on the bar when nothing is hidden, without the zoom group and the "…" button */
  buttons: number;
  dividers: number;
  zoom: boolean;
  /** The file path field: it shrinks to 0, but its gap stays */
  path: boolean;
}

export function toolbarWidth({ buttons, dividers, zoom, path }: ToolbarContents): number {
  const elements = buttons + dividers + (zoom ? 1 : 0) + (path ? 1 : 0);
  return (
    PADDING +
    buttons * BUTTON +
    dividers * DIVIDER +
    (zoom ? ZOOM : 0) +
    Math.max(0, elements - 1) * GAP
  );
}

/** What Toolbar.svelte shows. **Keep it in step with the template** */
export interface ToolbarState {
  file: boolean;
  zoom: boolean;
  ocr: boolean;
  record: boolean;
  shell: boolean;
  chat: boolean;
}

export function toolbarContents(s: ToolbarState): { contents: ToolbarContents; present: OverflowItem[] } {
  const present: OverflowItem[] = ["folder", "timer"];
  if (s.file) present.push("pin");
  if (s.ocr) present.push("ocr");
  if (s.record) present.push("record");
  // Always there: saved images, auto-copy, capture. With a file: drag, copy path, copy image
  const buttons = 3 + (s.file ? 3 : 0) + (s.shell ? 1 : 0) + (s.chat ? 1 : 0) + present.length;
  const dividers = 2 + (s.zoom ? 1 : 0) + (s.shell || s.chat ? 1 : 0);
  return { contents: { buttons, dividers, zoom: s.zoom, path: s.file }, present };
}

/** `present`: the hideable buttons that are on the bar right now (Windows has no OCR and no recording) */
export function hiddenToolbarItems(
  width: number,
  contents: ToolbarContents,
  present: readonly OverflowItem[],
): Set<OverflowItem> {
  const hidden = new Set<OverflowItem>();
  // 0 = not measured yet
  if (width <= 0) return hidden;
  for (const item of OVERFLOW_ORDER) {
    const menuButton = hidden.size > 0 ? 1 : 0;
    const buttons = contents.buttons - hidden.size + menuButton;
    if (toolbarWidth({ ...contents, buttons }) <= width) break;
    if (present.includes(item)) hidden.add(item);
  }
  return hidden;
}
