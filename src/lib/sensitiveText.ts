/**
 * From OCR results, picks the lines containing strings that should be hidden (emails / IPs / API keys and tokens / credit card numbers)
 * (CYBERNEURA-DEV-1210, "Redact sensitive text"). A pure function; the check looks only at the line's text.
 * Placing masks on the boxes of detected lines is done by `+page.svelte` (`redactSensitiveText`).
 *
 * False positives can be removed with Delete and misses can be masked by hand, so this leans toward "catching what might be overlooked"
 * while staying narrow enough not to hide ordinary words and numbers.
 */

/** One line of `ocr.swift --json` (same shape as OcrLine in src-tauri/src/ocr_lines.rs) */
export interface OcrLine {
  text: string;
  /** [x, y, w, h] in the image's natural-resolution pixels, origin at top-left */
  box: [number, number, number, number];
}

export type SensitiveKind = "email" | "ip" | "token" | "jwt" | "secret" | "card";

// Upper limit on the number of characters used to check one line. OCR lines are short, but this runs on the UI thread, so
// the amount of work must not grow with the input length (anything beyond is ignored)
const MAX_LINE_CHARS = 2000;
// Emails are checked per whitespace-separated token with an anchored regex (applying `[^\s@]+@` to the whole line
// would, on a long line without @, scan to the end from every start position and take quadratic time)
const EMAIL_TOKEN = /^[^@]+@[^@.]+(?:\.[^@.]+)*\.[a-z]{2,}$/i;
// Afterwards, only "a digit" or "a . followed by a digit" (= a fifth octet) is rejected. A sentence-ending period is allowed
const IPV4 = /(?<![\d.])(?:25[0-5]|2[0-4]\d|1?\d?\d)(?:\.(?:25[0-5]|2[0-4]\d|1?\d?\d)){3}(?!\d|\.\d)/;
// Common key prefixes (OpenAI / GitHub / Slack / AWS). The prefix is followed by alphanumerics, _ and -
const TOKEN_PREFIX = /(?:^|[^A-Za-z0-9])(?:sk-|ghp_|gho_|xox[abp]-|AKIA)[A-Za-z0-9_-]{8,}/;
// JWT-like: three base64url parts joined by . (each part 20 characters or more)
const JWT = /(?:^|[^A-Za-z0-9_-])[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,}\.[A-Za-z0-9_-]{20,}/;
// A run of 16 or more alphanumerics only (no whitespace). Limited to runs containing both digits and letters so that
// ordinary long words (internationalization) and digit-only IDs are not caught
const LONG_ALNUM = /(?:^|[^A-Za-z0-9])(?=[A-Za-z0-9]{16,}(?![A-Za-z0-9]))(?=[A-Za-z0-9]*\d)(?=[A-Za-z0-9]*[A-Za-z])[A-Za-z0-9]{16,}/;
// Credit-card-like: 13–19 digits (space / hyphen separators allowed). The digit groups are split at each separator,
// and combinations of consecutive groups totalling 13–19 digits are checked with Luhn
// (so the leading `1` in `Order 1 4242 4242 4242 4242` does not drag 17 digits into one candidate)
const CARD_MIN_DIGITS = 13;
const CARD_MAX_DIGITS = 19;

/** Luhn check (the check digit at the end of a card number) */
export function luhnValid(digits: string): boolean {
  if (!/^\d{13,19}$/.test(digits)) return false;
  let sum = 0;
  let double = false;
  for (let i = digits.length - 1; i >= 0; i--) {
    let d = digits.charCodeAt(i) - 48;
    if (double) {
      d *= 2;
      if (d > 9) d -= 9;
    }
    sum += d;
    double = !double;
  }
  return sum % 10 === 0;
}

function hasEmail(text: string): boolean {
  // Split not only on whitespace but also on address-list separators (`,` `;`) (so `a@x.com,b@y.com` is not one token)
  for (const token of text.split(/[\s,;]+/)) {
    if (!token.includes("@")) continue;
    // Strip trailing punctuation and brackets before checking (lines like "mail: a@b.com)")
    const bare = token.replace(/^[(<["']+|[)>\]"',.;:]+$/g, "");
    if (EMAIL_TOKEN.test(bare)) return true;
  }
  return false;
}

/** For each sequence of digit groups (runs separated by spaces / hyphens), checks the 13–19 digit combinations with Luhn */
function looksLikeCard(text: string): boolean {
  for (const run of text.matchAll(/\d(?:[ -]?\d)*/g)) {
    const groups = run[0].split(/[ -]/);
    for (let i = 0; i < groups.length; i++) {
      let digits = "";
      for (let j = i; j < groups.length; j++) {
        digits += groups[j];
        if (digits.length > CARD_MAX_DIGITS) break;
        if (digits.length >= CARD_MIN_DIGITS && luhnValid(digits)) return true;
      }
    }
  }
  return false;
}

/** Which kind of secret the line contains (null if none). The kind is the first one that matches */
export function classifySensitive(line: string): SensitiveKind | null {
  const text = line.length > MAX_LINE_CHARS ? line.slice(0, MAX_LINE_CHARS) : line;
  if (hasEmail(text)) return "email";
  if (IPV4.test(text)) return "ip";
  if (TOKEN_PREFIX.test(text)) return "token";
  if (JWT.test(text)) return "jwt";
  if (LONG_ALNUM.test(text)) return "secret";
  if (looksLikeCard(text)) return "card";
  return null;
}

/** Returns only the lines containing strings that should be hidden (in the original order) */
export function findSensitive(lines: readonly OcrLine[]): OcrLine[] {
  return lines.filter((line) => classifySensitive(line.text) !== null);
}

/** The mask rectangle: the line's box widened by `pad` on all sides (does not stick out of the image) */
export function maskRectFor(
  line: OcrLine,
  pad: number,
  imageWidth: number,
  imageHeight: number,
): { x: number; y: number; width: number; height: number } {
  const [bx, by, bw, bh] = line.box;
  const x = Math.max(0, bx - pad);
  const y = Math.max(0, by - pad);
  const right = Math.min(imageWidth, bx + bw + pad);
  const bottom = Math.min(imageHeight, by + bh + pad);
  return { x, y, width: Math.max(0, right - x), height: Math.max(0, bottom - y) };
}

// Default fill color of automatic masks (used when the mask setting's color cannot be read as an opaque color)
export const REDACT_FALLBACK_COLOR = "#000000";
// Only accept color notations that are definitely opaque (#rgb / #rrggbb). The toolbar's <input type="color"> is
// always #rrggbb, but editing config.json by hand can also put in `transparent` or `#00000000`
const OPAQUE_HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i;

/**
 * The mode and color used for automatic masks (`redactSensitiveText`) (CYBERNEURA-DEV-1253).
 *
 * The mode is always `fill` regardless of the mask setting. With mosaic, blocks on Retina captures get as fine as 3.5 logical px
 * (masks are not multiplied by annotationScale), and monospaced tokens leave room for recovery by Depix-style
 * techniques. Blur can also be readable depending on the radius. If a "hide secrets automatically" feature placed a reversible mask,
 * it would betray people who share thinking it was hidden, so it is fixed to fill.
 * The color is the mask setting's color, but black unless it is an opaque #rgb / #rrggbb (a transparent fill hides nothing).
 * Changing the mode of individual masks by hand after placing them is left to the user.
 */
export function redactMaskStyle(color: string): { mode: "fill"; color: string } {
  return {
    mode: "fill",
    color: OPAQUE_HEX.test(color) ? color : REDACT_FALLBACK_COLOR,
  };
}
