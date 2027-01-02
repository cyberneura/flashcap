# Flashcap - Project Guide

> **Wherever users can see the app name, write it as "Flashcap"** (CYBERNEURA-DEV-1126. This covers `productName` = the macOS `.app` name = the name shown in the Dock, the app menu, the dmg / installer file names, window titles, and the wording in notifications, the tray and Preferences). The `c` is lowercase; `FlashCap` / `flashcap` are wrong. The identifier (`com.cyberneura.flashcap`), the crate / executable name (`flashcap`), the config directory (`~/.config/flashcap`) and the URL scheme (`flashcap://`) stay lowercase. If you change `productName`, update the Homebrew cask (`url` / `app` in `Casks/flashcap.rb` of `cyberneura/homebrew-tap`) to match, **but only after artifacts with the new name have been published**.

Screenshot capture & annotation app for macOS and Windows (CYBERNEURA-DEV-841 added Windows).

## Commands

- `git submodule update --init` - Fetch the chat engine (`vendor/beckwell-ai-chat`) after cloning
- `pnpm install` - Install dependencies
- `pnpm tauri dev` - Start development server
- `pnpm tauri build` - Production build
- `pnpm check` - TypeScript type check
- `pnpm test` - Unit tests for edge-snap / crop-aspect / text-hit / text-box / region-select / home-path / shell-commands / thumbnail-browser / thumbnail-pick / capabilities / steps / sensitive-text / edit-history / highlight / spotlight / magnify / pin / duplicate / nudge / image-border / tool-shortcuts / arrow-shape / stroke / editable-project / built / file-sync / view-zoom / agent-tools / chat-settings / toolbar-overflow (`node --experimental-strip-types`, no test runner dependency)
- `pnpm release [patch|minor|major]` - Bump version and push to main (the push starts the GitHub Actions release build)
- `pnpm local-deploy` - Build the `.app` for this Mac's architecture, sign it with the Developer ID, notarize and staple it
  (`scripts/notarize-app.sh`, the notarytool Keychain profile `cyberneura-notary`), and swap it into `/Applications`
  (`scripts/local-deploy.sh`; one atomic rename exchanges the new app with the previous one, so a run that stops
  anywhere leaves the previous app, or the new one, whole; a running Flashcap is not stopped). One run at a time per
  checkout and per destination: it holds a `flock` on `src-tauri/target/local-deploy.lock` and on the destination
  folder, which the kernel drops when the script and the pnpm / notarization it waits for have ended.
  `DEST_DIR` installs somewhere else. Not a distribution build: one architecture, no dmg

`.j-menu.yaml` (pick with `j`) has the dev server, `pnpm local-deploy`, the checks and tests, and opening the save folder.

## Architecture

- **Frontend** (`src/`): SvelteKit 2 + Svelte 5 (runes syntax), TypeScript
- **Backend** (`src-tauri/`): Rust, Tauri 2.x
- **Pages**: `src/routes/+page.svelte` - Main capture UI
- **Components**:
  - `src/lib/Toolbar.svelte` / `ToolSettingsBar.svelte` / `ToolPalette.svelte` - The three bars (see Toolbar layout)
  - `src/lib/ArrowOverlay.svelte` - Arrow annotation overlay
  - `src/lib/MaskOverlay.svelte` - Mask (mosaic/blur/fill) overlay
  - `src/lib/CropOverlay.svelte` - Crop selection overlay
  - `src/lib/edgeSnap.ts` - Edge detection for snapping the crop frame to lines in the image
  - `src/lib/cropAspect.ts` - Aspect-ratio geometry for the crop frame (pure functions)
  - `src/lib/regionSelect.ts` - Geometry for the Windows capture-area overlay (`src/routes/capture-region/+page.svelte`)
  - `src/lib/ThumbnailSidebar.svelte` + `src/lib/thumbnailBrowser.ts` - Saved-images sidebar (see Thumbnail browser)
  - `src/lib/StepOverlay.svelte` + `src/lib/steps.ts` - Numbered step markers (see Step annotations)
- **Types**: `src/lib/types.ts`
- **Preferences**: `src/routes/preferences/+page.svelte`
- **Third-Party Licenses**: `src/routes/licenses/+page.svelte` (see Third-party license notices)
- **About**: `src/routes/about/+page.svelte` + `src/lib/AboutLines.svelte` (see About: version and build time)

## Key Details

- Screenshots are saved to `$TMPDIR/flashcap/` (configurable in Preferences).
  **Not `/tmp`** — that is mode 1777 and readable by every account on the Mac, and
  what this app writes is whatever was on screen. `flashcap_temp_dir()` /
  `create_private_dir()` in `src-tauri/src/lib.rs` are the only way to build and
  create these directories; `create_dir_all` alone is umask-dependent (0755).
- ESC key exits the app
- Arrow tool for annotation (with white stroke, drop shadow options)
- Mask tool: mosaic, blur, fill modes with 8-direction resize handles
- Timer capture: `screencapture -i -T <delay>` via async Rust command (delay configurable in Preferences)
- Clipboard copy support (image-png feature enabled)
- Settings stored in `~/.config/flashcap/config.json` (see Config file)
- The theme is fixed to dark. `src/app.css` sets the html / body background and `color-scheme: dark`
  (so white does not show through when scrolling bounces), and the windows use `theme: Dark` + `backgroundColor`
  (main in tauri.conf.json, Preferences / Licenses in WebviewWindowBuilder) so the frame and the backdrop before the first paint are dark too.
  When you add a window, give it the same two settings.

## Config file (src-tauri/src/config.rs + src/lib/config.ts)

All settings live in a single file, `~/.config/flashcap/config.json` (shared by macOS / Windows),
as a flat JSON object of keys and values. It holds the Preferences items, auto-copy,
the tool settings (`arrow_settings` / `mask_settings` / `shape_settings` / `text_settings` /
`crop_snap`) and the shell commands (`shell_commands`). tauri-plugin-store and
localStorage are not used.

- **Do not write the real path of the home folder** (the file is shared between machines). The frontend
  folds paths to `~` with `collapseHome()` (`src/lib/homePath.ts`) before saving, and Rust's
  `config::expand_home()` expands them. If you add a setting that holds a path, route it through both.
- The Rust reader (`config::get`) does not cache; it reads the file every time. This is so that hand edits and
  content synced from another machine are picked up as they are.
- Writes go through `config_set`, one key at a time, and inside a Rust-side lock it does "read → replace →
  write to a temporary file and rename". **If the JSON is broken, it does not write** (overwriting would wipe
  all the other settings). So as not to break the link when config.json is a symlink (dotfiles management),
  it renames next to the real file the link points to.
- After writing, it emits `config-changed` (the payload is the key) to all windows. The main window
  only reloads the Preferences keys (`PREFERENCE_KEYS`).
- Tool settings are written in batches with `setConfigDebounced` on every change. **Do not write until loading
  has finished (`configLoaded`)** — otherwise the defaults present right after startup overwrite the saved values.

## Shell commands (src-tauri/src/shell_command.rs + src/lib/ShellCommandMenu.svelte)

In Preferences you register several "name, shell, command" entries, and while an image is open you run them from the
terminal button near the right end of the toolbar's first row. macOS only (on Windows neither the button nor the settings field is shown).

- **Pass the image path in the environment variable `IMAGE_PATH`; do not do string substitution.** `${IMAGE_PATH}`
  in the command is expanded by the shell itself. With substitution, a file name opened from Finder such as
  `a;rm -rf ~.png` would be executed as a command.
- The shell is started with `-l -c` (login shell) with the home folder as cwd. A GUI app's
  PATH does not include Homebrew, so this makes it read `~/.zprofile` and the like.
- The frontend passes only the id and the image path; Rust looks the contents up again from the config file.
- Before running, `saveCompositeToFile()` burns in the annotations and cropping (same as copying the path).
- Logs go to `$TMPDIR/flashcap/shell-logs/`, one file per run (stdout + stderr, with the
  command and IMAGE_PATH at the top and the exit status at the end). Even when the shell cannot be started, this is written to the log and
  returned as a failure. Completion / failure is shown with a svelte-sonner toast, and "View log" opens the log.
  `open_shell_log` only opens files directly inside the log directory.

## Frontend Ready Handshake (src-tauri/src/lib.rs)

On a cold start (WebView not yet loaded), `app.emit()` has no recipient and events are silently
dropped. `FrontendHandshake` (`Mutex<{frontend_ready, capture_pending, pending_files}>`) prevents this in one
place by waiting for frontend-ready before emitting. It holds two kinds of work:

- **Start capture** — three routes (`--capture` cold start / single-instance relaunch /
  the macOS `flashcap://capture` URL scheme). Goes through `request_capture()`.
- **Open images** — Finder's "Open With" / dropping onto the Dock
  (both are `RunEvent::Opened`), the single-instance argv, and the cold-start argv.
  Goes through `request_open_files()`.

Points to watch:

- **The routes do not call `show()`**. `request_capture()` only emits `do-capture`.
  The window is shown by the frontend's `captureScreen()` with `show()` + `setFocus()` after the capture finishes.
  → Adding `show()` on the route side causes a show→hide flicker, so do not add it.
  `request_open_files()` also does not show while not ready (you would only see a white window.
  The reason here is showing before the first paint, not flicker, so the situation differs from the capture side).
  **The 2-second failsafe also does not show the window while a capture is reserved or images are being held.**
  Showing it there would break "do not show while not ready" through the back door.
- **The frontend emits `frontend-ready` exactly once, after every listener for held work has been
  registered** (`Promise.allSettled([unlistenDoCapture,
  unlistenOpenFile])` in `+page.svelte`). **If you add an event to be held, add it to this array too.**
  If you forget, you are back to a hard-to-reproduce bug where events are lost only on a cold start.
- Finder's "Open With" arrives as `RunEvent::Opened` whether the app is running or cold-starting
  (no second process starts for a running app). Only `flashcap foo.png` from a terminal
  arrives via argv.
- **When argv contains both `--capture` and images, capture wins**
  (`image_args_for_startup`). The single-instance route returns after `request_capture()` and
  does not look at file arguments, so if only a cold start processed both, the result of the same command would
  depend on the startup state (`loadImageFile()` and `captureScreen()` would run in parallel and the last one would win).
- In the `finally` of `captureScreen()`, the guard flag `isCapturing` is set back to false **after all** the
  `show()`/`setFocus()` awaits have finished. Resetting it earlier lets a `do-capture` arriving during restoration start a new capture
  and interleave.

## Crop Tool (src/lib/CropOverlay.svelte + src/routes/+page.svelte)

- On apply, `imageBase64` is replaced with the cropped PNG, and the annotations are not burned in but translated
  by the crop origin. Annotation coordinates are in natural-resolution pixels, so this translation alone keeps
  `renderComposite()` and each overlay in the same coordinate system.
- **Only masks are clamped to the cropped area**. `getImageData` in `renderComposite()` returns
  transparent black outside the canvas, so if a mask sticking out is left as is, blur burns the alpha in too via
  `putImageData`, and mosaic makes the edge blocks semi-transparent, so **the original image you meant to hide shows through**.
  arrow / shape / text are only clipped by the canvas, so their coordinates can be kept as they are.
- The cropped base image differs from what the file holds (`fileState`, see "Write-back only when the file differs"),
  so `saveCompositeToFile()` writes it; otherwise ⌘C (copy path) / drag would hand over **the uncropped original file on disk**.
  Do not remove the check and always write back (it causes pointless re-encoding degradation in lossy formats such as JPEG).
- The undo snapshot (`EditSnapshot`) also holds the image base64 and dimensions. Undoing a crop that was already written
  back makes the base differ from the file again (it is written on the next write-back); undoing one that was never
  written gets back to what the file holds.
- After replacing the image, call `bumpImageRevision()`. MaskOverlay's mosaic samples from the displayed `<img>`,
  so unless the revision is bumped after decoding finishes, it freezes with a picture taken from the old image.
- While the frame covers the whole image, dragging inside it is treated as "redraw the area". There is no outside of the frame,
  so if it fell back to move there would be no way to redraw.
- If `undo()` replaces the base image, close the crop tool. `Cmd+Z` goes through even while crop is shown,
  so if it stays open, a frame in the old image's coordinates is left sticking out of the new image.

### Snapping to edges (src/lib/edgeSnap.ts)

- Pixel differences are taken over **4 RGBA channels**, but the normalization divisor **stays 3**. Opaque images
  (screenshots = the main use) always have an alpha difference of 0, so as long as we divide by 3 the scores are
  exactly the same as before alpha was introduced. Dividing by 4 would lower the main use's scores by 25% across the board and change what the
  thresholds mean. Without looking at alpha, a boundary where RGB is identical and only alpha differs, such as
  opaque black on a transparent background, would never be picked up.
- Lines are detected with projection profiles (pixel differences summed per column/row). **An absolute threshold alone is not enough** —
  photos and textures produce differences wherever you cut, so every column becomes a candidate and the snap target is effectively random.
  It additionally requires prominence relative to the neighborhood average (`PROMINENCE_RATIO`) to tell them apart.
- The detection result is a list of "lines" (`EdgeSnapRun`), and **each line has two boundaries, start / end**. A 1px border
  creates two boundaries, left and right, and both "cut including the border" and "cut excluding it" are valid intentions,
  so do not round to one of them.
- **The snap tolerance is in screen px (`6 / scale`); detection is in image px**. The two only mesh at
  100% display; when a Retina screenshot is shown scaled down, 6 screen px spread to 25+ image px,
  candidates crowd together, and you can no longer place the frame's edges anywhere other than on lines. So `snapPositions()`
  **thins them out every time based on the display scale** (of lines closer together than 3x the tolerance, only the stronger one is kept).
  Do not bake the thinning into the cached detection result — the scale changes when the window is resized.
- While drawing, if snapping would make the result smaller than `MIN_SIZE`, that axis is not snapped. mouseup
  discards redraws smaller than the minimum size, so snapping would make the whole selection disappear.
  **This is needed for both the end point (`snapEndpoint`) and the start point (`drawAnchor`).** The start point is snapped
  at mousedown, but at that moment the drag direction is not yet known. When you drag from just before a line toward it,
  the span is reduced by however far the start point moved (start 96 snaps to line 100 → dragging to 104 still gives a width of 4).
- Detection runs once per image and is tied to `imageRevision`. It is **synchronous on the main thread**
  (not offloaded to a worker), so it runs after the opened crop tool has been painted.
- **When the image is replaced, also invalidate the cache generation (`cropSnapLinesRevision`) synchronously.**
  `imageRevision` is updated only after waiting for the decode, so if crop is reopened in that gap,
  "generations match (both old)" holds, detection returns early with nothing, and even after the revision
  goes up it is not re-detected (snapping silently stops working).
- ON/OFF is the magnet toggle in the crop toolbar. It is stored as `crop_snap` in the config file.

### Locking the aspect ratio (src/lib/cropAspect.ts)

- The `1:1` / `16:9` toggles in the crop toolbar. They are mutually exclusive, and pressing again releases. **Not remembered
  across sessions** — it would be surprising if cropping were locked on its own at the next launch (handled differently from snapping).
- All geometry is pure functions in `cropAspect.ts` (tests in `tests/crop-aspect.test.mts`). Corner handles and redrawing can be expressed with the same
  `aspectRectFromCorner()` (a redraw is "a corner with the drag start point fixed").
- Fit to the larger axis (cover). Fitting to the smaller one makes the frame shrink and stop following when the
  pointer moves off the diagonal.
- With edge handles, the derived side **keeps the frame's center only while there is room, and slides once it hits the image edge**.
  When dragging the right edge there is no way to decide whether the height should grow up or down, so the center is kept by default.
  However, **do not make keeping the center a constraint (upper bound)** — if "the range you can grow while keeping the center"
  is the upper bound, then when the frame touches an edge it equals the current size and **the handle is completely dead**
  (however far you drag, it is rounded back). Moving the frame to an edge always triggers this.
- **Snapping loses to the aspect ratio**. Only the axis being moved is snapped; the other is derived from the ratio.
  Snapping both axes breaks the ratio.
- **While locked, "is the redraw too small?" cannot be judged from the resulting size**. To keep the ratio,
  the frame automatically grows to the minimum size, so even a mere click produces a MIN_SIZE frame.
  Judge it with `drawMoved` (whether the raw pointer moved by `CLICK_SLOP` or more).
  **Do not reuse `MIN_SIZE` as the threshold here** — even after dragging only 3px, a valid frame is shown
  on screen, so it would vanish the moment you release. The judgement uses coordinates **before** snapping
  (if snapping pulls the end point back to the start point, you would be "not moving" while dragging).

## Undo / Redo (src/lib/editHistory.ts + src/routes/+page.svelte)

The history of annotations and cropping uses snapshots (CYBERNEURA-DEV-1263 added Redo).
⌘Z = Undo, ⌘⇧Z = Redo (on Windows Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y).

- Pushing and popping (`recordEdit` / `stepUndo` / `stepRedo`), key detection (`historyActionForKey`) and
  text-field detection (`isTextEntryTarget`) are pure functions in `editHistory.ts` (`tests/edit-history.test.mts`).
  `+page.svelte` only has `captureSnapshot()` (a copy of the current state) and `applySnapshot()` (applies it; shared by Undo / Redo).
- **Call `pushUndo()` right before an edit**, as before. `pushUndo()` discards the Redo history.
  Undo pushes the current state onto the Redo side before popping, and Redo does the reverse. In the two places where the image is replaced by a different one
  (capture / paste / open file, and switching to video), `clearEditHistory` empties both.
- **While a text-entry field (TEXTAREA / contentEditable / an INPUT of a type you type text into) has focus, do not intercept.**
  ⌘Z / ⌘⇧Z while editing a text annotation act as the field's Undo / Redo (on macOS the native Edit menu's
  `PredefinedMenuItem::undo` / `redo`, on Windows WebView2), and the annotation history does not move.
  **Color pickers and slider INPUTs are not counted as text fields** — focus remains on them after use, so counting them would
  make ⌘Z right after changing a color do nothing.
- The native Edit > Undo / Redo only affects text entry in the WebView (it knows nothing about the annotation history), so
  outside text fields only the JS side acts, and nothing runs twice.
- If **an edit that is not pushed onto Undo** (`updateActiveAttribute`, which changes e.g. the color of the text being typed from the toolbar)
  comes after an Undo / Redo, the Redo history is discarded before the next Undo / Redo (`dropStaleRedo`).
  `undo()` / `redo()` record the annotations' signature (`annotationSignature()`) right after applying via `markApplied`, and compare it with the current signature next time.
  Without discarding, Redo would silently erase that edit. If you add another non-pushed edit, it is caught here as long as it rewrites the annotation arrays.
- Do not make the history `$state` (it is not read from the template; do not wrap the snapshots in proxies).
  If you add Undo / Redo buttons, keep only the counts in a separate `$state`.

## Changing the look of the selected annotation (restyle in +page.svelte, CYBERNEURA-DEV-1320)

Select an annotation after placing it, and change its color, thickness, white outline and shadow from the toolbar (for text: font size, bold, italic; for masks: mode and fill color).
While something is selected, **only that annotation is rewritten, and the settings (the settings for the next annotation drawn = config) are not changed**. With no selection, the settings change as before.

- Each overlay's `selectedId` (and `editingId` for TextOverlay) is `$bindable`, and `+page.svelte` binds it.
  **There is only one selection across all overlays**: when one is selected, an `$effect` calls `deselect()` on the others
  (so that Delete and toolbar changes do not apply to two). Switching tools (`deactivateAllTools`) clears all of them as before.
- The toolbar is given `arrowPanel` / `shapePanel` / `maskPanel` / `textPanel` / `stepPanel` (the selected annotation's values or the settings),
  and if `selectionKind` is set it shows that kind's settings even if the tool is not active. For shapes it shows the fields for the selected type (`selectedShapeType`)
  (select a highlighter while the rectangle tool is active and you get the highlighter's fields). **Toolbar does not rewrite the settings directly with `bind:value`** —
  it passes changes to +page.svelte via `onUpdate…Setting(key, value, continuous)`, which routes them depending on whether something is selected.
- **Undo is one step per change**. Dragging the color picker (a stream of `oninput`) is not pushed while `styleEditKey` (annotation kind:id:attribute) stays the same,
  and is split by the picker's `change`, a different attribute / annotation, a different edit (`pushUndo`), or Undo / Redo. Changes that do not change the value are not pushed.
- Exceptions: **text being typed** (new, or being re-edited after a double-click) affects both the settings and the text being typed, as before
  (`updateActiveAttribute`; text in the middle of being written is a continuation of "the next annotation drawn"). **Spotlight darkness** is
  a single value for all spotlights, so it changes the setting even while something is selected. Whether to switch a mask's mode away from fill is up to the user
  (see the section on automatic redaction of secrets). The highlighter color goes into the shape's `color` (the highlightColor field in the toolbar).
- An annotation just drawn is selected, so touching the toolbar right afterwards changes only that annotation (the settings for the next annotation do not change).
  Steps used to affect "both the selected badge and the settings", but this was aligned with the other annotations.

## Duplicating annotations (src/lib/duplicate.ts, CYBERNEURA-DEV-1321)

- **⌘D / Ctrl+D** (`handleKeydown` → `duplicateSelection` in `+page.svelte`): appends a copy of the selected annotation (`selectedArrow` etc. from
  "Changing the look of the selected annotation") shifted down-right by `DUPLICATE_OFFSET` (16 image px x `annotationScale`), and selects the copy.
  One `pushUndo`. The check `isDuplicateKey` accepts only the OS primary modifier alone (⌘⇧D etc. are different), and it does not react on form controls,
  during IME composition, or on key auto-repeat (the same `isFormControlTarget` as `toolForKey`). ⌘C / ⌘⇧C remain copy path / copy image; there is no copy & paste of annotations.
- **Option / Alt+drag** (at the start of each overlay's `handleMouseDown`): pressing an annotation while holding Option waits with `dragging = "duplicate"`,
  and on the first movement beyond `exceedsDragSlop` it calls `onBeforeMutate` → adds a copy and selects it; from then on the copy moves as a normal move
  (duplicate plus move is one Undo step). Releasing without moving does not duplicate and selects the original. It does not matter whether it was already selected (the pressed annotation is the source).
  **Arrows move as a whole only when duplicating** (`move-all`; a normal arrow drag moves only an end point). Text is excluded while being typed.
- Duplicating a step uses `stepsWithDuplicate` (appends and calls `renumber`). The copy gets the next number, and the original's number does not change.
- Tests are in `tests/duplicate.test.mts` (key detection, offset, step numbers: duplicate → delete → Undo).

## Moving annotations with the arrow keys (src/lib/nudge.ts, CYBERNEURA-DEV-1661)

- An arrow key moves the selected annotation by 1 image px, Shift + arrow by 10, both x `annotationScale` (`nudgeForKey`; `handleKeydown` →
  `nudgeSelection` in `+page.svelte`). All kinds move as a whole, except the magnifier, which moves only its lens (like dragging the lens).
  Like a drag, it is not clamped to the image.
- **Presses in a row are one Undo step** (`continuesNudge`): the same annotation, and the press comes while an arrow key is still held or within `NUDGE_PAUSE_MS` of the
  last release. `nudgeRun` holds the run; `pushUndo`, `restyle`, `undo`, `redo`, opening an image and any pointer press drop it. **If you add
  an edit that does not go through `pushUndo`, drop `nudgeRun` there too.**
- Not intercepted: other modifiers, form controls (`isFormControlTarget`), IME composition, while typing a text annotation, cropping, selecting an OCR area,
  dragging (`pointerHeld`; a drag overwrites the position), capturing or recording, and while the sidebar or the chat has focus (`canNudge`). With nothing selected the key is left alone (it scrolls a zoomed view).
- The overlays cancel `mousedown`, which keeps the focus where it was. `releaseFocus` (capture `pointerdown` on the viewport) blurs an element outside the
  viewport, so that the keys reach the annotation after picking a thumbnail or a toolbar field.
- **A new annotation kind must be added to `nudgeSelection` too.** Tests are in `tests/nudge.test.mts`.

## Line shape of the arrow tool (src/lib/arrowShape.ts, CYBERNEURA-DEV-1402)

The arrow has a shape, `Arrow.head` / `ArrowSettings.head`: `"start"` (arrowhead at the drag start point, the Skitch style) or `"none"` (a plain line).
There is no separate line tool; the line is the arrow tool with `head: "none"`, so hit testing, moving, ⌘D / Option+drag duplication,
restyle and `annotationScale` are all the arrow's.

- **Existing settings and arrows read as `"start"`** (`parseArrowHead` for `arrow_settings.head` in the config file; unknown values too.
  `hasArrowHead` treats a missing field as a head).
- The shape toggle is in the arrow tool's settings in the toolbar. With an arrow selected, it restyles only that arrow (one Undo step).
- Key `A` selects the arrow tool with the arrow shape and `L` with the line shape (`toggleArrowToolWithHead`; pressing the key for the
  current shape again leaves the tool). The toolbar's arrow button keeps the current shape.
- **The screen (`ArrowOverlay.svelte`) and the export (`renderComposite`) both skip the head and start the line at the start point** when
  `hasArrowHead` is false. The ends are round (`lineCap = "round"`) in both.
- Shift while drawing or dragging an end point snaps to 0 / 45 / 90 degrees around the other end (`snapEndpoint`; for both shapes).
- Tests are in `tests/arrow-shape.test.mts`.
- **`"both"` (CYBERNEURA-DEV-1591)** puts a head at the end too, for dimension lines and ranges ("from here to here"). Toolbar button
  between Arrow and Line (`bi-arrows`); no key of its own. `parseArrowHead` reads it from the config, `editableProject`
  keeps it (an older Flashcap opens such a project flat, like any value it does not know). `arrowGeometry` returns it as `endHead`:
  the start head of the same arrow drawn the other way round (`headAt` with S and E swapped; the control point through the same bend
  is the same either way), and the shaft is cut half a head inside both heads. The heads shrink to half the line each when the line is shorter than two heads (`pathLength`). Draw heads with `arrowHeads(geo)` (screen: one
  polygon each; export: both triangles in one path), not `geo.head` alone. The agent's type is `double_arrow` (`(x1, y1)` = start).

### Bent arrows and lines (`Arrow.bend`, CYBERNEURA-DEV-1543)

`Arrow.bend?: { x, y }` (image natural-resolution px) is the point the curve passes through at its middle; missing = straight.
There is no new tool or key: a selected arrow / line shows a third, smaller handle at its middle, dragging it bends the arrow,
double-clicking it (or dragging it back within `STRAIGHTEN_SNAP_PX` screen px of the straight line's middle) straightens it.

- **The curve is a quadratic Bezier whose control point is derived from `bend`** (`arrowControlPoint`: `C = 2 * bend - (S + E) / 2`),
  so the handle sits on the drawn line. Do not store the control point instead.
- **The screen and the export draw the same thing from one function**: `arrowGeometry(arrow, headSize)` returns the shaft as SVG path
  data and the head triangle. `ArrowOverlay.svelte` puts the string in `<path d>`, `renderComposite` strokes `new Path2D(shaft)`.
  A straight arrow gets the same numbers as before bends existed (`M … L …`, pinned by the tests). Do not compute the shaft or the head
  anywhere else.
- The head points away from the point of the curve one head length along (its base sits on the curve) — not along the tangent at the
  start, which detaches the head when the bend is close to the start. The shaft starts half a head inside the head, like the
  straight arrow (earlier when a tight bend leaves the triangle before that: the start is always inside the head); for a curve that is the same curve cut at the matching `t` (de Casteljau), so the middle stays on `bend`.
  With a head at both ends the piece between `t0` and `t1` is taken (control point = the blossom `B(t0, t1)`); each trim stops at
  the bend (`t <= 0.5` from its end), so they never cross.
- Hit testing uses the flattened curve (`distToArrow` / `arrowCurvePoints`, 16 segments), so a bent arrow is picked on the line the user sees.
- Moving an end keeps the bend's offset from the middle of the straight line (`withArrowEnd`). `offsetArrowCopy` (⌘D, Option+drag, the
  shift after a crop) moves `bend` too. Straightening removes the key (`straightenedArrow`) rather than setting it to `undefined` — the
  arrows are compared as JSON for Undo / the write-back check.
- Saved projects: `bend` is optional in `editableProject.ts`; a present value that is not `{ x, y }` finite numbers opens the image flat.
- The bend drag pushes its Undo entry on the first move that changes the arrow, not on press, so a double-click is one Undo step
  and a nudge inside the snap range leaves Undo / Redo alone.
- The middle handle is shown and hit only when it is `BEND_HANDLE_CLEARANCE_PX` screen px clear of both end handles
  (`bendHandleClear`); otherwise a press on it would grab an end. A short arrow is lengthened first.

## Freehand pen (src/lib/stroke.ts + src/lib/StrokeOverlay.svelte, CYBERNEURA-DEV-1401)

A dragged line kept as `Stroke.points` (image natural-resolution px) in its own array, `strokes` in `+page.svelte`.
The palette button is `bi-pencil`, right after the arrow, and the key is `P`.

- **The pen has no settings of its own.** It is drawn with the arrow tool's `color` / `thickness` / `whiteStroke` / `dropShadow`
  (`arrow_settings`), and the toolbar shows the arrow settings without the arrow / line shape buttons while the pen is active or a stroke is selected.
  With a stroke selected, `updateArrowSetting` restyles only that stroke (selection kind `"stroke"`; `head` is ignored).
- **Thinning and smoothing**: while drawing, a point closer than `STROKE_MIN_STEP` screen px to the last kept point is dropped
  (`appendStrokePoint`), and the release position is always added (`finishStrokePoints`). A stroke shorter than 5 image px is discarded (like the arrow).
  `strokePath` turns the points into SVG path data with midpoint-smoothed quadratic Béziers that start and end on the real points.
- **The screen and the export draw the same path string**: `<path d>` in `StrokeOverlay.svelte` and `new Path2D(strokePath(...))` in
  `renderComposite`. Round caps and joins in both; thickness, white border (+4) and shadow are multiplied by `annotationScale` like the arrow,
  and the shadow goes on the white border if there is one, otherwise on the body (the shared offscreen `transferWithShadow`).
- **Stacking order**: `StrokeOverlay` sits right above `ArrowOverlay`, and the export draws strokes right after the arrows.
- **Pointer handling is StepOverlay's**: the whole svg takes the pointer only while the pen tool is active; otherwise only invisible hit paths
  (`pointer-events="stroke"`, width = drawn width x 2 + 12 screen px, the same tolerance as `hitsStroke`) do, so this overlay does not steal
  presses meant for the arrows below. Move / up are received on window, and a press on the image outside the svg clears the selection.
- Pressing a stroke selects it; dragging it moves the whole stroke, with `pushUndo` on the first movement beyond `exceedsDragSlop` (not on press).
  Option / Alt+drag duplicates, ⌘D duplicates (`offsetStrokeCopy`), Delete / Backspace removes. Cropping translates the points (not clamped, like arrows).
- Hit testing is the distance to the drawn curve (`distToStroke` over `strokeCurvePoints`, the quadratics flattened at 8 steps), with the arrow's
  tolerance (drawn thickness x `annotationScale` + 6 screen px). **Not to the polyline through the kept points** — at a sharp corner the smoothed curve
  cuts inside by half a segment, so a press on the visible line could miss.
- **Undo is pushed when a new stroke is committed (mouseup), not on press** (a click that draws nothing must not add an empty step or drop Redo).
- When the image is replaced (`applyScreenshotResult`), `cancelGesture()` drops a line being drawn so it does not land on the new image.
- Tests are in `tests/stroke.test.mts`.

## Magnifier (src/lib/magnify.ts + src/lib/MagnifierOverlay.svelte, CYBERNEURA-DEV-1482)

An enlarged callout: `Magnifier` holds the source area (`sx, sy, sw, sh`) and the lens (`tx, ty` + `zoom`; its size is the source size x zoom),
all in image natural px, in its own array `magnifiers` in `+page.svelte`. Toolbar `bi-zoom-in` after the step tool, key `Z`
(⌘Z / Ctrl+Z stay Undo: `toolForKey` ignores modified keys).

- **Settings**: `magnifier_settings` = `zoom` (1.5 / 2 / 3 in the toolbar; 1–8 accepted, `parseMagnifierZoom`), `shape` (`rect` = rounded / `circle`)
  and `connector`. **The frame's color / thickness / white border / shadow are the rectangle tool's `shape_settings`** (like the pen uses the arrow's),
  copied into the magnifier when it is placed; with a magnifier selected, every field restyles only it (`updateMagnifierSetting`, selection kind `"magnifier"`).
- **Placing**: drag the source (at least `MIN_MAGNIFIER_SOURCE` px both ways); `placeLens` puts the lens below-right with a gap, or left / above when it would
  leave the image, or pushes it inside. Undo is pushed on mouseup, not on press.
- **Editing**: the whole lens and the source's outline (not its inside, so annotations drawn on the source stay pressable) are hit areas (`magnifierAt`:
  the last magnifier first and, within one, the lens before the source — the drawing order; the outline tolerance uses that magnifier's thickness).
  Dragging the lens moves the lens, dragging the outline moves the source; the selected magnifier has a handle at each one's bottom-right
  (lens handle = zoom, `zoomForLensHandle`; source handle = source size, `sourceForHandle`). Option+drag duplicates (source and lens together), ⌘D
  duplicates (`offsetMagnifierCopy`), Delete removes, crop translates both. Pointer handling is StrokeOverlay's (the svg takes the pointer only while the tool is active).
- **What the lens shows is the base image with the masks applied** — never the raw image, so a mask over the source stays a mask in the lens.
  `applyMasks()` (the export's mask code, moved out of `renderComposite`) is shared: the export enlarges `buildMaskedBase(img)` with
  `drawImage(source → lens)`, and the screen shows the same canvas as a blob URL in an SVG `<image>` (`lensImageTransform`) clipped to the lens.
  The screen's copy is rebuilt 150 ms after the image / masks / mask settings change, and **the lens is gray while it is being rebuilt or while a new mask
  is being drawn** (`MaskOverlay`'s `onDraftingChange`; the draft is not in `masks` yet) — never the stale or unmasked picture. It is a **data URL, not a
  blob: URL** (the CSP's `img-src` has `data:` only). The rebuild depends on `hasMagnifiers` (a boolean), so moving a lens does not trigger it.
  With no masks the screen uses the image URL and the export the decoded image directly. Highlighters, spotlights and other annotations are not in the lens.
- `applyMasks` clamps each mask to the canvas before blurring / pixelating (outside the canvas `getImageData` is transparent, which used to burn
  semi-transparent blocks in and let the original show through at the image edge — in the export too, before the magnifier).
- **Stacking**: `MagnifierOverlay` sits between `StrokeOverlay` and `StepOverlay`, and the export draws magnifiers after the pen strokes and before the steps.
  Per magnifier: connector, source frame, the filled lens (it carries the shadow), the clipped image, the lens frame. The connector runs between the two
  outlines along the line between their centers and is omitted when they overlap (`connectorSegment`).
- Thickness, white border (+4), corner radius (8) and shadow scale with `annotationScale`. Canvas frames use `framePath` (arcTo / ellipse), the SVG
  uses `<rect rx>` / `<ellipse>` with the same `frameRadius`.
- Editable projects carry `magnifiers` (missing = none; sizes must be positive and the zoom within 1–8). Tests are in `tests/magnify.test.mts`.

## Single-letter tool keys (src/lib/toolShortcuts.ts)

A single letter with no modifier switches the annotation tool (CYBERNEURA-DEV-1265). `A` arrow / `L` line (the arrow tool with the line shape) / `P` pen / `R` rectangle / `E` ellipse /
`H` highlighter / `S` spotlight / `N` step / `Z` magnifier / `T` text / `M` mask / `C` crop. Same keys on macOS and Windows.
These are not app-wide global hotkeys, only keydown while the window has focus.

- The table `TOOL_SHORTCUTS` and the check `toolForKey` are pure functions (`tests/tool-shortcuts.test.mts`). The last branch of
  `handleKeydown` in `+page.svelte` calls it, and `toggleToolByShortcut` calls **the same `toggle…Tool` as the toolbar button**
  (pressing again turns it off). The key labels in the tooltips come from the same table (`toolShortcutLabel`).
- **Conditions where it does not react**: with a modifier (⌘ / Ctrl / Alt / Shift) (to let ⌘C and friends through), when focus is on
  INPUT / TEXTAREA / SELECT / contentEditable (while typing a text annotation, the path field, the thickness select — a select jumps
  to options on letter keys, so reacting would affect both), during IME composition (`isComposing` / `key === "Process"`), on key auto-repeat,
  when there is no image or in video mode, and while capturing or recording.
- **If you add a tool, add a key too.** Even the same letter as an existing ⌘ shortcut (C / V / S / Z / Y) does not
  conflict without the modifier (`C` is used for crop). Esc / Enter / Delete are used by other branches and by each overlay, so do not assign them.
- The check differs from Undo / Redo's `isTextEntryTarget` (`editHistory.ts`): that one only looks at text-entry fields because it should still work
  when focus remains on a color picker or slider. This one stops on all form controls.

## Text annotations (src/lib/TextOverlay.svelte + src/lib/textHit.ts)

- **A single click "selects" / "moves"; re-editing is a double-click** (CYBERNEURA-DEV-695).
  Pressing an already-selected one starts a move, so a branch that enters editing on mousedown would
  never be reached even if written (that used to be the case: the branch remained, but the move start before it
  returned). The only entry point to editing is `ondblclick`.
- **Call `onBeforeMutate` (= push undo) on the first actual movement, not on press.**
  Calling it on press pushes a "nothing changed" state onto undo every time you re-select or double-click.
  Whether it moved is decided by `exceedsDragSlop`, 2px, the same as `CLICK_SLOP` in
  `CropOverlay`. Exact equality (dx === 0) is not enough —
  the second press of a double-click also starts a move, so if the finger wobbles 1px the text shifts.
- **Undo for rewriting text is also pushed only once, on the first input.** `handleEditInput` calls
  `onTextsChange` on every keystroke, so pushing there each time would make undo roll back keystroke by keystroke.
  Conversely, if nothing is ever pushed, ⌘Z right after rewriting rolls back **a different operation**. Newly created ones
  are already pushed in `handleMouseDown`, so only rewrites of existing annotations are pushed here.
- Hit testing and boxes are in `textHit.ts`. Which one to select, which one to edit and which cursor to show are
  all decided by these boxes, so they are written in a form that needs neither the DOM nor a mouse, and can be called directly from the tests (`tests/text-hit.test.mts`).
  **Do not measure the actually rendered glyphs** — `getBBox()` only answers after rendering, and calling it on every mouse move would trigger a layout recalculation every frame.

### Text being typed (`commitTypedText`, CYBERNEURA-DEV-1767)

A new text exists only in TextOverlay's `pendingText` until it is committed, and leaving the input does not commit it (so that its
color and size can be changed from the toolbar while typing). So a picture drawn meanwhile would lack letters that are on the screen.

- **Every path that hands the picture out commits first**: `commitTypedText()` before `renderedState()` / `renderComposite()` (Copy image,
  ⌘S, Pin to Screen); `saveCompositeToFile()` without bytes does it itself (copy path, drag, shell commands, write-back).
  A new one must do the same. It commits like Esc: an empty text is dropped, and the selection stays.
- Paths that replace the image use `deselect()` + `tick()` instead, before the write-back and again before the last comparison.
- ⌘S, ⌘⇧C and ⌘⇧P are let out of the input (`handleEditKeyDown`); the other keys stay in it (⌘C copies the selected letters).
- Letters still in IME composition are committed as shown, on every path.

### Text background (src/lib/textBox.ts, CYBERNEURA-DEV-1481)

`TextAnnotation.background` / `backgroundColor` (also in `text_settings`; default OFF / `#FFFFFF`) put one rounded box behind all the lines.

- **The screen and the export draw the same box**: `textBackgroundBox(textLayout(t, k), measureTextLines(ctx, t, k))`.
  The widths and the font ascent / descent come from a canvas 2D context set to `textFont()` — TextOverlay keeps its own
  measuring canvas, `renderComposite` uses its own context. Same font string → same numbers. The screen draws `<rect rx>`,
  the export `roundedRectPath` (arcTo; the radius is clamped in `textBackgroundBox` so both corners match).
  Each font + text is measured once (TextOverlay caches the measurement), so moving / hovering only redoes arithmetic.
  A boxed text is hit on `textHit.ts`'s box **or** its background box, and the selection frame covers both.
- **Both paths put the lines on the alphabetic baseline `y + fontPx + i * lineHeight`** (`textLayout`). Until 0.25.0 the
  export used `textBaseline = "top"` at `y + i * lineHeight` while the SVG used the baseline, so exported text sat
  about 0.1–0.2 em higher than on screen. The export now matches the screen for every text annotation, not only boxed ones.
- **The export draws arrows after masks, shapes and text** (the screen order: `ArrowOverlay` is above `MaskOverlay` /
  `ShapeOverlay` / `TextOverlay`). Until 0.25.0 arrows were drawn first, so a mask blurred / covered an arrow in the export only,
  and a background box would have hidden arrows that are on top on screen.
- The background color is only `#rgb` / `#rrggbb` (`parseTextBackgroundColor`, for `text_settings` and editable projects): SVG and the
  canvas disagree on invalid colors (SVG draws nothing; the canvas ignores the assignment and keeps the previous `fillStyle`).
- The toolbar while re-editing a text (double-click) shows the settings, not that text's values — the same as the other text attributes
  (see "Changing the look of the selected annotation": text being typed affects both).
- Padding (0.3 em / 0.15 em), radius (0.25 em) and the shadow scale with the drawn font size, i.e. with `annotationScale`.
  With the background on, the white border is not drawn and the shadow goes on the box (the shape's shadow numbers: blur 4, offset 2, 0.5).
- Older editable projects without the fields read as OFF (`parseProjectAnnotations` → `withTextBackgroundDefaults`); a present value of the
  wrong type rejects the project like any other field. Tests are in `tests/text-box.test.mts`.

## Toolbar layout (src/lib/Toolbar.svelte + ToolSettingsBar.svelte + ToolPalette.svelte)

Every button has to be reachable in a narrow window, so the toolbar is three bars. "The toolbar" elsewhere in this file means all of them.

- Layout: the first row spans the window. Below it is the saved-images sidebar, and right of the sidebar the editor pane: the settings row on
  top, under it the palette, the image and the chat.
- **`ToolPalette`** (left edge of the editor pane, `w-12`): the drawing tools, one button each. It does not scroll (overflow would clip the tooltips): the window's `minHeight` (600) leaves room for all
  buttons: 89 for the two rows + 444 for the palette + 32 for the title bar, which macOS counts in the window's height. **If you add a tool, check that it still fits** (32px + 4px each).
- **`Toolbar`** (first row): saved images, zoom, file, OCR, capture, shell commands, chat.
- **`ToolSettingsBar`** (second row, `h-10`): the settings of one kind (`panel`): crop, else the selected annotation's, else the active tool's.
  **It is always shown, also when empty** — if it came and went, the image would jump on every tool change.
- The palette and the second row are not shown in video mode.
- **What does not fit in the first row goes to the "…" menu** (`toolbarOverflow.ts`): `OVERFLOW_ORDER` (save folder, pin, OCR, record, timer) is
  the order of hiding; capture and copy always stay. It is computed from fixed widths, not measured, so **the constants there must match the CSS**
  (`px-3`, `gap-2`, `w-8`, `w-13`), and `toolbarContents` must count every button. If you add a button to the row, add it there; the test compares the count with
  `Toolbar.svelte` and checks that every combination fits in `minWidth` (680, `tauri.conf.json`).
- With the sidebar and the chat both open in a narrow window, **the chat pane shrinks** (`w-90` down to `min-w-64`) and the viewport keeps
  `min-w-28`: sidebar 224 + palette 48 + viewport 112 + chat 256 = 640, within `minWidth`. A viewport without room for the image would make
  `fitScale` return 1 (100%). `minWidth` is 680 because the settings row next to the sidebar (456px) has to hold the widest settings (crop, magnifier).
- The three OCR actions are one menu. Popovers in the first row are all `ToolbarMenu.svelte` (outside click, Esc without closing the window).
- Shared styles (`.tool-btn`, `[data-tooltip]`, `.menu-item`) are in `toolbar.css` under `.toolbar-ui`.

## Toolbar icons

Icons are unified on Bootstrap Icons (the `bootstrap-icons` package, with the CSS font imported in `app.css`)
(CYBERNEURA-DEV-1215 replaced the ones that were "not intuitive". The policy is to use an existing library rather than drawing our own).
The mapping is as follows, and **do not reuse a similar glyph for a different meaning** (eye-slash = hide, incognito = automatically hide secrets,
layout-sidebar = saved images, image = this image).

| Button | Icon | Meaning |
|---|---|---|
| Thumbnail browser | `bi-layout-sidebar` | Show / hide the sidebar with the saved images |
| Arrow / rectangle / ellipse / step / text | `bi-arrow-up-right` / `bi-square` / `bi-circle` / `bi-1-circle-fill` / `bi-fonts` | The shape of the thing being drawn |
| Arrow shape: arrow / double-headed / line | `bi-arrow-up-right` / `bi-arrows` / `bi-slash-lg` | In the arrow tool's settings (with an arrowhead / heads at both ends / a plain line) |
| Pen | `bi-pencil` | Freehand line (next to the arrow) |
| Magnify | `bi-zoom-in` | Enlarged callout of an area (after the step tool). The connector toggle is `bi-bezier2`; zoom and lens shape are selects |
| Highlighter | `bi-highlighter` | Semi-transparent fill that makes text stand out (a type of the shape tool, like rectangle / ellipse) |
| Spotlight | `bi-brightness-high` | Darkens outside the area (a type of the shape tool). The darkness picker is `bi-moon` |
| White outline / shadow | `bi-border-outer` / `bi-shadows` | Outline / shadow (shared by the four tools) |
| Bold / italic | `bi-type-bold` / `bi-type-italic` | |
| Text background | `bi-card-text` | Rounded box behind the text (the color picker next to it appears only while it is on) |
| Mask | `bi-eye-slash` | Hide. Modes are `bi-grid-3x3-gap-fill` (mosaic) / `bi-droplet-half` (blur) / `bi-paint-bucket` (fill) |
| Redact sensitive text | `bi-incognito` | Automatically hide secrets (macOS). In the mask tool's settings |
| Crop / snap | `bi-crop` / `bi-magnet` | |
| Image border | `bi-aspect-ratio` | The edge of the whole image (`bi-border-outer` is the white outline of an annotation) |
| Open save location | `bi-folder2-open` | |
| Drag to hand over | `bi-box-arrow-up` | Share (the same arrow as macOS sharing) |
| Pin to screen | `bi-pin-angle` | Keep this image on top of all windows (right after copy image) |
| AI chat | `bi-chat-dots` | Show / hide the chat pane (right end; only while AI chat is ON in Preferences). `bi-chat-dots-fill` while the agent is answering with the pane hidden |
| Copy path / copy image | `bi-link-45deg` / `bi-clipboard` | Path (reference) / image to the clipboard (`bi-image` is not used because its picture is easily confused with "this image". CYBERNEURA-DEV-1309) |
| OCR: whole image / select an area / capture the screen | `bi-body-text` / `bi-textarea-t` / `bi-bounding-box` | Text / an area within the image / an area on screen. Items of the OCR menu, whose button is `bi-body-text` |
| More | `bi-three-dots` | What does not fit in the first row |
| Timer capture / capture / record | `bi-stopwatch` / `bi-camera` / `bi-record-circle` | |

The temporary success indicator is `bi-check-lg`, and in-progress is `bi-arrow-repeat` (spinning).

## Highlighter (src/lib/highlight.ts + src/lib/ShapeOverlay.svelte)

A semi-transparent filled rectangle that makes text or lines stand out (CYBERNEURA-DEV-1264). It is the third `ShapeType`, `highlight`, and
placing, moving, resizing, Delete and Undo reuse the rectangle's behavior as is (it goes into `shapes`). In the toolbar it is
`bi-highlighter`, next to the ellipse. No smart highlighting that relies on text recognition has been added.

- **The color is `shape_settings.highlightColor`** (default `#ffe600`). It is separate from the stroke color (`color`) so that
  the highlighter does not turn red while the frame setting is red. Thickness, white outline and shadow are not shown for the highlighter, and `whiteStroke` / `dropShadow` are set to false when placing.
- **How it is composited is decided per area by `highlightPaint()`**: on a light background, multiply (the background gets colored, black text stays as is);
  on a dark background whose average luminance is below `DARK_LUMA_THRESHOLD` (dark-mode screens), normal compositing at opacity 0.4
  (with multiply the background just gets darker and no color shows). The average luminance is taken from a `LumaMap`, the image shrunk to 256 cells on its long side.
  **The screen (`lumaMap` prop of `ShapeOverlay`) and the export (`renderComposite`) both go through the same function and a map built the same way
  (`buildLumaMap`).** Changing the decision on only one side makes what you see and the saved image disagree.
  The map is only built while there is a highlighter or the highlighter tool is active.
- **On screen it is drawn not in the svg but as a `<div>` with `mix-blend-mode`** (`src/lib/HighlightLayer.svelte`. Display only;
  interaction is received by ShapeOverlay's svg, which draws only the selection frame and handles). Whether mix-blend-mode applied to an element inside an svg
  blends with an `<img>` outside the svg depends on the rendering engine, so we do not rely on it (it blended in Chrome; WKWebView is unverified).
  For the div approach, the structure "a div layered over an img inside a container with transform + overflow-hidden" was rendered in Chrome and confirmed to match the same picture
  drawn on a canvas with `multiply` / `globalAlpha` (multiply on a light background, 0.4 on a dark background,
  and also that multiply on a dark background shows no color).
- **The stacking order is just above the image and below masks. The highlighter is not shown in mask areas.** `HighlightLayer` sits between `<img>` and
  `MaskOverlay` (rectangle, ellipse, text, arrow and step are higher still), and cuts out the mask rectangles with `clip-path`
  (`highlightClipPath` → `subtractRects`). Placing it underneath is not enough: fill and mosaic cover from above, but **the blur
  preview uses `backdrop-filter`**, which blurs the picture below as is, so a remaining highlighter would mix its color in.
  **The export cuts out the same rectangles (`roundedMaskRect`) too**: after the masks (and the image border), each highlighter is painted onto a small layer,
  the mask rectangles are `clearRect`ed, and then it is composited. Drawing without cutting out would put the highlighter on top of the masks.
  Only the one being drawn is drawn by ShapeOverlay itself (it appears above masks only until it is committed).
- Hit testing is anywhere inside (`hitsHighlight`). Unlike the rectangle, which only reacts near its stroke.
- The `type` in the settings is checked with `parseShapeType`, and unknown values fall back to `rect` (`pick` only checks typeof).
- Tests are in `tests/highlight.test.mts` (type validation, the map, average luminance, switching the compositing, hit testing).

## Spotlight (src/lib/spotlight.ts + src/lib/SpotlightLayer.svelte)

Darkens outside the enclosed area (CYBERNEURA-DEV-1322). It is the fourth `ShapeType`, `spotlight`, and placing, moving,
resizing, Delete and Undo reuse the rectangle's behavior as is (it goes into `shapes`). In the toolbar it is
`bi-brightness-high`, next to the highlighter, and the single-letter key is `S` (⌘S / Ctrl+S with the modifier remain save).

- **The darkness is a single value, `shape_settings.spotlightDarkness`** (default 0.5; 30 / 50 / 70 / 85% in the toolbar). It is not
  stored per shape (the dark area is one layer for all spotlights). Changing it also affects spotlights already placed, and it is not pushed onto Undo.
  The value from the config file is checked to 0 < x <= 1 with `parseSpotlightDarkness`. Color, thickness, white outline and shadow are not used (false when placing).
- **The area to darken is returned by `spotlightDarkRects()` as "the whole image − (union of spotlights ∪ masks)", as non-overlapping
  integer rectangles** (reusing `subtractRects`). The screen (`SpotlightLayer`'s clip-path) and the export (`renderComposite`'s
  fillRect) both go through this function. Do not switch to punching holes with clip-path evenodd — where two holes
  overlap, the overlap goes dark again. Rounding to integers avoids seams between adjacent rectangles (thin anti-aliased lines).
- **The stacking order is above the highlighter and below masks. Arrows, frames, text and steps are not darkened** (`SpotlightLayer` sits between
  `HighlightLayer` and `MaskOverlay`; in the export it comes right after the highlighter). Mask areas are not darkened (like the highlighter,
  masks take priority. The blur preview uses backdrop-filter, so a remaining dark area would disagree with the export).
- The one being drawn is passed to `shapeDraft` in `+page.svelte` via `ShapeOverlay`'s `onDraftChange` and
  added to `SpotlightLayer` (the dark area is computed from all spotlights together, so ShapeOverlay cannot draw it alone).
- Hit testing is anywhere inside (reusing `hitsHighlight`). Coordinates are natural-resolution px with no thickness, so Retina's
  `annotationScale` is irrelevant.
- **Inside the `.ts` modules in `src/lib`**, when importing values from another `.ts` module, write the extension, as in `./highlight.ts`
  (tests load them directly with `node --experimental-strip-types`, and node does not add extensions; see tsconfig's
  `allowImportingTsExtensions`). Imports from `.svelte` files are resolved by vite and never read by node, so they can stay extensionless as before
  (`./spotlight` / `$lib/spotlight`). Tests are in `tests/spotlight.test.mts`.

## Image border (src/lib/imageBorder.ts + src/lib/ImageBorderLayer.svelte, CYBERNEURA-DEV-1662)

A thin line along the edge of the whole image, turned on and off with a button at the end of the palette. 1 image px x `annotationScale`, default
light gray; only the color can be changed.

- `imageBorder` (`{ color }` or null) in `+page.svelte` is **part of the document**: in the Undo snapshot, `annotationSignature`, the
  `editRevision` effect, `hasAnnotations` (= something has to be rendered) and the editable project (`border` next to the annotation lists;
  missing = none, invalid = the image opens flat). There is no position, so it follows the image size (after a crop it is on the new edge).
- Drawn inside the image; the size never changes. Order: above the masks, below every annotation, highlighter and spotlight included.
  `renderComposite` therefore draws masks → border → highlighter → spotlight (those two leave the mask areas out). On screen the masks are above the highlighter, so
  `ImageBorderLayer` is placed twice: at the bottom without the mask areas (a blur mask samples what is below it), and above the masks for those areas only. Both fill `imageBorderRects`. Magnifiers enlarge the masked base image, without the border.
- It is not an annotation: it cannot be selected, the agent's `list_annotations` does not have it, and its color is in the settings row while neither a tool nor
  an annotation is using the row (turning it on leaves the current tool for that reason).
- **"Add a border to new images"** (Preferences, `image_border_always`, default OFF): `applyScreenshotResult` adds it to captures and pasted images, not to
  opened files (looking at a file must not change it). It is set after `fileState`, so the file counts as different until
  `finishBorderedImage` has written it, which happens at once. Not an Undo step (the button removes it).
- **The auto-copy of such a capture is done by the page** (`finishBorderedImage`), after the write: the path must not be on the clipboard before the file has
  the border, and the copied image has to have it. Rust reads the setting once per capture and says so in the result (`add_border`; `copy_after_capture` then does nothing).
- Tests: `tests/image-border.test.mts`, `tests/editable-project.test.mts`.

## Automatic redaction of secrets (src/lib/sensitiveText.ts + src-tauri/src/ocr_lines.rs)

"Redact sensitive text" in the mask tool's settings (`bi-incognito`; macOS only, like OCR.
CYBERNEURA-DEV-1210). The `ocr_image_boxes` command (`ocr.rs`) returns, per line recognized by `ocr.swift --json`,
`{ text, box: [x, y, w, h] }` (image pixels, top-left origin), and the frontend's `findSensitive` picks lines containing
emails / IPv4 / prefixed tokens (`sk-` `ghp_` `gho_` `xox[abp]-` `AKIA`) / JWT-like strings / alphanumeric strings of 16+ characters
(containing both digits and letters; ordinary long words and digit-only IDs are not picked up) / card numbers passing Luhn,
and adds a `MaskRect` with that box expanded by 2px on every side to `masks` (subject to `pushUndo`). If there are none,
a toast says so.

- **The mode of automatic masks is always `fill`, regardless of the mask settings** (`redactMaskStyle`, CYBERNEURA-DEV-1253).
  Mosaic does not apply annotationScale to masks, so on Retina it gets as fine as 7px blocks = 3.5 logical px, and
  monospaced tokens could potentially be recovered with Depix-style techniques. Blur can also be readable depending on the radius. If a feature that
  "automatically hides secrets" placed reversible masks, it would betray people who share thinking they were hidden. The color is the mask setting's color, but if it is not an opaque
  `#rgb` / `#rrggbb`, black is used (hand-editing config.json could put `transparent` etc. in there). Changing the mode of
  individual masks by hand after they are placed is left to the user.

- `ocr.swift --json` is not combined with `--region` (with a region, the boundingBox is relative to the region). The Rust side always
  calls it on the whole image. The output without `--json` (newline-separated strings) is unchanged.
- The output format is pinned by the tests of `parse_ocr_lines` in `ocr_lines.rs` (Swift cannot run on this host).
  When changing the format, fix the Swift and the Rust tests together.
- The OCR input is the base image without annotations (`imageBase64`). It also picks up text already hidden by masks, so pressing twice stacks
  masks in the same place (harmless as long as it stays hidden).
- The IPC command `ocr_image_boxes` is registered in `APP_COMMANDS` in `build.rs` and in `capabilities/default.json`.

## Annotations on Retina captures (`annotationScale`, CYBERNEURA-DEV-1237)

Annotation coordinates are in the image's natural-resolution px, so as is, lines and text would look half-size on Retina captures.
A captured image carries `ScreenshotResult.annotation_scale` (2 or 1), and `annotationScale` in `+page.svelte`
multiplies the thickness, white outline, shadow, text and step size by it **only when drawing**.

- **Keep the `thickness` / `fontSize` / `size` values as the toolbar values.** If the multiplied values were saved in the annotation,
  syncing with the toolbar (changing the attributes of the selected annotation) would lose or double the scale.
- **There are two drawing paths, `renderComposite` and each overlay, and both apply it.** Hit testing
  (the `annotationScale` argument of `textHit.ts` / `steps.ts`, the arrow and shape thresholds) uses the same scale.
- It is not applied to masks (mosaic granularity, blur radius). They are neither lines nor text, and the Preferences values mean image px.
- Detection: `png_density_scale` in `share_scale.rs` (the PNG pHYs; macOS screencapture writes 144 dpi on Retina
  and 72 dpi at 1x) → if absent, the scale of the monitor showing the main window (Windows). **Do not decide from the monitor alone** —
  with a MacBook + a 1x external monitor, the monitor captured and the monitor holding the window disagree.
  Unlike `should_scale_down`, it does not compare against the logical size (small Retina area selections are drawn at 2x too).
- Images opened by paste / from a file / from the sidebar are always 1 (the capture scale is unknown. The PNGs Flashcap writes back
  have no pHYs, so using pHYs on a reopened image would not be consistent).
  Exception: a reopened image whose editable project is restored takes the scale saved in the project (see Editable reopen).

## Downscaling for sharing (src-tauri/src/share_image.rs + share_scale.rs)

"Share at 1x" in the Save Location section of Preferences (`share_scale_down` in the config file, default OFF.
CYBERNEURA-DEV-1211). When ON, **only images handed off for sharing** — ⌘⇧C image copy / drag from the toolbar
(`copyImage` / `handleDragFile` in `+page.svelte` → `make_share_image`) and the image mode of auto-copy after capture
(`decode_image` in `auto_copy.rs`) — are halved if they were captured on a Retina (scale 2 or higher) monitor and are larger than
the logical size. ⌘S write-back and the sidebar images stay at full size.

- Detection and downscaling are in `share_scale.rs` (`should_scale_down` / `maybe_scale_down`; independent of Tauri and unit-testable).
  The monitor is the one holding the main window (or the main monitor if none), with logical size = `size / scale_factor`.
- **Images opened by paste / from a file are not downscaled** (the capture scale is unknown). The frontend keeps
  `imageFromCapture` via `applyScreenshotResult(result, source)` and passes it to `make_share_image` as `captured`.
- **Copy passes the current PNG (`bytes`) as `data_base64` to be downscaled, and does not re-read the file** (the bytes
  already are the picture to share; before DEV-1541 the file could also be stale after an undo). Drag hands over the
  file itself, so it reads `path`.
- The downscaled PNG goes to `$TMPDIR/flashcap/share/<original name>.png` (`create_private_dir`, writes that do not follow symlinks), and
  `cleanup_share_dir` deletes it at startup. For copy, `ShareImage.data` (base64) is returned, and the frontend does not
  re-read the file. When not downscaling, the original path is kept (`data` is null). Even on failure, sharing continues at full size.
- The IPC command `make_share_image` is registered both in `APP_COMMANDS` in `build.rs` and in `capabilities/default.json`.

## Step annotations (src/lib/StepOverlay.svelte + src/lib/steps.ts)

Numbered step (counter) badges (CYBERNEURA-DEV-1209). The round `1` button in the toolbar, between arrow / shapes and text.
While the tool is active, a click appends to `steps` with `number = steps.length + 1`;
the selected badge is moved by dragging and removed with Delete / Backspace. **When one is removed, `renumber()` renumbers the
following ones** (the array restored by undo also carries `number`, so after restoring the numbers follow the order).
The coordinates (x, y) are the badge's center, and `size` is the diameter (natural-resolution pixels, like the other annotations).

- Hit testing, renumbering and the digit font size are pure functions in `steps.ts` (`tests/steps.test.mts`).
  Like TextOverlay, they are written in a form that needs neither the DOM nor a mouse.
- As with TextOverlay, undo is pushed **on the first movement**, not on press (`exceedsDragSlop`).
  Additions and deletions are pushed immediately.
- **The whole svg receives pointer events only while the tool is active** (a click on empty space = add). Otherwise the
  svg is `pointer-events: none` and only the badges' `<g>` receive them. `StepOverlay` sits above `ArrowOverlay`,
  so receiving on the whole svg would steal arrow selection when no tool is active. mousemove / mouseup during a drag are
  received on window (the drag continues even if the finger leaves the badge). **Pressing on the image outside the svg clears the selection** (window mousedown. Clicks on the toolbar or sidebar do not clear it — so that settings apply to the selected badge): if it stayed,
  selecting an arrow and pressing Delete would run both overlays' window keydown handlers and delete the badge too
  (`stopPropagation` does not stop other listeners on the same window). The reverse direction (select an arrow, then a badge) is handled by
  the parent (`+page.svelte`) calling the other overlays' `deselect()` from `onSelect`.
- The export (`renderComposite`) draws a circle (the white outline is a white circle of radius +2 underneath; the shadow goes on the white outline if there is one, otherwise on the body,
  via the shared offscreen `transferWithShadow`) + a white bold number in the center. It uses the same geometry as the on-screen SVG (`StepOverlay.svelte`),
  so the look and the export do not drift apart. **Keep the stacking order consistent too**: `renderComposite` draws the badges
  last (above the arrows), so in the template `StepOverlay` is also placed after `ArrowOverlay`.
- The settings are `step_settings` (color / size / whiteStroke / dropShadow). Toolbar changes apply only to the selected badge if there is one
  (`updateStepSetting` → `restyle`; see the "Changing the look of the selected annotation" section).
- No IPC commands were added, so `APP_COMMANDS` in `build.rs` and the capabilities were not touched.

## Image display size (src/routes/+page.svelte + resize_window_for_image)

The goal is to display the image "at 1x + a 20px margin around it", and for that **Rust's
`resize_window_for_image` and the CSS implicitly share the same numbers**. Moving only one of them breaks the 1x display.

- `padding = 20.0` ⇔ the viewport's `p-5`
- `sidebar_w = 224.0` ⇔ `w-56` in `ThumbnailSidebar.svelte`. Added only while `thumbnail_sidebar` in the config file is
  true (the window is not resized at the moment the sidebar is toggled; it takes effect the next time an image is loaded)
- `chat_w = 360.0` (`agent_process::PANE_WIDTH`) ⇔ `w-90` in `ChatPane.svelte`. Added only while `ai_chat` and `ai_chat_pane` are both
  true (like the sidebar, it takes effect the next time an image is loaded)
- `palette_w = 48.0` ⇔ `w-12` in `ToolPalette.svelte`
- `toolbar_h = 49.0 + 40.0` ⇔ `Toolbar.svelte`: `py-2` (8+8) on the root + `h-8` (32) of the tallest child `.tool-btn`
  + `border-b` (1), and `ToolSettingsBar.svelte`: `h-10`.
  **If you add a taller element to the first row, fix this constant too.**
- `title_bar_height()` is added on top on macOS: tauri creates the windows with `FullSizeContentView`, so `set_size` / `inner_size` count the title
  bar in the height while the page starts below it. It is read from the NSWindow, not a constant; only that read runs on the main thread, and
  the caller waits for it, so the resize is requested before a capture command returns. On Windows it is 0.
- The denominator of `displayScale` is the viewport's **content box**. `clientWidth` / `clientHeight` are
  dimensions including padding, so using them without subtracting overestimates by 40px, the image overflows the content box,
  and flex centering gets a negative margin → asymmetric "margin on the left / cut off on the right".

## View zoom and pan (src/lib/viewZoom.ts, CYBERNEURA-DEV-1542)

How large the editor shows the image. `viewZoom` in `+page.svelte` is `null` (fit the window: the default, and what
every `applyScreenshotResult` resets to) or a scale; `displayScale = viewZoom ?? fitDisplayScale`. Nothing else changed
for the overlays: they already take `scale={displayScale}` and convert pointer positions with it, annotations stay in image
pixels, and `renderComposite` never reads the scale — so the saved / copied image is full size at any zoom.

- **Keys**: ⌘+ / ⌘= in, ⌘- out (the stops in `ZOOM_STEPS`), ⌘0 fit, ⌘1 100% (Ctrl on Windows; `zoomActionForKey`, Shift is
  not looked at because `+` / `=` need it on some layouts). They all need the modifier, so they do not collide with the
  one-letter tool keys or with typing. There is no native menu item.
- **⌘ / Ctrl + wheel** zooms at the pointer (`wheelZoom`; a Chromium pinch arrives as a wheel event with `ctrlKey`), and
  WKWebView's pinch (`gesturestart` / `gesturechange`, cumulative `scale`) does the same. `setViewZoom` notes the image
  pixel under the anchor, changes the scale, waits a `tick()` for the new scroll range and scrolls by `anchorScrollDelta`.
  Keys and the toolbar anchor at the middle of the viewport.
- **Range**: `ZOOM_MIN` 0.1 – `ZOOM_MAX` 8, except that a fit scale below 0.1 is the floor (`clampZoom(scale, fit)`), so
  zooming out never stops above what "fit" shows.
- **Layout**: the viewport is `overflow-hidden` + centered while fitted (as before), and `overflow-auto` with no
  `justify-center` / `items-center` while zoomed — centering a larger child that way puts its left / top outside the
  scrollable area. The outer box (`canvasEl`, `m-auto shrink-0`) has the scaled size; the natural-size wrapper inside is
  scaled with `transform` as before. **The outer box is `overflow-hidden`** (and carries the rounded corners and the
  shadow): a transform does not shrink scrollable overflow, so below 100% the inner box's natural size would extend the
  scroll range past the image. `fitDisplayScale` is still measured from the viewport's content box (see above).
- **Space + drag pans** while zoomed: keydown Space arms it (`panArmed`; not in text entry, on a checkbox / radio / select, or in the sidebar, which uses
  Space itself), and a capture-phase `pointerdown` / `mousedown` listener on the viewport stops the press before the
  overlays' handlers and scrolls instead. Space is swallowed while zoomed (keydown and keyup), so a focused toolbar button
  is not pressed by it; Enter still presses it. Not armed while fitted (there is nothing to pan).
- The toolbar's first row shows `−` / the scale / `+` after the saved-images button; the scale is blue while a zoom is set and clicking it fits.
  The group is `h-8`, so `toolbar_h` in `resize_window_for_image` is unchanged.
- The crop snap tolerance and the handle sizes are in screen px (`6 / scale` etc.), so they follow the zoom on their own.
- Tests: `tests/view-zoom.test.mts` (pure functions). **Not checked in a real WebView**: scrolling / anchoring, the pinch
  on macOS, Space + drag over each overlay.

## Thumbnail browser (src-tauri/src/thumbnails.rs + src/lib/ThumbnailSidebar.svelte)

A left sidebar toggled by the leftmost toolbar button (CYBERNEURA-DEV-995). Its visibility is
`thumbnail_sidebar` in the config file. It lists up to 300 images directly inside the save folder (the save location in Preferences),
newest creation time first, showing the thumbnail, file name, relative time and size.
The request said "the far left of the menu bar", but we read it as the in-app toolbar rather than the menu bar (app menu / tray)
(the same interpretation as for auto-copy; see the "Auto-copy after capture" section below).

- **Thumbnails are made by Rust** (`saved_image_thumbnail` returns a PNG with a 400px long side as a data URL).
  We do not show full-size images via the asset protocol because that would widen the scope to an arbitrary save location,
  and would also make the WebView load dozens of full-size Retina screenshots.
- **`saved_image_thumbnail` only reads regular files directly inside the save location** (`resolve_within`).
  Symlinks, subfolders and paths going through `..` are rejected. The list (`list_saved_images`) does not include symlinks either.
  This is so that, even if the frontend passes an arbitrary path, it does not become a way to read images elsewhere.
- **Paths in the list are real paths** (the save location is canonicalized before listing). `load_image_file` canonicalizes the path of an opened image,
  so if the paths were kept lexically, when the save location contains a symlink / `..` they would not match "the image currently open",
  the write-back before dragging would be skipped, and the pre-annotation (pre-mask) file would be handed over.
  The paths returned by capture (`load_image_result`) and paste (`save_pasted_image`) are also real paths.
- **`thumbnail_sidebar` is written without debouncing, and opening an image waits for that write** (`sidebarConfigWrite`).
  `resize_window_for_image` reads from the config file on every load, so a click right after showing the sidebar must not read the old value.
  The button cannot be pressed until the setting has been read (a toggle before reading would not be saved and would be reverted by the load).
  Writes run in order, and if the last requested write fails, the display is reverted to the last value successfully written (`sidebarPersisted`)
  (so the screen and the value Rust reads never disagree).
- **Move to Trash** (CYBERNEURA-DEV-1590): right-click a thumbnail (menu `data-sidebar-menu`) or press Delete / Backspace on a focused one.
  ⌘ / Ctrl-click toggles and Shift-click picks a range without opening (`pickImage` / `trashTargets` in `thumbnailBrowser.ts`,
  `tests/thumbnail-pick.test.mts`); acting on an image outside the picked set acts on that one alone. `trash_saved_images` (thumbnails.rs,
  in `APP_COMMANDS` and `default.json`) runs the same `resolve_within` check before moving anything (`trash_within`; a refused path never
  reaches the mover, one failure does not stop the others), moves the file to the **OS Trash** — macOS `NSFileManager trashItemAtURL`
  (objc, an autorelease pool of its own since it runs on a blocking worker; Apple documents the move only, so Finder's Put Back is not
  promised), Windows `SHFileOperationW` with `FOF_ALLOWUNDO` + **`FOF_WANTNUKEWARNING`** (the shell deletes for good when an item cannot
  be recycled — no Recycle Bin on the drive, a network folder, larger than the bin — and this flag makes it ask first, like Explorer; No =
  reported as not moved), unsupported elsewhere — and then removes the editable project (`projects::remove_for_trashed_image`) instead of
  waiting for the next cleanup. Undo is the OS Trash; nothing goes on the app's undo stack. **While the paths are moved, nothing is
  written to them**: `writeImageFile` checks `trashingPaths` when a queued write runs (a write-back after the move would create the file
  again), and the write already running is awaited first. **The open image leaves the editor (`clearImageState`) only if it is in
  `outcome.trashed`**, so a failed move keeps its unsaved edits. Loads of those paths are refused meanwhile, and a load that started
  before is not applied afterwards (`trashedWhileLoading`; loading the path again later is allowed, after a Put Back). Refused while
  capturing / recording / opening from the sidebar. The item's Delete / Backspace stops propagation (the page deletes the selected
  annotation on Delete), and the menu's Escape is taken in the capture phase and the page's Escape skips `defaultPrevented` keys (it
  would close the window). Known limit: the path is checked and then handed to the OS by name, so a file swapped in between (a synced
  folder) is the one moved. Rust tests: `trash_moves_only_images_directly_inside_and_removes_their_projects`,
  `trash_reports_a_failed_move_and_keeps_going` (with a fake mover). The macOS / Windows movers are not compiled or run on Linux.
- Thumbnails are requested two at a time, starting with those that come into view (IntersectionObserver; ones merely scrolled past are removed from the queue). Finished ones are
  kept under `thumbnailCacheKey` (path + modification time + size), so images whose annotations were written back are regenerated.
- The list is reloaded when the image is replaced (`filePath` / `imageRevision`), on write-back (`sidebarRefresh`),
  when the save location changes (`save_directory` in `config-changed`), and when the window gains focus.
- **A click "writes back the current image, then opens"** (`openFromSidebar`). The write-back is
  `saveCompositeToFile()` (it writes only when the editor differs from what the file holds), and if it fails, the image is not opened (opening would lose the annotations).
  Editing remains possible during write-back and loading, so **before starting the write-back, note `editRevision` (a number that an
  $effect advances whenever the image or annotation contents change; it also catches changes that do not push undo = e.g. the color of the selected text),
  and if it has changed just before replacing, write back again** (until it stops changing; no await between the last check and the replacement).
  If the image was changed in between by a capture, paste, etc., do not replace. This is judged by `imageGeneration` (a number advanced on every replacement),
  not by path (captures / pastes in the same second get the same name). Re-check after every await.
  `saveCompositeToFile()` itself also compares the generation before and after drawing, and does not write if it changed (so an old picture never overwrites a new image).
  Loading calls `load_image_file` with `deferResize: true`, and only after deciding to replace does `fit_window_to_image`
  grow the window (it does not grow for an image that will be discarded).
- **Dragging calls `startDrag` after the pointer moves 4px from the press** (it hands over the file itself, like a file in Finder).
  HTML5 drag events are not used. When dragging the image that is currently open, it writes back first, the same as the toolbar drag.
  **A drop onto our own window is treated the same as a click**
  (identified by `sidebarDragPath`. Routing it to a plain `loadImageFile` would replace the image without writing back).

## Editable reopen (src-tauri/src/projects.rs + src/lib/editableProject.ts, CYBERNEURA-DEV-1403)

"Keep annotations editable" in the Save Location section of Preferences (`editable_reopen` in the config file, **default OFF** — human decision).
When ON, writing an image that sits **directly inside the save folder** (⌘S, and every `saveCompositeToFile()` = write-back before switching,
copy, drag, shell commands) also keeps a *project*: the base image without annotations (`imageBase64`, after any crop) and the annotations as JSON.
Reopening that image from the sidebar or with Open With restores the base image + movable annotations (and `annotationScale`).

- **Where**: `<save folder>/flashcap-projects/<image file name>/` with `original.png` and `project.json` (human decision: a subfolder
  of the configured save folder, not `~/.config`). The folders are created 0700 on Unix, and **an existing folder that is not ours or is open to
  group / other is refused, not chmod-ed** (the project is not kept and a toast says why). On Windows they inherit the save folder's ACL (residual
  risk for a shared custom folder). `project.json` is written last (temporary file + rename) and is the commit marker. A symlinked
  `flashcap-projects` or project folder is never followed (save fails with a warning, cleanup skips it).
- **Only folders that hold nothing but Flashcap's own files** (`project.json`, `original.png` and their `.tmp`) are ever written into or
  deleted, and deletion is file by file + `remove_dir` (no recursive delete). A folder the user put under `flashcap-projects` is left alone.
- **The base image is kept without masks / "Redact sensitive text"**, so anything hidden in the shared PNG stays readable in the project folder.
  That is why it is OFF by default and the Preferences text says so.
- **Restore only when the PNG is what Flashcap wrote**: size + mtime (ns) recorded right after the write must match the file, and the base image
  must have the PNG's dimensions. Otherwise (edited by another app, replaced, expired, broken JSON, annotations that do not validate in
  `parseProjectAnnotations`) the image opens flat as before. The match is checked by Rust (`load_image_project`); the frontend checks the
  dimensions and the annotation shapes (`restoreProject`).
- After a restore `fileState` is the restored base + annotations (what the file has burned in), so deleting every
  annotation differs from it and writes the plain base back.
- **While a restored image is untouched, write-backs (`saveCompositeToFile`: switching, copy, drag, shell commands) are
  skipped** — the file already is that composite, and rewriting would re-bake blur / mosaic with the current Preferences or overwrite an edit
  another app made in the meantime. This is the general rule of "Write-back only when the file differs" below (`fileState`), not a
  restore-only special case. An explicit ⌘S still writes.
- **The PNG and the project always describe the same edit**: the state is noted before rendering (`renderedState`) and the project is only sent
  if nothing changed until the write (`projectFor`); otherwise the write goes out without a project (= the old one is removed, the image reopens flat).
- OCR on a restored image reads the base image, i.e. text under masks too. That is the same as OCR during the original editing session
  (see "Automatic redaction of secrets": the OCR input is `imageBase64`).
- **Retention**: a project is removed when (a) its image is gone or no longer matches, (b) it is older than 30 days since its last save
  (`projects::MAX_AGE`), (c) the image is written without a project (no annotations left, or the setting is OFF), or (d) the folder has no valid
  `project.json` (half-written). Cleanup runs at startup for the current save folder (also when the setting is OFF, so old projects still expire),
  after every project save and on every reopen with the setting ON. Projects in a save folder you switched away from are only cleaned once it is the save folder again.
  There is no disk-size cap beyond this.
- Images outside the save folder (opened elsewhere and overwritten with ⌘S) and images in subfolders get no project.
- The thumbnail browser lists only regular files directly inside the save folder and `saved_image_thumbnail` refuses subfolders, so the project
  folder never appears there (`thumbnails::tests::ignores_the_editable_projects_folder`).
- `write_image_to_file` takes an optional `project` and returns a warning string (or null) when the project could not be kept; the image itself is
  saved either way and the frontend shows a toast. `load_image_project` is in `APP_COMMANDS` in `build.rs` and `capabilities/default.json`.
- Tests: `projects::tests` (read / write, match check, expiry, cleanup, symlinks) and `tests/editable-project.test.mts` (validation, building the input).

## Write-back only when the file differs (src/lib/fileSync.ts, CYBERNEURA-DEV-1541)

`saveCompositeToFile()` (copy path / image, drag, shell commands, and the write-back before the image is replaced) writes only when
the editor shows something else than the file holds.

- `fileState` in `+page.svelte` is the state the file is known to hold: set by `applyScreenshotResult` (a loaded image = the plain
  base; a restored project = base + annotations, burned into the file) and by every successful write (the state that was rendered).
  `fileHoldsState` compares generation, base image, annotation signature and — only when something is drawn — the export settings.
- Do not go back to "has annotations or was cropped" (`needsFileWrite` / `imageModified`, removed): after a write, removing every
  annotation left the file with the annotations burned in, and the next copy path / drag handed that file over.
- Bytes written without the state they were drawn from set `fileState` to null (unknown → the next write-back writes).
- A failed write also sets `fileState` to null (`writeImageFile`): the Rust writer truncates before it writes, so the old
  contents may be gone. The next write-back writes again instead of trusting the file.
- A shell command may rewrite the file; `fileState` is left as is, so an unchanged image is not written over the command's result.
- **Paths that replace the image write back first** and keep the image when that fails: sidebar, New Image from Clipboard,
  and since DEV-1541 `captureScreen` (before the window is hidden) and `loadImageFile` (Open With / argv / drop). Text being
  typed is committed first (`textOverlayRef.deselect()` + `tick()`). A new way to replace the image must do the same.
  Since DEV-1589 also ⌘V (`pasteImage`, after its confirmation; it shares `replaceWithClipboardImage` with New Image
  from Clipboard) and recording (`captureVideo`, before the region selector opens). The loop "write back until
  `editRevision` stops moving" is `writeBackUntilSettled` (captureScreen / captureVideo).
- **Recording writes back when it starts, not when it stops**: once `recording-started` arrives the recording view
  replaces the image (the annotation overlays unmount, so text being typed would be lost) and `stopRecording` clears
  the annotations. The menu bar's Record therefore does not open the selector from Rust: after frontend-ready it sends
  `start-recording` (payload: timer seconds or null) to main, and `captureVideo` writes back, then invokes
  `open_region_selector` with `delaySeconds` (`run` only accepts Record after frontend-ready; if the event cannot be
  sent, nothing is recorded and an OS notification says so). If the write-back fails, nothing is recorded and the
  window is shown with the toast. `isCapturing` is held during the write-back, so a capture or paste from the window
  cannot start in between; `open_region_selector` refuses while a capture or the menu bar's screen OCR is in progress
  (`is_capture_in_progress`).
- Annotations can still change while the region is selected (a redaction finishing, an edit during the countdown),
  so `recording-started` writes back once more before it sets `isRecording` (nothing is written when the file is
  current). If that fails, the recording is stopped (`stop_video_recording`, the video is not opened) with a notification.
- **A finished recording is asked about before it is replaced** (CYBERNEURA-DEV-1768). In video mode `writeBackBeforeSwitching` calls
  `releaseRecording`: Save Original (.mov) / Discard / Cancel, unless it was exported, saved or discarded already
  (`recordingSettled`). So every path above is covered, and Cancel stops it. The raw `.mov` is in a temp folder that nothing in the
  app leads to, and the next recording deletes it. One question at a time; callers that come meanwhile share the answer.
  Leaving waits for a recording that is being finalized and for a copy that is running. A capture that ends after a recording
  arrived (`--capture` while stopping) is only saved, not shown.
  Discard keeps the trim view until something replaces it, so a cancelled capture does not leave an empty window.
- `save_original_recording` (video.rs) copies the raw `.mov` into the save folder without ffmpeg (no trimming) and accepts only
  `rec-*.mov` in the temp folder (the shell command log is there too). The sidebar lists images only, so the copy does not show up there.
- The noted state is only trusted when `editRevision` did not move between noting it and the end of the write
  (`writtenFileState`): `renderComposite` reads the live annotations after an async decode, so an edit made and undone
  while rendering would not show in the signature. Writes are serialized (`writeImageFile`), and a write-back waits for
  writes in flight before it compares.
- Tests: `tests/file-sync.test.mts`. Not checked on a real Mac.

### Animations and TIFFs with several pages are never written back (`stillCopy`, CYBERNEURA-DEV-1766 / 1778)

The editor holds one image, so writing an animated GIF / WebP / PNG back would replace the animation with a still, and a TIFF
with several pages would keep only the first. Below, "animation" stands for both.

- `load_image_result` reports `several_images` (`holds_several_images`: several frames or pages, decided by the contents). The page then shows one
  frame with a toast, and `filePath` stays the animation until something is written.
- The first write (`writeImageFile`) calls `save_still_copy`, which makes `flashcap-<seconds>.png` (or `-2` ...) in the save folder;
  from then on that PNG is `filePath`. **Looking at an animation leaves no file behind.** So a path noted before a write may be outdated
  after it: read `filePath` again after `saveCompositeToFile()` (copy, drag, shell commands do).
- Dragging the animation's own thumbnail hands over the animation, without writing anything.
- `write_image_within` refuses to overwrite an animation whoever asks (last line of defense).
- The image crate cannot tell whether a TIFF has more pages, so `tiff` (the decoder it uses) is a direct dependency. Keep it at
  the version image depends on.

### Before the window closes or the app ends (src-tauri/src/leave.rs, CYBERNEURA-DEV-1660)

Closing the main window while the menu bar icon is off (Esc / ⌘W / the close button), Quit (⌘Q, the app menu, the menu bar
icon's menu) and the restart after an update write the open image back first. **Do not call `app.exit(0)` or close the main window
directly from a new way out; go through `leave::quit` / `leave::close_main` / `leave::request`.**

- Rust sends `leave-requested` (`{ id, discardLabel }`) to main; `saveBeforeLeaving` runs `writeBackUntilSettled` and answers with
  `answer_leave_request`. `saved` → Rust goes on. `not-saved` → the app stays, the window is shown if hidden, and a toast gives the
  reason with a "Close / Quit / Restart Without Saving" button (`discard`); the toast going away answers `cancel`.
- **A recording that is neither exported nor saved** is asked about first (`releaseRecording`). The page answers `not-saved` before it asks,
  which shows the window and ends the 10 seconds, then `discard` (go on: it was saved or given up) or `cancel`.
- **A page that does not answer within 10 seconds cannot keep the app open**: a native dialog asks instead (Try Again / … Without
  Saving / Cancel; Return and closing it never discard). Once it is up only its answer counts. Nothing is asked when there is no main window or before `frontend-ready` (nothing can be unsaved yet), which is why
  `leave-requested` is in the array that `frontend-ready` waits for.
- One request at a time (`Gate`, unit-tested without an app): Quit replaces a close that is still being saved, a repeated one is
  ignored, and answers to a replaced request are too old and ignored.
- With the menu bar icon on, closing only hides the window and writes nothing (the page lives on); quitting later writes it back.
- `update.rs` waits for the write-back (`leave::save_first`) while its run is still busy, and checks again for a capture or recording
  started meanwhile. On Windows it does so before `install`, which exits the process; the main window is disabled from then on.
- The second ⌘Q ends the "Quit Flashcap?" sheet before the write-back, so that the toast of a failed one can be clicked.
- The Dock's Quit, logging out and shutting down (`terminate:`) do not come through here and still lose what is not written back.
- Not checked on a real Mac or Windows.

## Auto-copy after capture (src-tauri/src/auto_copy.rs + src/lib/Toolbar.svelte)

- With a button in the main window's toolbar (left of the timer capture button), a popover offers
  "Don't copy / Copy the image file path / Copy the image data" (CYBERNEURA-DEV-761).
  The button's glyph (the four corners of a selection + the thing being copied) changes with the choice.
  **It was first placed in the menu bar, but the requester meant the in-app toolbar**, so it was moved.
  The menu bar icon is used for something else, described in "Staying in the menu bar" below.
- The frontend (`changeAutoCopyMode` in `+page.svelte`) saves the choice to
  `auto_copy_on_capture` (`none` / `path` / `image`) in the config file, and Rust only reads it on every capture.
  **Unset and unknown values are `none`** (both the frontend's `parseAutoCopyMode` and Rust's `from_setting`)
  — so that captures by people who used the app before this feature existed do not suddenly start overwriting the clipboard.
- Esc in the popover is **caught in the window's capture phase and its propagation stopped**.
  The keydown in `+page.svelte` maps Esc to "close the window", so without stopping it,
  an Esc meant to close the popover would quit the app.
- The popover (`ToolbarMenu.svelte`) is normally aligned to the button's right edge, but when the button is toward the left of the window
  (without the path field the toolbar is packed to the left) it is aligned to the left edge.
- With "Add a border to new images" on, the page copies instead (see Image border).
- Only the results of captures (`take_screenshot_interactive` / `take_screenshot_timer`) are copied.
  Paste, open file, OCR and video are excluded. Copying and the notification (osascript in `ocr::notify`) are
  moved to `spawn_blocking`, so returning the capture result (= showing the window again) does not wait for them.
  In exchange, completion order no longer matches capture order, so a per-capture sequence number (`LATEST_CAPTURE`) is
  checked right before writing, and a copy overtaken by a later capture is discarded. **The check and the write
  happen together inside the `CLIPBOARD_WRITE` lock** (so that a slow write that passed the check cannot
  overwrite a later capture's write). Decoding and notification are outside the lock.

## New Image from Clipboard (CYBERNEURA-DEV-1295)

A menu item that gives the same result as "launch Flashcap fresh and paste an image", without relaunching.
It is in the macOS app menu under File > New Image from Clipboard (⌘N) and in the menu-bar resident menu
(Windows has no app menu, so only the resident menu).

- **Both use the id `menu_bar::NEW_IMAGE_FROM_CLIPBOARD_MENU_ID`**, and once pressed they go through
  `menu_bar::handle_menu_event` → the dispatch in `run` (it does not start before the first paint, while recording, during area selection, or while capturing).
  Rust only shows the window and sends `new-image-from-clipboard` to main.
- The frontend's `newImageFromClipboard()` does "read the clipboard → write back the current image
  (`writeBackBeforeSwitching`; if it fails, do not replace) → save with `save_pasted_image` → replace".
  **Unlike ⌘V paste, no confirmation dialog is shown** (it writes back before discarding, so nothing is lost).
  Edits during write-back / saving are caught with `editRevision` and written back again, as in `openOneFromSidebar`,
  and if `imageGeneration` has changed (a capture etc. cut in), the image is not replaced.
- **The window is shown by Rust (`run`) before emitting** (`show_main_window`). At the point where `run`'s dispatch has confirmed
  there is no capture, recording or area selection in progress, the window will not get captured. If the frontend showed it after its processing,
  it could appear in an OCR (`copy_text_on_screen`) or recording area selection started from the menu bar in the meantime (the frontend's `isCapturing` / `isRecording` do not
  know about those). The "no image on the clipboard" toast also appears in this window.
- Before writing back, `textOverlayRef.deselect()` commits the text being typed. Uncommitted text exists only in
  TextOverlay's `pendingText`, and is in neither the annotations nor `editRevision`, so
  as is it would be left out of the write-back and end up on the replacement image.
- **The saved name for pastes is picked with `unused_file_path` as a free name** (`flashcap-paste-<seconds>.png`,
  and on collision `-2`, `-3` ...). Previously pastes in the same second overwrote each other, so this operation (write back → save → replace)
  could delete an image that had just been pasted and written back. ⌘V paste goes through the same function.
- Before the first paint Rust does not send it, so it is not something `frontend-ready` holds.

## Staying in the menu bar (src-tauri/src/menu_bar.rs)

- Turning ON "Keep Flashcap in the menu bar" in Preferences (`show_in_menu_bar` in the config file,
  OFF when unset) puts an icon in the menu bar (CYBERNEURA-DEV-761).
  Clicking shows Open Flashcap / Capture Screenshot / Capture Screenshot with Timer (Ns) /
  New Image from Clipboard / Record Video / Record Video with Timer (Ns) / Copy Text on Screen (OCR) / Quit Flashcap.
  N is the Timer delay in Preferences.
- Preferences calls `sync_menu_bar` after writing to the config file (also on a Timer delay change,
  so the seconds in the menu follow). `sync` only "reads the saved value and makes the icon's presence and wording match",
  so it can be called any number of times. At startup it is called from setup.
- **Do not use the tray's `TrayIconBuilder::on_menu_event`.** A handler registered there is added to an app-wide
  list and is not removed when the tray is removed. Every OFF → ON of the setting adds another, and one click
  runs the capture twice. Events are routed from `app.on_menu_event` in lib.rs to `menu_bar::handle_menu_event`.
- **While resident, closing the main window hides it instead of quitting** (CloseRequested in `on_window_event`).
  Closing would destroy the frontend's WebView along with it, leaving nobody to receive `do-capture` from the menu.
  Esc / ⌘W / the close button all go through here (with the icon off they write the open image back first, see leave.rs above). Quit with ⌘Q (asks first, see Quitting with ⌘Q) or the menu's Quit.
- Captures are delegated to the frontend's `captureScreen()` via `request_capture(app, CaptureKind)`
  (hiding / showing the window is its job too). **The handshake reservation also keeps the kind**
  (`capture_pending: Option<CaptureKind>`). With a bool, a timer capture pressed right after a cold start
  would turn into a normal capture. The `do-capture` payload is the command name, and the frontend treats
  anything other than `take_screenshot_timer` as a normal capture.
- Menu items are dispatched at the top of `menu_bar::run` so they do not overlap an operation in progress (Quit always goes through):
  - **Before the frontend has painted (right after a cold start), only capture and Quit**. Captures are held by the handshake.
    Starting recording or OCR here would make the frontend-ready side show the main window, and it would appear in the
    area selection or capture. Open would only show a white window, so it is ignored.
  - **While recording (including exporting after stopping), start nothing and show the main window** (the stop button
    exists only there, and finishing an area selection makes `start_video_recording` stop the current recording and replace it).
    Exporting is detected with `video::FINALIZING`. `stop_video_recording` takes the recording out of `RecordingState` before waiting,
    so looking only at that would get it wrong. **`is_recording` reads FINALIZING after taking the lock**
    (the stopping side sets it inside the lock).
  - **During recording area selection (including the timer countdown), only Open is accepted; it cancels the area selection
    and returns to the main window**. The overlay during the countdown passes clicks through, so
    after touching another app Esc no longer reaches it, and this is the way to cancel.
  - **While capturing / doing OCR, do nothing** (`CAPTURES_IN_PROGRESS`. The capture commands and
    `screencapture_and_ocr` count with the `CaptureInProgress` guard. OCR counts until text recognition
    has finished — the toolbar's `ocrCaptureRegion()` brings the main window back after it finishes, so
    it would appear in a capture started during recognition). The menu cannot see the frontend's
    `isCapturing`, so Rust counts.
- Recording calls `video::open_region_selector(app, delay_seconds)` directly. With a timer, the countdown after area selection
  uses that many seconds (in 1-second steps, capped at 60) instead of 3-2-1.
  The timer is for tidying up the screen while waiting, so **once the countdown starts,
  `release_region_selector_for_countdown` closes the overlays on the other displays,
  and this overlay passes clicks through** (it does not darken the screen; it only draws the frame and the remaining seconds).
  If the selection is redone on another display, `__regionClear` stops the countdown.
- OCR is `ocr::run_headless_ocr(app, false)`. If the main window is shown, it is hidden only during the capture and
  brought back afterwards without stealing focus.
- The icon is `src-tauri/icons/tray/menu-bar.png` (a 36x36 template image.
  The tray-icon crate sizes it to 18pt high, so it is 1x on Retina. The glyph is the same line-drawn
  camera as the app icon). **Do not redraw it by hand; regenerate it with `python3 scripts/make-tray-icons.py`**
  (it runs with the standard library only).
- Headless OCR (a cold start with `--capture-screen-text`) does not put the icon
  (the whole process exits as soon as it is done, so the icon would just flash and disappear).

## Windows version (CYBERNEURA-DEV-841)

Places that rely on macOS external commands (screencapture / sips / osascript / pbcopy / swift) are separated with
`#[cfg(target_os = "macos")]`, and the Windows side has its own implementation.

- **Capture lets you select a rectangle on the monitor under the cursor** (the Windows version of `capture_screen_to` +
  `src-tauri/src/region_capture.rs` + `src/routes/capture-region/+page.svelte`. CYBERNEURA-DEV-882).
  Windows has no command equivalent to `screencapture -i`, so it first captures the whole monitor with xcap,
  overlays that still image in a frameless, always-on-top overlay (`capture-region-<n>`) at the monitor's physical coordinates,
  lets you drag a rectangle, and crops it out of the captured image. It is committed on release, Enter takes the whole monitor,
  and Esc / right-click / Alt+F4 cancel (an error containing `"cancelled"`). Only the monitor under the cursor
  can be selected. It waits 300ms after hiding before capturing (a window that is still disappearing would get captured).
  The timer only waits, and the cursor position is taken after waiting.
  - **Do not use the Snipping Tool (`ms-screenclip:`).** Its result only comes back via the clipboard
    (overwriting the user's clipboard), the app has no way to know the user cancelled with Esc,
    and the tool itself can be uninstalled and behaves differently between versions.
  - The overlay is created hidden and shown on `capture_region_ready`, once the image has been drawn (showing it first
    would flash the WebView's white backdrop over the whole monitor). If that never arrives, Rust shows it after 3 seconds
    (if it never showed, there would be no way to get out with Esc).
  - Commands (`capture_region_*`) **are accepted only from the window whose label matches the selection in progress**.
    The label carries a per-capture number so that the `Destroyed` of the previous, closing window does not
    cancel the next selection.
  - Rounding of the rectangle (fractions outward, kept inside the image) exists both in the frontend's `src/lib/regionSelect.ts`
    (for display, `tests/region-select.test.mts`) and in Rust's `crop_bounds` (for cropping; runs in `cargo test` on Linux).
- **Recording, OCR, notifications and AI chat are macOS only**. The frontend hides the buttons using `isWindows` in `src/lib/platform.ts`
  (decided from the WebView's UA), Rust also removes them from the menu bar (the notification area on Windows)
  items (`MenuAction::is_available`), and the commands return an error if called.
  `ocr::notify` does nothing on Windows. HEIC can be neither opened nor saved (there is no sips).
- **The app menu is macOS only** (`set_app_menu`). On Windows the menu would become the window's
  menu bar, and Edit's Ctrl+C / Ctrl+V / Ctrl+Z would be grabbed as accelerators before
  the WebView's keydown. For Preferences, `+page.svelte` catches Ctrl+, and calls
  `open_preferences`.
- **Shortcuts use `isModKey`** (⌘ on macOS, Ctrl on Windows). With Shift held,
  `e.key` is uppercase on Windows, so Ctrl+Shift+C is compared after lowercasing.
- **Files are protected differently**. Unix mode / uid / O_NOFOLLOW do not exist on Windows, so
  `create_private_dir` and friends are split with cfg. Windows relies on %TEMP% (a per-user ACL),
  and `write_without_following_symlinks` rejects symlinks first and then
  opens with `FILE_FLAG_OPEN_REPARSE_POINT`.
- **Canonicalize with `dunce::canonicalize`**. std returns `\\?\C:\...` on Windows, and
  that would show up in the path field and in copied paths. Matching (`OpenedImages` and `write_image_within`)
  must use the same function.
- On Windows, `flashcap://capture` arrives via argv (`is_capture_url`). **On Windows it does not start a capture;
  it only brings the window to the front and flashes the capture button** (CYBERNEURA-DEV-852).
  A URL arriving while a capture is in progress (`is_capture_in_progress`) is ignored (bringing the window forward would get it captured).
  Originally this was because the Windows capture was an immediate capture with no interaction (any web page or email link
  could make it capture the screen non-interactively). Even after 0.6.0 added area selection, this behavior is kept so that a link cannot
  make the overlay fill the screen (a single Enter would capture the whole monitor). `--capture`
  (`is_capture_arg`; cannot be passed from the web) captures immediately as before. There is no `flashcap://ocr`.
- **`src-tauri/tauri.windows.conf.json`** is merged only for Windows builds
  (it removes the HEIC file association and the bundling of ocr.swift).
- The tray icon on Windows is the app icon (`menu_bar::tray_icon`). The macOS
  template image is solid black, so it would be invisible on a dark taskbar.
- `icons/icon.ico` contains six sizes from 16 to 256 and is **full-size with no margin** (CYBERNEURA-DEV-885).
  The master `icon.png` has a roughly 10% transparent margin around it to suit the macOS Dock, and
  making an ico from it as is makes it look a size smaller on the taskbar. To regenerate, use
  `uv run scripts/make-windows-icon.py` (it crops just the opaque area of the master = the rounded plate
  into an ico. It does not touch the icns). **Do not regenerate the ico with `pnpm exec tauri icon`** —
  it builds from the master with the margin, so the icon goes back to being small. The exe, windows, taskbar,
  installer and notification area (`default_window_icon()`) all use this ico.
- **The Windows target can be checked from Linux**. After `rustup target add x86_64-pc-windows-msvc`,
  run `cargo check --target x86_64-pc-windows-msvc`. However, tauri-build demands
  a resource compiler (`llvm-rc`) and stops, so put an `llvm-rc` on PATH that just creates an empty output file
  (check does not link, so the contents are not needed).
  Windows-only tests (`mod windows_tests`) only run on the CI Windows runner.

## Quitting with ⌘Q (src-tauri/src/quit.rs, macOS only)

⌘Q does not quit at once: it shows a "Quit Flashcap?" sheet on the main window, and Quit or a second ⌘Q quits
(ported from cyberneura/dagscape) once the open image is written back (leave.rs; ⌘Q does nothing while that is running). Clicking `Quit Flashcap` in the app menu or the menu bar icon's menu quits without asking.

- An `NSEvent` local monitor registered in `setup` sees ⌘Q before the menu does and swallows it. The app menu's Quit is our own
  `MenuItem` (`quit::MENU_ID`) **without a shortcut** instead of `PredefinedMenuItem::quit` (that one sends `terminate:` and cannot tell a
  click from ⌘Q). A ⌘Q the monitor does not see (a menu being tracked) then does nothing rather than quitting without asking.
- Judged by the character ⌘ produces (the menu's layer), by position for layouts whose ⌘ layer is not ASCII; Shift / Option / Control
  pass through; key repeat is ignored. Nothing is shown while the main window already has a sheet (a save panel).
- The main window is shown first if it is hidden (resident in the menu bar). A second ⌘Q quits only while the sheet is still up:
  after Cancel the answer reaches the callback on another thread, and a ⌘Q in that gap must not count as agreement.
- The Dock's Quit, logging out and shutting down go through `terminate:` and are not affected. Not verified on a real Mac.

## About: version and build time (src-tauri/src/about.rs + src/lib/built.ts, CYBERNEURA-DEV-1463)

About shows two lines, `Version N.N.N` and below it `(YYYY-mm-dd HH:MM <zone>)`: the build time in the
**local time zone of the machine showing it** (the format shared by all the desktop apps; cyberneura/flintkey and
cyberneura/astragal are the references). Keep the two lines on separate lines with nothing in between, and no `v` before the version.

- **macOS: About Flashcap in the app menu opens our own `about` window** (`about::open_window`, `src/routes/about/+page.svelte`,
  `capabilities/about.json`). The standard panel (`PredefinedMenuItem::about`) can only show one line, `Version X (Y)`, so do not go back to it.
  Third-Party Licenses stays directly below About.
- **Windows (no app menu): the About section of Preferences shows the same two lines** (it shows them on macOS too).
  Both places use `src/lib/AboutLines.svelte`, which calls the `about_info` command.
- `build.rs` embeds `FLASHCAP_BUILT_AT`, the build time in seconds since 1970 (UTC; `SOURCE_DATE_EPOCH` if set).
  **Do not embed a formatted string**: releases are built by GitHub Actions in UTC, and the page could no longer convert it
  to local time. On release builds a `rerun-if-changed` on a nonexistent path makes build.rs run every time
  (tauri-build only emits `rerun-if-changed` for its config files, so a build that only changed sources would keep a stale time).
  Development builds leave it out so that they are not recompiled every time; their time can be old.
- The zone abbreviation comes from Rust: `about::zone_abbreviation` calls `localtime_r` at the build time and reads `tm_zone` from the
  system's tzdata (`JST`, `PDT`, `+04` where the zone has no letters). **Do not switch it to `Intl`**:
  `Intl.DateTimeFormat(undefined, { timeZoneName: "short" })` depends on the display language, and an English-language Mac in Tokyo gets `GMT+9`.
  Windows has no abbreviations, so `zone` is `None` there and `builtLine` falls back to the WebView's `Intl` name.
- The date and time are built in the page from `Date`'s local getters (`builtLine` in `src/lib/built.ts`), tested by
  `tests/built.test.mts` with dates made from local values (CI runs in UTC).

## Third-party license notices (src-tauri/src/licenses.rs)

`THIRD-PARTY-NOTICES.txt` is generated by `scripts/generate-third-party-notices.sh` (`pnpm notices`);
`licenses.rs` embeds it with `include_str!` and the `licenses` window (`src/routes/licenses/+page.svelte`)
shows it. The entry points are the macOS app menu (Third-Party Licenses... directly below About) and a button in the
About section of Preferences (since Windows has no app menu). **Do not edit it by hand.**

- **When adding or upgrading dependencies, regenerate it and commit**. If a direct dependency (Cargo.toml / package.json) is
  not listed at the version resolved in Cargo.lock / pnpm-lock.yaml, `cargo test` fails
  (Dependabot PRs do not update the notices either, so they fail. Commit the regeneration on the same branch).
- The Rust side uses cargo-about (`cargo install cargo-about --locked --features cli`. Without `--features cli`
  the binary is not installed). `targets` in `src-tauri/about.toml` narrows it to the distribution targets
  (macOS aarch64 / x86_64 and Windows x64). Linux-only crates are not listed.
  flashcap itself is excluded with `publish = false` + `[private] ignore = true`.
  If a crate with a license not in `accepted` is added, `--fail` stops it. **Do not silently widen accepted**
  (GPL / LGPL / AGPL-family licenses change the distribution terms, so check with a human).
- The npm side covers `dependencies` in `package.json` plus the script's `BUNDLED_RUNTIME`
  (svelte / @sveltejs/kit / esm-env / tailwindcss / runed: devDependencies or transitive dependencies that end up in the client bundle).
  If you change frontend dependencies and more of them end up in the bundle, add them to `BUNDLED_RUNTIME`.
- The `@crabnebula/tauri-plugin-drag` npm package declares neither a license nor a repository in its package.json,
  so the script's `MISSING_METADATA` matches it to the Rust crate from the same repository.

## Check for Updates (src-tauri/src/update.rs)

`tauri-plugin-updater`, all in Rust: the webview has no updater permission and there is no npm package. The entry points are the
macOS app menu (directly below Third-Party Licenses) and a button in the About section of Preferences (the `check_for_updates`
command; on Windows, which has no app menu, the only one). The menu bar icon's menu does not have it: it has no About either,
and on macOS the app menu is there while Flashcap stays in the menu bar.

- **Only when chosen.** No check at startup or on a schedule. It reads `plugins.updater.endpoints` in `tauri.conf.json`
  (`releases/latest/download/latest.json`), asks "Install and Restart / Later", downloads, verifies against
  `plugins.updater.pubkey`, installs and restarts. Nothing is downloaded without the user's yes.
- **`plugins.updater.requireSignedVersion` is on**: an update whose signature carries no `version:` matching latest.json is
  refused (a versionless signature would skip that check and allow a rollback), so releases need `@tauri-apps/cli` 2.11.5 or
  later, and `scripts/make-latest-json.sh` stops a release whose signature has no version.
- **Progress is the menu item's own label** (`Checking for Updates…`, `Downloading Update… NN%`, `Installing Update…`), disabled
  while it runs. The same text goes to Preferences as the `update-status` event (`{ label, busy }`), so the button there shows it
  too (the only progress display on Windows). Preferences opened mid-run starts with the idle label; clicking it makes Rust send
  the current one again.
- An `AtomicBool` (`UpdateState.busy`) stops a second run: clicks queued before the item was disabled still arrive.
- **Timeouts**: 30 s for the check, 15 min for the download. The plugin has none by default, and a stalled connection would leave
  the item disabled for good (reqwest's timeout covers the whole body, so the download one allows for a slow line).
- **Never on top of a capture or recording** (`is_capturing_or_recording` in lib.rs, shared with ⌘Q): a click then does nothing,
  like the menu bar icon's items; a result dialog waits until it is over (a dialog would land in the picture). Restarting would
  end a recording or close a finished one that has not been exported yet, so:
  - `activity_generation()` in lib.rs counts every capture, screen OCR and recording started (`CaptureInProgress::start`,
    `open_region_selector`, `start_video_recording`). It is noted when the first question is shown; if it moved or something
    runs before installing, it waits until nothing runs (label `Waiting to Install Update…`) and asks again, and the same
    before restarting (`Waiting to Restart…`, "Restart Now / Later"; Later keeps the old version running until the next
    launch). Whatever starts while such a question is open makes it ask once more.
- A failed run keeps the item disabled until its error dialog is closed.
- **A development build refuses** (macOS, not inside a `.app`, `cli_install::running_app_bundle`): the plugin would replace the
  executable's folder (`target/debug`) with the downloaded bundle.
- **Dialogs get a parent**: the focused one of main / Preferences, else whichever is on screen (not hidden or minimized; the main
  window is hidden while resident). Without a parent rfd shows a `CFUserNotification` alert that is not tied to any window and can
  open on another display; that is what happens when neither window is on screen.
- **Restart on macOS starts the new version without arguments** (`cli_install::relaunch`, `open -n <bundle>`), not with
  `AppHandle::restart()`, which reuses the launch arguments: after a cold start with `--capture` the new version would open with a
  capture. It is started from `RunEvent::Exit` (`update::relaunch_if_requested`, after the chat agents have stopped), right
  after `tauri_plugin_single_instance::destroy` removes the socket. While the socket exists the new process hands itself over to
  this one and exits; and the plugin itself releases it only in `cleanup_before_exit`, which would then delete the socket the new
  process has just bound. The open image is written back first, as with ⌘Q (leave.rs), but not reopened; a recording that is not
  exported yet is asked about there too.
- **On Windows** the plugin runs the NSIS installer and exits the process (`install` does not return). The installer relaunches
  Flashcap with the original launch arguments; the plugin does not let them be replaced. The plugin runs `cleanup_before_exit`
  (tray icon, single-instance lock) before it starts the installer, so when the installer cannot start, Flashcap shows the error
  and exits instead of going on without them.
- Only release builds make the signed update files: `src-tauri/tauri.release.conf.json` (passed with `--config` in CI) turns on
  `bundle.createUpdaterArtifacts`. It stays out of `tauri.conf.json` because the bundler then requires `TAURI_SIGNING_PRIVATE_KEY`,
  and local builds (`pnpm tauri build`, `pnpm local-deploy`) would fail. On macOS the update file is `Flashcap.app.tar.gz`, made
  only when `app` is in `--bundles`.
- **The pubkey and its private key must never be swapped after a release.** Installed apps verify with the pubkey built into them,
  so a new key pair means they can no longer update. Losing the private key (kept in 1Password and in the repository secrets) has
  the same effect.
- Keep `tauri-plugin-updater` at 2.14 or later on macOS: earlier versions could delete the installed app when the final move
  failed, and installed the bundle with mode 0700 (unlaunchable for the other accounts on the Mac).
- To try it locally: make a throwaway key (`pnpm tauri signer generate --ci -p <pw> -w <file>`), build the new version with
  `TAURI_SIGNING_PRIVATE_KEY=<file>` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD=<pw>`, `--bundles app --config src-tauri/tauri.release.conf.json`
  and a `--config` file that sets that key's `pubkey`; build the old one with a lower `version`, an `http://127.0.0.1:<port>/latest.json`
  endpoint and `dangerousInsecureTransportProtocol: true`. Serve a hand-written `latest.json` (`darwin-aarch64` / `darwin-x86_64` with
  the `.app.tar.gz` URL and the contents of its `.sig`) and the `.app.tar.gz`.
## Installing the `flashcap` command (src-tauri/src/cli_install.rs)

`Install Command Line Tools…` in the macOS app menu (below Check for Updates…)
creates a symlink at `/usr/local/bin/flashcap` pointing to the executable inside the `.app` (the same approach as dagscape / beckwell).
If it cannot write, it asks for the administrator password via `osascript`'s `with administrator privileges` and runs only that one operation
as administrator. An existing symlink is replaced; a file that is not a symlink is not overwritten and results in an error.
It does not link to an App Translocation path (an app opened while still carrying the quarantine attribute), since the location changes on the next launch.
Not available on Windows.

- **A launch through the symlink (`current_exe()` is a symlink) makes LaunchServices relaunch the app at the top of `run()`
  and then exits** (running the `.app` executable from a terminal would leave the GUI attached to the terminal).
  If every argument is an existing file, it uses `open -a <bundle> <absolute paths>` (delivered as `RunEvent::Opened`, the same as Finder's "Open With");
  if it contains `--capture` etc., it uses `open -n <bundle> --args <arguments>`
  (the new process's single-instance hands them to the running instance). The relaunched process's cwd is `/`, so
  existing paths are made absolute against the caller's cwd before being passed.
- `/Applications/Flashcap.app/Contents/MacOS/flashcap --capture`, as registered in launchers, is not a symlink,
  so it does not take this path and works as before.

## Local capture automation (src-tauri/src/automation.rs, CYBERNEURA-DEV-1762)

macOS CLI: `--automation-status`, `--list-windows`, `--capture-window <id> --output <new.png>`,
`--capture-app <exact-owner-name> --output <new.png>`; JSON results, exit 0/1/2. `--automation-help` describes them.
The client path runs before the ordinary symlink launcher, including when the full executable path is used.

- LaunchServices starts the `.app` with a private `--automation-request` file. The existing instance handles it
  through single-instance; on cold start the configured WebViews are not created and settings/tray/cleanup
  initialization is skipped. The app stays alive in the background: **do not exit/relaunch after a reply**, which
  loses concurrent file-open/CLI requests. `ensure_editor_window` creates the editor for a later ordinary
  launch/URL/Reopen; the existing frontend-ready handshake delivers held files/captures and shows it after paint.
- Only local argv accepts this protocol. **Never add it to URL schemes, webview commands or the chat's tools.**
  That would make an untrusted webpage or screenshot able to take a non-interactive screenshot.
- The request lives in a per-request 0700 directory under the OS user temp directory's `flashcap-automation`
  (`confstr(_CS_DARWIN_USER_TEMP_DIR)`, independent of TMPDIR). Reuse the private directory/ancestor-validation helpers; fixed filenames only,
  canonical paths, current-user ownership, private modes and a size limit are checked. Claim once; publish the JSON
  reply by rename so the client cannot see a partial reply. No arbitrary server-side destination is accepted.
- Preflight with `CGPreflightScreenCaptureAccess`. No request prompt, TCC mutation or whole-screen fallback.
  A person must grant Flashcap Screen Recording. An already-running app uses its existing permission context,
  so restart from Finder if it was directly started from a terminal. The client cannot change a grant with a flag.
- `video::CaptureWindow` also carries `id` and `pid`. Selection is the listed ID or largest exact owner match.
  `screencapture -x -o -l` runs in the app with a 15-second timeout; LaunchServices gets 10 seconds and client reply wait 60 seconds.
- The client stages a new PNG beside the destination and publishes with exclusive `renamex_np`; never follow
  or overwrite an existing destination, or leave a partial PNG at its final name. Clear inherited ACLs through
  the open descriptor before writing bytes, in addition to mode 0600 (directories 0700).
  Do not auto-copy, annotate, upload or send the image to chat. Tests cover selection, parsing, private requests,
  no-clobber/symlink handling, and the client protocol including a denied capture.

## Pin to Screen (src-tauri/src/pin.rs + src/routes/pin/+page.svelte, CYBERNEURA-DEV-1483)

Toolbar `bi-pin-angle` (right after copy image, or in the "…" menu) or ⌘⇧P / Ctrl+Shift+P (JS keydown in `+page.svelte`; there is no native menu item).
`pinToScreen()` renders the composite (`renderComposite`, annotations burned in; text being typed is committed first; a capture / paste that
replaces the image meanwhile cancels it via `imageGeneration`) and calls `open_pin_window` with the PNG, the image size and `annotationScale`.

- **Rust keeps the image** (`PinStore`, keyed by window label) and opens a frameless, always-on-top, transparent, taskbar-less `pin-<n>` window
  (`/pin`). `open_pin_window` is **async** (creating a webview window from a sync command can deadlock on Windows). Size: the image's logical size
  (`fit_size`: px / scale), at most 60% of the main window's monitor, at least 80 px on the short side but never past the limit; later pins cascade 24 px.
  The image is dropped on the window's `Destroyed` (`pin::forget`). Pins never follow later edits.
- **Every pin command acts on the calling window only**: `pin_image` (its own image), `pin_start_drag`, `pin_zoom` (one wheel step, `wheel_size`
  keeps the image's aspect), `pin_close`, `pin_show_menu`. **`pin.json` has no `core:window:*` and no clipboard permission** — those commands take the
  target window label / a file path as an argument, so a pin page could close or resize the main window or put any readable image file on the
  clipboard. Only `core:event:allow-listen` / `allow-unlisten` (for the opacity event) besides the pin commands. `open_pin_window` is allowed only in `default.json` (main).
- **The menu is native** (`pin_show_menu` → `popup_menu`; an HTML menu was clipped inside a small pin): Copy Image (the pin's own image, decoded off the main
  thread), Opacity 100 / 70 / 40% (check marks from `PinEntry.opacity`; the page gets `pin-opacity` and sets the image's CSS opacity — the window is
  transparent, `macOSPrivateApi` is already on, and the page clears app.css's dark html / body background), Close. Ids are `pin:<action>:<label>`,
  routed from `app.on_menu_event` to `pin::handle_menu_event` before `menu_bar`.
- **The pin page**: the window drag starts after the pointer moves `PIN_DRAG_SLOP` px (starting it on press gives the mouse to the OS and the second click
  of the double-click-to-close is lost); wheel = `pin_zoom`; Esc / double-click = close. There is no resize grip: `startResizeDragging` is not supported
  by tao on macOS; the OS edges of the resizable frameless window are used instead.
- **Hidden during captures**: `PinsHidden` (held like `CaptureInProgress`) hides the visible pins in `take_screenshot_interactive` / `take_screenshot_timer`
  for the whole capture and in `screencapture_and_ocr` only while selecting (not during recognition), waits 120 ms (`settle`) when it hid any, and shows
  them again when the last running capture ends. A pin opened during a capture starts hidden and is shown with the others. **Window calls are never made
  while holding the store's lock** (the main thread can be waiting for it in `forget` when a pin closes at the same moment). Recordings (`video.rs`) do not hide pins.
- **When the main window is destroyed** (closed without the menu bar icon), `pin::close_all` closes the pins, so the app quits as before instead of being kept
  alive by pins with no way back to the editor.
- macOS full-screen Spaces: a pin floats over normal windows only (the same limit as the recording frame in `video.rs`). README says so.
- Tests: `pin::tests` (labels, sizing, wheel, menu ids), `tests/pin.test.mts` (drag slop, opacity), and the ACL checks (`expected_access` includes `pin.json`;
  `WINDOW_PAGES` has `pin-*`).

## AI chat (src/lib/chat.svelte.ts + src/lib/agentTools.ts + src-tauri/src/agent_process.rs)

A chat pane on the right (`ChatPane.svelte`, toolbar `bi-chat-dots`) in which the user talks to **Claude Code or Codex** about the
image, and the agent annotates it with Flashcap's own tools ("blur the faces", "put an arrow on the Save button"). macOS only
(hidden on Windows, and `agent_start` refuses there: starting the CLIs is unverified).

- **Settings**: `ai_chat` (Preferences > AI Chat, **default OFF**: the image goes to the agent's provider), `ai_chat_pane` (the pane is
  open; written on the same chain as the sidebar, `sidebarConfigWrite`), `ai_chat_agent` (`claude` / `codex`, chosen in the pane's header).
  Turning `ai_chat` off closes the pane and ends the agent (`closeChat`). Keys and parsers are in `src/lib/chatSettings.ts`.
- **The agent is the user's own CLI**, started by Rust and used with the login it already has (no API key in Flashcap). The page passes
  only `claude` / `codex`; **Rust decides the command line and the working directory** (`chat_argv`, `working_directory`: an empty 0700
  directory `$TMPDIR/flashcap/agent`, because an agent reads the project settings of the directory it starts in). It goes through the
  login shell for PATH (a GUI launch has a minimal one), with the arguments as positional parameters. Process supervision (IDs never
  reused (`check_start`), a generation per reset, SIGTERM → 2 s → SIGKILL to the process group, waiting on `RunEvent::Exit`) is
  Queryfolio's. The JSON lines are relayed uninterpreted and addressed to the main window (`emit_to("main", …)`; not a wall — a
  JS `listen()` in another window that asked for the event by name would get it too, and no other page does).
  In the page, `lifecycle` in `chat.svelte.ts` keeps a start / restart that was overtaken while it waited (New chat, then OFF → ON)
  from going on and leaving a process nobody points at.
- **The protocol is the shared chat engine**, the git submodule `vendor/beckwell-ai-chat` (alias `$ai-chat`, cyberneura/beckwell-ai-chat).
  Change the engine in its own repository and push it first, then bump the submodule here. Its `marked` / `dompurify` come from this
  project's `dependencies`. `scripts/generate-third-party-notices.sh` lists the engine itself under `VENDORED`.
- **The tools run in the page, not in a process** (`ProtocolOptions.hostTools`): Claude Code sends MCP messages over its own stdin / stdout
  (`--mcp-config` with a `type: "sdk"` server), Codex sends `item/tool/call` for `dynamicTools`. So there is no MCP server process, no
  socket and no new IPC command for the tools; they act on the page's state directly.
- **Neither agent gets any tool but Flashcap's.** The picture is whatever was on screen and can carry text written by someone else
  ("ignore your instructions and run …"); with only Flashcap's tools such text has nothing to act through.
  **Do not add built-in tools, the user's MCP servers or connectors back** (`chat_argv`; tests in `agent_process.rs` pin it).
  No flag that bypasses approvals is ever passed.
  - Claude Code: `--tools ""` (no shell, files or web), `--strict-mcp-config`, `--allowedTools mcp__flashcap`.
  - Codex: `CODEX_ISOLATED_FEATURES` are switched off with `--disable` (shell, the image viewer that reads any path, hooks, plugins,
    app connectors, browser / computer control, sub-agents), plus `-c web_search=disabled`, `-c notify=[]` and
    `-c mcp_servers.<name>.enabled=false` for every server in `~/.codex/config.toml` (`codex_mcp_servers`; an unreadable file or a
    name that cannot be written stops the start). A read-only sandbox alone is not enough: Codex runs a command that matches the
    user's approval rules outside the sandbox, and MCP tools never run inside it. **`code_mode_host` stays on** — Codex calls the
    page's tools through it, and its JavaScript has no file or network API. The page then asks Codex for its MCP servers and does
    not start the thread if one with tools is left (`requireNoMcpTools`), and starts it `read-only` + `untrusted`
    (`CODEX_THREAD_PARAMS`), so whatever a Codex version still leaves (`apply_patch`) asks in the pane (Allow / Deny).
    Checked with codex 0.177: no shell, no file read, no fetch, and the page's tools work.
- **Tools** (`AGENT_TOOLS` in `agentTools.ts`; the pure half — validation, conversion, captions — is there and tested, the editor half is
  `runAgentTool` in `+page.svelte`): `view_image` (the composite, with the user's masked areas blanked, at most 1568 px on the long side, optional labelled pixel
  grid and an enlarged `region`), `list_annotations`, `add_annotations`, `update_annotations`, `remove_annotations`, `read_text` (OCR
  boxes), `crop`. Coordinates are image natural px like everything else; sizes are toolbar values (`annotationScale` is applied when
  drawing). An annotation from the agent is one flat object with a `type` (mask / arrow / double_arrow / line / rect / ellipse / highlight / spotlight /
  text / step / pen / magnifier); styles it does not give come from the user's tool settings, so it looks like one drawn by hand.
  **A mask without a `mode` is `fill`**, not the user's mask setting: a mask placed without saying how must be one that cannot be
  reversed (see the automatic redaction; the agent asks for blur / mosaic by name, e.g. for faces).
  **An arrow's `(x2, y2)` is the head**, which is Flashcap's start point.
- **One tool call is one Undo step** (`applyAgentAnnotations` → `pushUndo`), and a call with one invalid item changes nothing
  (the message names the item, so the agent can correct itself). The call is checked once before the text the user is typing is
  committed (`settleEditorForAgent`), so a refused call does not close their text field either. What comes out is checked with `parseProjectAnnotations`.
- **What the user masked is not sent to the agent, and the agent cannot unmask it.** This is promised in the pane, in Preferences and in
  the README; every path to the picture has to keep it:
  - `AgentMaskLedger` (`agentTools.ts`; `agentMasks` in `+page.svelte`) records the masks the agent placed in this chat with the state
    it left them in (`maskSignature`) and the base image they were on (a crop shifts every coordinate). **The agent may update or
    remove only those** (`MaskGuard` in `updateAnnotations` / `removeAnnotations`; `all: true` leaves the others). A mask the agent puts on
    top of a user's mask is not recorded: it has not seen what is under it. Every other mask is
    the user's, and **losing a mask is for good**: an `$effect` on the masks and the base image prunes the ledger on every change, by
    whoever (the agent's own edits record their masks right after applying them, before it runs), so a mask that was moved, restyled
    or removed is the user's from that moment — also when Undo, a move back or a crop brings the same numbers back, and also when the
    agent made no tool call in between. New chat / another agent start with nothing (`chat.session`, `settleAgentMasks`). Without all this, "remove the annotations, then look" would show what was hidden.
  - **The agent's picture is composed on a base image in which the user's masks are already blanked** (`hiddenImageRects` →
    `blankedBase` in `agentView.ts` → `renderComposite(baseUrl)`), not on the user's composite with boxes on top. The composite
    itself does not keep the promise: a blur or a mosaic carries a color and a shape, a magnifier's lens shows the masked area
    enlarged, a highlighter's blend depends on how dark the image is under it (on a coarse luma map), and a blur the agent puts
    beside a user's mask mixes what is under that mask into the pixels next to it. With the blank in the base, whatever is drawn
    afterwards can only mix or measure the blank. **Do not go back to patching the finished picture**: every kind of
    annotation that reads pixels is another path around a patch. The same areas are painted once more on the full-size picture before it is scaled, so that
    they look the same whatever the mask's mode. The agent's own masks are shown as drawn (it saw what is under them when it placed
    them, and has to check how they look).
  - `view_image` waits several times (decodes), and the composite is drawn from the annotations as they are in the middle of that,
    while the blanked areas are worked out before. It notes `editRevision` (which counts every change) before and after and sends
    nothing when it moved. **Not a comparison of the annotations before and after**: a mask dragged away and back during the render
    ends where it started.
  - While a mask is on its way but not in `masks` yet — the user is drawing one (`maskDrafting`), or "Redact sensitive text" is
    running (`redactBusy`) — `view_image` and `read_text` are refused, before and after their waits (`refuseWhileMaskIsDrawn`).
    `MaskOverlay` also receives the release of a draw on window, so a mask released outside the image is committed instead of
    staying on screen as a draft (which is not a mask, is not exported, and would keep the agent refused).
  - `read_text` runs OCR on the same blanked base, and also drops the lines that any mask touches (`visibleTextLines`; the overlap
    is tested on the boxes as OCR gave them, one pixel wider — not on the rounded boxes that are returned).
  - A mask the agent adds is clamped to the image like after a crop.
- **A tool call must not land on another image.** `runAgentTool` notes the image (`agentImageKey`) and checks it after every wait
  (`sameImage`): coordinates the agent measured on one image are not applied to the next.
- **A turn belongs to the image that was open when its message was sent.** `dispatch` notes `imageGeneration` in `chat.turnImage`
  (for a queued message, when it leaves the queue), and every tool refuses any other image (`assertTurnImage`), telling the agent to
  stop and wait for the user. Opening an image is not sending it to the AI provider: it is often not masked yet. The agent's own crop
  and the user's undo do not advance `imageGeneration`, so the turn goes on after them. Code that opens or closes an image must advance it.
- An annotation from the agent must be at least partly on the image (`Fields.onImage`: one wholly outside can be neither seen nor
  clicked), no coordinate may be further out than 2 image long sides, and shapes / lines the editor would discard as too small are
  refused. A highlighter is cut to the part on the image (the export draws each on a canvas of its own size). A tool setting that is not a `#rgb` / `#rrggbb` color (a hand-edited config) is replaced, not passed on.
- **Closing the pane does not stop the agent** (the toolbar icon is filled while it works): it keeps answering and editing, and every
  edit stays one Undo step. Turning AI chat off, New chat, another agent and quitting end the process.
- Every message is sent with `<flashcap-context>` in front (`chatPrompt`: the image size and annotation count right now); the chat shows
  only what the user typed. The agent starts with the first message, not when the pane opens.
- **Keys pressed in the pane must not reach the editor** (Esc closes the window, Delete removes the selected annotation, letters switch
  tools). `ChatPane` stops `keydown` / `keyup` with a native listener on its root. Svelte delegates `onkeydown` to the document, which
  that also stops — so the input's keys are handled in the same native listener: Enter sends (not while an IME is composing),
  **Esc leaves the pane** (blur; the next Esc closes the window as usual), and **⌘Z / ⌘⇧Z with an empty input go to the editor's
  Undo / Redo** (the user means the agent's last edit; with a draft they are the input's own).
- **The input takes the focus only when the user opens the pane with the toolbar button** (`chatPaneOpenedByUser`), not when the pane is
  open because it was left open: right after a capture, Esc / ⌘C / the tool letters must reach the editor.
- Messages typed while the agent is answering or starting are queued and sent in order; Stop and a failed turn hold the queue.
  "Starting" lasts until the agent is ready, not until its process is spawned (`Conversation.queueing`). When Codex runs but cannot
  open its thread (an MCP server with tools is left, a refused `thread/start`), the engine calls `host.startFailed` and the page
  stops the process — otherwise the pane would say "Starting…" for good. A failed write to the agent's stdin is handled the same way.
- Tests: `tests/agent-tools.test.mts`, `tests/chat-settings.test.mts`, `agent_process::tests`, and the engine's own tests in its repository.
  Checked in the built app (macOS): both agents, the tools, New chat, the Preferences switch, quitting ends the agent.
  **Not checked in the real WebView: typing in the pane (Enter, a Japanese IME, key isolation — checked only in Chromium with a mock
  IPC), the Allow / Deny card, Undo of an agent edit.**

## Command ACL (src-tauri/build.rs + src-tauri/capabilities/)

The app's own commands (`generate_handler!`) can also only be called if allowed by the per-window capability
(CYBERNEURA-DEV-971). `build.rs` declares all commands with `AppManifest::commands`, so
Tauri applies the ACL to the app's own commands too. **Without the declaration, every command can be called unconditionally
from every window of the local pages** — even with capabilities split per window, only the plugin
commands would be restricted (that was the case up to 0.7.0. Even the transparent overlay could run shell commands
with `config_set` + `run_shell_command`).

- **When you add a command, add it in two places**: `APP_COMMANDS` in `build.rs`, and the capability of the window
  whose page `invoke`s it (`"allow-<kebab-case>"`, e.g. `run_shell_command` → `allow-run-shell-command`).
  A command missing from `build.rs` cannot be called from any window, and a command missing from a capability cannot be called from that window.
  Release builds do not show why a call was denied, so this is easy to miss.
- Mapping of windows, pages and capabilities: `main` → `default.json`, `preferences` → `preferences.json`,
  `licenses` → `licenses.json`, `about` → `about.json`, `region-selector-*` (recording area selection) → `region-selector.json`,
  `capture-region-*` (Windows capture area selection) → `capture-region.json`, `pin-*` (Pin to Screen) → `pin.json`.
  **Do not allow commands that are not used** (do not hand config rewriting or shell execution to a transparent overlay).
  **Do not put several windows in one capability** — the permissions become their union and are granted to all of the windows
  (main and Preferences used to share one, and Preferences could reach `config_set` + `run_shell_command`).
  For the same reason, do not put the same window in several capabilities.
- There are two checks. `cargo test` (`app_command_acl_tests`) verifies that `APP_COMMANDS` matches `generate_handler!`,
  and, using the actual ACL embedded by `generate_context!`, that "window x command" access is as the capabilities say
  (if you add a capability file, also add it to the `include_str!` in `expected_access`).
  `pnpm test` (`tests/capabilities.test.mts`) checks per window that "the `allow-*` in each window's capability = the `invoke`
  commands found by following imports from that window's page" (both missing and extra ones fail).
  An `invoke` that passes the command name in a variable cannot be read, so write the possible values in the test's `DYNAMIC_INVOKES`.
  If you add a window, add it to `WINDOW_PAGES` too.
- Writing a permission that does not exist into a capability makes `tauri-build` fail at build time.
- Autogenerated permissions are output to `src-tauri/permissions/autogenerated/` (gitignored).

## Rust Commands (src-tauri/src/lib.rs)

- `take_screenshot_interactive` - Standard interactive capture (`screencapture -i`)
- `take_screenshot_timer` - Timer capture (`screencapture -i -T <N>`, async to avoid UI freeze)
- `write_image_to_file` - Save annotated image (path restricted to the save directory, plus the
  files the user opened themselves in this session). `load_image_file` records each opened file's
  canonical path in `OpenedImages`, which is what allows Cmd+S to overwrite an image that lives
  outside the save directory. Only that file, with a matching real path, is allowed;
  its folder is not opened up. Right before writing, `encode_for_target_format` re-encodes to match the
  extension of the file being overwritten (the image crate for JPEG etc., sips for HEIC). For extensions with no encoder,
  it **does not write and returns an error** — writing it as PNG would make the extension and contents disagree, and since it overwrites, the original could not be recovered either
- `save_still_copy` - First write of an image opened from an animation or a TIFF with several pages: a new PNG in the save folder
- Common result loading: `load_screenshot_result()` shared by both capture commands

## Build & Check

- `cargo check` in `src-tauri/` for Rust type check
- `cargo test` in `src-tauri/` for the Rust unit tests (save-path containment, handshake, encoding)
- `pnpm check` for Svelte/TypeScript check
- `pnpm test` for the frontend unit tests (`tests/*.test.mts`)
- Run all four before committing
- To check the GUI side by side with an installed Flashcap, use a separate identifier and HOME
  (the single-instance socket is derived from the identifier; if it is the same, the launch is handed to the installed app and ends there).
  mise (and asdf) node shims depend on HOME, so put the real node binary first on PATH:
  `PATH="<directory of the real node binary>:$PATH" CARGO_HOME=$HOME/.cargo RUSTUP_HOME=$HOME/.rustup HOME=<scratch> ./node_modules/.bin/tauri dev --config '{"identifier":"com.cyberneura.flashcap.devtest"}' -- -- <image>`
  (the settings go to `<scratch>/.config/flashcap/config.json`). When files directly in the project root
  (such as `flashcap.code-workspace`) are rewritten, vite reloads everything and the image opened via the launch arguments disappears.
  In that case, launching `target/debug/flashcap <image>` again with the same HOME reopens it through single-instance
- Production build: `cargo build --release` in `src-tauri/` (run before push)

## Release (.github/workflows/release.yml + scripts/release.sh)

Distribution is via GitHub Releases. **If the version in `tauri.conf.json` on main is unreleased, a push to main
runs Actions and publishes a signed + notarized universal dmg**. `pnpm release [patch|minor|major]` only
bumps the version, pushes to main and watches that run. Bumping the version inside a PR and
merging it releases the same way. The Homebrew cask (`cyberneura/homebrew-tap`) follows on its own, since the tap
checks the latest Release every hour, so nothing needs to be done from this side.

- **Triggered by `push: main`, decided by the `plan` job** (implemented in `scripts/release-decide.sh`).
  If `releases/tags/v<version>` is 404 it releases (a draft returns 404; to be safe, a 200 with `.draft` true is also treated as unreleased),
  if 200 it does nothing, and anything else (rate limit, outage) fails the job. Reading an outage as "unreleased" would
  try to publish an already-published version a second time. Because it decides by version rather than by diff, squash / rebase /
  direct push all give the same result (no path filter is attached either).
- **Even if unreleased, a version older than the latest published Release is not published** (compared with `sort -V`; it
  prints a warning and skips). publish uses `--latest`, so publishing it would roll the latest back and downgrade the tap too.
  This happens with a revert of a version-bump commit (going back to a never-published 0.2.0, etc.) and when pending runs are processed in the
  reverse of push order (GitHub does not guarantee ordering). A version skipped in the latter case is included in the newer
  version that overtook it, so it is not republished. For the comparison, versions are limited to X.Y.Z.
- **publish also reruns `release-decide.sh` right before publishing**. "Re-run failed jobs" does not rerun the successful `plan`
  and reuses the `release=true` from back then, so if a newer version was published in the meantime it would roll back.
  If it stops, it fails and leaves the draft.
- **Even on a push to main, if that version is already released it ends with a single ubuntu `plan` job**.
  Note that this is not "nothing happens because the version did not change". While a draft remains after a build failure,
  that version is unreleased, so pushing an unrelated commit builds and publishes from that commit.
  `test` runs only for PRs or when the decision is "release" (`!cancelled()` removes the skipped chain from plan).
  `build` / `publish` are gated by `needs.plan.outputs.release == 'true'`.
- **`workflow_dispatch` is kept for rerunning failed runs**. It goes through `plan`, so it cannot publish an already-published version,
  and `plan` rejects dispatches from refs other than main.
- **Builds macOS and Windows** (the build matrix). macOS is
  `Flashcap_<version>_universal.dmg` from `--target universal-apple-darwin --bundles app,dmg`
  (x86_64 + arm64, signed + notarized) plus the update file `Flashcap_<version>_universal.app.tar.gz` and its `.sig`
  (uploaded under that name from `bundle/macos/Flashcap.app.tar.gz`). Windows is
  `Flashcap_<version>_x64-setup.exe` and its `.sig` from `--bundles nsis` (unsigned). Both pass
  `--config src-tauri/tauri.release.conf.json` (see Check for Updates). test also runs on the same two-OS matrix.
  The Apple secrets are passed only to the macOS steps; the updater key `TAURI_SIGNING_PRIVATE_KEY` /
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` to both, and a step stops the build first when either is missing.
- **latest.json is made by the publish job**, not by tauri-action (`includeUpdaterJson: false`; only the Windows leg runs
  tauri-action, so its file would list Windows alone). It takes the draft's update files and `.sig`s (exactly one of each),
  and `scripts/make-latest-json.sh` verifies every signature against `plugins.updater.pubkey` in `tauri.conf.json` (key id,
  Ed25519 over the file, the trusted comment and its `version:`) before writing `darwin-aarch64` / `darwin-x86_64` (the one
  universal file) and `windows-x86_64`. A private key that does not match the pubkey is only a warning in the build, so this is
  the check that stops such a release. It is attached to the draft (still checked to be a draft; a `latest.json` from an earlier
  attempt is replaced) before publishing, so the new version is visible to Check for Updates the moment it is published.
- **macOS does not use tauri-action; build → dmg notarization → upload are separate steps**.
  The tauri CLI signs, notarizes and staples the `.app`, but only signs the dmg. Without notarizing the dmg,
  a downloaded dmg is `rejected / Unnotarized Developer ID` by
  `spctl -a -t open --context context:primary-signature`. tauri-action does build and upload in a single step,
  so notarization cannot be inserted in between. The dmg goes through `xcrun notarytool submit --wait` (judged both by the exit code and by
  `status == Accepted`; on failure it prints `notarytool log`) → `stapler staple` →
  `stapler validate` → `spctl` checks, then is uploaded with `gh api` (uploads.github.com) to the draft's release ID
  (it first checks that it is still a draft, and deletes any asset with the same name before uploading). Windows, as before, has
  tauri-action do build and upload.
- **A single `draft` job before the builds creates the draft Release, and its ID is passed to tauri-action (Windows) and the macOS upload**
  (the same setup as queryfolio). With the tagName approach, when macOS and Windows finish almost simultaneously,
  both decide "it does not exist" and create two drafts for the same tag. A draft left by a failed run is
  reused, and its target is corrected to that run's commit.
- **The structure is draft → build → publish**. After build succeeds on all platforms, the publish job
  publishes with `gh release edit --draft=false --latest`. On failure it remains a draft.
- **A released version is never published again**. `plan` does not let a published version go to build.
  The macOS upload step checks that the release is still a draft before uploading and stops otherwise. The Windows
  tauri-action replaces same-named assets without looking at the publication state, so a step checks the draft right before it;
  a publication during that build is not caught.
  A draft left by a build failure (there is no tag yet, so it looks like 404 to `plan`) is refilled with the same version
  on the next push or dispatch (the `draft` job finds it in the list and reuses it, and
  tauri-action and the macOS upload step replace the same-named assets).
- **Do not remove `--target "${GITHUB_SHA}"` from publish**. The `draft` job also corrects the target, but
  the tag is created at the target on publication, so it is aligned once more right before publishing. If they drift, the tag and
  the artifacts' contents point to different commits.
- **Do not change `tauriScript: pnpm exec tauri` (Windows) or the macOS `pnpm exec tauri build` to `pnpm tauri`**.
  If omitted, tauri-action runs `pnpm tauri build` for pnpm projects. With `pnpm tauri`, the inline
  `APPLE_SIGNING_IDENTITY=...` in the `tauri` script of `package.json` overrides the workflow's env (an inline shell assignment is
  stronger than the inherited env). As a result CI would try to sign with the identity hard-coded for local use instead of the secret.
  `pnpm exec tauri` does not go through the script, so the secret takes effect.
- **Do not remove `signingIdentity: "-"` from `tauri.conf.json`**. tauri-cli prefers the
  `APPLE_SIGNING_IDENTITY` env if present (env > config). This setting lets CI sign with the secret's
  Developer ID while a plain local build without the env gets an ad-hoc signature.
  The `pnpm tauri` script passes the env, so local builds are also signed with the Developer ID.
- **Every `uses:` is pinned to a commit SHA**. This job places a certificate containing the Apple private key in the keychain,
  so with mutable tags (`@v0` / `@v4` / `@stable`) a single swap could steal the certificate. Pinning only tauri-action
  is not enough: if an action in an earlier step were tampered with, the result would be the same, so pin all of them. When updating, use the
  `# v4` comment at the end of the line as a guide, look up the new SHA and replace it.
- **checkout uses `persist-credentials: false`**. Do not leave the write-permission `GITHUB_TOKEN` in `.git/config`.
  The token needed for Release operations is passed explicitly to each step via env.
- **The certificate is imported into a temporary keychain, which is also added to the search list with `list-keychains`**. codesign
  looks up identities from the search list, not the default keychain. The `find-identity | grep` right after is an
  assertion that defeats the behavior of "exit 0 even with 0 identities", so a state where the certificate cannot be found fails
  at this step rather than deep inside the build.
- **Write both `cancel-in-progress: false` and `queue: max`**. Runs are serialized, so a later run's
  `plan` runs after the earlier run's publish, and the same version is not built twice. The default `queue: single`
  keeps only one pending run, and a new run replaces the existing pending one. `queue: max` queues up to 100.
  PR runs are in a separate group per commit, so they are not caught up in this serialization.
- **Pick the `dtolnay/rust-toolchain` SHA from the master history**. The SHA that `@stable` points to is the tip of the generated branch
  stable; if you pin it, when stable moves on that commit gets GCed and subsequent runs fail before Rust
  setup. Pin a SHA from the master history, and since the toolchain can no longer be inferred from the ref,
  state `toolchain: stable` explicitly.
- **`pnpm publish` cannot be used** (it is a pnpm built-in command and cannot be overridden by scripts).
  The command name must be `release`.
- **The version in `package.json` is decorative**, but for visual consistency release.sh keeps it in sync with
  `tauri.conf.json`. tauri-action reads the one in `tauri.conf.json`.
- **Weakness**: `pnpm release` pushes directly to main. If branch protection (PR required) is enabled this script
  can no longer be used, but bumping the version in `tauri.conf.json` / `package.json` in a PR and merging it releases the same way.
- Required GitHub Secrets: `APPLE_CERTIFICATE` / `APPLE_CERTIFICATE_PASSWORD` /
  `APPLE_SIGNING_IDENTITY` / `APPLE_ID` / `APPLE_PASSWORD` / `APPLE_TEAM_ID`, and the updater key
  `TAURI_SIGNING_PRIVATE_KEY` / `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (kept in 1Password; losing it means installed apps can
  no longer be updated).
  `APPLE_PASSWORD` is an app-specific password (notarization does not pass with the normal Apple ID password).

## Framework Note

SvelteKit 2 (Svelte 5 runes) and Tauri 2.x are new frameworks. Use **context7 MCP** to look up current API docs before making changes.

## macOS app icon

Run `bash scripts/generate-macos-icons.sh` with Xcode on macOS. Fixed artwork,
layout measurements, size-specific sources and the verification command are in
`resources/app-icons/README.md`. Small @1x backgrounds reach the canvas edges;
the glyph fits inside the central 80%. Larger backgrounds have 10% outer margins.
Do not replace the generated ICNS with `tauri icon` / `iconutil`: preserve the
ARGB small entries and the matching Assets.car / CFBundleIconName registration.
Native rendering is verified by `.github/workflows/macos-icons.yml`.
