/**
 * Whether the image file on disk already holds what the editor shows (CYBERNEURA-DEV-1541).
 *
 * The editor remembers the state the file was last known to hold: what was loaded, or what the last
 * successful write wrote. A write-back (copy path, drag, switching images, capturing again) is skipped
 * while the current state equals it, and happens whenever it differs. That covers both directions:
 * adding an annotation, and removing every annotation after a write (the file still has them burned in).
 */
export interface FileSyncState {
  /** Bumped whenever the image is replaced by a capture, a paste or an opened file */
  generation: number;
  /** The base image (base64). It changes on crop and on undo / redo of a crop */
  base: string | null;
  /** Signature of the annotation arrays */
  signature: string;
  /** Signature of the settings that change the exported picture (blur radius etc.) */
  settings: string;
}

/**
 * `file`: the state the file holds, or null when unknown (always write then).
 * `hasAnnotations`: the export settings only change the picture when something is drawn on it, so
 * they are ignored for a plain image (changing the blur radius must not rewrite an untouched capture).
 */
export function fileHoldsState(
  file: FileSyncState | null,
  current: FileSyncState,
  hasAnnotations: boolean,
): boolean {
  if (file === null) return false;
  if (file.generation !== current.generation) return false;
  if (file.base !== current.base || file.signature !== current.signature) return false;
  return !hasAnnotations || file.settings === current.settings;
}
