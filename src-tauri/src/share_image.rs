//! Downscales only the images that go out for sharing (Copy image / drag / auto-copy after
//! capture) from Retina 2x to 1x (CYBERNEURA-DEV-1211). Saved files and sidebar images stay at
//! full size.
//!
//! The setting is `share_scale_down` (bool, default false). The pure detection and downscaling
//! parts are in `share_scale.rs`.
//! The downscaled PNG is written to `$TMPDIR/flashcap/share/<original name>.png` (the file handed
//! over by drag), and the share directory is cleaned at startup (the same policy as deleting old
//! recordings in `video.rs`).

use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use tauri::Manager;

use crate::share_scale::{
    annotation_scale, maybe_scale_down, png_density_scale, should_scale_down, ScreenInfo,
};

/// The config file key. Written by the "Share at 1x" toggle in Preferences
pub(crate) const SHARE_SCALE_DOWN_KEY: &str = "share_scale_down";

pub(crate) fn is_enabled() -> bool {
    crate::config::get(SHARE_SCALE_DOWN_KEY)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// Uses the monitor the main window is on (or the primary monitor if none) as the captured
/// monitor (the monitor at capture time is not recorded; the window is normally on the same
/// monitor until just before the capture)
pub(crate) fn screen_info(app: &tauri::AppHandle) -> Option<ScreenInfo> {
    let monitor = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())?;
    let scale = monitor.scale_factor();
    let size = monitor.size();
    Some(ScreenInfo {
        logical_w: (size.width as f64 / scale).round() as u32,
        logical_h: (size.height as f64 / scale).round() as u32,
        scale_factor: scale,
    })
}

/// The scale of annotations drawn on a captured image (CYBERNEURA-DEV-1237). Prefers the
/// resolution recorded in the PNG (written by macOS screencapture), otherwise decides by the
/// scale factor of the same monitor as `screen_info`.
/// **The PNG is checked first because the captured monitor and the monitor the window is on are
/// not necessarily the same** (a MacBook + a 1x external monitor, etc.)
pub(crate) fn capture_annotation_scale(app: &tauri::AppHandle, path: &str) -> u32 {
    let density = std::fs::read(path)
        .ok()
        .and_then(|png| png_density_scale(&png));
    annotation_scale(density, screen_info(app).map(|s| s.scale_factor))
}

/// Returns the monitor info only when downscaling is enabled (used by auto-copy outside the
/// capture thread)
pub(crate) fn screen_info_if_enabled(app: &tauri::AppHandle) -> Option<ScreenInfo> {
    if is_enabled() {
        screen_info(app)
    } else {
        None
    }
}

/// Where downscaled PNGs go ($TMPDIR/flashcap/share). Private to the user (0700), like the
/// working directory
fn share_dir() -> Result<PathBuf, String> {
    let dir = crate::ensure_private_flashcap_dir()
        .map_err(|e| format!("Failed to prepare the working directory: {}", e))?
        .join("share");
    crate::create_private_dir(&dir)
        .map_err(|e| format!("Failed to prepare the share directory: {}", e))?;
    Ok(dir)
}

/// Deletes the previous run's downscaled images at startup (best-effort). They are not needed
/// once handed over for sharing, so they are not kept.
///
/// **Before cleaning, go through the same `ensure_private_flashcap_dir()` as the writer
/// (`share_dir`).** Checking only the final `share` with symlink_metadata cannot guard against
/// the parent `$TMPDIR/flashcap` or the temp directory itself having been replaced by someone
/// else (in a run without TMPDIR that falls back to `/tmp`, another user could make
/// `/tmp/flashcap` a symlink and get us to delete the files directly inside a `share` somewhere
/// else). The writer refuses this state and stops, so cleanup does nothing under the same
/// conditions
pub(crate) fn cleanup_share_dir() {
    cleanup_share_dir_with(crate::ensure_private_flashcap_dir);
}

/// The body of `cleanup_share_dir`. Preparing (checking) the working directory is pluggable
/// (so tests can use something other than `ensure_private_flashcap_dir`, which looks at
/// `std::env::temp_dir()` and so does not let tests set up different ancestor permissions). If
/// preparing fails, nothing is deleted
pub(crate) fn cleanup_share_dir_with(prepare: impl FnOnce() -> std::io::Result<PathBuf>) {
    let Ok(base) = prepare() else {
        return;
    };
    remove_regular_files_in(&base.join("share"));
}

/// Deletes the regular files directly inside `dir`. **Symlinks are not followed**: if `dir`
/// itself is a symlink (pointing somewhere else), its contents are not listed, and of the entries
/// inside, only those that `symlink_metadata` reports as regular files are deleted (link targets
/// are not deleted)
fn remove_regular_files_in(dir: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_regular = std::fs::symlink_metadata(&path)
            .map(|m| m.file_type().is_file())
            .unwrap_or(false);
        if is_regular {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// The result of `make_share_image`. `data` (base64 PNG) is set only when downscaled (the
/// frontend puts it on the clipboard, so it does not have to read the file again). If not
/// downscaled, the path is the original one
#[derive(serde::Serialize)]
pub struct ShareImage {
    pub path: String,
    pub data: Option<String>,
}

/// Prepares the image to share. Only when the setting is ON, the image came from a capture
/// (`captured`), and it is larger than the logical size on a Retina monitor, writes a PNG
/// downscaled to 1/2 into the share directory and returns its path.
/// Otherwise returns the original path as is. The original file is never touched.
/// The source to downscale is `data_base64` (the PNG being shared right now, passed by Copy image)
/// if present, otherwise the file at `path` (drag: the file itself is handed over, so its content
/// has already been written back). Re-reading the file for copy would downscale a stale file with
/// old annotations after an undo (when the annotations are gone and the write-back was skipped).
/// Loading, downscaling, encoding and writing the image are moved to `spawn_blocking` (a Retina
/// full screen is tens of MB, and doing it on the main thread freezes the UI on every copy / drag)
#[tauri::command]
pub async fn make_share_image(
    app: tauri::AppHandle,
    path: String,
    captured: bool,
    data_base64: Option<String>,
) -> Result<ShareImage, String> {
    let original = ShareImage {
        path: path.clone(),
        data: None,
    };
    if !captured || !is_enabled() {
        return Ok(original);
    }
    // Only the monitor info is taken here (on the command's thread)
    let Some(screen) = screen_info(&app) else {
        return Ok(original);
    };
    tauri::async_runtime::spawn_blocking(move || {
        build_share_image(&path, data_base64.as_deref(), screen)
    })
    .await
    .map_err(|e| format!("Failed to prepare the share image: {}", e))?
}

/// The heavy part of `make_share_image` (runs on a blocking thread)
fn build_share_image(
    path: &str,
    data_base64: Option<&str>,
    screen: ScreenInfo,
) -> Result<ShareImage, String> {
    let original = ShareImage {
        path: path.to_string(),
        data: None,
    };
    let source = Path::new(path);
    let img = match data_base64 {
        Some(data) => {
            let bytes = STANDARD
                .decode(data)
                .map_err(|e| format!("Failed to decode the image: {}", e))?;
            image::load_from_memory(&bytes)
                .map_err(|e| format!("Failed to read the image: {}", e))?
        }
        None => image::open(source).map_err(|e| format!("Failed to read the image: {}", e))?,
    };
    if !should_scale_down(
        img.width(),
        img.height(),
        screen.logical_w,
        screen.logical_h,
        screen.scale_factor,
    ) {
        return Ok(original);
    }
    let small = maybe_scale_down(img, Some(screen));
    let mut png = Vec::new();
    small
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode the image: {}", e))?;
    // The content is always PNG, so use the .png extension even if the original is JPEG etc.
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Invalid image path".to_string())?;
    let out = share_dir()?.join(format!("{stem}.png"));
    // The name is predictable, so do not follow symlinks (the same as save_pasted_image)
    crate::write_without_following_symlinks(&out, &png)
        .map_err(|e| format!("Failed to write the share image: {}", e))?;
    Ok(ShareImage {
        path: out.to_string_lossy().to_string(),
        data: Some(STANDARD.encode(&png)),
    })
}
