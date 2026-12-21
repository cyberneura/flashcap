// Checks that each window's capability (src-tauri/capabilities/*.json) exactly matches the app's own
// commands that the window's page invokes.
//
// build.rs declares the app manifest, so invoking a command not allowed by the capability is
// denied by the ACL (= that window's feature silently breaks). Conversely, allowing unused
// commands defeats the point of narrowing per window. Neither is noticed without using the real
// app, so invokes are collected from the pages' sources and compared.
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
// Paths inside the repository are handled with "/" separators on every OS (CI also runs on Windows)
const read = (path: string) => readFileSync(join(ROOT, path), "utf8");

// Window label (the capability's windows) → the page that window opens.
// Labels and URLs are decided on the Rust side: main in tauri.conf.json, preferences in
// open_preferences in lib.rs, licenses in licenses.rs, about in about.rs, region-selector-<n> in video.rs,
// capture-region-<n> in region_capture.rs. If you add a window, add it here too.
const WINDOW_PAGES: Record<string, string> = {
  main: "src/routes/+page.svelte",
  preferences: "src/routes/preferences/+page.svelte",
  licenses: "src/routes/licenses/+page.svelte",
  about: "src/routes/about/+page.svelte",
  "region-selector-*": "src/routes/region-select/+page.svelte",
  "capture-region-*": "src/routes/capture-region/+page.svelte",
  "pin-*": "src/routes/pin/+page.svelte",
};

// invokes that pass the command name in a variable. The name cannot be read from the source, so the
// possible values are written here (the count is pinned too, and the test fails if it grows).
const DYNAMIC_INVOKES: Record<string, { sites: number; commands: string[] }> = {
  // captureScreen(command) — a normal capture by default, with a timer via the do-capture payload
  "src/routes/+page.svelte": {
    sites: 1,
    commands: ["take_screenshot_interactive", "take_screenshot_timer"],
  },
};

/** Resolves `$lib/...` and relative imports to existing files (packages are ignored) */
function resolveImport(from: string, spec: string): string | null {
  let base: string;
  if (spec.startsWith("$lib/")) base = posix.join("src/lib", spec.slice("$lib/".length));
  else if (spec.startsWith(".")) base = posix.join(posix.dirname(from), spec);
  else return null;
  for (const candidate of [base, `${base}.ts`, `${base}.svelte`]) {
    if (/\.(ts|svelte)$/.test(candidate) && existsSync(join(ROOT, candidate))) return candidate;
  }
  return null;
}

/** Collects the page and every module under src reachable from it */
function moduleGraph(entry: string): string[] {
  const seen = new Set<string>();
  const queue = [entry];
  while (queue.length > 0) {
    const file = queue.pop()!;
    if (seen.has(file)) continue;
    seen.add(file);
    const source = read(file);
    for (const m of source.matchAll(/\bfrom\s+["']([^"']+)["']|\bimport\s+["']([^"']+)["']/g)) {
      const resolved = resolveImport(file, m[1] ?? m[2]);
      if (resolved) queue.push(resolved);
    }
  }
  return [...seen].sort();
}

/** Collects the invokes in a file. Literals as they are; variables are filled in from DYNAMIC_INVOKES */
function invokedCommands(file: string): Set<string> {
  const source = read(file);
  const commands = new Set<string>();
  let dynamicSites = 0;
  for (const m of source.matchAll(/\binvoke\s*(?:<[^>]*>)?\s*\(\s*([^,)]*)/g)) {
    const arg = m[1].trim();
    const literal = /^["']([a-z_]+)["']$/.exec(arg);
    if (literal) commands.add(literal[1]);
    else dynamicSites++;
  }
  const dynamic = DYNAMIC_INVOKES[file];
  assert.equal(
    dynamicSites,
    dynamic?.sites ?? 0,
    `${file}: the number of invokes passing the command name in a variable does not match DYNAMIC_INVOKES (add the possible values)`,
  );
  for (const command of dynamic?.commands ?? []) commands.add(command);
  return commands;
}

function buildRsCommands(): Set<string> {
  const source = read("src-tauri/build.rs");
  const body = /const APP_COMMANDS: &\[&str\] = &\[([\s\S]*?)\];/.exec(source);
  assert.ok(body, "build.rs has no APP_COMMANDS");
  return new Set([...body[1].matchAll(/"([a-z_]+)"/g)].map((m) => m[1]));
}

const appCommands = buildRsCommands();
assert.ok(appCommands.has("run_shell_command"), "could not read APP_COMMANDS in build.rs");

// If a page is added but left out of WINDOW_PAGES, nobody checks that page's invokes
const pages = readdirSync(join(ROOT, "src/routes"), { recursive: true })
  .map((p) => String(p).replaceAll("\\", "/"))
  .filter((p) => p.endsWith("+page.svelte"))
  .map((p) => posix.join("src/routes", p))
  .sort();
assert.deepEqual(pages, Object.values(WINDOW_PAGES).sort(), "the pages in src/routes do not match WINDOW_PAGES");

const capabilityDir = "src-tauri/capabilities";
const coveredWindows = new Set<string>();
for (const name of readdirSync(join(ROOT, capabilityDir)).filter((f) => f.endsWith(".json")).sort()) {
  const capability = JSON.parse(read(posix.join(capabilityDir, name))) as {
    windows: string[];
    permissions: (string | { identifier: string })[];
  };

  // Plugin permissions are "<plugin>:<name>"; the app's own are "allow-<kebab>" with no prefix
  const allowed = new Set<string>();
  for (const permission of capability.permissions) {
    const id = typeof permission === "string" ? permission : permission.identifier;
    if (id.includes(":")) continue;
    assert.ok(id.startsWith("allow-"), `${name}: the app's own commands are allowed only with allow-* (${id})`);
    const command = id.slice("allow-".length).replaceAll("-", "_");
    assert.ok(appCommands.has(command), `${name}: allows a command that is not in build.rs (${id})`);
    allowed.add(command);
  }

  // Compare per window. Putting several windows in one capability gives each window the union of
  // the permissions (Preferences would get capture and shell execution), so do not compare the union
  for (const window of capability.windows) {
    const page = WINDOW_PAGES[window];
    assert.ok(page, `${name}: the page of window ${window} is not in WINDOW_PAGES`);
    // A window in several capabilities gets the union of their permissions. That breaks the per-window comparison, so it is forbidden
    assert.ok(!coveredWindows.has(window), `${name}: window ${window} is in several capabilities`);
    coveredWindows.add(window);

    const used = new Set<string>();
    for (const file of moduleGraph(page)) {
      for (const command of invokedCommands(file)) {
        assert.ok(appCommands.has(command), `${file}: invokes a command that is not in build.rs (${command})`);
        used.add(command);
      }
    }

    const missing = [...used].filter((c) => !allowed.has(c)).sort();
    const extra = [...allowed].filter((c) => !used.has(c)).sort();
    assert.deepEqual(missing, [], `${name} (${window}): the page invokes these but they are not allowed (denied by the ACL, which breaks the feature)`);
    assert.deepEqual(extra, [], `${name} (${window}): allowed although this page does not invoke them`);
  }
}

assert.deepEqual(
  [...coveredWindows].sort(),
  Object.keys(WINDOW_PAGES).sort(),
  "there is a window without a capability",
);

console.log("capabilities: ok");
