// The tools the chat agent (Claude Code / Codex) can call, and the pure half of running them:
// what the agent may send, how it becomes Flashcap's annotations, and what it is told back.
// The half that touches the editor (undo, rendering, OCR) is `runAgentTool` in +page.svelte.
//
// The agent works in the same coordinates as everything else: image natural-resolution px.
// Sizes (thickness, fontSize, size) are toolbar values; `annotationScale` is applied when drawing.
import type {
  Arrow,
  ArrowSettings,
  Magnifier,
  MagnifierSettings,
  MaskRect,
  MaskSettings,
  Shape,
  ShapeSettings,
  Step,
  StepSettings,
  Stroke,
  TextAnnotation,
  TextSettings,
} from "./types.ts";
import type { ProjectAnnotations } from "./editableProject.ts";
import { parseProjectAnnotations } from "./editableProject.ts";
import { hasArrowHead, hasEndHead } from "./arrowShape.ts";
import { MAX_MAGNIFIER_ZOOM, MIN_MAGNIFIER_SOURCE, MIN_MAGNIFIER_ZOOM, placeLens } from "./magnify.ts";
import { renumber } from "./steps.ts";
import { strokeLength } from "./stroke.ts";
import { redactMaskStyle, type OcrLine } from "./sensitiveText.ts";

/** MCP server name for Claude Code (`mcp__flashcap__<tool>`) and tool namespace for Codex. Same as `agent_process::TOOLS_NAME` in Rust */
export const AGENT_TOOLS_NAME = "flashcap";

export const AGENT_TOOLS_DESCRIPTION =
  "Tools of Flashcap, the screenshot editor this chat is part of. They look at and annotate the image that is open in the editor " +
  "(the user sees every change at once and can undo it). The image is not a file you can read: look at it with view_image. " +
  "All coordinates are in image pixels, origin at the top-left, x to the right and y down; view_image tells the image size. " +
  "After adding or changing annotations, call view_image again and check that they are where you meant them to be.";

export const AGENT_ANNOTATION_TYPES = [
  "mask",
  "arrow",
  "double_arrow",
  "line",
  "rect",
  "ellipse",
  "highlight",
  "spotlight",
  "text",
  "step",
  "pen",
  "magnifier",
] as const;
export type AgentAnnotationType = (typeof AGENT_ANNOTATION_TYPES)[number];

/** An annotation as the agent sends and reads it: one flat object, only the fields its type uses */
export interface AgentAnnotation {
  id?: string;
  type: AgentAnnotationType;
  x?: number;
  y?: number;
  width?: number;
  height?: number;
  x1?: number;
  y1?: number;
  x2?: number;
  y2?: number;
  bend?: { x: number; y: number } | null;
  points?: { x: number; y: number }[];
  text?: string;
  mode?: MaskRect["mode"];
  color?: string;
  thickness?: number;
  fontSize?: number;
  bold?: boolean;
  italic?: boolean;
  background?: boolean;
  backgroundColor?: string;
  size?: number;
  number?: number;
  zoom?: number;
  lensX?: number;
  lensY?: number;
}

const RECT = "x, y = top-left corner; width, height";
const ANNOTATION_PROPERTIES: Record<string, unknown> = {
  type: {
    type: "string",
    enum: [...AGENT_ANNOTATION_TYPES],
    description:
      `mask: hides an area (${RECT}; mode). ` +
      "arrow: from (x1, y1) to (x2, y2), the head is at (x2, y2), the thing it points at. " +
      "double_arrow: heads at both (x1, y1) and (x2, y2), for a distance or a range (from here to here). " +
      "line: straight line from (x1, y1) to (x2, y2). " +
      `rect / ellipse: outline (${RECT}). ` +
      `highlight: semi-transparent marker over text (${RECT}). ` +
      `spotlight: darkens everything outside the area (${RECT}). ` +
      "text: a label, x, y = top-left corner of the text. " +
      "step: a numbered round badge centered on x, y (numbered 1, 2, 3… in the order added). " +
      "pen: a freehand line through points. " +
      `magnifier: an enlarged copy of an area (${RECT} of the area).`,
  },
  x: { type: "number" },
  y: { type: "number" },
  width: { type: "number" },
  height: { type: "number" },
  x1: { type: "number" },
  y1: { type: "number" },
  x2: { type: "number" },
  y2: { type: "number" },
  bend: {
    type: ["object", "null"],
    description: "arrow / double_arrow / line: a point the middle of the line passes through, which makes it a curve. null = straight",
    properties: { x: { type: "number" }, y: { type: "number" } },
    required: ["x", "y"],
  },
  points: {
    type: "array",
    description: "pen: the points of the line, at least 2",
    items: { type: "object", properties: { x: { type: "number" }, y: { type: "number" } }, required: ["x", "y"] },
  },
  text: { type: "string", description: "text: the label. May contain line breaks" },
  mode: {
    type: "string",
    enum: ["blur", "mosaic", "fill"],
    description:
      "mask: how the area is hidden. Default: fill, a solid box, the only mode that cannot be undone: use it for anything that must stay secret " +
      "(passwords, tokens, addresses, names). blur and mosaic look softer but can sometimes be reversed: use them only when asked to, or for things like faces",
  },
  color: { type: "string", description: "#rrggbb. Default: the color the user's tool is set to. For mask it is the fill color" },
  thickness: { type: "number", description: "Line thickness: 2 thin, 4 medium, 6 thick, 8 extra thick" },
  fontSize: { type: "number", description: "text: 16 to 64 are the usual sizes" },
  bold: { type: "boolean" },
  italic: { type: "boolean" },
  background: { type: "boolean", description: "text: a rounded box behind the text, for text on a busy picture" },
  backgroundColor: { type: "string", description: "text: #rrggbb of that box" },
  size: { type: "number", description: "step: diameter of the badge. 24 to 64" },
  zoom: { type: "number", description: "magnifier: 1.5, 2 or 3 (1 to 8 accepted)" },
  lensX: { type: "number", description: "magnifier: top-left of the enlarged copy. Default: placed next to the area" },
  lensY: { type: "number" },
};

export interface AgentToolSpec {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
}

export const AGENT_TOOLS: AgentToolSpec[] = [
  {
    name: "view_image",
    description:
      "Look at the image as the user sees it, with the annotations drawn. Returns the picture and its size in image pixels. " +
      "A large image is shown scaled down (the reply says by how much); positions you pass to the other tools are always in image pixels. " +
      "With grid: true, a labelled pixel grid is drawn over the picture (it is not part of the image): use it to read positions precisely. " +
      "With region, only that area is shown, enlarged: use it to look at small things and to check where an annotation landed. " +
      "Areas the user has masked stay hidden.",
    inputSchema: {
      type: "object",
      properties: {
        grid: { type: "boolean", description: "Draw a coordinate grid labelled in image pixels" },
        region: {
          type: "object",
          description: "The area to show, in image pixels. Omit for the whole image",
          properties: { x: { type: "number" }, y: { type: "number" }, width: { type: "number" }, height: { type: "number" } },
          required: ["x", "y", "width", "height"],
        },
      },
    },
  },
  {
    name: "list_annotations",
    description: "List the annotations on the image with their ids, positions and styles, and the image size.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "add_annotations",
    description:
      "Add annotations to the image. All of them are added together (one undo step for the user); if one is invalid, none is added. " +
      "Returns the added annotations with their ids.",
    inputSchema: {
      type: "object",
      properties: {
        annotations: {
          type: "array",
          items: { type: "object", properties: ANNOTATION_PROPERTIES, required: ["type"] },
        },
      },
      required: ["annotations"],
    },
  },
  {
    name: "update_annotations",
    description:
      "Change annotations that exist: move, resize or restyle them. Give the id and only the fields to change (same fields as add_annotations). " +
      "The type cannot be changed, except between rect / ellipse / highlight / spotlight and between arrow / double_arrow / line. " +
      "A mask the user placed (or changed) cannot be changed: it hides something from you on purpose.",
    inputSchema: {
      type: "object",
      properties: {
        changes: {
          type: "array",
          items: {
            type: "object",
            properties: { id: { type: "string" }, ...ANNOTATION_PROPERTIES },
            required: ["id"],
          },
        },
      },
      required: ["changes"],
    },
  },
  {
    name: "remove_annotations",
    description:
      "Remove annotations by id, or all of them with all: true. Masks the user placed (or changed) are never removed: only the user can remove those.",
    inputSchema: {
      type: "object",
      properties: {
        ids: { type: "array", items: { type: "string" } },
        all: { type: "boolean" },
      },
    },
  },
  {
    name: "read_text",
    description:
      "Read the text in the image (OCR). Returns each line with its box in image pixels: use the boxes to mask, highlight or point at text precisely. " +
      "A box fits the letters tightly: make a mask 2 px larger on every side. Text under masks is left out. macOS only.",
    inputSchema: { type: "object", properties: {} },
  },
  {
    name: "crop",
    description: "Crop the image to an area (image pixels). The annotations move with it. After a crop the image size and all positions have changed.",
    inputSchema: {
      type: "object",
      properties: { x: { type: "number" }, y: { type: "number" }, width: { type: "number" }, height: { type: "number" } },
      required: ["x", "y", "width", "height"],
    },
  },
];

/** A problem with what the agent sent. The message goes back to the agent as the tool's error result */
export class AgentToolError extends Error {}

/**
 * Refuses a tool call when the image in the editor is not the one that was open when the user sent the
 * message being answered. Opening an image is not sending it: the agent may see the new one only once
 * the user writes again. `turnImage` is null before any message was sent
 */
export function assertTurnImage(turnImage: number | null, currentImage: number): void {
  if (turnImage === currentImage) return;
  throw new AgentToolError(
    "The user opened another image, or closed the one your task was about. You cannot look at or edit what is open now. " +
      "Stop here, say so, and wait for the user's next message before going on.",
  );
}

/** What building an annotation needs besides the agent's input */
export interface AgentToolContext {
  imageWidth: number;
  imageHeight: number;
  annotationScale: number;
  arrow: ArrowSettings;
  mask: Pick<MaskSettings, "color">;
  shape: ShapeSettings;
  text: TextSettings;
  step: StepSettings;
  magnifier: MagnifierSettings;
  newId(): string;
}

export const MAX_ANNOTATIONS_PER_CALL = 100;
const MAX_PEN_POINTS = 2000;
const MAX_TEXT_LENGTH = 2000;
/** Smallest outline / marker the agent may place (a shape drawn by hand is discarded at about this size) */
const MIN_SHAPE_SIZE = 4;
/** Shortest arrow, line and pen stroke: the editor discards shorter ones drawn by hand */
const MIN_LINE_LENGTH = 5;
/**
 * How far outside the image a coordinate may be, in image long sides. An annotation may stick out
 * (an arrow from the margin, a spotlight to the edge), but one far away is a mistake of scale, and its
 * size would be the size of what the export has to draw
 */
const OUTSIDE_LIMIT = 2;

/**
 * What a mask looks like and where it is, as one string. The page records it for the masks the agent
 * placed: a mask whose signature no longer matches was changed by the user, and is then the user's
 */
export function maskSignature(mask: Pick<MaskRect, "x" | "y" | "width" | "height" | "mode" | "color">): string {
  return [mask.x, mask.y, mask.width, mask.height, mask.mode, mask.color].join("|");
}

/** Whether the agent may change or remove this mask (see maskSignature). Without one, every mask may be */
export type MaskGuard = (mask: MaskRect) => boolean;

/**
 * Which masks are the agent's own: the ones it placed in this conversation that nobody has touched since.
 * Every other mask hides something from the agent, and the agent may neither change nor remove it
 * (and the area is blanked in what it is shown, `hiddenImageRects`).
 *
 * A record holds the state the agent left the mask in and the base image it was on (`base`: a number
 * the page advances whenever the base image is another one — a crop shifts every coordinate, and a
 * mask dragged elsewhere could land on the recorded position by that shift).
 *
 * **Losing a mask is for good.** The page calls `prune` whenever the masks or the base image change:
 * it drops the record of a mask that is gone or differs from its record; from then on it is the
 * user's, also when a later move, crop or undo happens to bring the same numbers back.
 */
export class AgentMaskLedger {
  private records = new Map<string, string>();

  private key(mask: MaskRect, base: number): string {
    return `${base}|${maskSignature(mask)}`;
  }

  /** The agent may change or remove this mask */
  owns(mask: MaskRect, base: number): boolean {
    return this.records.get(mask.id) === this.key(mask, base);
  }

  /** Forget every mask that is no longer as the agent left it */
  prune(masks: readonly MaskRect[], base: number): void {
    const kept = new Map<string, string>();
    for (const mask of masks) {
      if (this.owns(mask, base)) kept.set(mask.id, this.key(mask, base));
    }
    this.records = kept;
  }

  /**
   * The masks with these ids are the agent's, in the state they are in now (it just added or changed them).
   *
   * Except one that lies on a mask the agent does not own: there the agent has not seen what is under
   * it (the area is blanked), so it is not "its own, shown as drawn". If the user later removed their
   * mask because the agent's covers the same place, an owned one would be drawn from the real pixels
   * and could be removed by the agent. Such a mask is the user's from the start
   */
  record(ids: readonly (string | undefined)[], masks: readonly MaskRect[], base: number): void {
    const others = masks.filter((mask) => !ids.includes(mask.id) && !this.owns(mask, base));
    for (const mask of masks) {
      if (!ids.includes(mask.id)) continue;
      const onHidden = others.some(
        (o) =>
          mask.x < o.x + o.width + HIDDEN_MARGIN &&
          mask.x + mask.width > o.x - HIDDEN_MARGIN &&
          mask.y < o.y + o.height + HIDDEN_MARGIN &&
          mask.y + mask.height > o.y - HIDDEN_MARGIN,
      );
      if (onHidden) this.records.delete(mask.id);
      else this.records.set(mask.id, this.key(mask, base));
    }
  }

  /** The ids of the agent's own masks (to record them again after the agent's crop moved them) */
  owned(masks: readonly MaskRect[], base: number): string[] {
    return masks.filter((mask) => this.owns(mask, base)).map((mask) => mask.id);
  }

  /** A new conversation has not seen what the previous one masked */
  clear(): void {
    this.records.clear();
  }
}

type Kind = keyof ProjectAnnotations;
type Built =
  | { kind: "arrows"; value: Arrow }
  | { kind: "strokes"; value: Stroke }
  | { kind: "masks"; value: MaskRect }
  | { kind: "shapes"; value: Shape }
  | { kind: "texts"; value: TextAnnotation }
  | { kind: "steps"; value: Step }
  | { kind: "magnifiers"; value: Magnifier };

const KIND_OF_TYPE: Record<AgentAnnotationType, Kind> = {
  mask: "masks",
  arrow: "arrows",
  double_arrow: "arrows",
  line: "arrows",
  rect: "shapes",
  ellipse: "shapes",
  highlight: "shapes",
  spotlight: "shapes",
  text: "texts",
  step: "steps",
  pen: "strokes",
  magnifier: "magnifiers",
};

const KINDS: Kind[] = ["masks", "shapes", "texts", "arrows", "strokes", "magnifiers", "steps"];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

const HEX_COLOR = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i;
/** Used when neither the agent nor the user's tool setting gives a usable color */
const DEFAULT_COLOR = "#ff0000";

/** Reads the fields of one annotation from the agent, with the name of the item in the messages */
class Fields {
  // Declared as fields, not constructor parameter properties: the tests load this file with
  // `node --experimental-strip-types`, which cannot strip those
  private readonly input: Record<string, unknown>;
  private readonly label: string;
  private readonly imageWidth: number;
  private readonly imageHeight: number;
  /** Far outside the image is a mistake (a wrong scale), not an annotation */
  private readonly limit: number;

  constructor(input: Record<string, unknown>, label: string, imageWidth: number, imageHeight: number) {
    this.input = input;
    this.label = label;
    this.imageWidth = imageWidth;
    this.imageHeight = imageHeight;
    this.limit = Math.max(imageWidth, imageHeight, 1) * OUTSIDE_LIMIT;
  }

  /**
   * The annotation must be at least partly on the image. One that is wholly outside cannot be seen or
   * clicked by the user, who could then only remove it with Undo
   */
  onImage(x0: number, y0: number, x1: number, y1: number): void {
    const left = Math.min(x0, x1);
    const right = Math.max(x0, x1);
    const top = Math.min(y0, y1);
    const bottom = Math.max(y0, y1);
    if (right < 0 || bottom < 0 || left > this.imageWidth || top > this.imageHeight) {
      this.fail(`is outside the image (${this.imageWidth} x ${this.imageHeight})`);
    }
  }

  fail(message: string): never {
    throw new AgentToolError(`${this.label}: ${message}`);
  }

  has(key: string): boolean {
    return this.input[key] !== undefined && this.input[key] !== null;
  }

  number(key: string, fallback?: number): number {
    const value = this.input[key];
    if (value === undefined || value === null) {
      if (fallback !== undefined) return fallback;
      this.fail(`${key} is required`);
    }
    if (typeof value !== "number" || !Number.isFinite(value)) this.fail(`${key} must be a number`);
    return value;
  }

  coordinate(key: string, fallback?: number): number {
    const value = this.number(key, fallback);
    if (Math.abs(value) > this.limit) this.fail(`${key} = ${value} is far outside the image`);
    return value;
  }

  range(key: string, min: number, max: number, fallback: number): number {
    const value = this.number(key, fallback);
    if (value < min || value > max) this.fail(`${key} must be between ${min} and ${max}`);
    return value;
  }

  boolean(key: string, fallback: boolean): boolean {
    const value = this.input[key];
    if (value === undefined || value === null) return fallback;
    if (typeof value !== "boolean") this.fail(`${key} must be true or false`);
    return value;
  }

  /**
   * `#rgb` / `#rrggbb` only: SVG and the canvas disagree on what an invalid color draws.
   * `fallback` is the user's tool setting, which comes from a config file that can be edited by
   * hand: when it is not such a color either, `safe` is used instead of passing it on
   */
  color(key: string, fallback: string, safe = DEFAULT_COLOR): string {
    const value = this.input[key];
    if (value === undefined || value === null) return HEX_COLOR.test(fallback) ? fallback : safe;
    if (typeof value !== "string" || !HEX_COLOR.test(value)) this.fail(`${key} must be a color like #ff0000`);
    return value;
  }

  point(value: unknown, name: string): { x: number; y: number } {
    if (!isRecord(value) || typeof value.x !== "number" || typeof value.y !== "number" || !Number.isFinite(value.x) || !Number.isFinite(value.y)) {
      this.fail(`${name} must be { x, y } with numbers`);
    }
    if (Math.abs(value.x) > this.limit || Math.abs(value.y) > this.limit) this.fail(`${name} is far outside the image`);
    return { x: value.x, y: value.y };
  }

  /** x, y, width, height with a positive size, at least partly on the image */
  rect(minSize: number): { x: number; y: number; width: number; height: number } {
    const rect = { x: this.coordinate("x"), y: this.coordinate("y"), width: this.coordinate("width"), height: this.coordinate("height") };
    if (rect.width < minSize || rect.height < minSize) this.fail(`width and height must be at least ${minSize}`);
    this.onImage(rect.x, rect.y, rect.x + rect.width, rect.y + rect.height);
    return rect;
  }
}

function typeOf(input: Record<string, unknown>, label: string): AgentAnnotationType {
  const type = input.type;
  if (typeof type !== "string" || !(AGENT_ANNOTATION_TYPES as readonly string[]).includes(type)) {
    throw new AgentToolError(`${label}: type must be one of ${AGENT_ANNOTATION_TYPES.join(", ")}`);
  }
  return type as AgentAnnotationType;
}

/**
 * One annotation from the agent's flat form. `base` is the annotation being updated: the styles the
 * agent cannot set (white border, shadow, lens shape, connector) are kept from it; for a new
 * annotation they come from the user's tool settings, like an annotation drawn by hand
 */
export function buildAnnotation(input: unknown, ctx: AgentToolContext, id: string, label: string, base?: Built): Built {
  if (!isRecord(input)) throw new AgentToolError(`${label}: must be an object`);
  const type = typeOf(input, label);
  // The explicit type lets TypeScript treat f.fail() (returns never) as the end of a branch
  const f: Fields = new Fields(input, `${label} (${type})`, ctx.imageWidth, ctx.imageHeight);

  switch (type) {
    case "mask": {
      const rect = f.rect(1);
      // A mask reaching outside the image lets the original show through at the edge (see applyMasks), so it is clamped
      const left = Math.max(0, rect.x);
      const top = Math.max(0, rect.y);
      const width = Math.min(rect.x + rect.width, ctx.imageWidth) - left;
      const height = Math.min(rect.y + rect.height, ctx.imageHeight) - top;
      if (width <= 0 || height <= 0) f.fail("is outside the image");
      // Not the user's mask setting: a mask the agent places without saying how must be one that cannot
      // be reversed (mosaic on small text can be; see redactMaskStyle). The agent asks for blur / mosaic by name
      const mode = input.mode ?? "fill";
      if (mode !== "blur" && mode !== "mosaic" && mode !== "fill") f.fail("mode must be blur, mosaic or fill");
      // The same fallback as the automatic redaction: a setting that is not an opaque color would hide nothing
      return { kind: "masks", value: { id, x: left, y: top, width, height, mode, color: f.color("color", redactMaskStyle(ctx.mask.color).color) } };
    }
    case "arrow":
    case "double_arrow":
    case "line": {
      const from = { x: f.coordinate("x1"), y: f.coordinate("y1") };
      const to = { x: f.coordinate("x2"), y: f.coordinate("y2") };
      if (Math.hypot(to.x - from.x, to.y - from.y) < MIN_LINE_LENGTH) f.fail(`is shorter than ${MIN_LINE_LENGTH} px`);
      f.onImage(from.x, from.y, to.x, to.y);
      const style = base?.kind === "arrows" ? base.value : ctx.arrow;
      // An arrow's head is at its start point (the Skitch style), which is where the agent's (x2, y2) goes
      const ends = type === "arrow" ? { startX: to.x, startY: to.y, endX: from.x, endY: from.y } : { startX: from.x, startY: from.y, endX: to.x, endY: to.y };
      const arrow: Arrow = {
        id,
        ...ends,
        color: f.color("color", style.color),
        thickness: f.range("thickness", 1, 40, style.thickness),
        whiteStroke: style.whiteStroke,
        dropShadow: style.dropShadow,
        head: type === "arrow" ? "start" : type === "double_arrow" ? "both" : "none",
      };
      // Straight = no key at all (arrows are compared as JSON for Undo and the write-back check)
      if (f.has("bend")) arrow.bend = f.point(input.bend, "bend");
      return { kind: "arrows", value: arrow };
    }
    case "rect":
    case "ellipse":
    case "highlight":
    case "spotlight": {
      let rect = f.rect(MIN_SHAPE_SIZE);
      if (type === "highlight") {
        // The export draws a highlighter on a canvas of its own size: keep it to the part on the image
        const left = Math.max(0, rect.x);
        const top = Math.max(0, rect.y);
        rect = { x: left, y: top, width: Math.min(rect.x + rect.width, ctx.imageWidth) - left, height: Math.min(rect.y + rect.height, ctx.imageHeight) - top };
        if (rect.width < MIN_SHAPE_SIZE || rect.height < MIN_SHAPE_SIZE) f.fail(`has less than ${MIN_SHAPE_SIZE} px on the image`);
      }
      const plain = type === "highlight" || type === "spotlight";
      const style = base?.kind === "shapes" ? base.value : ctx.shape;
      const sameType = base?.kind === "shapes" && base.value.type === type;
      return {
        kind: "shapes",
        value: {
          id,
          type,
          ...rect,
          color: f.color("color", sameType ? style.color : type === "highlight" ? ctx.shape.highlightColor : ctx.shape.color, type === "highlight" ? "#ffe600" : DEFAULT_COLOR),
          thickness: f.range("thickness", 1, 40, style.thickness),
          // The highlighter and the spotlight have neither border nor shadow
          whiteStroke: plain ? false : style.whiteStroke,
          dropShadow: plain ? false : style.dropShadow,
        },
      };
    }
    case "text": {
      const text = input.text;
      if (typeof text !== "string" || text.trim() === "") f.fail("text is required");
      if (text.length > MAX_TEXT_LENGTH) f.fail(`text is longer than ${MAX_TEXT_LENGTH} characters`);
      const style = base?.kind === "texts" ? base.value : ctx.text;
      const x = f.coordinate("x");
      const y = f.coordinate("y");
      // The top-left corner, where the text starts
      f.onImage(x, y, x, y);
      return {
        kind: "texts",
        value: {
          id,
          x,
          y,
          text,
          fontSize: f.range("fontSize", 8, 200, style.fontSize),
          color: f.color("color", style.color),
          bold: f.boolean("bold", style.bold),
          italic: f.boolean("italic", style.italic),
          whiteStroke: style.whiteStroke,
          dropShadow: style.dropShadow,
          background: f.boolean("background", style.background),
          backgroundColor: f.color("backgroundColor", style.backgroundColor, "#ffffff"),
        },
      };
    }
    case "step": {
      const style = base?.kind === "steps" ? base.value : ctx.step;
      const x = f.coordinate("x");
      const y = f.coordinate("y");
      // The center of the badge
      f.onImage(x, y, x, y);
      return {
        kind: "steps",
        value: {
          id,
          x,
          y,
          // Numbers follow the order of the list (renumber)
          number: base?.kind === "steps" ? base.value.number : 0,
          color: f.color("color", style.color),
          size: f.range("size", 12, 200, style.size),
          whiteStroke: style.whiteStroke,
          dropShadow: style.dropShadow,
        },
      };
    }
    case "pen": {
      const points = input.points;
      if (!Array.isArray(points) || points.length < 2) f.fail("points must have at least 2 points");
      if (points.length > MAX_PEN_POINTS) f.fail(`points has more than ${MAX_PEN_POINTS} points`);
      const style = base?.kind === "strokes" ? base.value : ctx.arrow;
      const line = points.map((point, index) => f.point(point, `points[${index}]`));
      if (strokeLength(line) < MIN_LINE_LENGTH) f.fail(`is shorter than ${MIN_LINE_LENGTH} px`);
      const xs = line.map((p) => p.x);
      const ys = line.map((p) => p.y);
      f.onImage(Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys));
      return {
        kind: "strokes",
        value: {
          id,
          points: line,
          color: f.color("color", style.color),
          thickness: f.range("thickness", 1, 40, style.thickness),
          whiteStroke: style.whiteStroke,
          dropShadow: style.dropShadow,
        },
      };
    }
    case "magnifier": {
      const source = f.rect(MIN_MAGNIFIER_SOURCE);
      const existing = base?.kind === "magnifiers" ? base.value : null;
      const zoom = f.range("zoom", MIN_MAGNIFIER_ZOOM, MAX_MAGNIFIER_ZOOM, existing?.zoom ?? ctx.magnifier.zoom);
      // The lens follows the source unless the agent places it (or it was placed before and nothing about the source changed)
      const auto = placeLens(source, zoom, ctx.imageWidth, ctx.imageHeight, ctx.annotationScale);
      const lens = { x: f.coordinate("lensX", auto.tx), y: f.coordinate("lensY", auto.ty) };
      f.onImage(lens.x, lens.y, lens.x + source.width * zoom, lens.y + source.height * zoom);
      const frame = existing ?? ctx.shape;
      return {
        kind: "magnifiers",
        value: {
          id,
          sx: source.x,
          sy: source.y,
          sw: source.width,
          sh: source.height,
          tx: lens.x,
          ty: lens.y,
          zoom,
          shape: existing?.shape ?? ctx.magnifier.shape,
          connector: existing?.connector ?? ctx.magnifier.connector,
          color: f.color("color", frame.color),
          thickness: f.range("thickness", 1, 40, frame.thickness),
          whiteStroke: frame.whiteStroke,
          dropShadow: frame.dropShadow,
        },
      };
    }
  }
}

/** An annotation in the agent's flat form (what list_annotations and the results of add / update show) */
export function describeAnnotation(built: Built): AgentAnnotation {
  switch (built.kind) {
    case "masks": {
      const m = built.value;
      return { id: m.id, type: "mask", x: m.x, y: m.y, width: m.width, height: m.height, mode: m.mode, color: m.color };
    }
    case "arrows": {
      const a = built.value;
      // Only the single-headed arrow is turned round: its head (Flashcap's start) is the agent's (x2, y2)
      const arrow = hasArrowHead(a) && !hasEndHead(a);
      return {
        id: a.id,
        type: arrow ? "arrow" : hasEndHead(a) ? "double_arrow" : "line",
        x1: arrow ? a.endX : a.startX,
        y1: arrow ? a.endY : a.startY,
        x2: arrow ? a.startX : a.endX,
        y2: arrow ? a.startY : a.endY,
        ...(a.bend ? { bend: { x: a.bend.x, y: a.bend.y } } : {}),
        color: a.color,
        thickness: a.thickness,
      };
    }
    case "shapes": {
      const s = built.value;
      const plain = s.type === "highlight" || s.type === "spotlight";
      return {
        id: s.id,
        type: s.type,
        x: s.x,
        y: s.y,
        width: s.width,
        height: s.height,
        ...(s.type === "spotlight" ? {} : { color: s.color }),
        ...(plain ? {} : { thickness: s.thickness }),
      };
    }
    case "texts": {
      const t = built.value;
      return {
        id: t.id,
        type: "text",
        x: t.x,
        y: t.y,
        text: t.text,
        fontSize: t.fontSize,
        color: t.color,
        bold: t.bold,
        italic: t.italic,
        background: t.background,
        ...(t.background ? { backgroundColor: t.backgroundColor } : {}),
      };
    }
    case "steps": {
      const s = built.value;
      return { id: s.id, type: "step", x: s.x, y: s.y, number: s.number, color: s.color, size: s.size };
    }
    case "strokes": {
      const s = built.value;
      return { id: s.id, type: "pen", points: s.points.map((p) => ({ x: p.x, y: p.y })), color: s.color, thickness: s.thickness };
    }
    case "magnifiers": {
      const m = built.value;
      return { id: m.id, type: "magnifier", x: m.sx, y: m.sy, width: m.sw, height: m.sh, zoom: m.zoom, lensX: m.tx, lensY: m.ty, color: m.color, thickness: m.thickness };
    }
  }
}

function listOf(state: ProjectAnnotations, kind: Kind): { id: string }[] {
  return state[kind] as { id: string }[];
}

/** Every annotation, in the order they are drawn (bottom first) */
export function listAnnotations(state: ProjectAnnotations): AgentAnnotation[] {
  return KINDS.flatMap((kind) => listOf(state, kind).map((value) => describeAnnotation({ kind, value } as Built)));
}

function withList(state: ProjectAnnotations, kind: Kind, list: { id: string }[]): ProjectAnnotations {
  const next = { ...state, [kind]: list } as ProjectAnnotations;
  if (kind === "steps") next.steps = renumber(next.steps);
  return next;
}

/** The overlays must be able to draw what comes out, whatever the agent sent */
function checked(next: ProjectAnnotations): ProjectAnnotations {
  if (!parseProjectAnnotations(next)) throw new AgentToolError("The annotations are not valid");
  return next;
}

function arrayArg(value: unknown, name: string): unknown[] {
  if (!Array.isArray(value) || value.length === 0) throw new AgentToolError(`${name} must be a list with at least one item`);
  if (value.length > MAX_ANNOTATIONS_PER_CALL) throw new AgentToolError(`${name} has more than ${MAX_ANNOTATIONS_PER_CALL} items`);
  return value;
}

export interface AgentEdit {
  next: ProjectAnnotations;
  /** The annotations the call added or changed, as they are now */
  changed: AgentAnnotation[];
}

/** add_annotations. Throws AgentToolError, with nothing added, when an item is invalid */
export function addAnnotations(state: ProjectAnnotations, input: unknown, ctx: AgentToolContext): AgentEdit {
  const items = arrayArg(input, "annotations");
  let next = state;
  const ids: { kind: Kind; id: string }[] = [];
  items.forEach((item, index) => {
    const built = buildAnnotation(item, ctx, ctx.newId(), `annotations[${index}]`);
    next = withList(next, built.kind, [...listOf(next, built.kind), built.value]);
    ids.push({ kind: built.kind, id: built.value.id });
  });
  next = checked(next);
  return { next, changed: describeByIds(next, ids) };
}

function describeByIds(state: ProjectAnnotations, ids: { kind: Kind; id: string }[]): AgentAnnotation[] {
  return ids.flatMap(({ kind, id }) => {
    const value = listOf(state, kind).find((item) => item.id === id);
    return value ? [describeAnnotation({ kind, value } as Built)] : [];
  });
}

function findById(state: ProjectAnnotations, id: string): Built | null {
  for (const kind of KINDS) {
    const value = listOf(state, kind).find((item) => item.id === id);
    if (value) return { kind, value } as Built;
  }
  return null;
}

/** update_annotations. Throws AgentToolError, with nothing changed, when a change is invalid */
export function updateAnnotations(state: ProjectAnnotations, input: unknown, ctx: AgentToolContext, mayEditMask?: MaskGuard): AgentEdit {
  const changes = arrayArg(input, "changes");
  let next = state;
  const ids: { kind: Kind; id: string }[] = [];
  // Asked about the mask as it was before this call (a second change to the same mask in one call is still the agent's)
  const editable = new Set(state.masks.filter((mask) => !mayEditMask || mayEditMask(mask)).map((mask) => mask.id));
  changes.forEach((change, index) => {
    const label = `changes[${index}]`;
    if (!isRecord(change) || typeof change.id !== "string") throw new AgentToolError(`${label}: id is required`);
    const found = findById(next, change.id);
    if (!found) throw new AgentToolError(`${label}: there is no annotation with the id ${change.id}`);
    if (found.kind === "masks" && !editable.has(change.id)) {
      throw new AgentToolError(`${label}: the mask ${change.id} was placed or changed by the user. It hides something on purpose, and only the user can change it`);
    }
    const current = describeAnnotation(found) as unknown as Record<string, unknown>;
    const merged: Record<string, unknown> = { ...current, ...change };
    // A magnifier's lens follows its source again when the source or the zoom changes and the lens is not given
    if (found.kind === "magnifiers" && ["x", "y", "width", "height", "zoom"].some((key) => key in change)) {
      if (!("lensX" in change)) delete merged.lensX;
      if (!("lensY" in change)) delete merged.lensY;
    }
    const built = buildAnnotation(merged, ctx, change.id, label, found);
    if (built.kind !== found.kind) throw new AgentToolError(`${label}: a ${current.type} cannot become a ${String(merged.type)}`);
    next = withList(next, built.kind, listOf(next, built.kind).map((item) => (item.id === change.id ? built.value : item)));
    if (!ids.some((entry) => entry.id === change.id)) ids.push({ kind: built.kind, id: change.id });
  });
  next = checked(next);
  return { next, changed: describeByIds(next, ids) };
}

export interface AgentRemoval {
  next: ProjectAnnotations;
  removed: number;
  /** With `all`: masks left in place because they are the user's */
  kept: string[];
}

/**
 * remove_annotations: `{ ids }` or `{ all: true }`. Like the other edits, a call with something wrong
 * in it removes nothing: an id that is not a string, matches nothing, or names a mask of the user's
 * (`mayEditMask`). `all` removes everything the agent may remove and leaves the user's masks
 */
export function removeAnnotations(state: ProjectAnnotations, input: unknown, mayEditMask?: MaskGuard): AgentRemoval {
  const args = isRecord(input) ? input : {};
  const all = args.all === true;
  const ids = args.ids === undefined || args.ids === null ? [] : args.ids;
  if (!Array.isArray(ids) || !ids.every((id): id is string => typeof id === "string" && id !== "")) {
    throw new AgentToolError("ids must be a list of annotation ids");
  }
  if (!all && ids.length === 0) throw new AgentToolError("Give ids, or all: true");
  const protectedMask = (kind: Kind, item: { id: string }) => kind === "masks" && mayEditMask !== undefined && !mayEditMask(item as MaskRect);
  if (!all) {
    for (const id of ids) {
      const found = findById(state, id);
      if (!found) throw new AgentToolError(`There is no annotation with the id ${id}. Nothing was removed`);
      if (protectedMask(found.kind, found.value)) {
        throw new AgentToolError(`The mask ${id} was placed or changed by the user. It hides something on purpose, and only the user can remove it. Nothing was removed`);
      }
    }
  }
  const wanted = new Set(ids);
  const kept: string[] = [];
  let next = state;
  let removed = 0;
  for (const kind of KINDS) {
    const list = listOf(next, kind);
    const remaining = list.filter((item) => {
      if (!all && !wanted.has(item.id)) return true;
      if (protectedMask(kind, item)) {
        kept.push(item.id);
        return true;
      }
      return false;
    });
    if (remaining.length === list.length) continue;
    removed += list.length - remaining.length;
    next = withList(next, kind, remaining);
  }
  return { next, removed, kept };
}

// --- view_image ---

/** Long side of the picture sent to the agent. Larger pictures cost more and are scaled down by the model's API anyway */
export const VIEW_MAX_SIDE = 1568;
/** A region is enlarged at most this much (a 20 px icon does not become a 1568 px blur) */
const VIEW_MAX_ZOOM = 4;

export interface ViewPlan {
  /** The part of the image that is shown, in image px (integers, inside the image) */
  sx: number;
  sy: number;
  sw: number;
  sh: number;
  /** The size of the picture sent */
  width: number;
  height: number;
  /** Picture px per image px */
  scale: number;
  whole: boolean;
}

export function planView(imageWidth: number, imageHeight: number, region: unknown, maxSide = VIEW_MAX_SIDE): ViewPlan {
  let sx = 0;
  let sy = 0;
  let sw = imageWidth;
  let sh = imageHeight;
  const whole = region === undefined || region === null;
  if (!whole) {
    if (!isRecord(region)) throw new AgentToolError("region must be { x, y, width, height }");
    const values = ["x", "y", "width", "height"].map((key) => region[key]);
    if (!values.every((v): v is number => typeof v === "number" && Number.isFinite(v))) {
      throw new AgentToolError("region must be { x, y, width, height } with numbers");
    }
    const [x, y, width, height] = values;
    // Before rounding outward: an empty area would otherwise become one pixel wide
    if (!(width > 0) || !(height > 0)) throw new AgentToolError("region must have a width and a height above 0");
    sx = Math.max(0, Math.floor(x));
    sy = Math.max(0, Math.floor(y));
    sw = Math.min(imageWidth, Math.ceil(x + width)) - sx;
    sh = Math.min(imageHeight, Math.ceil(y + height)) - sy;
    if (sw < 1 || sh < 1) throw new AgentToolError(`region is outside the image (${imageWidth} x ${imageHeight})`);
  }
  // The whole image is never enlarged; a region is, so that small things can be read
  const scale = Math.min(whole ? 1 : VIEW_MAX_ZOOM, maxSide / Math.max(sw, sh));
  return { sx, sy, sw, sh, width: Math.max(1, Math.round(sw * scale)), height: Math.max(1, Math.round(sh * scale)), scale, whole };
}

/** Grid spacing in image px: a round number that gives about 6 to 14 lines along `span` */
export function gridStep(span: number): number {
  const rough = span / 10;
  const magnitude = 10 ** Math.floor(Math.log10(Math.max(rough, 1)));
  const candidates = [1, 2, 5, 10].map((factor) => factor * magnitude);
  return candidates.find((step) => span / step <= 14) ?? candidates[candidates.length - 1];
}

export interface GridLine {
  /** Position in the picture (px) */
  at: number;
  /** The image coordinate the line stands for */
  label: number;
}

/** The lines of a view's grid: multiples of the step that fall inside the shown area */
export function gridLines(plan: ViewPlan): { step: number; x: GridLine[]; y: GridLine[] } {
  const step = gridStep(Math.max(plan.sw, plan.sh));
  const axis = (start: number, size: number): GridLine[] => {
    const lines: GridLine[] = [];
    for (let value = Math.ceil(start / step) * step; value <= start + size; value += step) {
      lines.push({ at: (value - start) * plan.scale, label: value });
    }
    return lines;
  };
  return { step, x: axis(plan.sx, plan.sw), y: axis(plan.sy, plan.sh) };
}

export interface ViewRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Image pixels hidden around a mask as well: masks are painted rounded (up to a pixel past the stored rect) */
const HIDDEN_MARGIN = 2;

/**
 * The areas that are blanked for the agent, in image px: the masks the agent may not edit (the
 * user's), each a little wider (`HIDDEN_MARGIN`).
 *
 * The promise is that what the user masked is not sent. The composite the user exports does not keep
 * it: a blur or a mosaic still carries a color and a shape, a magnifier's lens shows the masked area
 * enlarged, a highlighter is drawn differently over a dark and a light area, and a blur the agent
 * itself puts next to a user's mask mixes what is under that mask into the pixels beside it.
 *
 * So the picture for the agent is not the user's composite with boxes on top. These areas are
 * painted over **in the base image first** (`blankedBase` in agentView.ts), and the composite is
 * drawn from that base: whatever is drawn afterwards — masks of any owner, lenses, highlighters —
 * can only mix or measure the blank. `read_text` runs on the same blanked base. The same boxes are
 * painted once more on the finished picture, so that the areas look the same whatever the mask's mode.
 *
 * Masks the agent placed itself are not blanked: it saw what is under them when it placed them, and
 * has to check how they look.
 */
export function hiddenImageRects(masks: readonly MaskRect[], mayEditMask?: MaskGuard): ViewRect[] {
  return masks
    .filter((mask) => mayEditMask !== undefined && !mayEditMask(mask))
    .map((m) => {
      const left = Math.floor(m.x - HIDDEN_MARGIN);
      const top = Math.floor(m.y - HIDDEN_MARGIN);
      return { x: left, y: top, width: Math.ceil(m.x + m.width + HIDDEN_MARGIN) - left, height: Math.ceil(m.y + m.height + HIDDEN_MARGIN) - top };
    });
}

/** How many of the hidden areas a view shows (the caption explains the gray boxes only when there is one) */
export function hiddenInView(plan: ViewPlan, rects: readonly ViewRect[]): number {
  return rects.filter(
    (r) => r.x < plan.sx + plan.sw && r.x + r.width > plan.sx && r.y < plan.sy + plan.sh && r.y + r.height > plan.sy,
  ).length;
}

/** The text that goes with the picture: what it shows and how its pixels relate to image pixels */
export function viewCaption(plan: ViewPlan, imageWidth: number, imageHeight: number, grid: boolean, annotationCount: number, hiddenAreas = 0): string {
  const percent = Math.round(plan.scale * 1000) / 10;
  const lines = [`The image is ${imageWidth} x ${imageHeight} px and has ${annotationCount} annotation${annotationCount === 1 ? "" : "s"}.`];
  if (plan.whole) {
    lines.push(
      plan.scale === 1
        ? "The picture shows the whole image at its full size: a position in the picture is the position in image pixels."
        : `The picture shows the whole image scaled to ${percent}% (${plan.width} x ${plan.height}). Positions for the tools are in image pixels: divide a position measured in the picture by ${trim(plan.scale)}.`,
    );
  } else {
    lines.push(
      `The picture shows the area x ${plan.sx} to ${plan.sx + plan.sw}, y ${plan.sy} to ${plan.sy + plan.sh} of the image, at ${percent}%. ` +
        `Image position = (${plan.sx}, ${plan.sy}) + position in the picture / ${trim(plan.scale)}.`,
    );
  }
  if (grid) lines.push("The grid lines and their numbers are image pixel coordinates. They are drawn for you and are not part of the image.");
  if (hiddenAreas > 0) {
    lines.push("The plain gray boxes are areas the user has masked. What is in them is not shown to you; do not try to uncover it.");
  }
  return lines.join("\n");
}

function trim(value: number): string {
  return String(Math.round(value * 10000) / 10000);
}

// --- read_text ---

export interface AgentTextLine {
  text: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * OCR lines for the agent. A line that a mask touches is left out, whoever placed the mask, so that
 * asking the agent to read the image does not undo a mask. (OCR for the agent already runs on the
 * base with the user's masks blanked, `hiddenImageRects`; this also covers the agent's own masks.)
 *
 * The overlap is tested on the boxes as OCR gave them, one pixel wider on every side — not on the
 * rounded boxes that are returned (rounding 39.6 to 40 would move a line out from under a mask that
 * ends at 40). A line whose box is not made of finite numbers is left out too: it cannot be tested
 */
export function visibleTextLines(lines: readonly OcrLine[], masks: readonly Pick<MaskRect, "x" | "y" | "width" | "height">[]): AgentTextLine[] {
  const visible: AgentTextLine[] = [];
  for (const line of lines) {
    const box = line.box;
    if (!Array.isArray(box) || box.length !== 4 || !box.every((v) => typeof v === "number" && Number.isFinite(v))) continue;
    const [x, y, width, height] = box;
    const touched = masks.some(
      (m) => x - 1 < m.x + m.width && x + width + 1 > m.x && y - 1 < m.y + m.height && y + height + 1 > m.y,
    );
    if (touched) continue;
    const left = Math.floor(x);
    const top = Math.floor(y);
    visible.push({ text: line.text, x: left, y: top, width: Math.ceil(x + width) - left, height: Math.ceil(y + height) - top });
  }
  return visible;
}

// --- crop ---

/** The crop rectangle from the agent, rounded and kept inside the image. Null when it is the whole image */
export function cropArea(input: unknown, imageWidth: number, imageHeight: number): { x: number; y: number; width: number; height: number } | null {
  const area = isRecord(input) ? [input.x, input.y, input.width, input.height] : [];
  if (area.length !== 4 || !area.every((v) => typeof v === "number" && Number.isFinite(v))) {
    throw new AgentToolError("crop needs x, y, width and height as numbers");
  }
  const [x, y, width, height] = area;
  const plan = planView(imageWidth, imageHeight, { x, y, width, height });
  if (plan.sx === 0 && plan.sy === 0 && plan.sw === imageWidth && plan.sh === imageHeight) return null;
  return { x: plan.sx, y: plan.sy, width: plan.sw, height: plan.sh };
}

// --- what every message tells the agent ---

/**
 * Put in front of the user's message (not shown in the chat): the state of the editor right now.
 * The agent cannot see the editor, and the image may have been replaced or edited by hand since its last turn
 */
export function chatPrompt(text: string, editor: { width: number; height: number; annotations: number } | null): string {
  const state = editor
    ? `The image open in Flashcap is ${editor.width} x ${editor.height} px and has ${editor.annotations} annotation${editor.annotations === 1 ? "" : "s"}. ` +
      `Use the ${AGENT_TOOLS_NAME} tools to look at it (view_image) and to annotate it. The user may have changed it since your last turn.`
    : "No image is open in Flashcap right now.";
  return `<flashcap-context>\n${state}\n</flashcap-context>\n\n${text}`;
}
