// Pin to Screen (CYBERNEURA-DEV-1483): the pure parts of the pin window (src/routes/pin/+page.svelte).
// Sizing and the menu live in Rust (src-tauri/src/pin.rs). Tests: tests/pin.test.mts

/** Pointer travel (CSS px) after which a press on the image becomes a window drag (so a double-click still closes) */
export const PIN_DRAG_SLOP = 3;

/** Whether a press has turned into a drag */
export function pinDragStarted(fromX: number, fromY: number, x: number, y: number): boolean {
  return Math.hypot(x - fromX, y - fromY) >= PIN_DRAG_SLOP;
}

/** The opacity sent by the menu (0–1). Anything else reads as fully opaque */
export function parsePinOpacity(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) && value > 0 && value <= 1 ? value : 1;
}
