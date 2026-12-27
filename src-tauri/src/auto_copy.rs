//! Auto-copy when taking a screenshot (CYBERNEURA-DEV-761)
//!
//! "Don't copy / Copy path / Copy image" is chosen with the main window's toolbar button
//! (`src/lib/Toolbar.svelte`). The frontend writes the chosen value to `auto_copy_on_capture` in
//! the config file (`config.rs`), and this module only reads it on each capture.
//!
//! Auto-copy only applies to "captures" (take_screenshot_interactive / take_screenshot_timer).
//! Paste, opening a file, OCR and video are not captures, so they do not copy.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use tauri::image::Image;
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::ScreenshotResult;

/// Config file key. The value is the string from AutoCopyMode::as_setting().
/// Keep it in sync with the frontend (AUTO_COPY_KEY in `src/routes/+page.svelte`)
const STORE_KEY: &str = "auto_copy_on_capture";

/// Config file key of "Add a border to new images" (`IMAGE_BORDER_ALWAYS_KEY` in `src/lib/imageBorder.ts`)
const BORDER_ALWAYS_KEY: &str = "image_border_always";

/// Whether new captures get a border (CYBERNEURA-DEV-1662). Read once per capture and handed to the page in the
/// result, so that this module and the page agree on who copies
pub(crate) fn adds_border() -> bool {
    crate::config::get(BORDER_ALWAYS_KEY).and_then(|v| v.as_bool()) == Some(true)
}

/// Sequence number of the latest capture
///
/// Copies run on a separate thread per capture, so they do not finish in capture order (decoding
/// is slower for larger images). Check against this right before writing, and discard copies
/// overtaken by a later capture
static LATEST_CAPTURE: AtomicU64 = AtomicU64::new(0);

/// Serializes the "is this the latest capture" check together with the clipboard write
///
/// The check alone is not enough. If an earlier capture that passed the check writes slowly, a
/// later capture may finish its check and write in the meantime, and the earlier capture ends up
/// overwriting the clipboard last. Decoding happens outside this lock, so the wait is only for
/// the write
static CLIPBOARD_WRITE: Mutex<()> = Mutex::new(());

/// What to put on the clipboard after a capture
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutoCopyMode {
    None,
    Path,
    Image,
}

// The frontend writes the value, so converting to a string is only used to cross-check with the frontend (tests)
impl AutoCopyMode {
    #[cfg(test)]
    const ALL: [AutoCopyMode; 3] = [AutoCopyMode::None, AutoCopyMode::Path, AutoCopyMode::Image];

    #[cfg(test)]
    fn as_setting(self) -> &'static str {
        match self {
            AutoCopyMode::None => "none",
            AutoCopyMode::Path => "path",
            AutoCopyMode::Image => "image",
        }
    }

    /// Reads the saved value. **Unset or unknown values fall back to None (do not copy).**
    /// So that captures by people who used the app before this feature do not silently start
    /// overwriting the clipboard
    fn from_setting(value: Option<&str>) -> Self {
        match value {
            Some("path") => AutoCopyMode::Path,
            Some("image") => AutoCopyMode::Image,
            _ => AutoCopyMode::None,
        }
    }
}

fn current_mode() -> AutoCopyMode {
    let value = crate::config::get(STORE_KEY)
        .and_then(|v| v.as_str().map(String::from));
    AutoCopyMode::from_setting(value.as_deref())
}

/// Puts the finished capture on the clipboard according to the setting, and notifies
///
/// **Does not hold up returning the capture result.** The notification's osascript takes hundreds
/// of ms to launch, and copying the image expands the PNG into RGBA (tens of MB for a full Retina
/// screen). Waiting inside the capture command would delay the window appearing after the capture
/// by that much.
pub(crate) fn copy_after_capture(app: &tauri::AppHandle, result: &ScreenshotResult) {
    // Advance the number even for captures with copying off, so that an earlier capture's copy
    // finishing later does not rewrite the clipboard right after a later capture
    let generation = next_capture_generation();
    let mode = current_mode();
    if mode == AutoCopyMode::None {
        return;
    }
    // The file and the image do not have the border yet. The page copies once they do (`finishBorderedImage`)
    if result.add_border {
        return;
    }

    let app = app.clone();
    let file_path = result.file_path.clone();
    // Do not duplicate several MB of base64 unless copying the image
    let data = (mode == AutoCopyMode::Image).then(|| result.data.clone());
    // If share scale-down (share_scale_down) is on, note the monitor info (taken outside the thread).
    // Same decision as copy / drag: only 2x Retina captures are scaled down to 1x before copying
    let screen = (mode == AutoCopyMode::Image)
        .then(|| crate::share_image::screen_info_if_enabled(&app))
        .flatten();

    tauri::async_runtime::spawn_blocking(move || {
        let image = match data.as_deref().map(|d| decode_image(d, screen)).transpose() {
            Ok(image) => image,
            Err(e) => {
                crate::ocr::notify("Flashcap", &e);
                return;
            }
        };

        // It guards no data, so it is fine to continue even if another thread panicked while writing
        let guard = CLIPBOARD_WRITE.lock().unwrap_or_else(|e| e.into_inner());
        let outcome = if !is_latest_capture(generation) {
            Ok(None)
        } else if let Some(image) = image {
            app.clipboard()
                .write_image(&image)
                .map(|_| Some("Copied the image to the clipboard"))
                .map_err(|e| format!("Failed to copy the image: {}", e))
        } else {
            app.clipboard()
                .write_text(file_path)
                .map(|_| Some("Copied the image path to the clipboard"))
                .map_err(|e| format!("Failed to copy the image path: {}", e))
        };
        // Do not make the next capture's write wait through the notification (launching osascript)
        drop(guard);

        match outcome {
            Ok(Some(message)) => crate::ocr::notify("Flashcap", message),
            // Overtaken by a later capture. The clipboard gets the later capture's content
            Ok(None) => {}
            Err(e) => crate::ocr::notify("Flashcap", &e),
        }
    });
}

/// Advances the per-capture sequence number by one and returns this capture's number
fn next_capture_generation() -> u64 {
    LATEST_CAPTURE.fetch_add(1, Ordering::SeqCst) + 1
}

fn is_latest_capture(generation: u64) -> bool {
    LATEST_CAPTURE.load(Ordering::SeqCst) == generation
}

/// Turns a base64 PNG into an image for the clipboard. If `screen` is given (scaling down is on),
/// halves it when the capture qualifies. Otherwise passes the PNG through as before
fn decode_image(
    data_base64: &str,
    screen: Option<crate::share_scale::ScreenInfo>,
) -> Result<Image<'static>, String> {
    let png = STANDARD
        .decode(data_base64)
        .map_err(|e| format!("Failed to copy the image: {}", e))?;
    let Some(screen) = screen else {
        return Image::from_bytes(&png).map_err(|e| format!("Failed to copy the image: {}", e));
    };
    let decoded =
        image::load_from_memory(&png).map_err(|e| format!("Failed to copy the image: {}", e))?;
    let rgba = crate::share_scale::maybe_scale_down(decoded, Some(screen)).into_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(Image::new_owned(rgba.into_raw(), width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        for mode in AutoCopyMode::ALL {
            assert_eq!(AutoCopyMode::from_setting(Some(mode.as_setting())), mode);
        }
    }

    #[test]
    fn an_overtaken_capture_is_no_longer_the_latest() {
        let first = next_capture_generation();
        assert!(is_latest_capture(first));
        let second = next_capture_generation();
        assert!(!is_latest_capture(first), "discard the earlier copy");
        assert!(is_latest_capture(second));
    }

    #[test]
    fn missing_or_unknown_settings_do_not_copy() {
        // Captures by existing users must not suddenly start overwriting the clipboard
        assert_eq!(AutoCopyMode::from_setting(None), AutoCopyMode::None);
        assert_eq!(
            AutoCopyMode::from_setting(Some("clipboard")),
            AutoCopyMode::None
        );
        assert_eq!(AutoCopyMode::from_setting(Some("")), AutoCopyMode::None);
    }
}
