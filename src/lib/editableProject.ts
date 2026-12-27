// Editable reopen (CYBERNEURA-DEV-1403). Rust side: src-tauri/src/projects.rs
//
// When the setting `editable_reopen` is ON, saving an image directly inside the save folder also keeps
// "the base image + the annotations" (a project) in `<save folder>/flashcap-projects/<file name>/`.
// Reopening the image restores them so the annotations can be moved again.
// This module holds the pure parts: validating what comes back from disk and building what is sent.
import type { Arrow, Magnifier, MaskRect, Shape, Step, Stroke, TextAnnotation } from "./types.ts";
import { parseImageBorder, type ImageBorder } from "./imageBorder.ts";
import { withTextBackgroundDefaults } from "./textBox.ts";
import { MAX_MAGNIFIER_ZOOM, MIN_MAGNIFIER_ZOOM } from "./magnify.ts";

/** Config key (bool, missing = OFF). Same spelling as `projects::ENABLED_KEY` in Rust */
export const EDITABLE_REOPEN_KEY = "editable_reopen";

export interface ProjectAnnotations {
  arrows: Arrow[];
  strokes: Stroke[];
  masks: MaskRect[];
  shapes: Shape[];
  texts: TextAnnotation[];
  steps: Step[];
  magnifiers: Magnifier[];
}

/** What `load_image_project` returns (snake_case like ScreenshotResult) */
export interface ImageProject {
  data: string;
  width: number;
  height: number;
  annotation_scale: number;
  annotations: unknown;
}

/** What `write_image_to_file` takes as `project` */
export interface ProjectInput {
  originalBase64: string;
  width: number;
  height: number;
  annotationScale: number;
  /** The image's border sits next to the lists (missing = none, also in projects from before CYBERNEURA-DEV-1662) */
  annotations: ProjectAnnotations & { border?: ImageBorder };
}

/** A project restored and checked against the image that was just loaded */
export interface RestoredProject {
  data: string;
  annotationScale: number;
  annotations: ProjectAnnotations;
  border: ImageBorder | null;
}

type FieldKind = "number" | "string" | "boolean" | "points" | ((v: unknown) => boolean);

const isNum = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);

const SCHEMAS: Record<keyof ProjectAnnotations, Record<string, FieldKind>> = {
  arrows: {
    startX: "number", startY: "number", endX: "number", endY: "number",
    color: "string", thickness: "number", whiteStroke: "boolean", dropShadow: "boolean",
    // Missing = with a head (`hasArrowHead`), so only a present value is checked
    head: (v) => v === undefined || v === "start" || v === "none" || v === "both",
    // Missing = straight (projects saved before CYBERNEURA-DEV-1543)
    bend: (v) =>
      v === undefined ||
      (typeof v === "object" && v !== null && !Array.isArray(v) && isNum((v as { x: unknown }).x) && isNum((v as { y: unknown }).y)),
  },
  strokes: { points: "points", color: "string", thickness: "number", whiteStroke: "boolean", dropShadow: "boolean" },
  masks: {
    x: "number", y: "number", width: "number", height: "number", color: "string",
    mode: (v) => v === "mosaic" || v === "blur" || v === "fill",
  },
  shapes: {
    x: "number", y: "number", width: "number", height: "number",
    color: "string", thickness: "number", whiteStroke: "boolean", dropShadow: "boolean",
    type: (v) => v === "rect" || v === "ellipse" || v === "highlight" || v === "spotlight",
  },
  texts: {
    x: "number", y: "number", text: "string", fontSize: "number", color: "string",
    bold: "boolean", italic: "boolean", whiteStroke: "boolean", dropShadow: "boolean",
    // Added by CYBERNEURA-DEV-1481. Missing (older projects) = no background (`withTextBackgroundDefaults`)
    background: (v) => v === undefined || typeof v === "boolean",
    backgroundColor: (v) => v === undefined || typeof v === "string",
  },
  steps: {
    x: "number", y: "number", number: "number", color: "string", size: "number",
    whiteStroke: "boolean", dropShadow: "boolean",
  },
  // CYBERNEURA-DEV-1482. Missing list (older projects) = none. Sizes must be positive and the zoom in range:
  // a zero-size source or a zoom of 0 / 1000 is not something the overlay can draw
  magnifiers: {
    sx: "number", sy: "number", tx: "number", ty: "number",
    sw: (v) => isNum(v) && v > 0, sh: (v) => isNum(v) && v > 0,
    zoom: (v) => isNum(v) && v >= MIN_MAGNIFIER_ZOOM && v <= MAX_MAGNIFIER_ZOOM,
    shape: (v) => v === "circle" || v === "rect",
    connector: "boolean", color: "string", thickness: "number", whiteStroke: "boolean", dropShadow: "boolean",
  },
};

function fieldOk(kind: FieldKind, value: unknown): boolean {
  if (typeof kind === "function") return kind(value);
  if (kind === "number") return isNum(value);
  if (kind === "points") {
    return Array.isArray(value) && value.length > 0 &&
      value.every((p) => typeof p === "object" && p !== null && isNum((p as { x: unknown }).x) && isNum((p as { y: unknown }).y));
  }
  return typeof value === kind;
}

function itemOk(item: unknown, schema: Record<string, FieldKind>): boolean {
  if (typeof item !== "object" || item === null || Array.isArray(item)) return false;
  const record = item as Record<string, unknown>;
  if (typeof record.id !== "string" || record.id === "") return false;
  return Object.entries(schema).every(([key, kind]) => fieldOk(kind, record[key]));
}

/**
 * Annotations read back from disk. The file was written by Flashcap, but it lives in a user folder
 * and could have been edited or come from a newer version: anything that does not look like an
 * annotation the overlays can draw is a reason to open the image flat (null), not to draw half of it
 */
export function parseProjectAnnotations(value: unknown): ProjectAnnotations | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const record = value as Record<string, unknown>;
  const result = {} as Record<keyof ProjectAnnotations, unknown[]>;
  for (const key of Object.keys(SCHEMAS) as (keyof ProjectAnnotations)[]) {
    // Only a missing kind reads as empty (older projects). `null` or anything else is not trusted —
    // dropping a mask list would bring back what the saved PNG hides
    const list = record[key] === undefined ? [] : record[key];
    if (!Array.isArray(list)) return null;
    if (!list.every((item) => itemOk(item, SCHEMAS[key]))) return null;
    result[key] = key === "texts" ? list.map((t) => withTextBackgroundDefaults(t as Partial<TextAnnotation>)) : list;
  }
  return result as unknown as ProjectAnnotations;
}

export function hasAnyAnnotation(a: ProjectAnnotations): boolean {
  return a.arrows.length + a.strokes.length + a.masks.length + a.shapes.length + a.texts.length + a.steps.length + a.magnifiers.length > 0;
}

/**
 * Check a project from `load_image_project` against the image just loaded. The base image must have
 * the same size as the saved PNG (the PNG is the base with annotations burned in), the scale must be
 * sane and there must be something to restore
 */
export function restoreProject(project: ImageProject | null, width: number, height: number): RestoredProject | null {
  if (!project || typeof project.data !== "string" || project.data === "") return null;
  if (project.width !== width || project.height !== height) return null;
  const scale = project.annotation_scale;
  if (!Number.isInteger(scale) || scale < 1 || scale > 4) return null;
  const annotations = parseProjectAnnotations(project.annotations);
  if (!annotations) return null;
  const border = parseImageBorder((project.annotations as { border?: unknown }).border);
  if (border === undefined || (!border && !hasAnyAnnotation(annotations))) return null;
  return { data: project.data, annotationScale: scale, annotations, border };
}

/**
 * The project to send with a write. Null (= Rust removes any old project of that image) when the
 * setting is OFF or there is nothing to keep editable
 */
export function buildProjectInput(
  enabled: boolean,
  originalBase64: string | null,
  width: number,
  height: number,
  annotationScale: number,
  annotations: ProjectAnnotations,
  border: ImageBorder | null = null,
): ProjectInput | null {
  if (!enabled || !originalBase64 || width <= 0 || height <= 0) return null;
  if (!border && !hasAnyAnnotation(annotations)) return null;
  return { originalBase64, width, height, annotationScale, annotations: border ? { ...annotations, border } : annotations };
}
