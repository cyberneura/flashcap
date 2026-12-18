#!/bin/sh
# Builds, signs and notarizes the .app and puts it in /Applications. The running app is not
# stopped: quit and reopen it to use the new one.
set -eu

cd "$(dirname "$0")/.."
[ "$(uname -s)" = Darwin ] || { echo "macOS is required." >&2; exit 1; }
# notarize-app.sh requires a signature with this certificate, so it cannot be changed by an environment variable.
SIGN_IDENTITY="Developer ID Application: Cyberneura K.K. (2YN5TLNQ9J)"
NOTARY_PROFILE="${NOTARY_PROFILE:-cyberneura-notary}"
DEST_DIR="${DEST_DIR:-/Applications}"
DEST_DIR="$(cd "$DEST_DIR" && pwd -P)"
root="$(pwd -P)"
product_name="$(node -p "require('./src-tauri/tauri.conf.json').productName")"
bundle="$root/src-tauri/target/release/bundle/macos/${product_name}.app"
dest="$DEST_DIR/${product_name}.app"

# Two things are shared: every run from this checkout writes the same build output (whatever
# its DEST_DIR), and runs from different checkouts can swap the same app. Each gets a lock, held
# as an open file descriptor (8: a file beside the build output, 9: DEST_DIR itself), so the
# kernel drops it when the processes that hold it are gone, however they ended. Nothing is left
# to clean up or to take over from a run that died. sh cannot flock: python takes the locks and
# starts this script again.
if [ "${LOCAL_DEPLOY_LOCKED:-}" != 1 ]; then
  mkdir -p "$root/src-tauri/target"
  export LOCAL_DEPLOY_LOCKED=1
  exec python3 -c '
import errno, fcntl, os, sys
for fd, path, flags in ((8, sys.argv[1], os.O_RDWR | os.O_CREAT), (9, sys.argv[2], os.O_RDONLY)):
    held = os.open(path, flags, 0o644)
    try:
        fcntl.flock(held, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError as e:
        if e.errno not in (errno.EAGAIN, errno.EWOULDBLOCK):
            raise
        sys.exit("Another local deploy is running (it holds a lock on %s)." % path)
    if held != fd:
        os.dup2(held, fd)
        os.close(held)
    else:
        os.set_inheritable(fd, True)
os.execv("/bin/sh", ["sh"] + sys.argv[3:])
' "$root/src-tauri/target/local-deploy.lock" "$DEST_DIR" "$root/scripts/local-deploy.sh"
fi

# A closed output must make a command fail, not kill this shell before it removes staging.
trap '' PIPE
staging="" leftover=""
cleanup() {
  [ -z "$staging" ] || rm -rf "$staging" 2>/dev/null || leftover="$staging"
  staging=""
}
finish() {
  cleanup
  # A write to an output that nobody reads blocks, and only a signal's default action ends it.
  trap - HUP INT TERM
  [ -z "$leftover" ] || echo "Remove $leftover by hand." >&2
}
trap finish EXIT
trap 'exit 1' HUP INT TERM

# Without notarization credentials, fail before spending time on the build.
xcrun notarytool history --keychain-profile "$NOTARY_PROFILE" --output-format json >/dev/null
# The build removes and rewrites the bundle. An installed app that is the bundle (a link to it)
# would be gone after a failed build.
if [ "$dest" -ef "$bundle" ]; then
  echo "$dest is this checkout's build output. Install to another place." >&2
  exit 1
fi
# A build that writes its bundle somewhere else (CARGO_TARGET_DIR, a default target) must not
# leave an older bundle here to be notarized and installed in its place.
rm -rf "$bundle"
(
  # Notarize once after the build using the Keychain credentials. Do not let Tauri notarize.
  unset APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH
  # pnpm keeps the lock on the build output (8) while it waits for the build, so the output
  # stays locked if only this script dies. (node does not pass descriptors on: the build's own
  # processes do not hold it.) pnpm has no use for the destination's lock (9).
  APPLE_SIGNING_IDENTITY="$SIGN_IDENTITY" pnpm exec tauri build --bundles app 9>&-
)
bash scripts/notarize-app.sh "$bundle" "$NOTARY_PROFILE"

# Stage on the same volume, then put it in place with one rename that also takes the previous
# app out (RENAME_SWAP). There is no moment without an app at the destination and nothing to
# put back: whenever this stops, the destination holds the previous app or the new one, whole.
staging="$(mktemp -d "$DEST_DIR/.notarized-deploy.XXXXXX")"
ditto "$bundle" "$staging/$product_name.app"
codesign --verify --deep --strict "$staging/$product_name.app"
xcrun stapler validate "$staging/$product_name.app"
# A signal that arrives with the rename must not report a failure for an app that is installed.
trap '' HUP INT TERM
python3 -c '
import ctypes, errno, os, sys
new, dest = os.fsencode(sys.argv[1]), os.fsencode(sys.argv[2])
renamex_np = ctypes.CDLL(None, use_errno=True).renamex_np
renamex_np.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint)
RENAME_SWAP, RENAME_EXCL = 2, 4
# No app there yet: a plain rename, which refuses if one has appeared in the meantime.
if renamex_np(new, dest, RENAME_SWAP) != 0 and (
        ctypes.get_errno() != errno.ENOENT or renamex_np(new, dest, RENAME_EXCL) != 0):
    sys.exit("Could not put the app in place: %s" % os.strerror(ctypes.get_errno()))
' "$staging/$product_name.app" "$dest"
# The app is installed: nothing below may turn that into a failed run. Remove the previous app
# before printing, for the same reason as in finish.
set +e
cleanup
trap - EXIT HUP INT TERM
echo "Installed notarized app: $dest"
[ -z "$leftover" ] || echo "Remove $leftover by hand (it holds the previous app)." >&2
codesign -dv --verbose=2 "$dest" 2>&1 | awk '/^Authority=/ && !seen++'
# The executable is named after the crate (flashcap), not the product
if pgrep -xq flashcap; then
  echo "${product_name} is running; quit and reopen it to use the new build."
fi
exit 0
