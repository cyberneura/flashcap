// The build date-time line shown in About (CYBERNEURA-DEV-1463). Directly below the version line,
// in the form "(2026-12-03 10:20 JST)", in the local time zone of the machine displaying it.
// Rust takes the abbreviation from tzdata (localtime_r's tm_zone) and passes it in (src-tauri/src/about.rs).

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

/** Line 1. No `v` prefix */
export function versionLine(version: string): string {
  return `Version ${version}`;
}

/**
 * Short name of the local time zone from the WebView (`Intl`). An abbreviation only when the display language has one
 * (`PST` in English), otherwise an offset (`GMT+9`). Used on Windows, where the OS has no abbreviation
 */
export function zoneName(date: Date): string {
  const parts = new Intl.DateTimeFormat(undefined, { timeZoneName: "short" }).formatToParts(date);
  return parts.find((part) => part.type === "timeZoneName")?.value ?? "";
}

/**
 * Line 2. Shows `date` in this machine's local time down to the minute, adds the abbreviation, and wraps it in parentheses.
 * `zone` is the abbreviation from the OS; when there is none (Windows) it is filled in with `fallbackZone` (the WebView's name by default)
 */
export function builtLine(
  date: Date,
  zone: string | null,
  fallbackZone: (date: Date) => string = zoneName,
): string {
  const day = `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
  const time = `${pad(date.getHours())}:${pad(date.getMinutes())}`;
  const name = zone || fallbackZone(date);
  return `(${[day, time, name].filter((part) => part !== "").join(" ")})`;
}
