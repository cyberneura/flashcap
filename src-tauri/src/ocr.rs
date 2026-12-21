use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use std::process::Stdio;
#[cfg(target_os = "macos")]
use tauri::Manager;

/// OCR relies on macOS's Vision Framework (called through a Swift script), which other OSes do not have
#[cfg(not(target_os = "macos"))]
const OCR_UNSUPPORTED: &str = "Text recognition (OCR) is only available on macOS";

/// Shows a notification in the macOS Notification Center
#[cfg(target_os = "macos")]
pub(crate) fn notify(title: &str, body: &str) {
    let _ = std::process::Command::new("osascript")
        .args([
            "-e",
            &format!(
                "display notification \"{}\" with title \"{}\"",
                body.replace('\\', "\\\\").replace('"', "\\\""),
                title.replace('\\', "\\\\").replace('"', "\\\""),
            ),
        ])
        .output();
}

/// osascript is the only notification mechanism, so nothing is shown outside macOS
/// (showing it in the Windows notification center needs tauri-plugin-notification and app registration)
#[cfg(not(target_os = "macos"))]
pub(crate) fn notify(_title: &str, _body: &str) {}

/// Copies text to the clipboard (pbcopy)
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn copy_to_clipboard(text: &str) -> Result<(), String> {
    use std::io::Write;
    let mut child = std::process::Command::new("pbcopy")
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn pbcopy: {}", e))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| format!("Failed to write to pbcopy: {}", e))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("pbcopy failed to wait: {}", e))?;
    if !status.success() {
        return Err(format!("pbcopy exited with non-zero status: {:?}", status));
    }
    Ok(())
}

/// Tauri command that shows a notification in the macOS Notification Center
#[tauri::command]
pub fn show_notification(title: String, body: String) {
    notify(&title, &body);
}

#[derive(Debug, Deserialize)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct OcrRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Gets the Swift script path (directly under resources/ in development, the bundled resource in builds)
#[cfg(target_os = "macos")]
fn get_ocr_script_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    // Get it from Tauri's resource directory
    let resource_path = app
        .path()
        .resource_dir()
        .map_err(|e| format!("Failed to get resource dir: {}", e))?
        .join("resources")
        .join("ocr.swift");

    if resource_path.exists() {
        return Ok(resource_path);
    }

    // Fallback during development: src-tauri/resources/ocr.swift
    let dev_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("ocr.swift");

    if dev_path.exists() {
        return Ok(dev_path);
    }

    Err(format!(
        "ocr.swift not found at {:?} or {:?}",
        resource_path, dev_path
    ))
}

/// Runs OCR and returns the recognized text
#[cfg(target_os = "macos")]
async fn recognize_text(
    app: &tauri::AppHandle,
    png_data: &[u8],
    region: Option<OcrRegion>,
    img_width: u32,
    img_height: u32,
) -> Result<String, String> {
    let script_path = get_ocr_script_path(app)?;
    let base64_input = STANDARD.encode(png_data);

    let mut args = vec![script_path.to_string_lossy().to_string()];
    args.extend(["--size".to_string(), format!("{},{}", img_width, img_height)]);

    if let Some(ref r) = region {
        args.extend([
            "--region".to_string(),
            format!("{},{},{},{}", r.x, r.y, r.width, r.height),
        ]);
    }

    let mut child = tokio::process::Command::new("/usr/bin/swift")
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn swift: {}", e))?;

    // Write the base64 data to stdin
    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin
            .write_all(base64_input.as_bytes())
            .await
            .map_err(|e| format!("Failed to write to stdin: {}", e))?;
        stdin
            .write_all(b"\n")
            .await
            .map_err(|e| format!("Failed to write newline: {}", e))?;
        drop(stdin);
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Failed to wait for swift process: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("OCR failed: {}", stderr));
    }

    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok(text)
}

#[cfg(not(target_os = "macos"))]
async fn recognize_text(
    _app: &tauri::AppHandle,
    _png_data: &[u8],
    _region: Option<OcrRegion>,
    _img_width: u32,
    _img_height: u32,
) -> Result<String, String> {
    Err(OCR_UNSUPPORTED.to_string())
}

/// Runs OCR and returns the recognized lines and boxes (`ocr.swift --json`). Always the whole image
#[cfg(target_os = "macos")]
async fn recognize_boxes(
    app: &tauri::AppHandle,
    png_data: &[u8],
    img_width: u32,
    img_height: u32,
) -> Result<Vec<crate::ocr_lines::OcrLine>, String> {
    let script_path = get_ocr_script_path(app)?;
    let base64_input = STANDARD.encode(png_data);
    let args = vec![
        script_path.to_string_lossy().to_string(),
        "--size".to_string(),
        format!("{},{}", img_width, img_height),
        "--json".to_string(),
    ];

    let mut child = tokio::process::Command::new("/usr/bin/swift")
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn swift: {}", e))?;

    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin
            .write_all(base64_input.as_bytes())
            .await
            .map_err(|e| format!("Failed to write to stdin: {}", e))?;
        stdin
            .write_all(b"\n")
            .await
            .map_err(|e| format!("Failed to write newline: {}", e))?;
        drop(stdin);
    }

    let output = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Failed to wait for swift process: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("OCR failed: {}", stderr));
    }

    crate::ocr_lines::parse_ocr_lines(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(not(target_os = "macos"))]
async fn recognize_boxes(
    _app: &tauri::AppHandle,
    _png_data: &[u8],
    _img_width: u32,
    _img_height: u32,
) -> Result<Vec<crate::ocr_lines::OcrLine>, String> {
    Err(OCR_UNSUPPORTED.to_string())
}

/// Returns the text and box (image pixels, top-left origin) of each recognized line in the image
/// being shown. Used by "Redact sensitive text" (the frontend's `sensitiveText.ts` detects emails /
/// IPs / tokens etc. and places masks). Recognition always covers the whole image (CYBERNEURA-DEV-1210)
#[tauri::command]
pub async fn ocr_image_boxes(
    app: tauri::AppHandle,
    data_base64: String,
) -> Result<Vec<crate::ocr_lines::OcrLine>, String> {
    let png_data = STANDARD
        .decode(&data_base64)
        .map_err(|e| format!("Failed to decode base64: {}", e))?;

    let img =
        image::load_from_memory(&png_data).map_err(|e| format!("Failed to decode image: {}", e))?;

    recognize_boxes(&app, &png_data, img.width(), img.height()).await
}

/// Extracts text with OCR from the image being shown
#[tauri::command]
pub async fn ocr_image(
    app: tauri::AppHandle,
    data_base64: String,
    region: Option<OcrRegion>,
) -> Result<String, String> {
    let png_data = STANDARD
        .decode(&data_base64)
        .map_err(|e| format!("Failed to decode base64: {}", e))?;

    let img = image::load_from_memory(&png_data)
        .map_err(|e| format!("Failed to decode image: {}", e))?;

    recognize_text(&app, &png_data, region, img.width(), img.height()).await
}

/// Exclusively creates the working directory for one OCR run and returns it with the output path inside
///
/// **Never capture to a predictable path.** It used to be fixed at /tmp/flashcap-ocr-<pid>.png, and
/// /tmp is shared by all users, so a symlink of the same name planted in advance redirected
/// screencapture's output to the link target (overwriting an arbitrary file), and conversely, if
/// pointed at a file someone wanted read, its contents were OCRed and put on the clipboard.
///
/// What actually blocks attacks from other users is ensure_private_flashcap_dir(): once the parent is
/// confirmed to be 0700 and owned by us, there is no room to plant a link there
/// (even when there is no TMPDIR and it falls back to /tmp, that directory itself is locked down first).
///
/// For how the name is reserved and the cleanup (drop), see crate::create_private_workdir.
#[cfg(target_os = "macos")]
fn create_ocr_workdir() -> Result<crate::PrivateWorkdir, String> {
    crate::create_private_workdir("ocr", "capture.png")
}

/// Shared flow of screencapture -i → temp file → OCR
#[cfg(target_os = "macos")]
async fn screencapture_and_ocr(app: &tauri::AppHandle) -> Result<String, String> {
    // The temp directory exists only while `work` is alive. Wherever we exit after this
    // (including cancel), drop deletes it along with the capture, so no explicit cleanup is written
    let work = create_ocr_workdir()?;
    // Captures / recordings from the menu bar are refused from region selection until text
    // recognition finishes (menu_bar.rs). Recognition counts too: the caller (the toolbar's
    // ocrCaptureRegion() / the menu's OCR) brings the main window back afterwards, so it would show
    // up in a capture or region selection started in the meantime
    let _capturing = crate::CaptureInProgress::start();
    // Pinned images are hidden only while selecting (not during the OCR afterwards) (CYBERNEURA-DEV-1483)
    let pins_hidden = crate::pin::PinsHidden::start(app);
    pins_hidden.settle().await;

    let status = tokio::process::Command::new("screencapture")
        .arg("-i")
        .arg(&work.path)
        // If this Future is dropped by a cancel and screencapture is left alive, it keeps trying to
        // write into the deleted directory. Kill it along with the Future
        .kill_on_drop(true)
        .status()
        .await
        .map_err(|e| format!("Failed to run screencapture: {}", e))?;
    drop(pins_hidden);

    if !status.success() {
        return Err("Screenshot was cancelled".to_string());
    }

    let png_data =
        std::fs::read(&work.path).map_err(|e| format!("Failed to read screenshot: {}", e))?;
    // From here on the bytes in memory are enough. Do not leave the screen contents on disk during
    // the OCR (which takes several seconds)
    drop(work);

    let img = image::load_from_memory(&png_data)
        .map_err(|e| format!("Failed to decode image: {}", e))?;

    recognize_text(app, &png_data, None, img.width(), img.height()).await
}

/// No screencapture, so no capture either (OCR after capturing is not possible)
#[cfg(not(target_os = "macos"))]
async fn screencapture_and_ocr(_app: &tauri::AppHandle) -> Result<String, String> {
    Err(OCR_UNSUPPORTED.to_string())
}

/// New capture with screencapture -i → OCR → returns only the text
#[tauri::command]
pub async fn ocr_capture_region(app: tauri::AppHandle) -> Result<String, String> {
    screencapture_and_ocr(&app).await
}

/// Headless mode: screencapture → OCR → clipboard → notification (→ exit)
pub async fn run_headless_ocr(app: &tauri::AppHandle, exit_after: bool) {
    match screencapture_and_ocr(app).await {
        Ok(text) if !text.is_empty() => {
            let char_count = text.chars().count();
            match copy_to_clipboard(&text) {
                Ok(_) => {
                    notify("Flashcap", &format!("Copied {} characters", char_count));
                }
                Err(e) => {
                    notify("Flashcap", &format!("Failed to copy: {}", e));
                }
            }
        }
        Ok(_) => {
            notify("Flashcap", "No text recognized");
        }
        Err(e) if e != "Screenshot was cancelled" => {
            notify("Flashcap", &format!("OCR failed: {}", e));
        }
        _ => {}
    }
    if exit_after {
        std::process::exit(0);
    }
}
