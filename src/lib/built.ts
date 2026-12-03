// About に出すビルド日時の行 (CYBERNEURA-DEV-1463)。バージョンの行の直下に
// "(2026-12-03 10:20 JST)" の形で、表示しているマシンのローカルタイムゾーンで出す。
// 略称は Rust が tzdata (localtime_r の tm_zone) から取って渡す (src-tauri/src/about.rs)。

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

/** 1 行目。`v` は付けない */
export function versionLine(version: string): string {
  return `Version ${version}`;
}

/**
 * WebView (`Intl`) によるローカルのタイムゾーンの短い名前。表示言語に略称がある時だけ略称で
 * (英語なら `PST`)、それ以外はオフセット (`GMT+9`) になる。OS が略称を持たない Windows で使う
 */
export function zoneName(date: Date): string {
  const parts = new Intl.DateTimeFormat(undefined, { timeZoneName: "short" }).formatToParts(date);
  return parts.find((part) => part.type === "timeZoneName")?.value ?? "";
}

/**
 * 2 行目。`date` をこのマシンのローカル時刻で分まで出し、略称を添えて丸括弧で囲む。
 * `zone` は OS から取った略称で、無い時 (Windows) は `fallbackZone` (既定は WebView の名前) で補う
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
