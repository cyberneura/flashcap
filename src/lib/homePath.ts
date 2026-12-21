// The config file is meant to be shared between machines, so it must not contain the real home folder path.
// Before saving, collapse a leading home folder into `~` (expansion is config::expand_home in Rust)

export function collapseHome(path: string, home: string): string {
  const base = home.replace(/[\\/]+$/, "");
  if (!base) return path;
  if (path === base) return "~";
  for (const sep of ["/", "\\"]) {
    if (path.startsWith(base + sep)) return "~" + sep + path.slice(base.length + 1);
  }
  return path;
}
