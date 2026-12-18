// The picture view_image sends to the chat agent: the composite (with what the user masked blanked),
// cut to the planned area, scaled, optionally with a coordinate grid. The planning (sizes, grid positions) is
// pure and lives in agentTools.ts; this is the canvas half.
import { gridLines, type ViewPlan, type ViewRect } from "./agentTools.ts";

const JPEG_QUALITY = 0.85;
const LABEL_FONT = "600 11px -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif";

function drawLabel(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, maxX: number, maxY: number) {
  const width = ctx.measureText(text).width + 6;
  const height = 14;
  const left = Math.max(0, Math.min(x, maxX - width));
  const top = Math.max(0, Math.min(y, maxY - height));
  ctx.fillStyle = "rgba(0, 40, 160, 0.9)";
  ctx.fillRect(left, top, width, height);
  ctx.fillStyle = "#ffffff";
  ctx.fillText(text, left + 3, top + 11);
}

function drawGrid(ctx: CanvasRenderingContext2D, plan: ViewPlan) {
  const { x, y } = gridLines(plan);
  // A light line under a dark one, so that the grid shows on both dark and light pictures
  const stroke = (style: string, width: number) => {
    ctx.strokeStyle = style;
    ctx.lineWidth = width;
    ctx.beginPath();
    for (const line of x) {
      const at = Math.min(Math.round(line.at) + 0.5, plan.width - 0.5);
      ctx.moveTo(at, 0);
      ctx.lineTo(at, plan.height);
    }
    for (const line of y) {
      const at = Math.min(Math.round(line.at) + 0.5, plan.height - 0.5);
      ctx.moveTo(0, at);
      ctx.lineTo(plan.width, at);
    }
    ctx.stroke();
  };
  stroke("rgba(255, 255, 255, 0.45)", 3);
  stroke("rgba(0, 60, 220, 0.85)", 1);
  ctx.font = LABEL_FONT;
  ctx.textBaseline = "alphabetic";
  for (const line of x) drawLabel(ctx, String(line.label), line.at + 2, 0, plan.width, plan.height);
  // The first row's label would sit on the column labels
  for (const line of y) if (line.at > 14) drawLabel(ctx, String(line.label), 0, line.at + 2, plan.width, plan.height);
}

/** What is painted over the areas the agent must not see (`hiddenImageRects`): opaque, so nothing of the picture is left */
const HIDDEN_FILL = "#808080";

/**
 * The base image with the hidden areas painted over, as a data URL. The agent's picture is composed
 * from this instead of the real base (see `hiddenImageRects` for why the boxes go in first), and OCR
 * for the agent reads it. Full size, PNG: the composite is drawn on top of it pixel for pixel
 */
export async function blankedBase(baseBase64: string, hidden: readonly ViewRect[]): Promise<string> {
  const bytes = Uint8Array.from(atob(baseBase64), (c) => c.charCodeAt(0));
  const bitmap = await createImageBitmap(new Blob([bytes as BlobPart], { type: "image/png" }));
  try {
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const ctx = canvas.getContext("2d")!;
    ctx.drawImage(bitmap, 0, 0);
    ctx.fillStyle = HIDDEN_FILL;
    for (const rect of hidden) ctx.fillRect(rect.x, rect.y, rect.width, rect.height);
    return canvas.toDataURL("image/png");
  } finally {
    bitmap.close();
  }
}

/**
 * JPEG (base64, no data: prefix) of the planned view of `png`, the full-size composite (drawn from
 * `blankedBase` when there are hidden areas). `hidden` (image px) is painted once more on the full-size
 * picture, **before** it is scaled: the areas then look the same whatever the mask's mode, and a box
 * painted after scaling would leave a rim of smoothed color from under it
 */
export async function renderAgentView(png: Uint8Array, plan: ViewPlan, grid: boolean, hidden: readonly ViewRect[]): Promise<string> {
  const bitmap = await createImageBitmap(new Blob([png as BlobPart], { type: "image/png" }));
  try {
    const canvas = document.createElement("canvas");
    canvas.width = plan.width;
    canvas.height = plan.height;
    const ctx = canvas.getContext("2d")!;
    // JPEG has no transparency: a transparent area would come out black
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, plan.width, plan.height);
    ctx.imageSmoothingQuality = "high";
    let source: CanvasImageSource = bitmap;
    if (hidden.length > 0) {
      const full = document.createElement("canvas");
      full.width = bitmap.width;
      full.height = bitmap.height;
      const fullCtx = full.getContext("2d")!;
      fullCtx.drawImage(bitmap, 0, 0);
      fullCtx.fillStyle = HIDDEN_FILL;
      for (const rect of hidden) fullCtx.fillRect(rect.x, rect.y, rect.width, rect.height);
      source = full;
    }
    ctx.drawImage(source, plan.sx, plan.sy, plan.sw, plan.sh, 0, 0, plan.width, plan.height);
    if (grid) drawGrid(ctx, plan);
    const dataUrl = canvas.toDataURL("image/jpeg", JPEG_QUALITY);
    return dataUrl.slice(dataUrl.indexOf(",") + 1);
  } finally {
    bitmap.close();
  }
}
