/**
 * One detected line.
 *
 * Coordinates are natural-resolution pixel values meaning "**between** pixels i-1 and i", so they can be used
 * directly for any of a CropRect's x / x+width / y / y+height (all of which are "boundary coordinates",
 * not "pixel coordinates").
 *
 * **One line has two boundaries, start and end.** A 1px border line makes two boundaries (left and right),
 * and both "crop including the border" and "crop excluding it" are legitimate intents, so both are snap targets.
 * A transition band blurred by anti-aliasing also collapses into one line, leaving only its two ends. For a simple step
 * (white→gray switching at one place), start === end.
 */
export interface EdgeSnapRun {
  start: number;
  end: number;
  /** Average channel difference per pixel across the boundary (0-255). Used to keep the stronger one when thinning */
  strength: number;
}

export interface EdgeSnapLines {
  xs: EdgeSnapRun[];
  ys: EdgeSnapRun[];
}

/** Upper limit on rows / columns scanned. Larger images are read with thinning */
const MAX_SCAN_LINES = 1024;

/** Average channel difference per pixel across the boundary (0-255) required to accept a candidate */
const MIN_EDGE_STRENGTH = 10;

/**
 * How many times the neighborhood average a line must be to count as a "line".
 *
 * With only an absolute threshold, images that differ wherever you cut, such as photos and textures, would make
 * nearly every column a candidate, making the snap target effectively random and fine positioning impossible.
 * UI border lines stand out from their surroundings, so this ratio separates them from photos.
 */
const PROMINENCE_RATIO = 1.5;

/** Radius for the neighborhood average */
const PROMINENCE_RADIUS = 12;

/** Boundaries this close together are treated as one line (an anti-aliasing transition band) */
const LINE_GAP = 2;

/**
 * Upper limit on the number of lines returned from one image.
 *
 * This is **a cap on memory and computation, not a guard against over-snapping**.
 * A limit in image px does not know the display scale, so it cannot control "how many px apart on screen"
 * while zoomed out. The thinning that prevents unusable snapping is done by snapPositions
 * taking the display scale into account.
 */
const LINES_PER_PIXEL = 1 / 40;
const MIN_LINES = 24;

/**
 * Detects vertical / horizontal line candidates from the image.
 *
 * Projection profile: the strength of column i is defined as "the pixel difference between columns i-1 and i summed over all rows".
 * Screenshots are dominated by long straight boundaries, so this works well enough.
 * If the canvas cannot be read (getImageData fails), returns null and the caller
 * works without snapping.
 */
export function detectEdgeSnapLines(img: HTMLImageElement): EdgeSnapLines | null {
  const w = img.naturalWidth;
  const h = img.naturalHeight;
  if (w < 2 || h < 2) return { xs: [], ys: [] };

  // **Do not read it downscaled.** Snap target coordinates need 1px precision at natural resolution, so
  // positions derived from downscaled pixels would not put the frame on the line. This takes a buffer for every pixel,
  // but that is the same scale as what renderComposite() / applyCrop() do on every save or copy,
  // and this runs only once per image
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  ctx.drawImage(img, 0, 0);

  try {
    return snapLinesFromPixels(ctx.getImageData(0, 0, w, h).data, w, h);
  } catch {
    return null;
  } finally {
    // Release the backing store (tens of MB) right after reading instead of leaving it for GC
    canvas.width = 0;
    canvas.height = 0;
  }
}

/**
 * Finds candidate lines from RGBA pixels (the body of detectEdgeSnapLines).
 * It is separated from the DOM so that synthetic images can be built and verified directly.
 */
export function snapLinesFromPixels(
  data: Uint8ClampedArray | Uint8Array,
  w: number,
  h: number
): EdgeSnapLines {
  if (w < 2 || h < 2) return { xs: [], ys: [] };

  const strideY = Math.max(1, Math.ceil(h / MAX_SCAN_LINES));
  const strideX = Math.max(1, Math.ceil(w / MAX_SCAN_LINES));

  // Vertical lines: scan only the thinned rows from left to right (contiguous access per row)
  const colScore = new Float64Array(w);
  let sampledRows = 0;
  for (let y = 0; y < h; y += strideY) {
    const base = y * w * 4;
    let pr = data[base];
    let pg = data[base + 1];
    let pb = data[base + 2];
    let pa = data[base + 3];
    for (let x = 1; x < w; x++) {
      const i = base + x * 4;
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      const a = data[i + 3];
      colScore[x] +=
        Math.abs(r - pr) + Math.abs(g - pg) + Math.abs(b - pb) + Math.abs(a - pa);
      pr = r;
      pg = g;
      pb = b;
      pa = a;
    }
    sampledRows++;
  }

  // Horizontal lines: y precision cannot be reduced, so every row is examined, but columns are thinned
  const rowScore = new Float64Array(h);
  let sampledCols = 0;
  for (let x = 0; x < w; x += strideX) sampledCols++;
  for (let y = 1; y < h; y++) {
    const base = y * w * 4;
    const prev = (y - 1) * w * 4;
    let sum = 0;
    for (let x = 0; x < w; x += strideX) {
      const i = base + x * 4;
      const j = prev + x * 4;
      sum +=
        Math.abs(data[i] - data[j]) +
        Math.abs(data[i + 1] - data[j + 1]) +
        Math.abs(data[i + 2] - data[j + 2]) +
        Math.abs(data[i + 3] - data[j + 3]);
    }
    rowScore[y] = sum;
  }

  return {
    xs: pickLines(colScore, w, sampledRows),
    ys: pickLines(rowScore, h, sampledCols),
  };
}

/**
 * Picks lines from the accumulated scores.
 *
 * score[i] is the accumulated value "between i-1 and i"; score[0] is not a boundary and is not used.
 * The image edges (0 and size) are not included here — they are not detected lines, and including them
 * in thinning would crush real lines near the edges. snapPositions adds the edges.
 */
function pickLines(score: Float64Array, size: number, samples: number): EdgeSnapRun[] {
  if (samples <= 0 || size < 2) return [];

  // **Divide the sum of the 4 channels by 3.** For opaque images (screenshots = the main use) the
  // alpha difference is always 0, so as long as we divide by 3 the score is exactly the same as before.
  // Dividing by 4 would lower the main use's scores uniformly by 25% and change what the threshold means.
  // Boundaries that differ only in alpha (an opaque shape on a transparent background) become visible only with this
  const norm = samples * 3;
  const strength = new Float64Array(size);
  for (let i = 1; i < size; i++) strength[i] = score[i] / norm;

  // Subtract the neighborhood average using a prefix sum
  const prefix = new Float64Array(size + 1);
  for (let i = 0; i < size; i++) prefix[i + 1] = prefix[i] + strength[i];

  // Merge nearby boundaries into one line (EdgeSnapRun). See the type's description for how the two ends are handled
  const runs: EdgeSnapRun[] = [];
  for (let i = 1; i < size; i++) {
    const v = strength[i];
    if (v < MIN_EDGE_STRENGTH) continue;
    const lo = Math.max(0, i - PROMINENCE_RADIUS);
    const hi = Math.min(size, i + PROMINENCE_RADIUS + 1);
    const localMean = (prefix[hi] - prefix[lo]) / (hi - lo);
    if (v < PROMINENCE_RATIO * localMean) continue;

    const last = runs[runs.length - 1];
    if (last && i - last.end <= LINE_GAP) {
      last.end = i;
      last.strength = Math.max(last.strength, v);
    } else {
      runs.push({ start: i, end: i, strength: v });
    }
  }

  // When there are too many, take the strongest lines first
  const limit = Math.max(MIN_LINES, Math.round(size * LINES_PER_PIXEL));
  if (runs.length > limit) {
    runs.sort((a, b) => b.strength - a.strength);
    runs.length = limit;
    runs.sort((a, b) => a.start - b.start);
  }
  return runs;
}

/** Gap between two lines (0 if they overlap) */
function runDistance(a: EdgeSnapRun, b: EdgeSnapRun): number {
  return Math.max(b.start - a.end, a.start - b.end, 0);
}

/**
 * The minimum gap between kept lines, as a multiple of the snap tolerance.
 *
 * One line absorbs tolerance on each side, i.e. a width of 2×tolerance. With a gap of exactly
 * 2×, the absorbing ranges chain without gaps and **frame edges can no longer be placed anywhere but on a line**.
 * With 3×, a free zone of tolerance remains between lines (1/3 of the positions where an edge can be placed).
 * Widening it further drops too many real lines in tightly spaced UIs (rows of icons, etc.).
 */
const MIN_SPACING_RATIO = 3;

/**
 * Converts lines into a list of snap target coordinates. Of lines too close together, only the stronger is kept.
 *
 * **Thinning is needed because the tolerance is in screen px.** The tolerance grows in image px in inverse
 * proportion to the display scale (zooming out a Retina screenshot turns 6 screen px into
 * 25 image px or more), so a line count limit in image px at detection time cannot prevent "candidates too crowded
 * as seen on screen". So thinning is kept separate from the cached detection results and
 * redone **every time the display scale changes**.
 *
 * **Thinning is between lines; the two ends of one line are not separated.** The two ends are only 1–3px apart,
 * so they would always be judged "too crowded", but they are exactly the two choices we want to offer.
 *
 * The image edges (0 and imageSize) are always included. They are not detected lines, so they do not
 * take part in thinning either (so as not to crush real lines near the edges).
 *
 * Passing 0 for tolerance disables thinning (for tests that want to see the detection results as is).
 */
export function snapPositions(
  runs: EdgeSnapRun[] | undefined,
  imageSize: number,
  tolerance: number
): number[] {
  const positions = [0, imageSize];
  if (runs && runs.length > 0) {
    const minSpacing = tolerance * MIN_SPACING_RATIO;
    const kept: EdgeSnapRun[] = [];
    // Discard lines pointing outside the image. Detection never produces them, but if the caller passes lines taken from
    // an image of a different size (e.g. for an instant right after the image is replaced), the frame would jump outside the image
    const inside = runs.filter((run) => run.start >= 0 && run.end <= imageSize);
    // Taking them strongest first means the one that survives thinning is "the clearest line in that area"
    for (const run of [...inside].sort((a, b) => b.strength - a.strength)) {
      if (kept.some((k) => runDistance(k, run) < minSpacing)) continue;
      kept.push(run);
    }
    for (const run of kept) {
      positions.push(run.start);
      if (run.end !== run.start) positions.push(run.end);
    }
  }
  positions.sort((a, b) => a - b);
  return positions.filter((v, i) => i === 0 || v !== positions[i - 1]);
}

/**
 * Returns the snap target nearest to value. null if none is within the tolerance.
 * On a tie the smaller coordinate is taken (if nearest were not uniquely determined,
 * the snap target would flicker even while the drag is held still at the same position).
 */
export function snapToLine(
  value: number,
  positions: number[] | undefined,
  tolerance: number
): number | null {
  if (!positions || positions.length === 0) return null;
  let best: number | null = null;
  let bestDistance = Infinity;
  for (const position of positions) {
    const d = Math.abs(position - value);
    if (d <= tolerance && d < bestDistance) {
      bestDistance = d;
      best = position;
    }
  }
  return best;
}
