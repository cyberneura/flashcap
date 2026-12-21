// Reading and writing the config file ~/.config/flashcap/config.json (implemented in src-tauri/src/config.rs)

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type ConfigValues = Record<string, unknown>;

export function loadConfig(): Promise<ConfigValues> {
  return invoke<ConfigValues>("config_get_all");
}

export function setConfig(key: string, value: unknown): Promise<void> {
  return invoke("config_set", { key, value });
}

/** Whichever window writes, the written keys reach all windows */
export function onConfigChange(callback: (key: string) => void): Promise<UnlistenFn> {
  return listen<string>("config-changed", (e) => callback(e.payload));
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// The value last sent out for writing (without waiting for completion). Comparing against the completed value would discard
// a change back to the original value made during a write as "same, so don't write", leaving the intermediate value in the file
const lastQueued = new Map<string, string>();
const pending = new Map<string, { timer: ReturnType<typeof setTimeout>; value: unknown }>();

/** Remembers loaded values as "already written", so the same value is not written back right after reading it */
export function rememberConfig(key: string, value: unknown) {
  lastQueued.set(key, JSON.stringify(value));
}

/**
 * Writes in batches. Color picker drags and text input change dozens of times in one operation,
 * so the file is not rewritten each time. Nothing is written if the value equals the one written last.
 */
export function setConfigDebounced(key: string, value: unknown, delayMs = 300) {
  const previous = pending.get(key);
  if (previous) clearTimeout(previous.timer);
  pending.delete(key);
  if (lastQueued.get(key) === JSON.stringify(value)) return;
  const timer = setTimeout(() => {
    pending.delete(key);
    write(key, value);
  }, delayMs);
  pending.set(key, { timer, value });
}

/** Sends pending writes immediately (e.g. right before a window closes) */
export function flushConfig() {
  for (const [key, { timer, value }] of pending) {
    clearTimeout(timer);
    write(key, value);
  }
  pending.clear();
}

function write(key: string, value: unknown) {
  const json = JSON.stringify(value);
  lastQueued.set(key, json);
  setConfig(key, value).catch((e) => {
    console.error(`Failed to save "${key}" to the config file:`, e);
    // Do not treat a value that failed to write as "written" (it is rewritten the next time it changes to the same value)
    if (lastQueued.get(key) === json) lastQueued.delete(key);
  });
}
