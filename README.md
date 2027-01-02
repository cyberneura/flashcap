# Flashcap

![](./src-tauri/icons/128x128@2x.png)

A screenshot capture & annotation app for macOS and Windows.

Website: https://www.cyberneura.com/app/flashcap

![Drawing a box, numbered steps and an arrow on a screenshot, then hiding the email, API key and IP address with one click](docs/images/demo.gif)

## What it can do

**[See every feature with screenshots →](docs/features.md)**

- **Point at things.** Arrows (which you can bend around things), lines, pen, rectangles, ellipses and text with an
  optional background box. Every shape can be moved, resized and restyled afterwards.
- **Numbered steps.** Click to place 1, 2, 3…; delete one and the rest are numbered again.
- **Spotlight, highlighter and magnifier.** Darken everything except one area, mark a line of text, or show a small
  area larger in a lens next to it.
- **Hide secrets with one click (macOS).** Redact sensitive text covers emails, IP addresses, API keys and card
  numbers with solid masks. Mosaic, blur and fill masks by hand on both macOS and Windows.
- **AI chat (macOS, off by default).** Tell Claude Code or Codex "hide the email addresses" or "put an arrow on the
  Save button", and it edits the image with Flashcap's own tools.
- **Pin to screen.** Keep the image in a small window on top of all other windows.
- **Saved-images sidebar.** Reopen earlier screenshots, optionally with their annotations still editable.
- **Copy text on screen (macOS).** Read the text in an area and copy it, also without opening the window.
- **Share fast.** Drag the image into Slack, copy the image or its path, or copy every new capture automatically.
- **Screen recording (macOS).** Record an area and save it as MP4 or animated GIF, or keep the original .mov.

## Who it's for / goal

Flashcap is built as its developer's own everyday tool: take a screenshot, point at things
with arrows and boxes, hide what must not be shared, and drag the result into Slack or
another app. **The goal is to make that personal workflow quick and comfortable**, not to grow
a user base. Others are welcome to use it, but features are added only when they help this
workflow, and the app is kept simple rather than feature-complete.

What this means in practice:

- A feature request is judged by "does it make the developer's own capture → annotate → share
  loop faster or easier?", not by what competing screenshot tools offer.
- Things that mainly attract new users (a built-in global hotkey, wider distribution such as
  winget, marketing pages) are not priorities. The Windows version exists because it is cheap
  to keep building; it is not a target to grow.
- Release download counts and brew installs are not tracked as success numbers. The measure
  is whether the developer keeps using Flashcap day to day instead of the OS screenshot tool.

![](./documents/images/flashcap-20260130-104529.png)

## Download

### Homebrew (macOS)

```shell
brew install --cask cyberneura/tap/flashcap
```

### Manual download (macOS)

Get the latest `Flashcap_x.y.z_universal.dmg` from the
[Releases](https://github.com/cyberneura/flashcap/releases) page and drag the app into
`/Applications`.

### Windows

Get the latest `Flashcap_x.y.z_x64-setup.exe` from the
[Releases](https://github.com/cyberneura/flashcap/releases) page and run it.
The installer is not code-signed, so SmartScreen warns on first run
("Windows protected your PC" → More info → Run anyway).

The Windows version differs from the macOS one:

- A capture freezes the monitor under the mouse cursor and lets you drag a rectangle
  on it (Windows has no equivalent of `screencapture -i`, so Flashcap draws its own
  selection overlay). Press Enter to take the whole monitor, Esc or right-click to
  cancel. Only the monitor under the cursor can be selected from.
- Screen recording, OCR and shell commands are macOS-only and are not shown.
- No notifications (e.g. after auto-copy).
- HEIC / HEIF images cannot be opened.
- Shortcuts use Ctrl instead of ⌘ (Ctrl+C / Ctrl+Shift+C / Ctrl+V / Ctrl+S / Ctrl+Z,
  Ctrl+Shift+Z or Ctrl+Y to redo, Ctrl+, for Preferences).

### Check for Updates

**Check for Updates…** (in the application menu on macOS, and in the About section of
Preferences on both macOS and Windows) checks GitHub for a newer release. Nothing is checked
in the background: Flashcap contacts GitHub (sending only your IP address and a User-Agent)
only when you pick it.

When a newer version is out, **Install and Restart** downloads it, checks its signature,
installs it and restarts Flashcap; **Later** does nothing. The progress shows in the menu
item (and in the Preferences button). An update is never installed while a capture or a
recording is going on. This works the same whether Flashcap was installed from the dmg,
the Windows installer or Homebrew.

## First launch (macOS)

Both methods install the same app from the same dmg. It is signed with a
Developer ID certificate and notarized by Apple, so it passes Gatekeeper — no
"unidentified developer" warning, and no `xattr -dr com.apple.quarantine`
workaround. macOS still shows the usual "downloaded from the Internet, are you
sure you want to open it?" confirmation on first launch. The binary is universal
(Intel + Apple Silicon).

macOS grants the app Screen Recording permission on first capture
(System Settings → Privacy & Security → Screen Recording).

OCR uses `/usr/bin/swift`, which ships with the Xcode Command Line Tools. If OCR
fails, install them with `xcode-select --install`.

## Features

- Screenshot capture with interactive area selection (on Windows, within the monitor under the cursor)
- Timer capture (configurable delay: 3/5/10 seconds)
- Arrow annotation tool (color, thickness, white stroke, drop shadow), with a Double-headed shape
  (arrowheads at both ends) for dimension lines and ranges, and a Line shape (no arrowhead) for
  underlines and separators; hold Shift to snap to 0 / 45 / 90 degrees
- Bend an arrow or line: drag the handle at the middle of a selected arrow to curve it around what it
  would otherwise cross (the arrowhead follows the curve); double-click the handle to straighten it
- Pen tool: draw freehand to circle or underline things that do not fit a rectangle. The line is
  smoothed and uses the arrow tool's color, thickness, white stroke and drop shadow; select a line
  to move, restyle, duplicate or delete it
- Rectangle and ellipse tools (color, thickness, white stroke, drop shadow; hold Shift for a
  square / circle) with resize/move handles
- Highlighter tool: drag a translucent rectangle over a line of text to make it stand out
  (yellow by default; the text underneath stays readable, on light and dark backgrounds)
- Spotlight tool: drag a rectangle to dim everything outside it (50% darker by default; 30–85%
  from the toolbar). Several spotlights all stay bright. Moves, resizes and undoes like a rectangle;
  arrows, text and other annotations stay on top of the dimming
- Text tool (color, size, bold, italic, white stroke, drop shadow, background). Turn on the background
  to put the text on a rounded box (white by default, any color) so it stays readable on photos and busy UI.
  Text can span multiple lines:
  Enter adds a line, ⌘+Enter (Ctrl+Enter on Windows) finishes. Double-click a text annotation to
  edit it again
- Step tool: numbered markers (1, 2, 3…) placed with a click for step-by-step instructions
  (color, size, white border, drop shadow). Deleting one renumbers the rest
- Magnify tool (`Z`): drag over a small area to place an enlarged copy of it (1.5x / 2x / 3x) next to it,
  as a rounded or round lens with an optional connector line. Drag the lens or the area's outline to move
  them, the round handles to resize (the lens handle changes the zoom). The lens shows the image with the
  masks applied, so anything you hid stays hidden in it. Frame color, thickness, white border and shadow
  follow the rectangle tool's settings
- Mask tool (mosaic, blur, fill) with resize/move handles
- Redact sensitive text (macOS only): one click runs OCR and places masks over lines that
  contain an email address, an IPv4 address, an API key / token (`sk-`, `ghp_`, `xoxb-`,
  `AKIA`…, JWT-like, long alphanumeric secrets) or a card number that passes the Luhn check.
  The masks are ordinary mask annotations: delete a false positive, add what was missed.
  They are always solid fills (whatever the mask tool's mode is), because mosaic and blur can be
  reversed; change a mask's mode afterwards only if you accept that
- Retina captures: annotations keep their on-screen size. On a capture from a 2x display, arrow
  and shape thickness, outlines, text and step markers are drawn at twice their pixel size
  (pasted images and files opened from disk are drawn as is)
- "Share at 1x" (Preferences): downscale Retina (2x) captures to 1x only for the copies that
  leave the app (image copy, drag to another app, auto-copy after capture). Saved files keep
  the full size
- Crop tool (drag to select, Enter to apply, annotations move with the image)
- OCR text recognition (macOS only: Vision Framework, Japanese/English): the whole image, an area of it, or an area of the screen
- Clipboard integration (copy path or image)
- Auto-copy each capture (off / file path / image data) from the toolbar, with a notification
- Optional menu bar icon (Preferences) to capture, record, and copy text on screen without opening the window
- **New Image from Clipboard** (File menu, ⌘N, and the menu bar icon): saves the current image with its annotations and opens the image on the clipboard, just like launching Flashcap afresh and pasting
- Drag & drop to external apps (e.g. Slack)
- **Pin to Screen** (toolbar pin button, ⌘⇧P / Ctrl+Shift+P): opens the annotated image in a small frameless window that
  stays on top of all windows. Drag it to move, scroll or drag an edge to resize, double-click or Esc to close; right-click to
  copy the image, change the opacity (100 / 70 / 40%) or close. Pin as many as you like; a pin does not change with later edits.
  Pins are hidden while Flashcap takes a screenshot so they do not show up in it (they do show up in screen recordings).
  On macOS a pin floats over normal windows, not over apps in their own full-screen Space
- **AI chat** (macOS; Preferences > AI Chat, off by default): a chat pane with [Claude Code](https://claude.com/claude-code)
  or [Codex](https://developers.openai.com/codex), opened with the chat button near the right end of the toolbar. Ask about the
  image, or tell the agent what to change — "blur the faces", "put an arrow on the Save button", "hide the email addresses" —
  and it looks at the image and uses Flashcap's mask, arrow, line, shape, text, step, pen, magnifier and crop tools. Every
  change can be undone. Flashcap starts the `claude` / `codex` command installed on your Mac and uses the login it already
  has; no API key is set in Flashcap. **The image is sent to that agent's provider** (Anthropic or OpenAI) when the agent
  looks at it; areas you have masked are not sent. The agent gets no other tools than Flashcap's: its shell, file access,
  web access, MCP servers and connectors are switched off for the chat. A mask it places is a solid fill unless you ask for
  blur or mosaic. Where the agent puts things is its own estimate: check the result
- Saved-images sidebar (toggle at the left end of the toolbar): thumbnails of the save folder,
  newest first. Click one to save the current image and open it; drag one to another app like a
  file from Finder; right-click (or select and press Delete) to move images to the Trash, ⌘ / Shift-click
  to pick several
- "Keep annotations editable" (Preferences, off by default): reopening a saved image from the sidebar
  or a file brings back the original image with movable annotations. The original (without masks)
  and the annotations are kept in `flashcap-projects` inside the save folder, and are deleted when
  the image is changed by another app or removed, and 30 days after the last save
- Screen recording (macOS only)
- Configurable save location (tmp / OS default / custom folder)
- Restyle placed annotations: select an arrow, pen line, shape, highlighter, text, step marker, magnifier or mask and
  change its color, thickness, white border, shadow (text: size, bold, italic; mask: mode, fill
  color) from the toolbar. The change applies to that annotation only (one undo step; dragging
  the color picker counts as one) and does not change the settings for the next annotation
- Drawing tools in a bar on the left, their settings in a row of their own at the top. In a narrow window, buttons
  that do not fit move to a "…" menu
- View zoom: ⌘+ / ⌘- zoom the editor in and out, ⌘0 fits the image to the window again and ⌘1 shows it at
  100% (Ctrl on Windows); ⌘ / Ctrl + scroll or a pinch zooms at the pointer. While zoomed, scroll to move around or
  hold Space and drag. The toolbar shows the current scale (click it to fit). This only changes how large the image
  is shown: saved and copied images are always full size. A new image starts fitted to the window
- Image border: a thin light-gray line along the edge of the whole image, so a white screenshot stays visible on a
  white page. It is drawn inside the image (the size does not change), its color can be changed, and Preferences can
  add it to every new capture and pasted image
- Duplicate the selected annotation with ⌘D (Ctrl+D on Windows; the copy lands slightly to the
  lower right and is selected), or Option+drag (Alt+drag on Windows) an annotation to drag out a
  copy. A copied step marker gets the next number. One undo step either way
- Keyboard shortcuts (ESC to close the window; annotations are saved to the image file before Flashcap closes or quits, Delete to remove selected annotation, ⌘Z to undo, ⌘⇧Z to redo,
  ⌘V to paste an image, ⌘C / ⌘⇧C to copy the file path / image, ⌘S to save, ⌘D to duplicate the selected annotation, the arrow keys to move it by 1 px or 10 px with Shift, ⌘⇧P to pin the image to the screen; Ctrl instead of ⌘ on
  Windows, where Ctrl+Y also redoes)
- Single-key tool shortcuts while an image is open: `A` arrow, `L` line, `P` pen, `R` rectangle, `E` ellipse,
  `H` highlighter, `S` spotlight, `N` step marker, `Z` magnifier, `T` text, `M` mask, `C` crop (press again to leave the tool;
  ignored while typing in a text annotation or any other field)
- Shell commands (macOS only): register commands in Preferences and run them on the open image
  from the toolbar. The image path is passed as `$IMAGE_PATH` (write `"${IMAGE_PATH}"` with the
  quotes). Output is logged to `$TMPDIR/flashcap/shell-logs/`
- Preferences window (save location, border on new images, timer delay, menu bar icon, shell commands)

## Configuration

All settings live in `~/.config/flashcap/config.json` (macOS and Windows). Paths under your
home folder are stored as `~/...`, so the file can be shared between machines (a symlink into
a dotfiles repository works).

`share_scale_down` (default `false`): when true, a capture taken on a 2x (Retina) display that
is larger than the display's logical size is halved before it is copied as an image, dragged
to another app, or auto-copied after a capture. The file on disk is never changed; the
downscaled copy lives in `$TMPDIR/flashcap/share/` and is cleaned up on the next launch.
Pasted images and files opened from disk are never downscaled (their capture scale is unknown).

## CLI Options

On macOS, choose **Flashcap › Install Command Line Tools…** in the menu bar to put the
`flashcap` command at `/usr/local/bin/flashcap` (a symlink to the executable inside the app;
an administrator password is asked for when `/usr/local/bin` is not writable). Run it again
after moving the app. Launched through that link, `flashcap` hands the launch to macOS, so
the app is not tied to the terminal.

```bash
# Open images (relative paths are fine)
flashcap screenshot.png

# Headless OCR: capture region → OCR → copy text → notify → exit
flashcap --capture-screen-text

# Start capture directly on relaunch (instead of blinking the capture button)
flashcap --capture
```

### Capture an app from an AI agent or script (macOS)

The automation CLI waits for a result and prints one JSON object to stdout. It launches
Flashcap through macOS LaunchServices and **Flashcap itself** performs the capture. If Flashcap
is already running, that process handles the request and its current permission context applies.
This also works with the full executable path when the
`flashcap` command has not been installed:

```bash
/Applications/Flashcap.app/Contents/MacOS/flashcap --automation-status
flashcap --list-windows
flashcap --capture-app Beckwell --output ./beckwell.png
flashcap --capture-window 12345 --output './specific window.png'
flashcap --automation-help
```

`--automation-status` reports `data.screen_recording_granted` without requesting permission.
If it is false, a person must enable **Flashcap** in System Settings > Privacy & Security >
Screen & System Audio Recording, then quit and reopen Flashcap from Finder. If Flashcap is
absent from that list, open its normal editor and choose Capture once to display macOS's
standard permission request. A process previously started directly from a terminal can retain
that launcher's permission context; restart it from Finder before diagnosing its grant. Granting permission to a
terminal, SSH or cron does not establish that a launchd agent has permission. These commands
do not change permissions or bypass a denial. They require a logged-in macOS GUI session
and a built `.app`; a bare development executable reports an error.

`--list-windows` returns `data.windows`, with `id`, `pid`, `app`, `title` and bounds in
Quartz points. Only visible, normal windows at least 50 x 50 points are included. Use the
window ID to choose precisely. `--capture-app` matches the owner name exactly (ignoring case)
and takes its largest listed window; it does not launch, activate or rearrange the target.
If no window matches, it fails without capturing the whole screen. Bring minimized or
off-screen windows into view first. Automation is available only through local CLI arguments,
not `flashcap://` URLs or the AI chat's editor tools.

Captures are PNGs without a window shadow. The output's parent directory must already exist;
existing files and symlinks are never overwritten. A new file has owner-only permissions.
The clipboard, annotations and chat are not used. A running Flashcap keeps its editor open.
If the app is not running, it starts without an editor and stays in the background until you
quit it. An ordinary launch later creates the editor and handles files/captures normally; there
is no shutdown or relaunch between consecutive automation requests. An active capture or
recording returns a `busy` error. Launching is capped at 10 seconds and the reply wait at 60 seconds.
The OS-provided user temp directory is used regardless of shell `TMPDIR` overrides.

Success example:

```json
{"ok":true,"data":{"path":"/Users/example/beckwell.png","width":1600,"height":1200,"window_id":12345,"app":"Beckwell"}}
```

Failures use `{"ok":false,"error":{"code":"screen_recording_denied","message":"..."}}`.
Exit codes: 0 for success, 1 for a capture/launch/save failure, 2 for invalid arguments.
Check `ok` and inspect the saved image before publishing it; the CLI does not redact secrets
or send screenshots to an AI provider.

## Starting a capture with a hotkey

Flashcap has no global hotkey setting of its own. Register the CLI (or the URL scheme) in a
launcher such as Alfred, Raycast or Keyboard Maestro and give it the hotkey there:

```bash
# Capture (rectangle selection)
/Applications/Flashcap.app/Contents/MacOS/flashcap --capture

# Headless OCR (macOS only)
/Applications/Flashcap.app/Contents/MacOS/flashcap --capture-screen-text
```

If Flashcap is already running, the running instance receives the arguments and starts the
capture, so the launcher does not open a second window. On Windows, point the launcher (or a
shortcut with a shortcut key) at `flashcap.exe --capture`.

## URL Scheme

```bash
# Headless OCR via URL scheme (for Alfred, Raycast, etc.)
open "flashcap://ocr"

# Start capture via URL scheme
open "flashcap://capture"
```

On Windows only `flashcap://capture` is supported, and it does not take a
screenshot by itself: it brings the window to the front and highlights the capture
button, so a link on a web page cannot put the capture overlay over your screen
(where a single Enter would take the whole monitor). Use `flashcap --capture` from a local
shortcut or launcher to start a capture directly.

## Tech Stack

- **Frontend**: SvelteKit 2, Svelte 5, TypeScript
- **Backend**: Rust (Tauri 2.x)
- **Build**: Vite, pnpm

## Prerequisites

- Rust (stable)
- Node.js
- pnpm
- macOS or Windows

## Development

```bash
git submodule update --init   # the chat engine (vendor/beckwell-ai-chat)
pnpm install
pnpm tauri dev
```

## Build

```bash
pnpm tauri build
```

## Type Check

```bash
pnpm check
```

## Release

A push to `main` whose `src-tauri/tauri.conf.json` version has no published GitHub Release yet,
and is newer than the latest one, builds and publishes it (signed + notarized universal dmg,
and an unsigned Windows NSIS installer). `pnpm release` bumps the
version, pushes it to `main`, and watches that build until the Release is published.
Bumping the version in a pull request and merging it releases the same way.

```bash
pnpm release           # 0.1.0 -> 0.1.1 (patch, default)
pnpm release minor     # 0.1.0 -> 0.2.0
pnpm release major     # 0.1.0 -> 1.0.0
```

Requires an authenticated `gh` CLI, and `main` must be clean and in sync with
`origin/main`. See [AGENTS.md](./AGENTS.md) for how the workflow is put together.

## Project Structure

```
src/                          # SvelteKit frontend
  routes/
    +page.svelte              # Main capture UI
    preferences/+page.svelte  # Preferences page
    licenses/+page.svelte     # Third-Party Licenses window
  lib/
    ArrowOverlay.svelte       # Arrow annotation overlay
    MaskOverlay.svelte        # Mask (mosaic/blur/fill) overlay
    CropOverlay.svelte        # Crop selection overlay
    ThumbnailSidebar.svelte   # Saved-images sidebar (thumbnail browser)
    ChatPane.svelte           # AI chat pane (state in chat.svelte.ts, the agent's tools in agentTools.ts)
    types.ts                  # Shared types
src-tauri/                    # Rust backend (Tauri)
  src/lib.rs                  # Tauri commands & app setup
  src/licenses.rs             # Embeds THIRD-PARTY-NOTICES.txt
  src/thumbnails.rs           # Lists the save folder and makes thumbnails for the sidebar
  src/projects.rs             # Editable projects (original image + annotations) for reopening
  src/agent_process.rs        # Starts Claude Code / Codex for the AI chat and relays their JSON lines
vendor/beckwell-ai-chat/      # Chat engine shared with Beckwell and its sibling apps (git submodule)
```

## License

Flashcap is released under the [MIT License](./LICENSE).

## Third-party licenses

`THIRD-PARTY-NOTICES.txt` lists the licenses of the libraries bundled into the app: every
Rust crate compiled into the macOS and Windows binaries, the npm packages named in
`dependencies` in `package.json`, and the parts of the dev toolchain that end up in the
web view bundle (the Svelte / SvelteKit runtime and Tailwind CSS). It is compiled into
the app and shown by **Flashcap > Third-Party Licenses...** in the macOS menu bar, or by
the **Third-Party Licenses** button in Preferences (macOS and Windows). Regenerate it
after adding or updating a dependency; the Rust tests fail if a direct dependency is
missing from it.

```bash
cargo install cargo-about --locked --features cli   # once
pnpm notices
```

## Note for AI Assistants

SvelteKit 2 (with Svelte 5 runes) and Tauri 2.x are relatively new frameworks. When working on this project, use **context7 MCP** to look up the latest API documentation.
