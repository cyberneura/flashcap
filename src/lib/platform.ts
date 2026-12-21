// Switching behavior depending on the running OS
//
// Flashcap is distributed for macOS and Windows. Recording (screencapture -v) and OCR
// (Vision Framework) exist only on macOS, and the shortcut modifier keys differ too.
//
// Detection uses the WebView's UA. Windows' WebView2 includes "Windows" in its UA,
// macOS' WKWebView does not. We do not ask the backend because we want to use this synchronously
// from the very first render (without waiting for the await in onMount).

/** Whether we are running inside Windows' WebView2 */
export const isWindows =
  typeof navigator !== "undefined" && /\bWindows\b/.test(navigator.userAgent);

/** Whether the shortcut modifier key (⌘ on macOS, Ctrl on Windows) is pressed */
export function isModKey(e: KeyboardEvent): boolean {
  return isWindows ? e.ctrlKey : e.metaKey;
}

/** How a shortcut is written in a tooltip (e.g. ⌘⇧C / Ctrl+Shift+C) */
export function shortcutLabel(key: string, { shift = false } = {}): string {
  if (isWindows) {
    return `Ctrl+${shift ? "Shift+" : ""}${key}`;
  }
  return `⌘${shift ? "⇧" : ""}${key}`;
}
