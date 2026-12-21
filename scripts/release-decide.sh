#!/usr/bin/env bash
# Decides whether VERSION may be released now and prints true / false on one line to stdout.
# When it cannot decide (API outage, unexpected shape) it exits 1. The reason goes to stderr.
#
# Called both from plan (whether to build) and from publish (right before publishing) in release.yml.
# publish asks again because Actions' "Re-run failed jobs" does not rerun a successful plan
# and reuses the decision from that time. If a newer version was published between plan and
# publish, --latest would then roll the latest back.
#
# Required env: GH_TOKEN, GH_REPO (owner/repo), VERSION (X.Y.Z)
set -euo pipefail

: "${GH_REPO:?GH_REPO is required}"
: "${VERSION:?VERSION is required}"

# The old/new comparison relies on sort -V between X.Y.Z values, so any other shape is not decided.
semver='^[0-9]+\.[0-9]+\.[0-9]+$'
if ! [[ "$VERSION" =~ $semver ]]; then
  echo "::error::version is not X.Y.Z: '${VERSION}'" >&2
  exit 1
fi

http_status() {
  gh api "$1" --silent --include 2>/dev/null | head -n 1 | awk '{print $2}' || true
}

# What we want to know is "is it published?". A draft is treated as unreleased: a draft left by a
# failed run is refilled by rerunning with the same version, and publish calls this decision with
# the draft the build created in front of it. This endpoint returns 404 for a draft (the docs say
# "Get a published release", and so does measurement), but if a draft came back with 200, reading it
# as published would stop publish forever, so on 200 it also checks whether it is a draft.
#
# Only 404 is read as "not found". Reading a rate limit or an outage that way would build an already
# published version again and try to publish it a second time.
status=$(http_status "repos/${GH_REPO}/releases/tags/v${VERSION}")
case "$status" in
  404) ;;
  200)
    # Take it in an assignment: inside `[ "$(gh ...)" ]` a gh failure becomes an empty string and set -e does not fire.
    draft=$(gh api "repos/${GH_REPO}/releases/tags/v${VERSION}" --jq '.draft')
    if [ "$draft" != "true" ] && [ "$draft" != "false" ]; then
      echo "::error::could not read whether v${VERSION} is a draft (got '${draft}'). Not guessing." >&2
      exit 1
    fi
    if [ "$draft" = "false" ]; then
      echo "v${VERSION} is already released." >&2
      echo false
      exit 0
    fi
    ;;
  *)
    echo "::error::could not tell whether v${VERSION} exists (HTTP ${status:-none}). Not guessing." >&2
    exit 1
    ;;
esac

# Even if unreleased, a version older than the latest published one is not released. publish passes
# --latest, so releasing it would roll the latest back and downgrade the Homebrew tap too.
# This can happen with a revert of the version-bump commit (going back to a never-published 0.2.0
# etc.) and when pending runs are processed in the reverse of push order. A version skipped in the
# latter case is included in the newer version, so there is no need to release it again.
status=$(http_status "repos/${GH_REPO}/releases/latest")
case "$status" in
  404)
    echo "Releasing v${VERSION} (no release yet)." >&2
    echo true
    exit 0
    ;;
  200) ;;
  *)
    echo "::error::could not read the latest release (HTTP ${status:-none}). Not guessing." >&2
    exit 1
    ;;
esac

latest=$(gh api "repos/${GH_REPO}/releases/latest" --jq '.tag_name')
latest="${latest#v}"
if ! [[ "$latest" =~ $semver ]]; then
  echo "::error::latest release tag is not vX.Y.Z: 'v${latest}'. Not guessing." >&2
  exit 1
fi

if [ "$(printf '%s\n%s\n' "$latest" "$VERSION" | sort -V | tail -n 1)" != "$VERSION" ]; then
  echo "::warning::v${VERSION} is older than the latest release v${latest}; not releasing it." >&2
  echo false
  exit 0
fi

echo "Releasing v${VERSION} (latest is v${latest})." >&2
echo true
