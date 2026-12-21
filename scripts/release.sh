#!/usr/bin/env bash
# Assigns the next version, puts it on main, and watches the Release workflow that it starts.
# Called from `pnpm release [patch|minor|major]` (patch when omitted).
#
# Flow:
#   1. Verify that the working tree is clean and HEAD == origin/main
#   2. Compute the version from tauri.conf.json according to the bump type
#   3. Rewrite the version in tauri.conf.json / package.json, then commit & push
#   4. Find the run started by that push and watch it
#
# What starts the release is the push, not this script (the workflow's on: push).
# Even if this script fails the build still runs, and pushing the same version again makes the
# workflow's decision see "already released" and do nothing.
#
# Requires the gh CLI (authenticated).
set -euo pipefail

cd "$(dirname "$0")/.."

BUMP="${1:-patch}"
case "${BUMP}" in
  patch | minor | major) ;;
  *)
    echo "Usage: pnpm release [patch|minor|major]  (default: patch)" >&2
    exit 1
    ;;
esac

# Check that gh exists and is authenticated before rewriting anything. The release itself starts with
# the push, so the build runs even without gh, but this script would then end without being able to watch.
# Better to say so up front and stop than to end "without knowing whether it started".
if ! command -v gh >/dev/null 2>&1; then
  echo "Error: gh CLI not found. Install it and run 'gh auth login'." >&2
  exit 1
fi
if ! gh auth status >/dev/null 2>&1; then
  echo "Error: gh is not authenticated. Run 'gh auth login'." >&2
  exit 1
fi

# Versions are only assigned from a clean main. This prevents uncommitted local changes from slipping in
# and building while out of sync with origin/main (the build runs on the contents of origin/main).
if [ "$(git branch --show-current)" != "main" ]; then
  echo "Error: not on the 'main' branch. Switch to main first." >&2
  exit 1
fi
if [ -n "$(git status --porcelain)" ]; then
  echo "Error: working tree is not clean. Commit or stash your changes first." >&2
  exit 1
fi
# Give the refspec explicitly so origin/main is surely updated. `git fetch origin main` also
# updates the remote-tracking ref (opportunistic update since git 1.8.4), but being explicit
# always compares against the latest regardless of the remote's fetch configuration.
# The leading + is a forced update, the same as clone's default refspec. Even after a force push the
# fetch itself succeeds, and the divergence is detected by the HEAD comparison below.
git fetch origin +main:refs/remotes/origin/main
if [ "$(git rev-parse HEAD)" != "$(git rev-parse origin/main)" ]; then
  echo "Error: local HEAD does not match origin/main. Push (or pull) first." >&2
  exit 1
fi

# Read the current version and compute the next one according to the bump type. Only a strict X.Y.Z
# is accepted (Number.isNaN(undefined) is false, so rejecting invalid values such as "1.2" or "1.2.3.4"
# requires validating the whole string with a regular expression).
CURRENT=$(node -p "require('./src-tauri/tauri.conf.json').version")
VERSION=$(node -e '
  const cur = process.argv[1];
  const bump = process.argv[2];
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(cur)) {
    console.error("Error: current version is not X.Y.Z: " + cur);
    process.exit(1);
  }
  const [maj, min, pat] = cur.split(".").map(Number);
  const next = bump === "major" ? [maj + 1, 0, 0]
    : bump === "minor" ? [maj, min + 1, 0]
    : [maj, min, pat + 1];
  process.stdout.write(next.join("."));
' "${CURRENT}" "${BUMP}")

echo "Bumping version: ${CURRENT} -> ${VERSION} (${BUMP})"

# Update the version in tauri.conf.json / package.json. Both files are read first and the
# replacement is confirmed to succeed before writing (to avoid ending half-done with only one
# updated). It parses the JSON to get the top-level version value and replaces only the first
# "version" line holding that value (the file is not reformatted, so the diff stays within the
# single version line). In both files the top-level version is near the top, so it does not hit the
# wrong line, but it would if a nested version key with the same value came before it in the future.
node -e '
  const fs = require("fs");
  const version = process.argv[1];
  const files = ["src-tauri/tauri.conf.json", "package.json"];
  const edits = files.map((file) => {
    const text = fs.readFileSync(file, "utf8");
    const old = JSON.parse(text).version;
    if (typeof old !== "string") {
      throw new Error("no top-level string version in " + file);
    }
    const esc = old.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const needle = new RegExp("(\"version\"\\s*:\\s*\")" + esc + "(\")");
    const out = text.replace(needle, "$1" + version + "$2");
    if (out === text) throw new Error("version not replaced in " + file);
    return { file, out };
  });
  for (const e of edits) fs.writeFileSync(e.file, e.out);
' "${VERSION}"

git add src-tauri/tauri.conf.json package.json
git commit -m "chore: release v${VERSION}"
if ! git push origin HEAD:main; then
  echo "Error: push failed. The local release commit remains." >&2
  echo "  Undo it:  git reset --hard origin/main" >&2
  echo "  Or retry: git push origin HEAD:main" >&2
  exit 1
fi

echo "Waiting for the release build of v${VERSION} ..."

# A run started by a push takes a while to show up in the API, so poll for it.
# Look for "the push run whose head is the bump commit just pushed", not "the latest run":
# even if another push or dispatch comes in while waiting, it does not watch some other run.
RELEASE_SHA=$(git rev-parse HEAD)

# Without `|| true`, a transient GitHub API error would make set -e kill the whole retry loop.
# This loop waits for the "run has not appeared yet" state, so failures are treated as an empty string.
# 60 times x 2 seconds = waits up to 2 minutes. A run usually appears within seconds, but GitHub's run
# list API can lag, and a short limit would misjudge it as "started but not found".
RUN_ID=""
for _ in $(seq 1 60); do
  sleep 2
  RUN_ID=$(gh run list --workflow=release.yml --branch main --event push --limit 20 \
    --json databaseId,headSha \
    --jq "[.[] | select(.headSha == \"${RELEASE_SHA}\")] | .[0].databaseId // \"\"" \
    2>/dev/null || true)
  if [ -n "${RUN_ID}" ]; then
    break
  fi
done
if [ -z "${RUN_ID}" ]; then
  # It just was not found; the run itself is most likely running (it only cannot be watched).
  echo "Error: could not find the workflow run within 2 minutes." >&2
  echo "  The build may still be running. Check it with:" >&2
  echo "    gh run list --workflow=release.yml" >&2
  exit 1
fi
echo "Watching run ${RUN_ID} ..."
gh run watch "${RUN_ID}" --exit-status

# A successful run does not mean "published". A run where plan returned release=false
# (e.g. a newer version pushed later was published first) also ends in success with build
# and later skipped. Say Done only after confirming a published (non-draft) Release exists.
if [ "$(gh release view "v${VERSION}" --json isDraft --jq '.isDraft' 2>/dev/null || true)" != "false" ]; then
  echo "Error: the run succeeded but v${VERSION} is not published. See why in the plan job:" >&2
  echo "  gh run view ${RUN_ID} --log" >&2
  exit 1
fi

echo "Done:https://github.com/cyberneura/flashcap/releases/tag/v${VERSION}"
