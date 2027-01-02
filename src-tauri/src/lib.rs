// Suppress the unexpected_cfgs (cargo-clippy) warning raised when objc 0.2's msg_send! macro expands
#![allow(unexpected_cfgs)]

mod about;
#[cfg(target_os = "macos")]
mod automation;
mod agent_process;
mod pin;
mod auto_copy;
mod cli_install;
mod config;
mod leave;
mod licenses;
mod menu_bar;
mod ocr;
mod ocr_lines;
mod projects;
#[cfg(target_os = "macos")]
mod quit;
mod region_capture;
mod share_image;
mod share_scale;
mod shell_command;
mod thumbnails;
mod update;
mod video;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::process::Command;
#[cfg(target_os = "macos")]
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{Emitter, Listener, Manager, WebviewUrl, WebviewWindowBuilder};

const SUPPORTED_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp", "tiff", "tif", "heic", "heif"];

#[derive(Debug, Serialize, Deserialize)]
pub struct ScreenshotResult {
    pub width: usize,
    pub height: usize,
    pub data: String,      // base64 encoded PNG
    pub file_path: String, // saved file path
    /// Factor applied to annotation line thickness and text size (CYBERNEURA-DEV-1237). 2 for a Retina
    /// capture. 1 for anything other than a capture (paste / file), since the capture scale is unknown
    pub annotation_scale: u32,
    /// "Add a border to new images" is on for this capture (CYBERNEURA-DEV-1662): the page draws the border, writes the
    /// file and does the auto-copy. Always false for paste / file
    pub add_border: bool,
    /// The file holds several images (an animation, or a TIFF with several pages) and `data` is only one of them
    /// (CYBERNEURA-DEV-1766, CYBERNEURA-DEV-1778). The page must write to a new PNG (`save_still_copy`), never back to
    /// `file_path`
    pub several_images: bool,
}

/// Directory flashcap uses for temporary files and the default save folder ($TMPDIR/flashcap)
///
/// **Do not use /tmp directly.** On macOS /tmp (= /private/tmp) is a shared area with mode 1777,
/// readable from other user accounts on the same Mac. What this app handles is exactly what was on
/// screen (password prompts, internal documents, email), so the default location must not be
/// readable by others.
///
/// On macOS std::env::temp_dir() normally returns $TMPDIR (/var/folders/.../T/), which is private to
/// the user. However, **in an environment where TMPDIR is unset it falls back to /tmp**, so do not
/// assume "it's temp_dir(), so it's safe". The actual permissions are checked and tightened by
/// ensure_private_flashcap_dir().
pub(crate) fn flashcap_temp_dir() -> PathBuf {
    std::env::temp_dir().join("flashcap")
}

/// Create a directory that only the owner can read and write (along with its parents, if missing)
///
/// std::fs::create_dir_all does not take a mode, so depending on the umask it can end up 0755.
/// That is too wide for a place holding screenshots, so we create it with an explicit mode.
/// mkdir(2)'s mode is only ever narrowed by the umask, so it never ends up wider than 0700.
///
/// **The mode of an already existing directory is not changed.** This is so we do not tighten, for
/// our own convenience, the permissions of an existing folder the user named with custom:. To
/// re-tighten flashcap's own working directory, use ensure_private_flashcap_dir().
#[cfg(unix)]
pub(crate) fn create_private_dir<P: AsRef<Path>>(dir: P) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// Windows has no Unix mode. A created directory inherits its parent's ACL, so the default location
/// (%TEMP%\flashcap; %TEMP% is %LOCALAPPDATA%\Temp, private to the user) cannot be read from other
/// accounts. For an arbitrary custom: folder, it depends on the ACL of that folder's parent
#[cfg(not(unix))]
pub(crate) fn create_private_dir<P: AsRef<Path>>(dir: P) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

/// Check that dir and its ancestors contain no element that accounts other than ours can tamper with
///
/// **dir's own mode is not enough.** Even for a 0700 directory, if its **entry** sits under a parent
/// that anyone can write to, the whole thing can be renamed and swapped without traversing into it.
/// As long as we walk the path by name again, no element along the way may be interfered with.
///
/// What we look at is the group and other write bits. **Sticky is not made an exception.**
/// With sticky, others cannot remove someone else's entries, so swapping by rename is prevented, but
/// allowing it would let /tmp (1777) pass. The ancestors of macOS's $TMPDIR
/// (/var/folders/... and /private/var, /) are all unwritable by others, so making an exception would
/// let /tmp in with no practical benefit.
///
/// **The owner is checked too.** The mode alone is not enough: a 0755 directory owned by someone else
/// has no group/other write bits set, so it passes the mode check, but **its owner can write to it**,
/// and so can rename and swap the next element between the check and the write.
/// The final chmod proves ownership only for the `flashcap` directory, so the path along the way can
/// only be checked here. Only root and ourselves are allowed (without allowing root, `/` and `/var`
/// would fail).
///
/// Limits: only the Unix mode and uid are looked at. macOS extended ACLs are not checked, so an
/// element opened to other users by an ACL passes here. Also, the path is not fully pinned between
/// this check and the actual write (that would require holding handles with openat/O_NOFOLLOW).
/// Both are residual risks, not something this function closes off.
#[cfg(unix)]
fn reject_if_others_can_meddle(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::fs::PermissionsExt;

    // SAFETY: getuid always succeeds, is async-signal-safe and has no side effects
    let self_uid = unsafe { libc::getuid() };

    for ancestor in dir.ancestors() {
        let meta = std::fs::metadata(ancestor)?;
        let mode = meta.permissions().mode();
        if mode & 0o022 != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "{} is writable by other accounts, so {} cannot be trusted; refusing to \
                     store screen captures there (is TMPDIR set?)",
                    ancestor.display(),
                    dir.display()
                ),
            ));
        }
        let owner = meta.uid();
        if owner != 0 && owner != self_uid {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "{} is owned by uid {} (neither root nor the current user), so {} cannot \
                     be trusted; refusing to store screen captures there (is TMPDIR set?)",
                    ancestor.display(),
                    owner,
                    dir.display()
                ),
            ));
        }
    }
    Ok(())
}

/// Return flashcap's own working directory, made accessible only to the owner
///
/// **The point of this function is to re-tighten a directory that already exists.** $TMPDIR/flashcap
/// was created by the video_temp_dir() of earlier versions with create_dir_all, and depending on the
/// umask it remains 0755. Passing a mode only on creation does not fix the environment of users who
/// have already recorded once (and while it stays unfixed, screenshots would start being placed
/// there).
///
/// There is no need to look up the uid to check the owner. **chmod only succeeds for the owner**, so
/// for a directory created by someone else this fails here with EPERM. In that case we do not take it
/// back; we return an error and stop writing. That is why chmod is called **every time, whatever the
/// current mode**. Skipping it when the mode is already 0700 would let a 0700 directory owned by
/// someone else slip through (the ownership check is this call itself, so skipping it also skips the
/// check).
///
/// **Only the Unix mode is guaranteed.** macOS extended ACLs are not looked at, so a directory opened
/// to other users by an ACL passes here. That is a residual risk, not something this function closes
/// off. To close it, go as far as chmod -N.
pub(crate) fn ensure_private_flashcap_dir() -> std::io::Result<PathBuf> {
    // If anywhere on the way to the location is writable by someone other than us, the checks that
    // follow mean nothing. "stat, chmod, then use" is three steps that walk the path by name again,
    // so if some element is swapped in between, what was checked and where we actually write are
    // different things (TOCTOU). First make sure nobody can interfere.
    //
    // macOS GUI processes are always given a user-private TMPDIR (0700) by launchd, so the only
    // things caught here are an abnormal launch that dropped TMPDIR, or a machine whose /var is
    // broken. In that case, stopping without capturing is better than silently falling back to /tmp.
    //
    // Windows is protected by ACLs instead of mode and uid, and this check does not apply.
    // %TEMP% (%LOCALAPPDATA%\Temp) has a user-private ACL, so we rely on that.
    #[cfg(unix)]
    reject_if_others_can_meddle(&std::env::temp_dir())?;

    let dir = flashcap_temp_dir();
    create_private_dir(&dir)?;

    // Do not let writes go through a symlink. If the working directory actually points somewhere
    // else, all later writes and deletions would go there. symlink_metadata does not follow links,
    // so it can tell here "is this a real directory and not a link".
    let meta = std::fs::symlink_metadata(&dir)?;
    if !meta.file_type().is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{} is not a real directory", dir.display()),
        ));
    }

    // **Tighten first, then clean up. The other order is pointless.**
    //
    // If cleanup came first, in the gap between finishing the cleanup and chmod taking effect, a new
    // symlink could be placed in the still-writable directory. It would remain inside "the cleaned,
    // trusted directory", and later writes would escape to where the link points.
    // Once it is 0700, others can no longer add entries, so the cleanup afterwards finishes without
    // missing anything.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }

    // Clean up what others left behind before it was tightened.
    //
    // **Fixing the mode alone is not enough.** A directory created 0755 / 0775 by an earlier version
    // still holds entries others could create before it was tightened. In particular,
    // `flashcap-paste-<timestamp>.png` has a predictable name, so if a symlink was planted in
    // advance, writes after re-tightening would escape to where the link points.
    let had_foreign_entries = purge_foreign_entries(&dir)?;
    if had_foreign_entries {
        eprintln!(
            "[flashcap] {} contained entries owned by other accounts or symlinks; removed them",
            dir.display()
        );
    }

    Ok(dir)
}

/// Remove everything from the working directory except "regular files / directories we own"
///
/// What is removed is symlinks and entries owned by anyone else. **Symlinks are removed without
/// looking inside** (following them would make the decision depend on the link target). Returns true
/// if even one entry was removed.
///
/// Only temporary files flashcap creates itself are kept here, so nothing is lost by removing.
/// Conversely, leaving them would make writes after re-tightening step on someone else's trap.
fn purge_foreign_entries(dir: &Path) -> std::io::Result<bool> {
    let mut removed_any = false;

    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        // symlink_metadata does not follow links
        let meta = std::fs::symlink_metadata(&path)?;
        let is_symlink = meta.file_type().is_symlink();
        if !is_symlink && is_owned_by_self(&meta) {
            continue;
        }
        let removed = if !is_symlink && meta.file_type().is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match removed {
            Ok(()) => removed_any = true,
            Err(e) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "{} could not be removed ({e}); refusing to use {} for screen captures",
                        path.display(),
                        dir.display()
                    ),
                ))
            }
        }
    }
    Ok(removed_any)
}

/// Whether the entry is owned by us
#[cfg(unix)]
fn is_owned_by_self(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: getuid always succeeds, is async-signal-safe and has no side effects
    meta.uid() == unsafe { libc::getuid() }
}

/// On Windows the owner is an ACL concept and cannot be read from std. %TEMP% is private to the user,
/// so other accounts cannot place entries there, and here we only clean up symlinks
#[cfg(not(unix))]
fn is_owned_by_self(_meta: &std::fs::Metadata) -> bool {
    true
}

/// A disposable private subdirectory used as the output location of an external command
///
/// What is reserved here is the **name**. A directory, not a file, is created with mkdir.
/// mkdir always fails for an existing name (= equivalent to O_EXCL), so if it succeeds it is certain
/// that "we took this name", and moreover **it stays reserved until we are done with the file name
/// inside**. With the approach of creating a file with O_EXCL and removing it, there was a gap from
/// the moment it was removed until the external command created it, so it was not a reservation.
/// The output file itself does not exist yet, so this also does not depend on whether the external
/// command can overwrite an existing file.
///
/// Cleaning up so that what was on screen is not left behind has many early exits, and writing it by
/// hand always misses some (especially **when the Future is cancelled, not a single following line
/// runs**). Putting it on drop removes it the same way whether cancelled or returning early.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) struct PrivateWorkdir {
    dir: PathBuf,
    /// Output location passed to the external command (a fixed name inside dir)
    ///
    /// **Do not reduce it to a String.** Unix paths are byte strings and not necessarily UTF-8, and
    /// to_string_lossy() replaces invalid bytes with U+FFFD. If TMPDIR contains non-UTF-8 bytes, a
    /// different (nonexistent) path from the directory actually created would be passed to the
    /// external command.
    pub(crate) path: PathBuf,
}

impl Drop for PrivateWorkdir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Reserve one PrivateWorkdir under flashcap's working directory
///
/// ensure_private_flashcap_dir() is used as the base. **Do not use std::env::temp_dir() directly.**
/// In an environment where TMPDIR is unset it falls back to /tmp (mode 1777), and what was on screen
/// becomes readable from other accounts on the same Mac.
/// If preparing the base fails, return an error without writing (stopping without capturing is right).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn create_private_workdir(
    prefix: &str,
    file_name: &str,
) -> Result<PrivateWorkdir, String> {
    let base = ensure_private_flashcap_dir()
        .map_err(|e| format!("Failed to prepare the temp directory: {}", e))?;
    reserve_private_workdir(&base, prefix, file_name)
}

/// Reserve one mode 0700 subdirectory under base
///
/// base is taken as an argument so that this reservation logic alone can be tested separately from
/// preparing the base. Real callers use create_private_workdir.
///
/// The name is PID + nanoseconds. PID alone would collide for concurrent runs in the same process.
/// Even on a collision mkdir rejects it, so the result is a retry rather than a mix-up.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn reserve_private_workdir(
    base: &Path,
    prefix: &str,
    file_name: &str,
) -> Result<PrivateWorkdir, String> {
    for _ in 0..16 {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = base.join(format!("{}-{}-{}", prefix, std::process::id(), ts));
        match create_exclusive_private_dir(&dir) {
            Ok(()) => {
                let path = dir.join(file_name);
                return Ok(PrivateWorkdir { dir, path });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Failed to create the temp directory: {}", e)),
        }
    }
    Err(format!("Failed to reserve a temp directory for {}", prefix))
}

/// Create a single level (AlreadyExists if it exists). On Unix it is created 0700, owner only
#[cfg(unix)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn create_exclusive_private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).create(dir)
}

/// On Windows it inherits the ACL of the parent (the user-private %TEMP%\flashcap)
#[cfg(not(unix))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn create_exclusive_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir(dir)
}

/// Return the save folder, made ready for writing
///
/// **Route by the resolved path, not by the kind of setting.** If it resolves to flashcap's working
/// directory itself, re-tighten it to owner-only even if it already exists — the same treatment
/// applies when custom: named that place, but it is still a place flashcap manages, so that is fine.
///
/// Anything else (an arbitrary folder the user chose) is only created 0700 if missing, and
/// **the permissions of an existing folder are not touched** — so as not to tighten, for our own
/// convenience, a folder that is shared on purpose.
pub(crate) fn prepare_save_directory(_app: &tauri::AppHandle) -> Result<String, String> {
    let managed = |e: std::io::Error, dir: &str| format!("Failed to prepare save directory '{}': {}", dir, e);

    let dir = get_save_directory();
    if Path::new(&dir) == flashcap_temp_dir() {
        return ensure_private_flashcap_dir()
            .map(|p| p.to_string_lossy().to_string())
            .map_err(|e| managed(e, &dir));
    }

    create_private_dir(&dir)
        .map_err(|e| format!("Failed to create save directory '{}': {}", dir, e))?;

    // The comparison above is lexical, so a custom: that points to the working directory through a
    // symlink or .. slips through. If it slips through, it goes to the "do not touch existing
    // permissions" side, and screenshots keep being placed in the 0755 directory an old version left.
    // Match by the real path to catch it (canonicalize fails for nonexistent paths, so call it after
    // creating). If it cannot be resolved, take the lexical comparison's result as is.
    if let (Ok(resolved), Ok(temp)) = (
        dunce::canonicalize(&dir),
        dunce::canonicalize(flashcap_temp_dir()),
    ) {
        if resolved == temp {
            return ensure_private_flashcap_dir()
                .map(|p| p.to_string_lossy().to_string())
                .map_err(|e| managed(e, &dir));
        }
    }
    Ok(dir)
}

/// Get the save folder from the settings
/// "tmp" -> $TMPDIR/flashcap/
/// "macos_default" -> the macOS screenshot location
/// "custom:<path>" -> a custom path
fn get_save_directory() -> String {
    let setting = config::get("save_directory")
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_else(|| "tmp".to_string());

    match setting.as_str() {
        "tmp" => default_save_directory(),
        // The setting value string stays "macos_default" for compatibility. On Windows it points to
        // the Win+PrintScreen location (Pictures\Screenshots)
        "macos_default" => get_os_screenshot_dir(),
        s if s.starts_with("custom:") => config::expand_home(s.strip_prefix("custom:").unwrap())
            .to_string_lossy()
            .to_string(),
        _ => default_save_directory(),
    }
}

/// The actual path the setting value "tmp" points to. The string stays "tmp" for compatibility
fn default_save_directory() -> String {
    flashcap_temp_dir().to_string_lossy().to_string()
}

/// Return the real path of the default save folder (for display in Preferences)
/// The path varies by environment, so it is looked up here instead of hard-coded in the UI
#[tauri::command]
fn get_default_save_directory() -> String {
    default_save_directory()
}

/// Open the save folder in Finder (for when nothing has been captured yet; create it if missing)
#[tauri::command]
fn open_save_directory(app: tauri::AppHandle) -> Result<(), String> {
    let dir = prepare_save_directory(&app)?;
    open_directory(&app, &dir)
}

#[cfg(target_os = "macos")]
pub(crate) fn open_directory(_app: &tauri::AppHandle, dir: &str) -> Result<(), String> {
    let status = Command::new("open")
        .arg(dir)
        .status()
        .map_err(|e| format!("Failed to open save directory '{}': {}", dir, e))?;
    if !status.success() {
        return Err(format!("`open` exited with {} for '{}'", status, dir));
    }
    Ok(())
}

/// Outside macOS, leave it to the opener plugin. Windows's explorer.exe returns exit code 1 even on
/// success, so the exit code cannot be used to judge it the way `open` can
#[cfg(not(target_os = "macos"))]
pub(crate) fn open_directory(app: &tauri::AppHandle, dir: &str) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_path(dir, None::<&str>)
        .map_err(|e| format!("Failed to open save directory '{}': {}", dir, e))
}

/// Get the macOS screencapture default save location
#[cfg(target_os = "macos")]
fn get_os_screenshot_dir() -> String {
    Command::new("defaults")
        .args(["read", "com.apple.screencapture", "location"])
        .output()
        .ok()
        .and_then(|out| {
            if out.status.success() {
                String::from_utf8(out.stdout)
                    .ok()
                    .map(|s| s.trim().to_string())
            } else {
                None
            }
        })
        .unwrap_or_else(|| {
            dirs::desktop_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(default_save_directory)
        })
}

/// Get the Windows Win+PrintScreen save location (Pictures\Screenshots)
///
/// The folder itself is a known folder (FOLDERID_Screenshots) and can be moved, but reading it needs
/// the Shell API (SHGetKnownFolderPath). The default location is enough, so return Screenshots
/// directly under Pictures (even if the display name is localized, the actual folder name is
/// Screenshots). If the user has moved the folder, this does not follow.
#[cfg(not(target_os = "macos"))]
fn get_os_screenshot_dir() -> String {
    dirs::picture_dir()
        .map(|p| p.join("Screenshots"))
        .or_else(dirs::desktop_dir)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(default_save_directory)
}

/// Build the save path for a capture result
///
/// If the save folder cannot be prepared, return an error and do not start the capture. Previously a
/// creation failure was swallowed here, but this function now also carries the guarantee "place it
/// where only the owner can read", so swallowing it would keep capturing without that guarantee.
fn get_screenshot_path(app: &tauri::AppHandle) -> Result<String, String> {
    let dir = PathBuf::from(prepare_save_directory(app)?);
    let timestamp = Local::now().format("%Y%m%d-%H%M%S");
    // A free name: the write-back just before the capture may have made flashcap-<this second>.png
    // (save_still_copy), and the capture must not overwrite it
    let path = unused_file_path(&dir, &format!("flashcap-{}", timestamp), "png");
    Ok(path.to_string_lossy().to_string())
}

/// Whether the thumbnail browser (left sidebar) is shown. The same key as the frontend's `+page.svelte`
const THUMBNAIL_SIDEBAR_KEY: &str = "thumbnail_sidebar";

/// The part of the window's height (as `set_size` / `inner_size` count it) that the title bar covers
///
/// tauri creates macOS windows with `FullSizeContentView`, also with a visible title bar, so there the
/// "inner" height includes the title bar while the page is laid out below it.
#[cfg(target_os = "macos")]
fn title_bar_height(window: &tauri::WebviewWindow) -> f64 {
    // The captures come from a worker thread and an NSWindow may only be read on the main one. Only this
    // read goes there (run at once when already on it), and it is waited for like tauri's own getters
    let (tx, rx) = std::sync::mpsc::channel();
    let target = window.clone();
    let sent = window.run_on_main_thread(move || {
        let Ok(ptr) = target.ns_window() else {
            return;
        };
        // SAFETY: ns_window() returns the window's live NSWindow, and this runs on the main thread
        let ns_window = unsafe { &*(ptr as *const objc2_app_kit::NSWindow) };
        let covered = ns_window.frame().size.height - ns_window.contentLayoutRect().size.height;
        let _ = tx.send(covered.max(0.0));
    });
    if sent.is_err() {
        return 0.0;
    }
    rx.recv().unwrap_or(0.0)
}

#[cfg(not(target_os = "macos"))]
fn title_bar_height(_window: &tauri::WebviewWindow) -> f64 {
    0.0
}

/// Enlarge the main window to fit the screenshot's image size
/// Keeps a +20px margin on all four sides, capped at the monitor's work area
/// Does not shrink if the window is larger than the image
fn resize_window_for_image(app: &tauri::AppHandle, width: usize, height: usize) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(Some(monitor)) = window.current_monitor() else {
        return;
    };

    let scale = monitor.scale_factor();
    // **These are implicitly coupled with the CSS.** Moving only one breaks the 1x image display:
    // - padding: `p-5` of the viewport (`+page.svelte`)
    // - toolbar_h: two rows. `Toolbar.svelte` = `py-2` (8+8) on the root + `h-8` (32) of the tallest child
    //   `.tool-btn` + `border-b` (1) = 49, and `ToolSettingsBar.svelte` = `h-10` (40, border included)
    // - palette_w: `w-12` (48, border included) of `ToolPalette.svelte`
    // - sidebar_w: only while the thumbnail browser (`w-56` = 224 in `ThumbnailSidebar.svelte`) is shown.
    //   The window is not re-enlarged each time it is toggled (it takes effect the next time an image is loaded)
    // - chat_w: only while the AI chat pane (`w-90` = 360 in `ChatPane.svelte`) is shown. Same as above
    let padding = 20.0;
    let toolbar_h = 49.0 + 40.0;
    let palette_w = 48.0;
    let sidebar_w = if config::get(THUMBNAIL_SIDEBAR_KEY)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        224.0
    } else {
        0.0
    };

    let chat_w = if agent_process::pane_shown() {
        agent_process::PANE_WIDTH
    } else {
        0.0
    };

    // Logical size of the image (screen points)
    let img_w = width as f64 / scale;
    let img_h = height as f64 / scale;

    // Window inner size needed to show the image at 1x
    let desired_w = img_w + padding * 2.0 + palette_w + sidebar_w + chat_w;
    let desired_h = img_h + padding * 2.0 + toolbar_h + title_bar_height(&window);

    // Logical size of the work area (the area excluding the menu bar and Dock)
    let work = monitor.work_area();
    let max_w = work.size.width as f64 / scale;
    let max_h = work.size.height as f64 / scale;

    // Current window inner size (logical pixels)
    let Ok(cur) = window.inner_size() else { return };
    let cur_w = cur.width as f64 / scale;
    let cur_h = cur.height as f64 / scale;

    // Enlarge only if larger than now, capped at the work area
    let new_w = desired_w.max(cur_w).min(max_w);
    let new_h = desired_h.max(cur_h).min(max_h);

    if (new_w - cur_w).abs() > 1.0 || (new_h - cur_h).abs() > 1.0 {
        let _ = window.set_size(tauri::LogicalSize::new(new_w, new_h));
        let _ = window.center();
    }
}

/// Convert a HEIC/HEIF file to PNG with the macOS sips command and return the bytes and dimensions
///
/// The intermediate PNG is the source image itself, so it is not placed where other accounts can read
/// it. The working directory exists only while work is alive, and wherever we exit from here on,
/// drop removes it along with the intermediate PNG, so no explicit cleanup is written.
#[cfg(target_os = "macos")]
pub(crate) fn convert_heic_to_png(source_path: &str) -> Result<(Vec<u8>, u32, u32), String> {
    let work = create_private_workdir("heic", "converted.png")?;

    let output = Command::new("sips")
        .args(["-s", "format", "png", source_path, "--out"])
        .arg(&work.path)
        .output()
        .map_err(|e| format!("Failed to run sips: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("sips conversion failed: {}", stderr));
    }

    let png_data =
        std::fs::read(&work.path).map_err(|e| format!("Failed to read converted PNG: {}", e))?;

    let img = image::load_from_memory(&png_data)
        .map_err(|e| format!("Failed to decode converted PNG: {}", e))?;

    Ok((png_data, img.width(), img.height()))
}

/// sips exists only on macOS, and the image crate cannot read HEIC
#[cfg(not(target_os = "macos"))]
pub(crate) fn convert_heic_to_png(_source_path: &str) -> Result<(Vec<u8>, u32, u32), String> {
    Err("HEIC / HEIF images can only be opened on macOS".to_string())
}

/// Read an image file and build a ScreenshotResult
fn load_image_result(file_path: String) -> Result<ScreenshotResult, String> {
    if !std::path::Path::new(&file_path).exists() {
        return Err("Image file does not exist".to_string());
    }

    // On Windows std::fs::canonicalize returns \\?\C:\... (a verbatim path), which would show up as is
    // in the path field and in copied paths. dunce returns the normal form when the path can be
    // expressed as one (on Unix it is the same as std). Everything it is matched against must use dunce too
    let absolute_path = dunce::canonicalize(&file_path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or(file_path);

    // The image crate does not support HEIC/HEIF, so convert to PNG with macOS sips
    let ext = std::path::Path::new(&absolute_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();

    if ext == "heic" || ext == "heif" {
        let (png_data, width, height) = convert_heic_to_png(&absolute_path)?;
        return Ok(ScreenshotResult {
            width: width as usize,
            height: height as usize,
            data: STANDARD.encode(&png_data),
            file_path: absolute_path,
            annotation_scale: 1,
            add_border: false,
            several_images: false,
        });
    }

    let img_data = std::fs::read(&absolute_path)
        .map_err(|e| format!("Failed to read image: {}", e))?;

    let several_images = holds_several_images(std::io::Cursor::new(&img_data));
    let img = image::load_from_memory(&img_data)
        .map_err(|e| format!("Failed to decode image: {}", e))?;

    // Re-encode formats other than PNG as PNG. An animated PNG is reduced to the frame that is shown too:
    // passed through, its frames would end up in the still copy
    let png_data = if !several_images && image::guess_format(&img_data).map(|f| f == image::ImageFormat::Png).unwrap_or(false) {
        img_data
    } else {
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png)
            .map_err(|e| format!("Failed to re-encode as PNG: {}", e))?;
        buf.into_inner()
    };

    Ok(ScreenshotResult {
        width: img.width() as usize,
        height: img.height() as usize,
        data: STANDARD.encode(&png_data),
        file_path: absolute_path,
        annotation_scale: 1,
        add_border: false,
        several_images,
    })
}

/// Whether one image cannot stand for the whole file: a GIF with a second frame, a WebP / PNG that declares itself
/// animated, or a TIFF with a second page. Flashcap edits one image, so writing such a file back would destroy the
/// rest (CYBERNEURA-DEV-1766, CYBERNEURA-DEV-1778). Decided by the contents, not the extension. Anything that cannot be
/// read as one of these formats is false
fn holds_several_images<R: std::io::BufRead + std::io::Seek>(reader: R) -> bool {
    use image::{AnimationDecoder, ImageDecoder};

    let Ok(reader) = image::ImageReader::new(reader).with_guessed_format() else {
        return false;
    };
    let format = reader.format();
    let reader = reader.into_inner();
    match format {
        // A GIF does not say how many frames it has. Decoding stops at the second one; a second frame that is
        // broken still counts
        Some(image::ImageFormat::Gif) => image::codecs::gif::GifDecoder::new(reader)
            .and_then(|mut d| {
                // The same limits as opening the image. The decoder has none by default
                d.set_limits(image::Limits::default())?;
                Ok(d.into_frames().nth(1).is_some())
            })
            .unwrap_or(false),
        Some(image::ImageFormat::WebP) => image::codecs::webp::WebPDecoder::new(reader)
            .map(|d| d.has_animation())
            .unwrap_or(false),
        Some(image::ImageFormat::Png) => image::codecs::png::PngDecoder::new(reader)
            .and_then(|d| d.is_apng())
            .unwrap_or(false),
        // The image crate reads the first page only and does not say whether there are more
        Some(image::ImageFormat::Tiff) => tiff::decoder::Decoder::new(reader)
            .map(|d| d.more_images())
            .unwrap_or(false),
        _ => false,
    }
}

/// Number of captures (screencapture's interactive selection) in progress
///
/// The menu bar menu cannot see the frontend's `isCapturing`, so the capture commands count them.
/// Starting another capture, recording or OCR, or showing the main window, during a capture either
/// gets it into the capture in progress or runs two screencaptures side by side (menu_bar.rs)
static CAPTURES_IN_PROGRESS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Marker of a capture in progress. Counted in CAPTURES_IN_PROGRESS only while alive (restored even
/// when exiting on an error or cancellation)
pub(crate) struct CaptureInProgress;

impl CaptureInProgress {
    pub(crate) fn start() -> Self {
        CAPTURES_IN_PROGRESS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        note_activity();
        CaptureInProgress
    }
}

/// Counts captures, screen OCRs and recordings ever started. Check for Updates… compares it to
/// see one that started and ended while it was not looking (update.rs)
static ACTIVITY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn note_activity() {
    ACTIVITY.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

pub(crate) fn activity_generation() -> u64 {
    ACTIVITY.load(std::sync::atomic::Ordering::SeqCst)
}

impl Drop for CaptureInProgress {
    fn drop(&mut self) {
        CAPTURES_IN_PROGRESS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

pub(crate) fn is_capture_in_progress() -> bool {
    CAPTURES_IN_PROGRESS.load(std::sync::atomic::Ordering::SeqCst) > 0
}

/// A capture, screen OCR or recording (including choosing its area, the countdown and exporting)
/// is going on. Nothing may appear on screen then (⌘Q in quit.rs, Check for Updates… in update.rs)
pub(crate) fn is_capturing_or_recording(app: &tauri::AppHandle) -> bool {
    is_capture_in_progress() || video::is_recording(app) || video::is_selecting_region(app)
}

#[tauri::command]
async fn take_screenshot_interactive(
    app: tauri::AppHandle,
) -> Result<ScreenshotResult, String> {
    let _capturing = CaptureInProgress::start();
    // Pinned images must not end up in the capture (CYBERNEURA-DEV-1483)
    let pins_hidden = pin::PinsHidden::start(&app);
    pins_hidden.settle().await;
    let file_path = get_screenshot_path(&app)?;

    capture_screen_to(&app, &file_path, None).await?;

    let mut result = load_image_result(file_path)?;
    result.annotation_scale = share_image::capture_annotation_scale(&app, &result.file_path);
    result.add_border = auto_copy::adds_border();
    auto_copy::copy_after_capture(&app, &result);
    resize_window_for_image(&app, result.width, result.height);
    Ok(result)
}

/// Capture the screen and write it to file_path as PNG (macOS: screencapture's interactive selection)
///
/// With delay_seconds, a timer is used (-T). When the user cancels the area selection with Esc,
/// screencapture exits non-zero, so this becomes an error containing "cancelled"
/// (the frontend tells cancellation from errors by this string).
#[cfg(target_os = "macos")]
async fn capture_screen_to(
    _app: &tauri::AppHandle,
    file_path: &str,
    delay_seconds: Option<u32>,
) -> Result<(), String> {
    let mut args = vec!["-i".to_string()];
    if get_exclude_shadow() {
        args.push("-o".to_string());
    }
    if let Some(delay) = delay_seconds {
        args.extend(["-T".to_string(), delay.to_string()]);
    }
    args.push(file_path.to_string());

    let status = tokio::process::Command::new("screencapture")
        .args(&args)
        .status()
        .await
        .map_err(|e| format!("Failed to run screencapture: {}", e))?;

    if !status.success() {
        return Err("Screenshot was cancelled".to_string());
    }
    Ok(())
}

/// Capture the screen and write it to file_path as PNG (Windows: select an area on the monitor under
/// the mouse cursor)
///
/// Windows has no command equivalent to screencapture -i that "lets you select an area and captures
/// it", so the whole monitor is captured first, and a rectangle is selected over that still image and
/// cropped out (region_capture.rs. Enter takes the whole monitor without selecting, Esc cancels).
///
/// Wait a little before capturing. The frontend's captureScreen() calls this command after waiting
/// for hide() to complete, but on Windows the animation that removes the window lasts past the return
/// of hide(), and capturing right away gets our half-vanished window into the capture.
#[cfg(windows)]
async fn capture_screen_to(
    app: &tauri::AppHandle,
    file_path: &str,
    delay_seconds: Option<u32>,
) -> Result<(), String> {
    const HIDE_SETTLE: std::time::Duration = std::time::Duration::from_millis(300);
    let delay = delay_seconds
        .map(|s| std::time::Duration::from_secs(u64::from(s)))
        .unwrap_or_default()
        .max(HIDE_SETTLE);
    tokio::time::sleep(delay).await;

    // Take the position after waiting, so that the monitor the cursor was moved to during the timer is captured
    let cursor = app
        .cursor_position()
        .map_err(|e| format!("Failed to get the cursor position: {}", e))?;
    let (x, y) = (cursor.x.round() as i32, cursor.y.round() as i32);
    let file_path = PathBuf::from(file_path);

    let (image, geometry) = tauri::async_runtime::spawn_blocking(move || capture_monitor_at(x, y))
        .await
        .map_err(|e| format!("Screen capture task failed: {}", e))??;
    let selected = region_capture::select_region(app, image, geometry).await?;

    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let mut png = std::io::Cursor::new(Vec::new());
        selected
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|e| format!("Failed to encode the screenshot: {}", e))?;
        // The name (flashcap-<seconds>.png) is predictable, so the capture is also written without
        // following symlinks
        write_without_following_symlinks(&file_path, &png.into_inner())
            .map_err(|e| format!("Failed to write the screenshot: {}", e))
    })
    .await
    .map_err(|e| format!("Screen capture task failed: {}", e))?
}

/// Capture the whole monitor containing (x, y) and return it with the position (physical pixels) to
/// place the overlay at
#[cfg(windows)]
fn capture_monitor_at(
    x: i32,
    y: i32,
) -> Result<(image::RgbaImage, region_capture::OverlayGeometry), String> {
    let monitor = xcap::Monitor::from_point(x, y)
        .or_else(|_| {
            // When the cursor position is on no monitor (e.g. right after one was disconnected),
            // capture the primary one
            xcap::Monitor::all()?
                .into_iter()
                .find(|m| m.is_primary().unwrap_or(false))
                .ok_or_else(|| xcap::XCapError::new("No primary monitor"))
        })
        .map_err(|e| format!("Failed to find a monitor to capture: {}", e))?;
    let image = monitor
        .capture_image()
        .map_err(|e| format!("Failed to capture the screen: {}", e))?;
    // The overlay is laid exactly over the monitor. Its size is the captured image's dimensions (physical pixels)
    let position_error = |e: xcap::XCapError| format!("Failed to get the monitor position: {}", e);
    let geometry = region_capture::OverlayGeometry {
        x: monitor.x().map_err(position_error)?,
        y: monitor.y().map_err(position_error)?,
        width: image.width(),
        height: image.height(),
    };
    Ok((image, geometry))
}

/// Not distributed for anything other than macOS and Windows. An implementation only so that it compiles
#[cfg(not(any(target_os = "macos", windows)))]
async fn capture_screen_to(
    _app: &tauri::AppHandle,
    _file_path: &str,
    _delay_seconds: Option<u32>,
) -> Result<(), String> {
    Err("Screen capture is not supported on this platform".to_string())
}

/// Whether to exclude the drop shadow in window captures (default true)
#[cfg(target_os = "macos")]
fn get_exclude_shadow() -> bool {
    config::get("exclude_shadow")
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
}

/// Get the timer seconds from the settings (default 5 seconds)
pub(crate) fn get_timer_delay() -> u32 {
    config::get("timer_delay")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(5)
}

/// Timer screenshot
/// Being async keeps the app from freezing while -T waits
#[tauri::command]
async fn take_screenshot_timer(
    app: tauri::AppHandle,
) -> Result<ScreenshotResult, String> {
    let _capturing = CaptureInProgress::start();
    // Pinned images must not end up in the capture (CYBERNEURA-DEV-1483)
    let pins_hidden = pin::PinsHidden::start(&app);
    pins_hidden.settle().await;
    let file_path = get_screenshot_path(&app)?;

    capture_screen_to(&app, &file_path, Some(get_timer_delay())).await?;

    let mut result = load_image_result(file_path)?;
    result.annotation_scale = share_image::capture_annotation_scale(&app, &result.file_path);
    result.add_border = auto_copy::adds_border();
    auto_copy::copy_after_capture(&app, &result);
    resize_window_for_image(&app, result.width, result.height);
    Ok(result)
}

/// Real paths of image files the user opened themselves
///
/// Even for an image outside the save folder, **one the user opened themselves** must be
/// overwritable with Cmd+S. The save folder containment (write_image_within) is a mechanism to
/// protect "captured images written under predictable names", and is not meant to prevent writing
/// files the user opened by specifying a path.
///
/// Only canonicalized paths are recorded. Matching is done on the real file after resolving symlinks
/// and redirects, so placing a symlink of the same name later does not widen what is allowed.
#[derive(Default)]
struct OpenedImages {
    inner: std::sync::Mutex<std::collections::VecDeque<PathBuf>>,
}

/// Upper limit of entries remembered. A cap so that overwrite permissions do not pile up without
/// limit; enough for the use of "saving an image you opened".
const OPENED_IMAGES_LIMIT: usize = 64;

impl OpenedImages {
    fn remember(&self, path: &Path) {
        // load_image_result returns the original path only when canonicalize fails, so try resolving
        // here too. Without matching on the real file, it would not match the canonicalized path on
        // the write side, and overwriting would not be allowed
        let path = &dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let Ok(mut paths) = self.inner.lock() else {
            return;
        };
        if paths.iter().any(|p| p == path) {
            return;
        }
        if paths.len() >= OPENED_IMAGES_LIMIT {
            paths.pop_front();
        }
        paths.push_back(path.to_path_buf());
    }

    fn snapshot(&self) -> Vec<PathBuf> {
        self.inner
            .lock()
            .map(|paths| paths.iter().cloned().collect())
            .unwrap_or_default()
    }
}

/// Open an image file from outside
#[tauri::command]
fn load_image_file(
    app: tauri::AppHandle,
    opened: tauri::State<'_, OpenedImages>,
    path: String,
    defer_resize: Option<bool>,
) -> Result<ScreenshotResult, String> {
    let result = load_image_result(path)?;
    // The file_path returned by load_image_result is canonicalized. Remembering it lets Cmd+S
    // overwrite even a file outside the save folder
    opened.remember(Path::new(&result.file_path));
    // The thumbnail browser decides whether to replace with the loaded image after loading
    // (if the image changed in the meantime through a capture etc., it is discarded). So as not to
    // enlarge the window for an image that will be discarded, fit_window_to_image is called once
    // replacing is decided
    if !defer_resize.unwrap_or(false) {
        resize_window_for_image(&app, result.width, result.height);
    }
    Ok(result)
}

/// After calling load_image_file with defer_resize, enlarge the window to fit the image chosen to replace with
#[tauri::command]
fn fit_window_to_image(app: tauri::AppHandle, width: usize, height: usize) {
    resize_window_for_image(&app, width, height);
}

/// Write a file without following symlinks
///
/// `std::fs::write` follows symlinks, so it cannot be used where the name being written is
/// predictable. With `O_NOFOLLOW`, it fails with ELOOP as soon as the target is a symlink.
#[cfg(unix)]
pub(crate) fn write_without_following_symlinks(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.write_all(bytes)
}

/// Windows version. Opens with FILE_FLAG_OPEN_REPARSE_POINT instead of O_NOFOLLOW
///
/// Opened with this flag, even if the target is a symlink (reparse point) the link is not followed.
/// However, this means "open the link itself and write to it", which does not fail the way Unix
/// does, so we first look with symlink_metadata and, if it is a symlink, return an error without
/// writing (to match the error shape of the Unix version). Even if the final element is swapped
/// between the check and open, open does not follow links, so nothing is written to the target.
///
/// **Only the final element is protected** (the same scope as Unix's O_NOFOLLOW). If a directory
/// along the way is swapped for a junction / mount point, the write goes there. The default location
/// (%TEMP%\flashcap) relies on its user-private ACL so that others cannot swap it; an arbitrary
/// custom: folder depends on that folder's ACL (residual risk).
#[cfg(windows)]
pub(crate) fn write_without_following_symlinks(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "{} is a symbolic link; refusing to write through it",
                    path.display()
                ),
            ));
        }
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    file.write_all(bytes)
}

/// Return a `<stem>.<ext>` / `<stem>-2.<ext>` / ... in `dir` where nothing exists yet (not even a symlink).
/// If 1000 are taken, return the last candidate (the writer just overwrites; this does not fail here)
fn unused_file_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{}.{}", stem, ext));
    for n in 2..=1000 {
        if std::fs::symlink_metadata(&candidate).is_err() {
            break;
        }
        candidate = dir.join(format!("{}-{}.{}", stem, n, ext));
    }
    candidate
}

/// Save an image pasted from the clipboard
#[tauri::command]
fn save_pasted_image(
    app: tauri::AppHandle,
    data_base64: String,
    width: usize,
    height: usize,
) -> Result<ScreenshotResult, String> {
    let dir = PathBuf::from(prepare_save_directory(&app)?);
    let timestamp = Local::now().format("%Y%m%d-%H%M%S");
    // Pasting within the same second makes the names collide. Overwriting would silently delete the
    // image that was just pasted and had its annotations written back (especially since New Image from
    // Clipboard writes back before replacing. CYBERNEURA-DEV-1295). Escape to a free name with -2, -3 ...
    let file_path = unused_file_path(&dir, &format!("flashcap-paste-{}", timestamp), "png")
        .to_string_lossy()
        .to_string();

    let bytes = STANDARD
        .decode(&data_base64)
        .map_err(|e| format!("Failed to decode base64: {}", e))?;
    // Write with O_NOFOLLOW. The name is predictable (`flashcap-paste-<seconds>.png`), so following
    // a planted symlink would make us write to a different file.
    // (The name is chosen as a free one by unused_file_path above, but a symlink placed between
    // choosing and writing is stopped here)
    write_without_following_symlinks(Path::new(&file_path), &bytes)
        .map_err(|e| format!("Failed to write file: {}", e))?;
    // Return the real path, as for captures (load_image_result). If the save folder contains a
    // symlink or .., the lexical path would not match the thumbnail browser's list (real paths)
    let file_path = dunce::canonicalize(&file_path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or(file_path);

    resize_window_for_image(&app, width, height);

    Ok(ScreenshotResult {
        width,
        height,
        data: data_base64,
        file_path,
        annotation_scale: 1,
        add_border: false,
        several_images: false,
    })
}

/// Write base64 PNG data to a file
/// The path is restricted to the save folder, or to images the user opened themselves
#[tauri::command]
fn write_image_to_file(
    app: tauri::AppHandle,
    opened: tauri::State<'_, OpenedImages>,
    path: String,
    data_base64: String,
    project: Option<projects::ProjectInput>,
) -> Result<Option<String>, String> {
    // An annotated image has the same contents as a screenshot, so it is prepared the same way as a
    // capture. This also removes the problem of canonicalize failing when the save folder does not exist yet
    let save_dir = dunce::canonicalize(prepare_save_directory(&app)?)
        .map_err(|e| format!("Failed to resolve save directory: {}", e))?;
    let target = write_image_within(&save_dir, &opened.snapshot(), &path, &data_base64)?;
    // Editable reopen (CYBERNEURA-DEV-1403): keep / drop the project of an image directly inside
    // the save folder. A failure here does not fail the save; it comes back as a warning
    Ok(projects::after_image_write(
        &save_dir,
        &target,
        project.as_ref(),
    ))
}

/// Write `<stem>.<ext>` (or `<stem>-2.<ext>` ...) in `dir` as a file that did not exist before, and return its path.
/// Nothing is overwritten and no symlink is followed (`create_new`). A failed write leaves no partial file
pub(crate) fn write_new_file(
    dir: &Path,
    stem: &str,
    ext: &str,
    content: &mut impl std::io::Read,
) -> std::io::Result<PathBuf> {
    let mut attempts = 0;
    loop {
        let path = unused_file_path(dir, stem, ext);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(e) = std::io::copy(content, &mut file) {
                    drop(file);
                    let _ = std::fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            // Taken between choosing the name and creating the file
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempts < 10 => attempts += 1,
            Err(e) => return Err(e),
        }
    }
}

/// Where `save_still_copy` wrote
#[derive(Debug, Serialize)]
struct StillCopy {
    file_path: String,
    /// As returned by `write_image_to_file`
    warning: Option<String>,
}

/// First write for an image opened from a file that holds several (CYBERNEURA-DEV-1766): it goes to a new PNG in the
/// save folder, and the original stays as it is. Later writes go to the returned path with `write_image_to_file`
#[tauri::command]
fn save_still_copy(
    app: tauri::AppHandle,
    opened: tauri::State<'_, OpenedImages>,
    data_base64: String,
    project: Option<projects::ProjectInput>,
) -> Result<StillCopy, String> {
    let save_dir = dunce::canonicalize(prepare_save_directory(&app)?)
        .map_err(|e| format!("Failed to resolve save directory: {}", e))?;
    let timestamp = Local::now().format("%Y%m%d-%H%M%S");
    let bytes = STANDARD
        .decode(&data_base64)
        .map_err(|e| format!("Failed to decode base64: {}", e))?;
    let target = write_new_file(&save_dir, &format!("flashcap-{}", timestamp), "png", &mut bytes.as_slice())
        .map_err(|e| format!("Failed to write file: {}", e))?;
    // Still writable after the save folder is changed in Preferences
    opened.remember(&target);
    let warning = projects::after_image_write(&save_dir, &target, project.as_ref());
    Ok(StillCopy {
        file_path: target.to_string_lossy().to_string(),
        warning,
    })
}

/// Write a base64 image only inside the save folder, or to an image the user opened
///
/// save_dir and opened are taken as arguments so that this check and the write alone can be tested
/// apart from the AppHandle. Real calls come from write_image_to_file.
/// save_dir and each element of opened are assumed to be canonicalized (resolved by the caller).
fn write_image_within(
    save_dir: &Path,
    opened: &[PathBuf],
    path: &str,
    data_base64: &str,
) -> Result<PathBuf, String> {
    let target = dunce::canonicalize(path)
        .or_else(|_| {
            // If the file does not exist yet, check with the parent directory
            std::path::Path::new(path)
                .parent()
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no parent"))
                .and_then(dunce::canonicalize)
                .map(|p| p.join(std::path::Path::new(path).file_name().unwrap()))
        })
        .map_err(|e| format!("Failed to resolve path: {}", e))?;

    // Even outside the save folder, overwriting the very image the user opened is allowed
    // (because "open, annotate and update the original file with Cmd+S" is one of the uses).
    // Only the one file whose real path matches is allowed; its directory is not opened up.
    if !target.starts_with(save_dir) && !opened.iter().any(|p| p == &target) {
        return Err(format!(
            "Path '{}' is outside the save directory '{}'",
            target.display(),
            save_dir.display()
        ));
    }

    let bytes = STANDARD
        .decode(data_base64)
        .map_err(|e| format!("Failed to decode base64: {}", e))?;
    // For a file that holds several images the page writes to a new PNG (save_still_copy). This is the last line of
    // defense: whatever asks for it, one image never replaces them all
    match std::fs::File::open(&target) {
        Ok(file) => {
            if holds_several_images(std::io::BufReader::new(file)) {
                return Err(format!(
                    "'{}' holds several images; saving one over it would destroy the rest",
                    target.display()
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Failed to check the file to overwrite: {}", e)),
    }
    // When overwriting the original file, keeping the contents as PNG would disagree with the
    // extension. Re-encode to match the extension before writing
    let bytes = encode_for_target_format(&target, bytes)?;
    // Write with O_NOFOLLOW. The containment check above **lets a symlink whose target does not exist
    // (a dangling symlink) slip through**: canonicalize fails with ENOENT, and the fallback "canonicalize
    // the parent and join the file name" builds a path inside save_dir without resolving the link.
    // Using std::fs::write there would follow the link and create a file outside save_dir.
    // The name flashcap-<seconds>.png is predictable, so anyone who can write to the save folder can
    // plant one (the default working directory is purged, but an arbitrary custom: folder is not re-tightened).
    // Keep truncate — overwriting the original file with the annotated image is the normal case.
    write_without_following_symlinks(&target, &bytes)
        .map_err(|e| format!("Failed to write file: {}", e))?;
    Ok(target)
}

/// Quality when writing back as JPEG (the image crate's default is 75)
///
/// It is an overwrite, so degradation accumulates every time the image is opened and saved. When
/// annotating on top of photos, ringing around edges becomes visible, so it is set higher than the default.
const JPEG_QUALITY: u8 = 92;

/// Re-encode PNG bytes into the format matching the extension of the file being overwritten
///
/// The frontend always passes PNG, but the target may be an image the user opened (JPEG / HEIC etc.).
/// To avoid creating a file whose contents and extension disagree, they are aligned here right
/// before writing.
///
/// **For an extension that cannot be encoded, return an error without writing.** Writing PNG as is
/// would leave an unopenable file with the original extension and only the contents replaced, and
/// since it is an overwrite the original could not be recovered. Every format Flashcap can open
/// (SUPPORTED_IMAGE_EXTENSIONS) has an encoder, so only unexpected extensions reach this branch.
fn encode_for_target_format(target: &Path, png_bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "png" | "" => Ok(png_bytes),
        // The image crate cannot write HEIC, so leave it to sips, as for reading
        // (sips's format name is "heic" for .heif too)
        "heic" | "heif" => convert_png_to_heic(&png_bytes),
        _ => {
            let format = image::ImageFormat::from_extension(&ext)
                .filter(image::ImageFormat::writing_enabled)
                .ok_or_else(|| {
                    format!("Saving as '{}' is not supported (copy the image or save it as PNG instead)", ext)
                })?;
            let img = image::load_from_memory(&png_bytes)
                .map_err(|e| format!("Failed to decode image: {}", e))?;
            // Normalize the color depth and channel count to a form every encoder can handle.
            // The original image may come as grayscale or 16-bit, which fails with Unsupported for
            // some formats. Only JPEG cannot handle alpha, so it gets RGB8
            let mut out = std::io::Cursor::new(Vec::new());
            if format == image::ImageFormat::Jpeg {
                // At the default quality (75), photos and annotation edges visibly degrade with every overwrite
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
                    .encode_image(&image::DynamicImage::ImageRgb8(img.to_rgb8()))
                    .map_err(|e| format!("Failed to encode {}: {}", ext, e))?;
            } else {
                image::DynamicImage::ImageRgba8(img.to_rgba8())
                    .write_to(&mut out, format)
                    .map_err(|e| format!("Failed to encode {}: {}", ext, e))?;
            }
            Ok(out.into_inner())
        }
    }
}

/// Convert PNG to HEIC with sips (macOS only. The reverse of convert_heic_to_png)
#[cfg(target_os = "macos")]
fn convert_png_to_heic(png_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let work = create_private_workdir("encode", "source.png")?;
    std::fs::write(&work.path, png_bytes)
        .map_err(|e| format!("Failed to write the temporary PNG: {}", e))?;

    let converted = work.path.with_file_name("converted.heic");
    let output = Command::new("sips")
        .args(["-s", "format", "heic"])
        .arg(&work.path)
        .arg("--out")
        .arg(&converted)
        .output()
        .map_err(|e| format!("Failed to run sips: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("sips conversion failed: {}", stderr));
    }

    std::fs::read(&converted).map_err(|e| format!("Failed to read the converted image: {}", e))
}

#[cfg(not(target_os = "macos"))]
fn convert_png_to_heic(_png_bytes: &[u8]) -> Result<Vec<u8>, String> {
    Err("Saving as HEIC / HEIF is only supported on macOS".to_string())
}

/// Whether headless OCR was requested with flashcap://ocr.
///
/// The URL arrives via `RunEvent::Opened` after setup, so on a cold start OCR runs in parallel with
/// the normal initialization that "waits for the frontend to finish painting and shows the window".
/// If the window appears during the capture, it ends up in the capture area as is.
///
/// It pairs with the hiding done when it arrives while running (the hide on the Opened side); this
/// one's role is to keep a headless start hidden until an explicit normal launch after OCR ends.
struct OcrVisibility {
    active: std::sync::atomic::AtomicUsize,
    startup_suppressed: std::sync::atomic::AtomicBool,
}

impl OcrVisibility {
    const fn new() -> Self {
        Self { active: std::sync::atomic::AtomicUsize::new(0), startup_suppressed: std::sync::atomic::AtomicBool::new(false) }
    }

    fn allow_user_reactivation(&self) {
        if self.active.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            self.startup_suppressed.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }

    fn suppressed(&self) -> bool {
        self.startup_suppressed.load(std::sync::atomic::Ordering::SeqCst)
            || self.active.load(std::sync::atomic::Ordering::SeqCst) > 0
    }
}

static HEADLESS_OCR_REQUESTED: OcrVisibility = OcrVisibility::new();

/// Track active URL OCR lifetimes separately from the startup latch. A finishing or cancelled
/// OCR cannot release another OCR's suppression; a later explicit launch clears the latch.
struct HeadlessOcrSuppression<'a>(&'a OcrVisibility);

impl<'a> HeadlessOcrSuppression<'a> {
    fn start(requests: &'a OcrVisibility) -> Self {
        requests.active.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        requests.startup_suppressed.store(true, std::sync::atomic::Ordering::SeqCst);
        Self(requests)
    }
}

impl Drop for HeadlessOcrSuppression<'_> {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

fn headless_ocr_requested() -> bool {
    HEADLESS_OCR_REQUESTED.suppressed()
}

/// Handshake state waiting for the frontend (WebView) to be ready
///
/// The capture start routes (--capture cold start / single-instance relaunch / macOS's
/// flashcap://capture) are all unified on the design "do not show the window, only send do-capture,
/// and leave showing it to the show in captureScreen() after the capture finishes".
/// However, on a cold start (WebView not yet loaded) no listener is registered yet, so do-capture
/// reaches nobody and is dropped; it must be emitted after frontend-ready is received.
///
/// **The routes that open files (Finder's "Open With" / dropping onto the Dock) drop events the same
/// way.** macOS sends application:openURLs: right after launch, so opening from a state where the app
/// is not running always discards open-file. So this is kept not as something capture-only but as
/// "the place that holds work until the frontend is ready".
///
/// Splitting frontend_ready and the queue into separate Atomics / Mutexes could cause a lost wakeup
/// in which the notification never goes out, in the order "the request side sees ready=false → the
/// mark_ready side sets ready=true and sees the queue empty → the request side pushes onto the queue",
/// so it is decided atomically with a single Mutex.
#[derive(Default)]
struct FrontendHandshake {
    inner: std::sync::Mutex<HandshakeInner>,
}

#[derive(Default)]
struct HandshakeInner {
    frontend_ready: bool,
    /// A capture reserved before frontend-ready. A later reservation wins
    capture_pending: Option<CaptureKind>,
    /// Paths of "images to open" that arrived before frontend-ready
    pending_files: Vec<String>,
    /// "Flash the capture button" that arrived before frontend-ready (Windows's flashcap://capture)
    reactivate_pending: bool,
}

/// Kind of capture
///
/// As the do-capture payload, the command name for the frontend's `captureScreen()` to run is
/// passed. **The reservation (capture_pending) keeps the kind too.** If the menu bar's "capture with
/// timer" is pressed right after a cold start, a reservation without a kind would turn it into a
/// normal capture
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptureKind {
    Interactive,
    Timer,
}

impl CaptureKind {
    fn command(self) -> &'static str {
        match self {
            CaptureKind::Interactive => "take_screenshot_interactive",
            CaptureKind::Timer => "take_screenshot_timer",
        }
    }
}

/// Pending work taken out when frontend-ready is received
struct PendingWork {
    capture: Option<CaptureKind>,
    files: Vec<String>,
    reactivate: bool,
}

impl FrontendHandshake {
    /// Take the lock. Even if poisoned (a panic while holding the lock), recover and continue.
    /// In a GUI app, reading what state can be read and moving on does less damage than chaining
    /// panics here and bringing the process down.
    fn lock(&self) -> std::sync::MutexGuard<'_, HandshakeInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Record that frontend-ready was received and take out the pending work (what is taken is cleared).
    fn mark_ready(&self) -> PendingWork {
        let mut s = self.lock();
        s.frontend_ready = true;
        PendingWork {
            capture: s.capture_pending.take(),
            files: std::mem::take(&mut s.pending_files),
            reactivate: std::mem::take(&mut s.reactivate_pending),
        }
    }

    /// Request flashing the capture button (reactivate). Returns true if the frontend is already ready
    /// (should show + emit immediately); if not ready, only reserves and returns false
    /// (emitted following the show when frontend-ready is received).
    fn request_reactivate(&self) -> bool {
        let mut s = self.lock();
        if s.frontend_ready {
            true
        } else {
            s.reactivate_pending = true;
            false
        }
    }

    /// Request a capture. Returns true if the frontend is already ready (should emit immediately);
    /// if not ready, only reserves and returns false (emitted when frontend-ready is received).
    fn request_capture(&self, kind: CaptureKind) -> bool {
        let mut s = self.lock();
        if s.frontend_ready {
            true
        } else {
            s.capture_pending = Some(kind);
            false
        }
    }

    /// Request opening images. If the frontend is already ready, return the given paths as they are
    /// (= the caller emits immediately); if not ready, hold them and return None.
    fn request_open_files(&self, files: Vec<String>) -> Option<Vec<String>> {
        let mut s = self.lock();
        if s.frontend_ready {
            Some(files)
        } else {
            s.pending_files.extend(files);
            None
        }
    }

    /// Reserve a capture before frontend-ready (for the --capture cold start).
    fn set_capture_pending(&self) {
        self.lock().capture_pending = Some(CaptureKind::Interactive);
    }

    fn reset_frontend(&self) {
        self.lock().frontend_ready = false;
    }

    fn is_ready(&self) -> bool {
        self.lock().frontend_ready
    }

    fn is_capture_pending(&self) -> bool {
        self.lock().capture_pending.is_some()
    }

    fn is_open_pending(&self) -> bool {
        !self.lock().pending_files.is_empty()
    }
}

/// Whether the frontend has finished painting (whether frontend-ready was received)
pub(crate) fn is_frontend_ready(app: &tauri::AppHandle) -> bool {
    app.state::<FrontendHandshake>().is_ready()
}

/// Notify the frontend to start a capture (do-capture).
/// The window is not shown (captureScreen() shows it after the capture finishes).
/// If the frontend is not ready yet (cold start), only reserve it; it is emitted when frontend-ready is received.
pub(crate) fn request_capture(app: &tauri::AppHandle, kind: CaptureKind) {
    if app.state::<FrontendHandshake>().request_capture(kind) {
        let _ = app.emit("do-capture", kind.command());
    }
}

/// Make the frontend open images (open-file).
///
/// **Do not show while not ready.** Showing before the WebView starts painting only shows a white
/// window, so showing is left to the show on the frontend-ready side. The held paths are emitted when
/// frontend-ready is received.
///
/// (The reason the capture route does not show is different: there it avoids a show→hide flicker
///  overlapping the hide before capturing. The open route has no hide before capturing)
fn request_open_files(app: &tauri::AppHandle, files: Vec<String>) {
    if files.is_empty() {
        return;
    }
    if let Some(files) = app.state::<FrontendHandshake>().request_open_files(files) {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.show();
            let _ = w.set_focus();
        }
        let _ = app.emit("open-file", files);
    }
}

/// Whether the extension is one of the image files Flashcap can open
pub(crate) fn is_supported_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_IMAGE_EXTENSIONS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Decide the "images to open" from the cold-start argv
///
/// **If `--capture` is present, images are ignored.** The single-instance route returns as soon as it
/// calls `request_capture()` and does not look at file arguments, so processing both only here would
/// make the result of `flashcap --capture foo.png` depend on the startup state (only on a cold start
/// would open-file and do-capture fire together, loadImageFile() and captureScreen() would run in
/// parallel, and the one that finished last would overwrite the display).
fn image_args_for_startup<I: IntoIterator<Item = String>>(args: I) -> Vec<String> {
    let args: Vec<String> = args.into_iter().collect();
    if args.iter().any(|a| is_capture_arg(a) || is_capture_url(a)) {
        return Vec::new();
    }
    collect_image_args(args)
}

/// Whether this argv element is an instruction to "start a capture"
///
/// **Only `--capture`.** It is passed from local shortcuts or launchers and cannot be passed from a
/// web page. `flashcap://capture` is checked separately by `is_capture_url`.
fn is_capture_arg(arg: &str) -> bool {
    arg == "--capture"
}

/// Whether this argv element is `flashcap://capture`
///
/// macOS passes URL schemes via `RunEvent::Opened`, so they do not come through argv, but on Windows
/// opening a URL launches flashcap.exe with that URL as an argument
/// (if it is running, single-instance forwards it to the existing instance).
///
/// **This does not start a capture (CYBERNEURA-DEV-852).** The Windows capture is an immediate capture
/// of the whole monitor and does not involve user interaction the way macOS's `screencapture -i` does.
/// URLs can be opened from any web page or email link, so capturing here would let outsiders capture
/// the screen non-interactively. It only brings the window to the front and flashes the capture
/// button; capturing is left to the user pressing the button.
fn is_capture_url(arg: &str) -> bool {
    tauri::Url::parse(arg)
        .map(|url| url.scheme() == "flashcap" && url.host_str() == Some("capture"))
        .unwrap_or(false)
}

/// Take only the existing, supported image files from the command-line arguments
///
/// Flags like `--capture` and arguments the OS adds (`-psn_0_...` etc.) have no extension, so the
/// extension check alone drops them. The existence check comes after that, so that paths ending in
/// `.png` that do not exist are not passed to the frontend (passing them would only make `load_image_file` fail)
fn collect_image_args<I: IntoIterator<Item = String>>(args: I) -> Vec<String> {
    args.into_iter()
        .filter(|a| {
            let path = Path::new(a);
            path.exists() && is_supported_image_path(path)
        })
        .collect()
}

/// Open the Preferences window (from the frontend's Ctrl+,)
///
/// macOS opens it from Preferences... (⌘,) in the app menu, but outside macOS no app menu is placed
/// (see setup), so the frontend catches the shortcut and calls this
#[tauri::command]
fn open_preferences(app: tauri::AppHandle) -> Result<(), String> {
    open_preferences_window(&app).map_err(|e| format!("Failed to open Preferences: {}", e))
}

/// Open the Preferences window (focus it if it is already open)
fn open_preferences_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("preferences") {
        let _ = window.set_focus();
        return Ok(());
    }

    WebviewWindowBuilder::new(app, "preferences", WebviewUrl::App("/preferences".into()))
        .title("Preferences")
        .inner_size(560.0, 640.0)
        .theme(Some(tauri::Theme::Dark))
        // Do not show a white screen before the page (bg-[#1a1a1a]) is painted
        .background_color(tauri::window::Color(0x1a, 0x1a, 0x1a, 0xff))
        .resizable(true)
        .center()
        .build()?;

    Ok(())
}

/// The macOS app menu (Flashcap / Edit / Window)
///
/// Not placed outside macOS. On Windows the menu would be attached inside the window as a menu bar,
/// and Edit's Ctrl+C / Ctrl+V / Ctrl+Z would be grabbed as accelerators before the WebView (image
/// copy and undo are handled in the frontend's keydown, so they would stop working).
#[cfg(target_os = "macos")]
fn set_app_menu(handle: &tauri::AppHandle) -> tauri::Result<()> {
    let preferences = MenuItem::with_id(
        handle,
        "preferences",
        "Preferences...",
        true,
        Some("CmdOrCtrl+,"),
    )?;

    // The standard About panel (PredefinedMenuItem::about) can only show one line, "Version X (Y)",
    // with no room for a build time line, so open our own About window (about.rs)
    let about = MenuItem::with_id(
        handle,
        about::MENU_ID,
        format!("About {}", handle.package_info().name),
        true,
        None::<&str>,
    )?;

    let third_party_licenses = MenuItem::with_id(
        handle,
        licenses::MENU_ID,
        "Third-Party Licenses...",
        true,
        None::<&str>,
    )?;

    let check_for_updates = update::menu_item(handle)?;

    let install_cli = MenuItem::with_id(
        handle,
        MENU_INSTALL_CLI,
        "Install Command Line Tools…",
        true,
        None::<&str>,
    )?;

    let app_submenu = Submenu::with_items(
        handle,
        handle.package_info().name.clone(),
        true,
        &[
            &about,
            &third_party_licenses,
            &check_for_updates,
            &install_cli,
            &PredefinedMenuItem::separator(handle)?,
            &preferences,
            &PredefinedMenuItem::separator(handle)?,
            &PredefinedMenuItem::services(handle, None)?,
            &PredefinedMenuItem::separator(handle)?,
            &PredefinedMenuItem::hide(handle, None)?,
            &PredefinedMenuItem::hide_others(handle, None)?,
            &PredefinedMenuItem::separator(handle)?,
            // Not the predefined Quit: ⌘Q asks first, a click does not (quit.rs)
            &quit::menu_item(handle)?,
        ],
    )?;

    // File > New Image from Clipboard (CYBERNEURA-DEV-1295). It has the same id as the menu bar
    // resident menu, so once pressed, menu_bar::handle_menu_event receives and dispatches both
    let new_image_from_clipboard = MenuItem::with_id(
        handle,
        menu_bar::NEW_IMAGE_FROM_CLIPBOARD_MENU_ID,
        menu_bar::NEW_IMAGE_FROM_CLIPBOARD_LABEL,
        true,
        Some("CmdOrCtrl+N"),
    )?;

    let file_submenu = Submenu::with_items(handle, "File", true, &[&new_image_from_clipboard])?;

    let edit_submenu = Submenu::with_items(
        handle,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(handle, None)?,
            &PredefinedMenuItem::redo(handle, None)?,
            &PredefinedMenuItem::separator(handle)?,
            &PredefinedMenuItem::cut(handle, None)?,
            &PredefinedMenuItem::copy(handle, None)?,
            &PredefinedMenuItem::paste(handle, None)?,
            &PredefinedMenuItem::select_all(handle, None)?,
        ],
    )?;

    let window_submenu = Submenu::with_items(
        handle,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(handle, None)?,
            &PredefinedMenuItem::maximize(handle, None)?,
            &PredefinedMenuItem::close_window(handle, None)?,
        ],
    )?;

    let menu = Menu::with_items(
        handle,
        &[&app_submenu, &file_submenu, &edit_submenu, &window_submenu],
    )?;
    handle.set_menu(menu)?;
    Ok(())
}

const MENU_INSTALL_CLI: &str = "install_cli";

/// Install Command Line Tools… in the app menu. It may ask for the administrator password, so it
/// does not block the thread that handles menu events
#[cfg(target_os = "macos")]
fn install_cli(app: tauri::AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    std::thread::spawn(move || {
        let (kind, title, message) = match cli_install::install() {
            Ok(installed) => (MessageDialogKind::Info, "Installed the flashcap command", installed),
            Err(e) => (MessageDialogKind::Error, "Failed to install the flashcap command", e),
        };
        app.dialog().message(message).title(title).kind(kind).show(|_| {});
    });
}

/// All macOS callers run on the main thread, so lazy creation cannot race Opened/Reopen.
fn handle_relaunch(app: &tauri::AppHandle, args: Vec<String>) {
    if args.iter().any(|a| a == "--capture-screen-text") {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move { ocr::run_headless_ocr(&handle, false).await; });
        return;
    }
    if args.iter().any(|a| is_capture_arg(a)) {
        request_capture(app, CaptureKind::Interactive);
        #[cfg(target_os = "macos")]
        if let Err(e) = ensure_editor_window(app) { eprintln!("[Flashcap] {e}"); }
        return;
    }
    if args.iter().any(|a| is_capture_url(a)) && is_capture_in_progress() {
        return;
    }
    let files = collect_image_args(args.iter().skip(1).cloned());
    if !files.is_empty() && !args.iter().any(|a| is_capture_url(a)) {
        request_open_files(app, files);
        #[cfg(target_os = "macos")]
        if let Err(e) = ensure_editor_window(app) { eprintln!("[Flashcap] {e}"); }
        return;
    }
    let ready = app.state::<FrontendHandshake>().request_reactivate();
    #[cfg(target_os = "macos")]
    if let Err(e) = ensure_editor_window(app) { eprintln!("[Flashcap] {e}"); }
    if ready {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.set_focus();
        }
        let _ = app.emit("reactivate", ());
    }
}

/// Automation can start without an editor. A later ordinary launch creates the usual window;
/// the existing frontend-ready handshake then delivers held captures and files without a race.
#[cfg(target_os = "macos")]
fn ensure_editor_window(app: &tauri::AppHandle) -> Result<bool, String> {
    HEADLESS_OCR_REQUESTED.allow_user_reactivation();
    if app.get_webview_window("main").is_some() {
        return Ok(false);
    }
    let config = app.config().app.windows.iter().find(|w| w.label == "main")
        .ok_or("Main window configuration is missing")?;
    WebviewWindowBuilder::from_config(app, config).map_err(|e| e.to_string())?
        .build().map_err(|e| e.to_string())?;
    if let Err(e) = menu_bar::sync(app) { eprintln!("[Flashcap] {e}"); }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        let handshake = handle.state::<FrontendHandshake>();
        if !handshake.is_ready() && !handshake.is_capture_pending() && !handshake.is_open_pending()
            && !is_capturing_or_recording(&handle) && !headless_ocr_requested() {
            if let Some(window) = handle.get_webview_window("main") { let _ = window.show(); }
        }
    });
    Ok(true)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "macos")]
    if let Some(code) = automation::run_cli_if_requested() {
        std::process::exit(code);
    }
    // Launched from a terminal through the flashcap (symlink) on PATH: have LaunchServices launch it
    // again (cli_install.rs). The executable inside the .app that launchers run is not a symlink, so it
    // works as before
    #[cfg(target_os = "macos")]
    if cli_install::invoked_via_symlink() {
        std::process::exit(cli_install::run_client());
    }

    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    #[cfg(target_os = "macos")]
    if automation::internal_request(&std::env::args().skip(1).collect::<Vec<_>>()).is_some() {
        // Keep the ordinary app alive, but create the editor lazily if a person opens it later.
        for window in &mut context.config_mut().app.windows {
            window.create = false;
        }
    }

    tauri::Builder::default()
        .manage(video::RecordingState::default())
        .manage(FrontendHandshake::default())
        .manage(OpenedImages::default())
        .manage(pin::PinStore::default())
        .manage(agent_process::AgentState::default())
        .manage(region_capture::RegionCaptureState::default())
        .manage(update::UpdateState::default())
        .manage(leave::LeaveState::default())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            #[cfg(target_os = "macos")]
            {
                if let Some(path) = automation::internal_request(&args[1..]) {
                    automation::serve(app.clone(), path);
                    return;
                }
                // Serialize lazy window creation with Opened/Reopen on the main thread.
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || handle_relaunch(&handle, args));
            }
            #[cfg(not(target_os = "macos"))]
            handle_relaunch(app, args);
        }))
        .setup(|app| {
            // Automation starts the usual application in the background, keeping its normal
            // file-open and capture handlers available. Only the initial show is suppressed.
            #[cfg(target_os = "macos")]
            let automation_start = automation::internal_request(&std::env::args().skip(1).collect::<Vec<_>>());
            #[cfg(not(target_os = "macos"))]
            let automation_start: Option<std::path::PathBuf> = None;
            #[cfg(target_os = "macos")]
            if let Some(path) = automation_start.clone() {
                automation::serve(app.handle().clone(), path);
            }
            let automation_start = automation_start.is_some();
            // The downscaled images for sharing from last time ($TMPDIR/flashcap/share) are not needed,
            // so remove them
            if !automation_start {
                share_image::cleanup_share_dir();
            // Editable projects that can no longer be restored (image gone / changed / older than 30 days).
            // Off the main thread: the save folder can be a slow or network folder
                std::thread::spawn(projects::cleanup_current_save_dir);
            }

            // macOS native menu
            #[cfg(target_os = "macos")]
            set_app_menu(app.handle())?;

            // ⌘Q asks before quitting (quit.rs). setup runs on the main thread, as the monitor needs
            #[cfg(target_os = "macos")]
            quit::watch_command_q(app.handle());

            app.on_menu_event(move |app, event| {
                #[cfg(target_os = "macos")]
                if event.id() == quit::MENU_ID {
                    // Only a click: the item has no shortcut (see quit::menu_item)
                    leave::quit(app);
                    return;
                }
                if event.id() == "preferences" {
                    let _ = open_preferences_window(app);
                } else if event.id() == about::MENU_ID {
                    let _ = about::open_window(app);
                } else if event.id() == licenses::MENU_ID {
                    let _ = licenses::open_window(app);
                } else if event.id() == update::MENU_ID {
                    update::check(app);
                } else if event.id() == MENU_INSTALL_CLI {
                    // Only in the macOS app menu (set_app_menu)
                    #[cfg(target_os = "macos")]
                    install_cli(app.clone());
                } else if !pin::handle_menu_event(app, event.id().as_ref()) {
                    menu_bar::handle_menu_event(app, event.id().as_ref());
                }
            });

            // --capture-screen-text: headless OCR mode
            let headless_ocr = std::env::args().any(|a| a == "--capture-screen-text");
            if headless_ocr {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    ocr::run_headless_ocr(&handle, true).await;
                });
            } else if !automation_start {
                if let Err(e) = menu_bar::sync(app.handle()) {
                // If set to stay in the menu bar, put the icon here.
                // Headless OCR exits the whole process as soon as it is done, so the icon would just flash
                // and disappear. Even if it cannot be put, everything can be operated from the window, so
                // startup is not stopped
                eprintln!("[flashcap] {}", e);
                }
            }

            // On a normal launch, show the main window and activate it
            // (the window is created with visible:false)
            // Calling show() during setup would briefly show a white window
            // with the WebView not yet painted, so wait for the frontend to
            // finish painting (frontend-ready) before showing. frontend-ready is
            // emitted exactly once after the WebView's JS has loaded.
            // Not shown during headless OCR
            if !headless_ocr {
                let handle = app.handle().clone();

                // --capture cold start: reserve the capture before frontend-ready is received.
                // (The cold start of the macOS URL scheme capture makes the same reservation via
                //  RunEvent::Opened → request_capture. Windows's flashcap://capture comes through
                //  argv, but it does not match is_capture_arg, so it is not reserved; it is shown as a
                //  normal launch and the capture button flashes, as when it is received while running)
                if std::env::args().any(|a| is_capture_arg(&a)) {
                    app.state::<FrontendHandshake>().set_capture_pending();
                }
                if std::env::args().any(|a| is_capture_url(&a)) {
                    // Not ready yet, so this is always a reservation
                    app.state::<FrontendHandshake>().request_reactivate();
                }

                // Images passed as cold-start arguments (`flashcap foo.png` from a terminal).
                // Running the same command while the app is running lets the single-instance side
                // receive argv and open them, but only the cold start ignored them, so align them (the
                // priority versus --capture is also matched to the single-instance route by
                // image_args_for_startup).
                //
                // Finder's "Open With" does not come here. Whether running or cold-starting,
                // LaunchServices sends openURLs (no second process starts for a running app), so that
                // is received on the RunEvent::Opened side
                request_open_files(&handle, image_args_for_startup(std::env::args().skip(1)));

                let handle_cb = handle.clone();
                app.listen_any("frontend-ready", move |_| {
                    let work = handle_cb.state::<FrontendHandshake>().mark_ready();
                    let show_after_ready = !automation_start || !work.files.is_empty() || work.reactivate;
                    // Images held from "Open With" during the cold start.
                    // Showing the window is left to the same route as the capture check below
                    if !work.files.is_empty() {
                        let _ = handle_cb.emit("open-file", work.files);
                    }
                    if let Some(kind) = work.capture {
                        // A capture is reserved: send do-capture.
                        // captureScreen calls hide before capturing, but the window is still
                        // visible:false, so hide is a no-op. It is shown after the capture
                        // finishes. The window is not shown here.
                        let _ = handle_cb.emit("do-capture", kind.command());
                    } else if !headless_ocr_requested() && show_after_ready {
                        // Normal launch: show after waiting for the frontend to finish painting.
                        // Not shown during headless OCR (it would end up in the capture).
                        if let Some(w) = handle_cb.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                        // A cold start of flashcap://capture (Windows), or one that arrived via
                        // single-instance during startup: do not capture; flash the capture button.
                        // The reactivate listener is registered before frontend-ready
                        if work.reactivate {
                            let _ = handle_cb.emit("reactivate", ());
                        }
                    }
                });

                // Failsafe: if frontend-ready does not come within a certain time
                // (the WebView's JS failed to load, an exception before reaching onMount, etc.),
                // the window would stay hidden forever, so force it to show.
                // However, do not show while a capture is reserved (a cold start of --capture /
                // macOS's flashcap://capture). If frontend-ready arrives after more than 2 seconds in
                // a slow environment, show → captureScreen's hide would flicker. If the frontend never
                // comes while reserved, captureScreen never runs and capturing is impossible anyway,
                // so showing an empty window is pointless.
                // **Also do not show while images are being held, for the same reason.**
                // request_open_files() says "do not show while not ready", and showing here would
                // make a white window appear at the 2-second mark in a slow environment before the
                // image arrives, creating exactly the look the handshake meant to avoid.
                // If the frontend never comes, open-file cannot be processed either, so there is no
                // point showing an empty window, the same as for capture.
                // Likewise not shown during headless OCR (it would end up in the capture. OCR does
                // not use the frontend, so it is fine if the window never appears).
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    let handshake = handle.state::<FrontendHandshake>();
                    if !handshake.is_ready()
                        && !handshake.is_capture_pending()
                        && !handshake.is_open_pending()
                        && !headless_ocr_requested()
                        && !automation_start
                    {
                        if let Some(w) = handle.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                });
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            // While resident in the menu bar, closing the main window only hides it instead of quitting.
            // Closing would destroy it along with the window (= the frontend's WebView), leaving nobody
            // to receive captures from the menu bar.
            // Otherwise the open image is written back before the window goes (leave.rs)
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    if menu_bar::is_shown(window.app_handle()) {
                        let _ = window.hide();
                    } else {
                        leave::close_main(window.app_handle());
                    }
                }
            }
            // A closed pin window's image is no longer needed. When the main window itself is destroyed (closed
            // without the menu bar icon), close the pins too: they would keep the app running with no editor
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "main" {
                    // A later lazy editor must hold work until its own listeners are ready.
                    window.app_handle().state::<FrontendHandshake>().reset_frontend();
                    // The page that talked to the chat agent is gone
                    agent_process::stop_all_chats(window.app_handle());
                    pin::close_all(window.app_handle());
                } else {
                    pin::forget(window.app_handle(), window.label());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![config::config_get_all, config::config_set, shell_command::run_shell_command, shell_command::open_shell_log, shell_command::open_shell_log_dir, menu_bar::sync_menu_bar, open_preferences, licenses::third_party_notices, licenses::open_third_party_licenses, update::check_for_updates, about::about_info, take_screenshot_interactive, take_screenshot_timer, write_image_to_file, save_still_copy, load_image_file, fit_window_to_image, open_save_directory, get_default_save_directory, save_pasted_image, ocr::ocr_image, ocr::ocr_image_boxes, ocr::ocr_capture_region, ocr::show_notification, video::open_region_selector, video::cancel_region_selection, video::release_region_selector_for_countdown, video::broadcast_region_selecting, video::list_capture_windows, video::start_video_recording, video::stop_video_recording, video::export_video, video::save_original_recording, video::check_ffmpeg_available, region_capture::capture_region_preview, region_capture::capture_region_ready, region_capture::capture_region_finish, thumbnails::list_saved_images, thumbnails::saved_image_thumbnail, thumbnails::trash_saved_images, share_image::make_share_image, projects::load_image_project, pin::open_pin_window, pin::pin_image, pin::pin_start_drag, pin::pin_zoom, pin::pin_close, pin::pin_show_menu, agent_process::agent_reset, agent_process::agent_start, agent_process::agent_write, agent_process::agent_stop, leave::answer_leave_request])
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            match event {
                tauri::RunEvent::ExitRequested { .. } => {
                    // When the app quits during recording, stop the recording process so it is not orphaned
                    video::abort_recording(app);
                }
                tauri::RunEvent::Exit => {
                    // Wait until the chat agents are gone (SIGTERM, then SIGKILL): a process left
                    // behind would keep running the user's CLI with nobody attached
                    agent_process::stop_all_and_wait(app);
                    #[cfg(target_os = "macos")]
                    update::relaunch_if_requested(app);
                }
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Reopen { .. } => {
                    let ready = app.state::<FrontendHandshake>().request_reactivate();
                    if let Err(e) = ensure_editor_window(app) { eprintln!("[Flashcap] {e}"); }
                    if !ready { return; }
                    // Dock icon clicked: show and focus the window
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.set_focus();
                    }
                    // Flash the capture button to draw attention
                    let _ = app.emit("reactivate", ());
                }
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Opened { urls } => {
                    // Commands via the flashcap:// URL scheme
                    for url in &urls {
                        if url.scheme() != "flashcap" {
                            continue;
                        }
                        match url.host_str() {
                            // flashcap://ocr: run headless OCR
                            Some("ocr") => {
                                // Headless OCR captures the screen, so if the main window is out,
                                // we end up in the capture area. There are two routes for keeping
                                // it hidden, and both are needed:
                                // - If already running, opening a URL makes macOS bring the app
                                //   to the front, so hide whatever is shown now
                                // - On a cold start the window is still visible:false, so hide is
                                //   a no-op. Instead, set a flag to stop the show on the
                                //   frontend-ready side
                                let suppression = HeadlessOcrSuppression::start(&HEADLESS_OCR_REQUESTED);
                                if let Some(w) = app.get_webview_window("main") {
                                    let _ = w.hide();
                                }
                                let handle = app.clone();
                                tauri::async_runtime::spawn(async move {
                                    let _suppression = suppression;
                                    ocr::run_headless_ocr(&handle, false).await;
                                });
                                return;
                            }
                            // flashcap://capture: start a capture.
                            // On a cold start it is emitted after waiting for frontend-ready
                            // (the handshake inside request_capture prevents it from being dropped).
                            Some("capture") => {
                                request_capture(app, CaptureKind::Interactive);
                                if let Err(e) = ensure_editor_window(app) { eprintln!("[Flashcap] {e}"); }
                                return;
                            }
                            _ => {}
                        }
                    }

                    // Opened through a file association (Finder's "Open With") or by
                    // dropping onto the Dock.
                    //
                    // **On a cold start this comes before the WebView has loaded its JS.**
                    // Emitting directly would have no recipient and be discarded, so hand the paths
                    // to request_open_files to be sent when frontend-ready is received
                    let file_paths: Vec<String> = urls.iter()
                        .filter_map(|url| {
                            if url.scheme() != "file" {
                                return None;
                            }
                            let path = url.to_file_path().ok()?;
                            // Allow only supported image extensions
                            if is_supported_image_path(&path) {
                                Some(path.to_string_lossy().to_string())
                            } else {
                                None
                            }
                        })
                        .collect();
                    if !file_paths.is_empty() {
                        request_open_files(app, file_paths);
                        if let Err(e) = ensure_editor_window(app) { eprintln!("[Flashcap] {e}"); }
                    }
                }
                _ => {}
            }
        });
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn ocr_suppression_is_released_after_the_last_request_finishes_or_is_dropped() {
        use std::sync::atomic::Ordering;
        let requests = OcrVisibility::new();
        let first = HeadlessOcrSuppression::start(&requests);
        let second = HeadlessOcrSuppression::start(&requests);
        assert_eq!(requests.active.load(Ordering::SeqCst), 2);
        requests.allow_user_reactivation();
        assert!(requests.suppressed());
        drop(first);
        assert_eq!(requests.active.load(Ordering::SeqCst), 1);
        drop(second);
        assert_eq!(requests.active.load(Ordering::SeqCst), 0);
        // OCR may finish before the first frontend paint: stay hidden until a normal launch.
        assert!(requests.suppressed());
        requests.allow_user_reactivation();
        assert!(!requests.suppressed());
    }

    #[test]
    fn a_recreated_editor_holds_work_until_its_own_frontend_is_ready() {
        let handshake = FrontendHandshake::default();
        handshake.mark_ready();
        handshake.reset_frontend();
        assert!(!handshake.is_ready());
        assert!(handshake.request_open_files(vec!["demo.png".into()]).is_none());
        assert!(!handshake.request_capture(CaptureKind::Interactive));
        let work = handshake.mark_ready();
        assert_eq!(work.files, vec!["demo.png"]);
        assert!(matches!(work.capture, Some(CaptureKind::Interactive)));
        assert!(handshake.mark_ready().files.is_empty());
    }

    /// Temporary directory for tests. Removed on Drop.
    struct TempDir(std::path::PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            // Separate by process id and tag so concurrent runs do not collide
            let base = std::env::temp_dir().join(format!(
                "flashcap-test-{}-{}-{tag}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            create_private_dir(&base).expect("failed to create test dir");
            Self(base)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn chmod(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
            .expect("chmod failed");
    }

    #[test]
    fn purge_removes_symlinks_and_foreign_entries() {
        let tmp = TempDir::new("purge");
        // Regular files we placed are kept
        std::fs::write(tmp.path().join("mine.png"), b"x").unwrap();
        // A planted symlink is removed without looking at its target
        std::os::unix::fs::symlink("/etc/passwd", tmp.path().join("evil.png")).unwrap();

        let removed = purge_foreign_entries(tmp.path()).unwrap();
        assert!(removed, "a symlink exists but was not removed");
        assert!(tmp.path().join("mine.png").exists());
        assert!(
            std::fs::symlink_metadata(tmp.path().join("evil.png")).is_err(),
            "the symlink is still there"
        );
        // The link target was not removed
        assert!(Path::new("/etc/passwd").exists());
    }

    #[test]
    fn purge_reports_false_when_nothing_to_remove() {
        let tmp = TempDir::new("purge-clean");
        std::fs::write(tmp.path().join("mine.png"), b"x").unwrap();
        assert!(!purge_foreign_entries(tmp.path()).unwrap());
        assert!(tmp.path().join("mine.png").exists());
    }

    #[test]
    fn write_refuses_to_follow_a_symlink() {
        let tmp = TempDir::new("nofollow");
        let victim = tmp.path().join("victim.txt");
        std::fs::write(&victim, b"original").unwrap();
        let link = tmp.path().join("link.png");
        std::os::unix::fs::symlink(&victim, &link).unwrap();

        let err = write_without_following_symlinks(&link, b"attacker").unwrap_err();
        // O_NOFOLLOW returns ELOOP when it hits a symlink
        assert!(
            matches!(err.raw_os_error(), Some(libc::ELOOP)),
            "unexpected error: {err:?}"
        );
        // The link target was not rewritten
        assert_eq!(std::fs::read(&victim).unwrap(), b"original");
    }

    #[test]
    fn write_creates_and_overwrites_regular_files() {
        // Pasting twice in the same second gives the same name, so overwriting has to pass as the normal case
        let tmp = TempDir::new("overwrite");
        let path = tmp.path().join("shot.png");
        write_without_following_symlinks(&path, b"first").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        write_without_following_symlinks(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
    }

    #[test]
    fn open_files_are_held_until_the_frontend_is_ready() {
        // Arrange: the state right after a cold start (WebView not loaded)
        let handshake = FrontendHandshake::default();

        // Act: Finder's "Open With" arrives
        let immediate = handshake.request_open_files(vec!["/tmp/a.png".to_string()]);

        // Assert: not emitted on the spot; received at frontend-ready
        assert!(immediate.is_none(), "trying to emit immediately while not ready");
        let work = handshake.mark_ready();
        assert_eq!(work.files, vec!["/tmp/a.png".to_string()]);
        assert!(work.capture.is_none());
    }

    #[test]
    fn open_files_go_straight_through_once_the_frontend_is_ready() {
        // Arrange
        let handshake = FrontendHandshake::default();
        handshake.mark_ready();

        // Act
        let immediate = handshake.request_open_files(vec!["/tmp/a.png".to_string()]);

        // Assert: emitted immediately and not kept as held work
        assert_eq!(immediate, Some(vec!["/tmp/a.png".to_string()]));
        assert!(handshake.mark_ready().files.is_empty(), "delivered twice");
    }

    #[test]
    fn held_work_is_taken_exactly_once() {
        // Arrange: opened several times during a cold start, with a capture also reserved
        let handshake = FrontendHandshake::default();
        handshake.set_capture_pending();
        handshake.request_open_files(vec!["/tmp/a.png".to_string()]);
        handshake.request_open_files(vec!["/tmp/b.png".to_string()]);

        // Act
        let first = handshake.mark_ready();
        let second = handshake.mark_ready();

        // Assert: handed over once, in the order they were held; the second time is empty
        assert_eq!(
            first.files,
            vec!["/tmp/a.png".to_string(), "/tmp/b.png".to_string()]
        );
        assert_eq!(first.capture, Some(CaptureKind::Interactive));
        assert!(second.files.is_empty());
        assert!(second.capture.is_none());
    }

    #[test]
    fn a_reactivate_before_ready_is_held_and_delivered_once() {
        // Arrange: flashcap://capture arrived in the middle of a cold start (Windows)
        let handshake = FrontendHandshake::default();

        // Act
        let immediate = handshake.request_reactivate();
        let first = handshake.mark_ready();
        let second = handshake.mark_ready();

        // Assert: not emitted on the spot; handed over exactly once at frontend-ready
        assert!(!immediate);
        assert!(first.reactivate);
        assert!(!second.reactivate);
        // After ready, emitted immediately and not kept as held work
        assert!(handshake.request_reactivate());
        assert!(!handshake.mark_ready().reactivate, "delivered twice");
    }

    #[test]
    fn a_held_capture_keeps_its_kind() {
        // Arrange: the menu bar's "capture with timer" was pressed right after a cold start
        let handshake = FrontendHandshake::default();

        // Act
        let immediate = handshake.request_capture(CaptureKind::Timer);

        // Assert: handed over at frontend-ready still as a timer capture, not turned into a normal capture
        assert!(!immediate, "trying to emit immediately while not ready");
        assert!(handshake.is_capture_pending());
        assert_eq!(handshake.mark_ready().capture, Some(CaptureKind::Timer));
        assert!(
            handshake.request_capture(CaptureKind::Interactive),
            "emit immediately after ready"
        );
        assert!(
            handshake.mark_ready().capture.is_none(),
            "holding a request made after ready"
        );
    }

    #[test]
    fn pending_work_is_visible_to_the_startup_fallback() {
        // Arrange: the 2-second failsafe uses "do not show while holding work" in its decision
        let handshake = FrontendHandshake::default();
        assert!(!handshake.is_open_pending());

        // Act
        handshake.request_open_files(vec!["/tmp/a.png".to_string()]);

        // Assert: true while held, back to false once taken out
        assert!(handshake.is_open_pending(), "the held work is not visible");
        handshake.mark_ready();
        assert!(!handshake.is_open_pending(), "still held after being taken");
    }

    #[test]
    fn capture_flag_wins_over_image_arguments_on_cold_start() {
        // Arrange: pass an existing image + --capture together
        let tmp = TempDir::new("precedence");
        let image = tmp.path().join("shot.png");
        std::fs::write(&image, b"x").unwrap();
        let path = image.to_string_lossy().to_string();

        // Act
        let with_capture =
            image_args_for_startup(vec!["--capture".to_string(), path.clone()]);
        let with_capture_url =
            image_args_for_startup(vec!["flashcap://capture".to_string(), path.clone()]);
        let without_capture = image_args_for_startup(vec![path.clone()]);

        // Assert: the same priority as the single-instance route (with capture, files are not looked at)
        assert!(
            with_capture.is_empty(),
            "trying to open images together with --capture: {with_capture:?}"
        );
        assert!(
            with_capture_url.is_empty(),
            "trying to open images together with flashcap://capture: {with_capture_url:?}"
        );
        assert_eq!(without_capture, vec![path]);
    }

    #[test]
    fn the_capture_url_is_not_a_capture_request_like_the_flag() {
        // Windows passes flashcap://capture through argv. It is a URL that can be opened from the web,
        // so unlike --capture it does not start a capture (CYBERNEURA-DEV-852)
        assert!(is_capture_arg("--capture"));
        assert!(!is_capture_arg("flashcap://capture"));
        assert!(!is_capture_arg("flashcap://capture/"));

        assert!(is_capture_url("flashcap://capture"));
        assert!(is_capture_url("flashcap://capture/"));
        assert!(!is_capture_url("--capture"));
        assert!(!is_capture_url("flashcap://ocr"));
        assert!(!is_capture_url("https://capture"));
        assert!(!is_capture_url("/tmp/capture.png"));

        // When launched by the URL, images in argv are not opened either (as before)
        assert!(image_args_for_startup(vec!["flashcap://capture".to_string()]).is_empty());
    }

    #[test]
    fn only_supported_image_extensions_are_opened() {
        // Arrange / Act / Assert
        assert!(is_supported_image_path(Path::new("/tmp/a.png")));
        assert!(is_supported_image_path(Path::new("/tmp/a.JPEG")));
        assert!(is_supported_image_path(Path::new("/tmp/a.heic")));
        assert!(!is_supported_image_path(Path::new("/tmp/a.pdf")));
        assert!(!is_supported_image_path(Path::new("/tmp/png")));
    }

    #[test]
    fn command_line_arguments_yield_only_existing_images() {
        // Arrange: mix flags, nonexistent paths and unsupported extensions
        let tmp = TempDir::new("args");
        let image = tmp.path().join("shot.png");
        std::fs::write(&image, b"x").unwrap();
        let document = tmp.path().join("note.pdf");
        std::fs::write(&document, b"x").unwrap();
        let missing = tmp.path().join("gone.png");

        // Act
        let picked = collect_image_args(vec![
            "--capture".to_string(),
            image.to_string_lossy().to_string(),
            document.to_string_lossy().to_string(),
            missing.to_string_lossy().to_string(),
        ]);

        // Assert
        assert_eq!(picked, vec![image.to_string_lossy().to_string()]);
    }

    #[test]
    fn create_private_dir_is_0700_regardless_of_umask() {
        let tmp = TempDir::new("mode");
        let nested = tmp.path().join("a/b");
        create_private_dir(&nested).unwrap();
        for dir in [tmp.path().join("a"), nested] {
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "{} is not 0700", dir.display());
        }
    }

    #[test]
    fn accepts_a_private_directory() {
        let tmp = TempDir::new("ok");
        // If the ancestors (std::env::temp_dir() = /tmp in many environments) are 1777 this fails,
        // so only the side we created is checked here.
        if reject_if_others_can_meddle(tmp.path()).is_err() {
            // In an environment where /tmp is writable by anyone, this check correctly refuses.
            // In that case "being refused" is the expected behavior, so stop here.
            return;
        }
        assert!(reject_if_others_can_meddle(tmp.path()).is_ok());
    }

    #[test]
    fn rejects_a_group_or_other_writable_ancestor() {
        let tmp = TempDir::new("writable");
        let child = tmp.path().join("child");
        create_private_dir(&child).unwrap();

        chmod(tmp.path(), 0o777);
        let err = reject_if_others_can_meddle(&child).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(
            err.to_string().contains("writable by other accounts"),
            "unexpected message: {err}"
        );

        // Restore it so cleanup can run
        chmod(tmp.path(), 0o700);
    }

    /// Put one regular file in `base/share/` and return its path
    fn put_share_file(base: &Path) -> std::path::PathBuf {
        let share = base.join("share");
        create_private_dir(&share).unwrap();
        let file = share.join("flashcap-share-1.png");
        std::fs::write(&file, b"png").unwrap();
        file
    }

    #[test]
    fn cleanup_share_dir_removes_files_when_the_workdir_is_trusted() {
        let tmp = TempDir::new("share-ok");
        let base = tmp.path().join("flashcap");
        let file = put_share_file(&base);
        share_image::cleanup_share_dir_with(|| Ok(base.clone()));
        assert!(!file.exists(), "a trusted working directory is cleaned");
    }

    #[test]
    fn cleanup_share_dir_leaves_files_when_an_ancestor_is_writable_by_others() {
        // When the writing side (share_dir) refuses = an ancestor is writable by others, do not clean either
        let tmp = TempDir::new("share-meddle");
        let base = tmp.path().join("flashcap");
        let file = put_share_file(&base);

        chmod(tmp.path(), 0o777);
        share_image::cleanup_share_dir_with(|| {
            reject_if_others_can_meddle(&base).map(|()| base.clone())
        });
        chmod(tmp.path(), 0o700);

        assert!(
            file.exists(),
            "must not delete inside a working directory that failed the check"
        );
    }

    #[test]
    fn cleanup_share_dir_does_not_follow_a_symlinked_share_dir() {
        let tmp = TempDir::new("share-link");
        let elsewhere = tmp.path().join("elsewhere");
        let victim = put_share_file(&elsewhere);
        let base = tmp.path().join("flashcap");
        create_private_dir(&base).unwrap();
        std::os::unix::fs::symlink(elsewhere.join("share"), base.join("share")).unwrap();

        share_image::cleanup_share_dir_with(|| Ok(base.clone()));
        assert!(victim.exists(), "the symlink target must survive");
    }

    #[test]
    fn rejects_a_group_writable_ancestor_even_without_other_bit() {
        // Refuse even with only 0o020 (the case where only one of the 0o022 bits is set)
        let tmp = TempDir::new("group");
        let child = tmp.path().join("child");
        create_private_dir(&child).unwrap();

        chmod(tmp.path(), 0o770);
        let err = reject_if_others_can_meddle(&child).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied);

        chmod(tmp.path(), 0o700);
    }

    #[test]
    fn accepts_root_owned_ancestors() {
        // `/` is owned by root with 0755. Regression test that, if the owner check did not allow root,
        // every path would always fail (= the feature would be completely dead).
        let root = Path::new("/");
        let meta = std::fs::metadata(root).unwrap();
        use std::os::unix::fs::MetadataExt;
        assert_eq!(meta.uid(), 0, "precondition: / is owned by root");
        assert_eq!(
            meta.permissions().mode() & 0o022,
            0,
            "precondition: / is not writable by others"
        );
        assert!(reject_if_others_can_meddle(root).is_ok());
    }

    #[test]
    fn reserved_workdir_is_0700_and_holds_the_output_name() {
        let tmp = TempDir::new("workdir");

        // It is 0700 regardless of the umask. The output file inside does not exist yet,
        // and only the name is reserved.
        let work = reserve_private_workdir(tmp.path(), "heic", "converted.png")
            .expect("failed to reserve workdir");

        let dir = work.path.parent().unwrap().to_path_buf();
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(dir.starts_with(tmp.path()));
        assert!(!work.path.exists(), "the output file is not created yet");

        // Reserving twice in the same base does not collide (they become different directories)
        let other = reserve_private_workdir(tmp.path(), "heic", "converted.png")
            .expect("failed to reserve second workdir");
        assert_ne!(work.path, other.path);

        drop(other);
        assert!(dir.exists(), "dropping the other must not remove it");
    }

    #[test]
    fn reserved_workdir_is_removed_on_drop() {
        let tmp = TempDir::new("workdir-drop");

        let work = reserve_private_workdir(tmp.path(), "ocr", "capture.png")
            .expect("failed to reserve workdir");
        let dir = work.path.parent().unwrap().to_path_buf();

        // Mimicking after an external command has written output: it is removed even with contents left
        std::fs::write(&work.path, b"captured").expect("failed to write");
        assert!(dir.exists());

        drop(work);
        assert!(!dir.exists(), "not removed with its contents on drop");
    }

    #[test]
    fn unused_file_path_skips_existing_files_and_symlinks() {
        let dir = TempDir::new("unused-name");
        let first = unused_file_path(&dir.0, "flashcap-paste-1", "png");
        assert_eq!(first, dir.0.join("flashcap-paste-1.png"));

        std::fs::write(&first, b"a").unwrap();
        let second = unused_file_path(&dir.0, "flashcap-paste-1", "png");
        assert_eq!(second, dir.0.join("flashcap-paste-1-2.png"));

        // A symlink with no target is also avoided as "in use"
        std::os::unix::fs::symlink(dir.0.join("missing"), &second).unwrap();
        assert_eq!(
            unused_file_path(&dir.0, "flashcap-paste-1", "png"),
            dir.0.join("flashcap-paste-1-3.png")
        );
    }

    /// A GIF with `frames` frames of different colors
    fn gif_with_frames(frames: u8) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
            for n in 0..frames {
                let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([n * 90, 0, 0, 255]));
                encoder.encode_frame(image::Frame::new(img)).unwrap();
            }
        }
        out
    }

    /// A TIFF with `pages` pages of different brightness
    fn tiff_with_pages(pages: u8) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        let mut encoder = tiff::encoder::TiffEncoder::new(&mut out).unwrap();
        for n in 0..pages {
            encoder
                .write_image::<tiff::encoder::colortype::RGB8>(4, 4, &[n; 4 * 4 * 3])
                .unwrap();
        }
        out.into_inner()
    }

    #[test]
    fn tiffs_with_several_pages_are_told_from_single_ones() {
        let several = |bytes: &[u8]| holds_several_images(std::io::Cursor::new(bytes));
        assert!(several(&tiff_with_pages(2)));
        assert!(!several(&tiff_with_pages(1)));
        // What Flashcap itself writes must stay writable
        let written = encode_for_target_format(Path::new("scan.tif"), tiny_png()).unwrap();
        assert!(!several(&written));
    }

    #[test]
    fn a_tiff_with_several_pages_is_never_replaced_by_one() {
        let tmp = TempDir::new("write-pages");
        let save_dir = std::fs::canonicalize(tmp.path()).unwrap();
        let path = save_dir.join("scan.tiff");
        let original = tiff_with_pages(3);
        std::fs::write(&path, &original).unwrap();
        let png = STANDARD.encode(tiny_png());

        let err = write_image_within(&save_dir, &[], &path.to_string_lossy(), &png).unwrap_err();
        assert!(err.contains("holds several images"), "unexpected error: {err}");
        assert_eq!(std::fs::read(&path).unwrap(), original);

        let loaded = load_image_result(path.to_string_lossy().to_string()).unwrap();
        assert!(loaded.several_images);
        assert_eq!((loaded.width, loaded.height), (4, 4));

        // A TIFF with one page is overwritten as before
        std::fs::write(&path, tiff_with_pages(1)).unwrap();
        assert!(!load_image_result(path.to_string_lossy().to_string()).unwrap().several_images);
        write_image_within(&save_dir, &[], &path.to_string_lossy(), &png).unwrap();
        assert_ne!(std::fs::read(&path).unwrap(), tiff_with_pages(1));
    }

    #[test]
    fn animations_are_told_from_still_images() {
        let animated = |bytes: &[u8]| holds_several_images(std::io::Cursor::new(bytes));
        assert!(animated(&gif_with_frames(2)));
        assert!(!animated(&gif_with_frames(1)));
        assert!(!animated(&tiny_png()));
        assert!(!animated(b"not an image"));

        // WebP: a VP8X header with the animation flag, an ANIM chunk and one ANMF frame around a still WebP
        let mut still = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(4, 4))
            .write_to(&mut still, image::ImageFormat::WebP)
            .unwrap();
        let still = still.into_inner();
        assert!(!animated(&still));
        let chunk = |id: &[u8], data: &[u8]| {
            let mut c = id.to_vec();
            c.extend((data.len() as u32).to_le_bytes());
            c.extend(data);
            if data.len() % 2 == 1 {
                c.push(0);
            }
            c
        };
        let mut frame = vec![0, 0, 0, 0, 0, 0, 3, 0, 0, 3, 0, 0, 100, 0, 0, 0];
        frame.extend(&still[12..]);
        let mut body = b"WEBP".to_vec();
        body.extend(chunk(b"VP8X", &[0b0001_0010, 0, 0, 0, 3, 0, 0, 3, 0, 0]));
        body.extend(chunk(b"ANIM", &[0, 0, 0, 0, 0, 0]));
        body.extend(chunk(b"ANMF", &frame));
        assert!(animated(&chunk(b"RIFF", &body)));
    }

    #[test]
    fn a_new_file_never_replaces_an_existing_one() {
        let dir = TempDir::new("new-file");
        let first = write_new_file(dir.path(), "flashcap-1", "png", &mut &b"a"[..]).unwrap();
        let second = write_new_file(dir.path(), "flashcap-1", "png", &mut &b"b"[..]).unwrap();
        assert_eq!(second, dir.path().join("flashcap-1-2.png"));
        assert_eq!(std::fs::read(first).unwrap(), b"a");
        assert_eq!(std::fs::read(second).unwrap(), b"b");
    }

    #[test]
    fn an_animation_is_never_replaced_by_one_frame() {
        let tmp = TempDir::new("write-animated");
        let save_dir = std::fs::canonicalize(tmp.path()).unwrap();
        let path = save_dir.join("recording.gif");
        let original = gif_with_frames(3);
        std::fs::write(&path, &original).unwrap();
        let png = STANDARD.encode(tiny_png());

        let err = write_image_within(&save_dir, &[], &path.to_string_lossy(), &png).unwrap_err();
        assert!(err.contains("holds several images"), "unexpected error: {err}");
        assert_eq!(std::fs::read(&path).unwrap(), original);

        // The page is told, and gets the first frame as a PNG
        let loaded = load_image_result(path.to_string_lossy().to_string()).unwrap();
        assert!(loaded.several_images);
        assert_eq!((loaded.width, loaded.height), (4, 4));

        // A GIF with one frame is overwritten as before
        std::fs::write(&path, gif_with_frames(1)).unwrap();
        assert!(!load_image_result(path.to_string_lossy().to_string()).unwrap().several_images);
        write_image_within(&save_dir, &[], &path.to_string_lossy(), &png).unwrap();
        assert!(std::fs::read(&path).unwrap().starts_with(b"GIF8"));
    }

    #[test]
    fn write_image_refuses_a_dangling_symlink_planted_in_the_save_dir() {
        // Shape of the attack: someone who can write to the save folder plants an outward symlink
        // under the predictable output name (flashcap-<seconds>.png). Its target **does not exist**,
        // so canonicalize fails, and the containment check looks at the path inside save_dir built by
        // "canonicalize the parent and join the file name".
        // The check alone does not stop it, so the writing side (O_NOFOLLOW) is the last line of defense.
        let tmp = TempDir::new("write-dangling");
        let save_dir = std::fs::canonicalize(tmp.path()).unwrap();

        let outside = save_dir.join("outside");
        create_private_dir(&outside).unwrap();
        let victim = outside.join("planted.png");

        let link = save_dir.join("flashcap-20260820-000000.png");
        std::os::unix::fs::symlink(&victim, &link).unwrap();

        let err =
            write_image_within(&save_dir, &[], link.to_str().unwrap(), &STANDARD.encode(b"png"))
                .unwrap_err();
        assert!(err.contains("Failed to write file"), "{}", err);
        assert!(
            !victim.exists(),
            "followed the symlink and wrote to its target"
        );
    }

    #[test]
    fn write_image_rejects_paths_outside_the_save_dir() {
        let tmp = TempDir::new("write-outside");
        let save_dir = std::fs::canonicalize(tmp.path()).unwrap();

        let other = tmp.path().join("other");
        create_private_dir(&other).unwrap();
        let outside = std::fs::canonicalize(&other).unwrap().join("x.png");

        // Make save_dir one level deeper so that outside is outside it
        let inner = save_dir.join("inner");
        create_private_dir(&inner).unwrap();

        let err =
            write_image_within(&inner, &[], outside.to_str().unwrap(), &STANDARD.encode(b"png"))
                .unwrap_err();
        assert!(err.contains("outside the save directory"), "{}", err);
        assert!(!outside.exists());
    }

    #[test]
    fn write_image_writes_and_overwrites_inside_the_save_dir() {
        let tmp = TempDir::new("write-inside");
        let save_dir = std::fs::canonicalize(tmp.path()).unwrap();
        let target = save_dir.join("flashcap-20260820-000001.png");

        // A file that does not exist yet (the route where canonicalize fails and the parent is checked)
        write_image_within(
            &save_dir,
            &[],
            target.to_str().unwrap(),
            &STANDARD.encode(b"first"),
        )
        .unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"first");

        // Overwriting the original file with the annotated image is the normal case
        write_image_within(
            &save_dir,
            &[],
            target.to_str().unwrap(),
            &STANDARD.encode(b"second"),
        )
        .unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"second");
    }

    #[test]
    fn write_image_overwrites_a_file_the_user_opened_outside_the_save_dir() {
        // The route of annotating an opened image and overwriting the original file with Cmd+S.
        // Even outside the save folder, the opened file itself can be written
        let tmp = TempDir::new("write-opened");
        let save_dir = std::fs::canonicalize(tmp.path()).unwrap().join("save");
        create_private_dir(&save_dir).unwrap();

        let elsewhere = std::fs::canonicalize(tmp.path()).unwrap().join("pictures");
        create_private_dir(&elsewhere).unwrap();
        let opened = elsewhere.join("photo.png");
        std::fs::write(&opened, b"original").unwrap();

        write_image_within(
            &save_dir,
            std::slice::from_ref(&opened),
            opened.to_str().unwrap(),
            &STANDARD.encode(b"annotated"),
        )
        .unwrap();
        assert_eq!(std::fs::read(&opened).unwrap(), b"annotated");
    }

    #[test]
    fn write_image_does_not_open_the_directory_of_an_opened_file() {
        // Only the one opened file is allowed. Other files in the same folder cannot be written
        let tmp = TempDir::new("write-opened-sibling");
        let save_dir = std::fs::canonicalize(tmp.path()).unwrap().join("save");
        create_private_dir(&save_dir).unwrap();

        let elsewhere = std::fs::canonicalize(tmp.path()).unwrap().join("pictures");
        create_private_dir(&elsewhere).unwrap();
        let opened = elsewhere.join("photo.png");
        std::fs::write(&opened, b"original").unwrap();
        let sibling = elsewhere.join("other.png");

        let err = write_image_within(
            &save_dir,
            &[opened],
            sibling.to_str().unwrap(),
            &STANDARD.encode(b"annotated"),
        )
        .unwrap_err();
        assert!(err.contains("outside the save directory"), "{}", err);
        assert!(!sibling.exists());
    }

    /// Make a 1x1 PNG (for testing the encoding paths)
    fn tiny_png() -> Vec<u8> {
        let img = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            1,
            1,
            image::Rgba([1, 2, 3, 255]),
        ));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn saving_to_a_jpeg_path_writes_jpeg_bytes() {
        // When a JPEG is opened and overwritten, its contents must not stay PNG
        // (the annotated image is RGBA, so encoding fails unless the alpha is dropped)
        let tmp = TempDir::new("encode-jpeg");
        let target = std::fs::canonicalize(tmp.path()).unwrap().join("photo.jpg");

        let bytes = encode_for_target_format(&target, tiny_png()).unwrap();
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::ImageFormat::Jpeg
        );
    }

    #[test]
    fn saving_to_a_png_path_keeps_the_bytes_untouched() {
        let tmp = TempDir::new("encode-png");
        let target = std::fs::canonicalize(tmp.path()).unwrap().join("shot.png");

        let png = tiny_png();
        assert_eq!(
            encode_for_target_format(&target, png.clone()).unwrap(),
            png,
            "PNG is written as is without re-encoding"
        );
    }

    #[test]
    fn every_openable_extension_can_be_encoded() {
        // Every format that can be opened can be written back. If this breaks, files of that format
        // become "openable but not savable" (HEIC is left to sips, so it only passes on macOS)
        let tmp = TempDir::new("encode-openable");
        let dir = std::fs::canonicalize(tmp.path()).unwrap();

        for ext in SUPPORTED_IMAGE_EXTENSIONS {
            if *ext == "heic" || *ext == "heif" {
                continue;
            }
            let target = dir.join(format!("photo.{}", ext));
            let bytes = encode_for_target_format(&target, tiny_png())
                .unwrap_or_else(|e| panic!("cannot write back {}: {}", ext, e));
            let expected = image::ImageFormat::from_extension(ext).unwrap();
            assert_eq!(
                image::guess_format(&bytes).unwrap(),
                expected,
                "the contents of {} disagree with the extension",
                ext
            );
        }
    }

    #[test]
    fn saving_to_an_unknown_extension_is_refused() {
        // Writing PNG as is would turn it into an unopenable file with the extension unchanged, and
        // since it is an overwrite the original could not be recovered either. Fail without writing
        let tmp = TempDir::new("encode-unknown");
        let target = std::fs::canonicalize(tmp.path()).unwrap().join("image.xyz");

        let err = encode_for_target_format(&target, tiny_png()).unwrap_err();
        assert!(err.contains("not supported"), "{}", err);
    }

    #[test]
    fn saving_a_grayscale_image_to_a_lossless_format_succeeds() {
        // A save without annotations comes in the opened image's color format (grayscale etc.) as is
        let tmp = TempDir::new("encode-gray");
        let target = std::fs::canonicalize(tmp.path())
            .unwrap()
            .join("photo.webp");

        let gray =
            image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(1, 1, image::Luma([128])));
        let mut png = std::io::Cursor::new(Vec::new());
        gray.write_to(&mut png, image::ImageFormat::Png).unwrap();

        let bytes = encode_for_target_format(&target, png.into_inner()).unwrap();
        assert_eq!(
            image::guess_format(&bytes).unwrap(),
            image::ImageFormat::WebP
        );
    }

    #[test]
    fn opened_images_dedupes_and_keeps_the_newest_within_the_limit() {
        let tmp = TempDir::new("opened-images");
        let dir = std::fs::canonicalize(tmp.path()).unwrap();

        let opened = OpenedImages::default();
        // A path that cannot be canonicalized (does not exist yet) is remembered as is
        let first = dir.join("first.png");
        opened.remember(&first);
        opened.remember(&first);
        assert_eq!(opened.snapshot(), vec![first.clone()]);

        for i in 0..OPENED_IMAGES_LIMIT {
            opened.remember(&dir.join(format!("f{}.png", i)));
        }
        let snapshot = opened.snapshot();
        assert_eq!(snapshot.len(), OPENED_IMAGES_LIMIT);
        assert!(
            !snapshot.contains(&first),
            "entries over the limit drop off from the oldest"
        );
        assert!(snapshot.contains(&dir.join(format!("f{}.png", OPENED_IMAGES_LIMIT - 1))));
    }
}

/// Tests for the Windows-only implementation (in place of Unix's mode / O_NOFOLLOW). Run on the Windows CI
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    /// Temporary directory for tests. Removed on Drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let base = std::env::temp_dir().join(format!(
                "flashcap-test-{}-{}-{tag}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            create_private_dir(&base).expect("failed to create test dir");
            Self(base)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn write_creates_and_overwrites_regular_files() {
        let tmp = TempDir::new("overwrite");
        let path = tmp.0.join("shot.png");
        write_without_following_symlinks(&path, b"first").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        write_without_following_symlinks(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
    }

    #[test]
    fn write_refuses_to_follow_a_symlink() {
        let tmp = TempDir::new("nofollow");
        let victim = tmp.0.join("victim.txt");
        std::fs::write(&victim, b"original").unwrap();
        let link = tmp.0.join("link.png");
        // Creating a symlink needs privileges (administrator or developer mode). In an environment
        // where it cannot be created, an attacker cannot create one either, so there is nothing to check
        if std::os::windows::fs::symlink_file(&victim, &link).is_err() {
            eprintln!("skipped: this account cannot create symbolic links");
            return;
        }

        assert!(write_without_following_symlinks(&link, b"attacker").is_err());
        assert_eq!(std::fs::read(&victim).unwrap(), b"original");
    }

    #[test]
    fn the_working_directory_can_be_prepared() {
        let dir = ensure_private_flashcap_dir().expect("failed to prepare the working directory");
        assert!(dir.is_dir());
        assert_eq!(dir, flashcap_temp_dir());
    }

    #[test]
    fn reserved_workdir_is_removed_on_drop() {
        let tmp = TempDir::new("workdir");
        let work = reserve_private_workdir(&tmp.0, "heic", "converted.png")
            .expect("failed to reserve workdir");
        let dir = work.path.parent().unwrap().to_path_buf();
        assert!(dir.is_dir());
        assert!(!work.path.exists(), "the output file is not created yet");

        let other = reserve_private_workdir(&tmp.0, "heic", "converted.png")
            .expect("failed to reserve second workdir");
        assert_ne!(work.path, other.path);

        drop(work);
        assert!(!dir.exists(), "not removed on drop");
    }

    #[test]
    fn the_os_screenshot_directory_is_an_absolute_path() {
        assert!(Path::new(&get_os_screenshot_dir()).is_absolute());
    }

    #[test]
    fn heic_is_refused_instead_of_being_written_as_png() {
        // Do not create a file whose extension and contents disagree (it is an overwrite, so the original
        // could not be recovered)
        let err = encode_for_target_format(Path::new("C:\\photo.heic"), Vec::new()).unwrap_err();
        assert!(err.contains("only supported on macOS"), "{}", err);
    }
}

/// Whether the ACL of the app's own commands (`APP_COMMANDS` in build.rs) matches `generate_handler!`.
/// It is an OS-independent string comparison, so it runs on any of macOS / Windows / Linux.
#[cfg(test)]
mod app_command_acl_tests {
    use std::collections::BTreeSet;

    const LIB_RS: &str = include_str!("lib.rs");
    const BUILD_RS: &str = include_str!("../build.rs");

    /// Command names listed in `generate_handler![...]` (function names without the module path)
    fn registered_commands() -> BTreeSet<String> {
        // Build the marker in pieces so that it does not match this test's own string
        let marker = concat!("generate_handler", "![");
        let start = LIB_RS
            .find(marker)
            .expect("generate_handler! not found in lib.rs")
            + marker.len();
        let end = start
            + LIB_RS[start..]
                .find(']')
                .expect("unterminated generate_handler!");
        LIB_RS[start..end]
            .split(',')
            .map(|path| path.trim())
            .filter(|path| !path.is_empty())
            .map(|path| path.rsplit("::").next().unwrap().to_string())
            .collect()
    }

    /// Command names listed in `APP_COMMANDS` in build.rs
    fn manifest_commands() -> BTreeSet<String> {
        let marker = "const APP_COMMANDS: &[&str] = &[";
        let start = BUILD_RS
            .find(marker)
            .expect("APP_COMMANDS not found in build.rs")
            + marker.len();
        let end = start
            + BUILD_RS[start..]
                .find("];")
                .expect("unterminated APP_COMMANDS");
        BUILD_RS[start..end]
            .split(',')
            .map(|item| item.trim().trim_matches('"').to_string())
            .filter(|name| !name.is_empty())
            .collect()
    }

    #[test]
    fn every_registered_command_has_an_acl_entry() {
        let registered = registered_commands();
        let manifest = manifest_commands();
        // Prevent both from being empty and matching because reading broke (checked with the first and
        // last elements)
        for name in ["config_get_all", "capture_region_finish"] {
            assert!(
                registered.contains(name),
                "{name} cannot be read from generate_handler!: {registered:?}"
            );
        }
        // A command not in build.rs cannot be called from any window (the ACL refuses it).
        // Conversely, one only in build.rs is a leftover that only creates a permission for a nonexistent command
        assert_eq!(
            registered, manifest,
            "APP_COMMANDS in build.rs and generate_handler! in lib.rs do not match"
        );
    }

    /// Build "window label → the app's own commands it allows" from the capability JSON.
    /// A pattern like `region-selector-*` is represented by an example label with `*` replaced by `0`
    fn expected_access() -> Vec<(String, BTreeSet<String>)> {
        let capabilities = [
            include_str!("../capabilities/default.json"),
            include_str!("../capabilities/preferences.json"),
            include_str!("../capabilities/licenses.json"),
            include_str!("../capabilities/about.json"),
            include_str!("../capabilities/region-selector.json"),
            include_str!("../capabilities/capture-region.json"),
            include_str!("../capabilities/pin.json"),
        ];
        let mut access = Vec::new();
        for json in capabilities {
            let capability: serde_json::Value = serde_json::from_str(json).unwrap();
            let allowed: BTreeSet<String> = capability["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|p| p.as_str())
                .filter_map(|p| p.strip_prefix("allow-"))
                .map(|p| p.replace('-', "_"))
                .collect();
            for window in capability["windows"].as_array().unwrap() {
                access.push((window.as_str().unwrap().replace('*', "0"), allowed.clone()));
            }
        }
        access
    }

    /// With the ACL actually built (the RuntimeAuthority that generate_context! embeds), check that
    /// whether each command can be called from each window is as the capabilities say.
    /// If build.rs's manifest is not in effect, the app's own commands are not in the ACL
    /// (= at runtime they pass from every window without checking the ACL), and everything is None here and fails
    #[test]
    fn built_acl_limits_app_commands_per_window() {
        // test = true: in macOS dev builds generate_context! embeds Info.plist as a symbol
        // (_EMBED_INFO_PLIST), which duplicates run()'s and fails at link time.
        // Setting test omits only that embedding (ACL generation does not change)
        let mut context: tauri::Context = tauri::generate_context!(test = true);
        let authority = context.runtime_authority_mut();
        let origin = tauri::ipc::Origin::Local;
        let allowed = |command: &str, label: &str| {
            authority
                .resolve_access(command, label, label, &origin)
                .is_some()
        };

        // Write representative cases directly (so the check does not come up empty if reading the JSON breaks)
        assert!(allowed("run_shell_command", "main"));
        assert!(allowed("config_set", "preferences"));
        assert!(allowed("start_video_recording", "region-selector-0"));
        assert!(allowed("capture_region_finish", "capture-region-0"));
        assert!(allowed("third_party_notices", "licenses"));
        assert!(allowed("about_info", "about"));
        assert!(allowed("about_info", "preferences"));
        // Running shells is main window only. Rewriting settings is main and Preferences only
        for window in [
            "preferences",
            "region-selector-0",
            "capture-region-0",
            "licenses",
            "about",
        ] {
            assert!(
                !allowed("run_shell_command", window),
                "run_shell_command can be called from {window}"
            );
        }
        for window in ["region-selector-0", "capture-region-0", "licenses", "about"] {
            assert!(
                !allowed("config_set", window),
                "config_set can be called from {window}"
            );
        }

        let access = expected_access();
        assert_eq!(access.len(), 7, "{access:?}");
        let commands = manifest_commands();
        for (label, expected) in &access {
            for command in &commands {
                assert_eq!(
                    allowed(command, label),
                    expected.contains(command),
                    "whether {command} can be called from {label} differs from the capability"
                );
            }
        }
        // Nothing can be called from a window that is in no capability
        for command in &commands {
            assert!(
                !allowed(command, "unknown-window"),
                "{command} can be called from an unknown window"
            );
        }
    }
}
