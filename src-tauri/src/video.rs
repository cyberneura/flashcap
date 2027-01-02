use chrono::Local;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

#[derive(Debug, Serialize)]
pub struct VideoResult {
    /// Absolute path of the raw recorded .mov (inside the temp directory)
    pub file_path: String,
}

/// Tauri managed state that holds the recording process in progress
#[derive(Default)]
pub struct RecordingState(pub Mutex<Option<Recording>>);

pub struct Recording {
    /// The background screencapture process
    pub child: std::process::Child,
    /// Output destination (the raw .mov in temp)
    pub path: String,
}

/// Returns the working directory for raw recordings ($TEMP/flashcap), after making it
/// owner-only
/// It is inside the asset protocol scope ($TEMP/**), so it can be previewed
///
/// Creation failures used to be swallowed, but this call now also guarantees "the raw recording
/// is put where other users cannot read it", so if it fails, recording does not start.
fn video_temp_dir() -> Result<PathBuf, String> {
    crate::ensure_private_flashcap_dir()
        .map_err(|e| format!("Failed to prepare the working directory: {}", e))
}

/// Deletes past raw recordings (rec-*.mov) (best-effort)
/// Only the export results are kept, so raw data is not accumulated.
/// keep is not deleted (this recording's file). Call this after a successful recording so as
/// not to delete the file being previewed
fn cleanup_old_recordings(dir: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path == keep {
            continue;
        }
        if is_recording_file(&path) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Whether the name is the one start_video_recording gives. Other working files are in the same directory
fn is_recording_file(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()) == Some("mov")
        && path
            .file_name()
            .and_then(|s| s.to_str())
            .map_or(false, |n| n.starts_with("rec-"))
}

/// Looks for an executable installed on the system
/// When launched from the GUI the PATH is minimal (/usr/bin:/bin etc.), so the usual
/// Homebrew / MacPorts paths are searched directly first
fn find_binary(name: &str) -> Option<String> {
    let candidates = [
        format!("/opt/homebrew/bin/{}", name),
        format!("/usr/local/bin/{}", name),
        format!("/opt/local/bin/{}", name),
    ];
    for c in candidates.iter() {
        if Path::new(c).is_file() {
            return Some(c.clone());
        }
    }
    // Fallback: search the PATH with which
    if let Ok(out) = std::process::Command::new("/usr/bin/which").arg(name).output() {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() && Path::new(&p).is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn find_ffmpeg() -> Option<String> {
    find_binary("ffmpeg")
}

/// For enabling / disabling the export UI: whether a system ffmpeg is available
#[tauri::command]
pub fn check_ffmpeg_available() -> bool {
    find_ffmpeg().is_some()
}

/// true while a stopped recording is being exported (waiting for screencapture to finalize)
///
/// stop_video_recording takes the recording out of RecordingState before waiting, so looking
/// only at RecordingState mistakes exporting for "not recording".
/// The frontend keeps isRecording / isStopping set during this time as well
static FINALIZING: AtomicBool = AtomicBool::new(false);

/// Sets FINALIZING only for the duration of the scope (always cleared, even on an error exit)
struct FinalizingGuard;

impl FinalizingGuard {
    fn start() -> Self {
        FINALIZING.store(true, Ordering::SeqCst);
        FinalizingGuard
    }
}

impl Drop for FinalizingGuard {
    fn drop(&mut self) {
        FINALIZING.store(false, Ordering::SeqCst);
    }
}

/// Whether recording, or exporting a stopped recording
/// (false during region selection, since nothing is being recorded yet)
pub fn is_recording(app: &tauri::AppHandle) -> bool {
    let state = app.state::<RecordingState>();
    let guard = state.0.lock();
    // **Read FINALIZING after taking the lock.** The stopping side sets FINALIZING inside the lock
    // before taking the recording out. Reading it first can go "read false → wait for the lock →
    // see the None left after the take", mistaking exporting for not recording
    let has_recording = guard.as_ref().map(|g| g.is_some()).unwrap_or(false);
    has_recording || FINALIZING.load(Ordering::SeqCst)
}

/// Sends SIGINT to the given PID. screencapture -v finalizes the recording and exits on SIGINT
fn send_sigint(pid: u32) {
    let _ = std::process::Command::new("/bin/kill")
        .args(["-INT", &pid.to_string()])
        .status();
}

/// Stops the recording in progress, e.g. when the app quits (keeps the process from being orphaned)
pub fn abort_recording(app: &tauri::AppHandle) {
    let state = app.state::<RecordingState>();
    let Ok(mut guard) = state.0.lock() else {
        return;
    };
    if let Some(mut rec) = guard.take() {
        send_sigint(rec.child.id());
        let _ = rec.child.wait();
    }
}

/// Information about an on-screen window (for window snapping)
/// Coordinates are global Quartz points (the same coordinate system as screencapture -R / the overlays)
#[derive(Debug, Serialize)]
pub struct CaptureWindow {
    pub id: u32,
    pub pid: i32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub app: String,
    pub title: String,
}

/// Lists the normal on-screen windows from front to back (CGWindowList).
/// Our own overlays are level=1000 (layer != 0), so they are excluded automatically.
/// The main window is hidden during selection, so it is not included in on-screen
#[cfg(target_os = "macos")]
#[tauri::command]
pub fn list_capture_windows() -> Vec<CaptureWindow> {
    use core_foundation::array::{CFArray, CFArrayRef};
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CFArrayRef;
    }
    const ON_SCREEN_ONLY: u32 = 1 << 0; // kCGWindowListOptionOnScreenOnly
    const EXCLUDE_DESKTOP: u32 = 1 << 4; // kCGWindowListExcludeDesktopElements
    const NULL_WINDOW_ID: u32 = 0; // kCGNullWindowID

    let raw = unsafe { CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, NULL_WINDOW_ID) };
    if raw.is_null() {
        return vec![];
    }
    let list: CFArray<CFDictionary<CFString, CFType>> =
        unsafe { CFArray::wrap_under_create_rule(std::mem::transmute(raw)) };

    let key = |s: &'static str| CFString::from_static_string(s);
    let num_f64 = |d: &CFDictionary<CFString, CFType>, k: &'static str| -> Option<f64> {
        d.find(key(k))?.downcast::<CFNumber>()?.to_f64()
    };
    let str_val = |d: &CFDictionary<CFString, CFType>, k: &'static str| -> String {
        d.find(key(k))
            .and_then(|v| v.downcast::<CFString>())
            .map(|s| s.to_string())
            .unwrap_or_default()
    };

    let mut out = Vec::new();
    for d in list.iter() {
        // Normal windows only (the menu bar, the Dock, our own overlays etc. have layer != 0)
        let layer = num_f64(&d, "kCGWindowLayer").unwrap_or(-1.0);
        if layer != 0.0 {
            continue;
        }
        // Exclude invisible and tiny windows
        let alpha = num_f64(&d, "kCGWindowAlpha").unwrap_or(1.0);
        if alpha <= 0.0 {
            continue;
        }
        let Some(bounds) = d
            .find(key("kCGWindowBounds"))
            .and_then(|v| v.downcast::<CFDictionary>())
        else {
            continue;
        };
        // bounds is an untyped CFDictionary, so read it again as CFString/CFType
        let bounds: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(bounds.as_concrete_TypeRef()) };
        let (Some(x), Some(y), Some(w), Some(h)) = (
            num_f64(&bounds, "X"),
            num_f64(&bounds, "Y"),
            num_f64(&bounds, "Width"),
            num_f64(&bounds, "Height"),
        ) else {
            continue;
        };
        if w < 50.0 || h < 50.0 {
            continue;
        }
        out.push(CaptureWindow {
            id: num_f64(&d, "kCGWindowNumber").unwrap_or(0.0) as u32,
            pid: num_f64(&d, "kCGWindowOwnerPID").unwrap_or(0.0) as i32,
            x,
            y,
            width: w,
            height: h,
            app: str_val(&d, "kCGWindowOwnerName"),
            title: str_val(&d, "kCGWindowName"),
        });
    }
    out
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub fn list_capture_windows() -> Vec<CaptureWindow> {
    vec![]
}

/// Makes an overlay window appear "on every Space and above full-screen apps" too.
/// Tauri's always_on_top alone cannot cover a macOS full-screen Space, so the NSWindow's
/// collectionBehavior and level are set directly
#[cfg(target_os = "macos")]
fn elevate_overlay_window(win: &tauri::WebviewWindow) {
    use objc::runtime::Object;
    use objc::{msg_send, sel, sel_impl};

    let Ok(ns_ptr) = win.ns_window() else {
        eprintln!("[flashcap] elevate: ns_window() failed for {}", win.label());
        return;
    };
    let ns = ns_ptr as *mut Object;
    // NSWindowCollectionBehavior bits:
    //   CanJoinAllSpaces(1<<0) | Stationary(1<<4) | FullScreenAuxiliary(1<<8)
    const COLLECTION_BEHAVIOR: u64 = (1 << 0) | (1 << 4) | (1 << 8);
    // A high window level that puts it in front of full-screen apps and the menu bar
    const OVERLAY_LEVEL: i64 = 1000; // Equivalent to NSScreenSaverWindowLevel
    unsafe {
        let _: () = msg_send![ns, setCollectionBehavior: COLLECTION_BEHAVIOR];
        let _: () = msg_send![ns, setLevel: OVERLAY_LEVEL];
        // Read back to confirm it was actually applied (to detect tao overwriting it)
        let behavior: u64 = msg_send![ns, collectionBehavior];
        let level: i64 = msg_send![ns, level];
        eprintln!(
            "[flashcap] elevate {}: applied behavior={} (want {}), level={} (want {})",
            win.label(),
            behavior,
            COLLECTION_BEHAVIOR,
            level,
            OVERLAY_LEVEL
        );
    }
}

#[cfg(not(target_os = "macos"))]
fn elevate_overlay_window(_win: &tauri::WebviewWindow) {}

/// Switches the app's activation policy.
/// On macOS, the windows of a normal app shown in the Dock (Regular) cannot be layered over
/// another app's full-screen Space (the same known limitation as Electron's app.dock.hide()).
/// Only during region selection it becomes Accessory, to show the overlays over full-screen apps
#[cfg(target_os = "macos")]
fn set_accessory_activation_policy(app: &tauri::AppHandle, accessory: bool) {
    use objc::runtime::{Class, Object, BOOL, YES};
    use objc::{msg_send, sel, sel_impl};

    let _ = app.run_on_main_thread(move || unsafe {
        let Some(cls) = Class::get("NSApplication") else {
            return;
        };
        let ns_app: *mut Object = msg_send![cls, sharedApplication];
        // NSApplicationActivationPolicy: Regular=0, Accessory=1
        let policy: i64 = if accessory { 1 } else { 0 };
        let ok: BOOL = msg_send![ns_app, setActivationPolicy: policy];
        if accessory {
            // Without reactivating after switching the policy, key input is lost
            let _: () = msg_send![ns_app, activateIgnoringOtherApps: YES];
        }
        eprintln!("[flashcap] activation policy -> {} (ok={})", policy, ok as i32);
    });
}

#[cfg(not(target_os = "macos"))]
fn set_accessory_activation_policy(_app: &tauri::AppHandle, _accessory: bool) {}

/// Closes every open region selector overlay
fn close_region_selectors(app: &tauri::AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with("region-selector") {
            let _ = window.close();
        }
    }
}

/// Opens one transparent region selector overlay on each display (multi-monitor support)
/// Each overlay is given the Quartz point origin (qx, qy) of its own display.
/// screencapture -R takes global Quartz coordinates (origin = top-left of main, y down, in points),
/// and each monitor's Quartz origin is obtained from Tauri's position()/scale_factor()
///
/// `delay_seconds` is the wait for a recording with a timer. The countdown after choosing the
/// region and pressing Record uses this many seconds instead of the default 3-2-1 (the menu bar's
/// "Record Video with Timer"). It does not wait before the region is chosen because the timer is
/// for tidying up the screen while waiting (the selector overlay would cover the screen)
#[tauri::command]
pub fn open_region_selector(
    app: tauri::AppHandle,
    delay_seconds: Option<u32>,
) -> Result<(), String> {
    // The front end writes the image back before calling this (CYBERNEURA-DEV-1589), and a
    // capture or the menu bar's screen OCR can start meanwhile. Do not lay a second selector over
    // it (nor hide / show the main window under it); the window is left as it is
    if crate::is_capture_in_progress() {
        return Err("A capture is in progress".to_string());
    }
    crate::note_activity();
    let result = open_region_selector_impl(&app, delay_seconds);
    if result.is_err() {
        // On failure: close the overlays already created and reliably restore the main window and
        // the activation policy (do not leave a half-finished state)
        close_region_selectors(&app);
        set_accessory_activation_policy(&app, false);
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.show();
            let _ = main.set_focus();
        }
    }
    result
}

fn open_region_selector_impl(
    app: &tauri::AppHandle,
    delay_seconds: Option<u32>,
) -> Result<(), String> {
    let main = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    let _ = main.hide();

    // If already open, do not recreate
    let already_open = app
        .webview_windows()
        .keys()
        .any(|l| l.starts_with("region-selector"));
    if already_open {
        return Ok(());
    }

    let monitors = main
        .available_monitors()
        .map_err(|e| format!("Failed to enumerate monitors: {}", e))?;
    if monitors.is_empty() {
        return Err("No monitors found".to_string());
    }

    // Accessory only during selection, so the overlays can also appear over a full-screen Space
    set_accessory_activation_policy(app, true);

    for (i, m) in monitors.iter().enumerate() {
        let pos = m.position();
        let size = m.size();
        let scale = m.scale_factor();
        // Logical points (= Quartz point origin / size).
        // With mixed Retina displays, placing in physical pixels gets converted wrongly by the
        // window's scale, so place in scale-independent logical points
        let lx = pos.x as f64 / scale;
        let ly = pos.y as f64 / scale;
        let lw = size.width as f64 / scale;
        let lh = size.height as f64 / scale;
        eprintln!(
            "[flashcap] monitor {}: phys_pos=({},{}) phys_size=({}x{}) scale={} -> logical pos=({},{}) size=({}x{})",
            i, pos.x, pos.y, size.width, size.height, scale, lx, ly, lw, lh
        );
        let label = format!("region-selector-{}", i);
        let url = region_selector_url(lx, ly, delay_seconds);

        // Do not use visible_on_all_workspaces (tao overwrites collectionBehavior).
        // The needed flags are set directly in elevate_overlay_window
        let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
            .transparent(true)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .visible(false)
            .build()
            .map_err(|e| format!("Failed to open region selector: {}", e))?;

        // Position, size and the NSWindow settings are all done on the main thread.
        // AppKit (setLevel/setCollectionBehavior) requires the main thread and has no effect
        // when called from a worker thread
        let win_main = win.clone();
        let _ = win.run_on_main_thread(move || {
            // Place in logical coordinates (NSWindow works in points, so scale-independent)
            let _ = win_main.set_position(tauri::LogicalPosition::new(lx, ly));
            let _ = win_main.set_size(tauri::LogicalSize::new(lw, lh));
            let _ = win_main.show();
            // NSWindow settings for appearing above full-screen apps too.
            // show() may reapply tao's level/collectionBehavior, so set them
            // after show
            elevate_overlay_window(&win_main);
        });
    }

    // Focus the first overlay (to receive Esc)
    if let Some(w) = app.get_webview_window("region-selector-0") {
        let _ = w.set_focus();
    }
    Ok(())
}

/// URL of the region selector overlay. The wait in seconds is passed to the overlay's countdown
///
/// The seconds are capped at 60. The setting offers 3 / 5 / 10 seconds, but if config.json is
/// edited by hand, a countdown that only Esc can stop would go on and on
fn region_selector_url(qx: f64, qy: f64, delay_seconds: Option<u32>) -> String {
    match delay_seconds {
        Some(delay) if delay > 0 => {
            format!("/region-select?qx={}&qy={}&delay={}", qx, qy, delay.min(60))
        }
        _ => format!("/region-select?qx={}&qy={}", qx, qy),
    }
}

/// Tells the other overlays that one overlay has started a selection, so they clear theirs.
/// Tauri's event delivery (emit / emit_to) did not reach the overlay webviews, so they are
/// notified reliably with eval on each webview (calling evaluateJavaScript directly)
#[tauri::command]
pub fn broadcast_region_selecting(app: tauri::AppHandle, origin: String) {
    for (label, window) in app.webview_windows() {
        if !label.starts_with("region-selector") || label == origin {
            continue;
        }
        // Labels are only alphanumerics and hyphens, so a {:?} string literal embeds safely in JS
        let js = format!("window.__regionClear && window.__regionClear({:?});", origin);
        let result = window.eval(&js);
        eprintln!(
            "[flashcap] region-clear eval -> {} (from {}): {:?}",
            label, origin, result
        );
    }
}

/// Whether the recording region selector overlay is open
pub fn is_selecting_region(app: &tauri::AppHandle) -> bool {
    app.webview_windows()
        .keys()
        .any(|label| label.starts_with("region-selector"))
}

/// Puts an overlay that has entered the countdown of a recording with a timer into a state that
/// does not get in the way of using the screen
///
/// The timer is for "tidying up the screen after choosing the region, before recording starts".
/// If the overlays kept every display darkened and kept taking the clicks, nothing could be done
/// while waiting. The calling overlay lets clicks through (drawing only the selection frame and
/// the countdown), and the overlays on the other displays are closed. Cancelling is done with Esc
/// while this overlay still has focus, or with Open Flashcap in the menu bar
#[tauri::command]
pub fn release_region_selector_for_countdown(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    if !window.label().starts_with("region-selector") {
        return Err("Only a region selector can be released".to_string());
    }
    for (label, other) in app.webview_windows() {
        if label.starts_with("region-selector") && label != window.label() {
            let _ = other.close();
        }
    }
    window
        .set_ignore_cursor_events(true)
        .map_err(|e| format!("Failed to let clicks through the region selector: {}", e))
}

/// Cancels region selection (closes the overlays and brings back the main window)
#[tauri::command]
pub fn cancel_region_selection(app: tauri::AppHandle) {
    close_region_selectors(&app);
    set_accessory_activation_policy(&app, false);
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.set_focus();
    }
}

/// Starts recording the given region in the background
/// x,y,width,height are global Quartz coordinates (in points, origin = top-left of main, y down).
/// The overlay has already computed them as each monitor's Quartz origin + the local selection.
/// They are passed to screencapture -R as is (external displays can have negative coordinates)
#[tauri::command]
pub fn start_video_recording(
    app: tauri::AppHandle,
    state: tauri::State<'_, RecordingState>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<String, String> {
    // Recording relies on screencapture -v. The Windows frontend does not show the record button,
    // but if called, refuse up front rather than fail confusingly trying to start a missing command
    if !cfg!(target_os = "macos") {
        return Err("Screen recording is only available on macOS".to_string());
    }
    crate::note_activity();
    // The upper bound is a defensive value that even the largest display setups do not reach
    if !(1..=16384).contains(&width) || !(1..=16384).contains(&height) {
        return Err("Invalid recording region".to_string());
    }

    let dir = video_temp_dir()?;
    let timestamp = Local::now().format("%Y%m%d-%H%M%S");
    let path = dir
        .join(format!("rec-{}.mov", timestamp))
        .to_string_lossy()
        .to_string();

    let region = format!("{},{},{},{}", x, y, width, height);
    // -r: no DPI metadata (keeps players from scaling it on their own when displaying)
    let child = std::process::Command::new("screencapture")
        .args(["-v", "-x", "-r", "-R", &region, &path])
        .spawn()
        .map_err(|e| format!("Failed to start recording: {}", e))?;

    {
        let mut guard = state.0.lock().map_err(|e| e.to_string())?;
        // Stop any existing recording first (prevents running twice)
        if let Some(mut prev) = guard.take() {
            send_sigint(prev.child.id());
            let _ = prev.child.wait();
        }
        *guard = Some(Recording {
            child,
            path: path.clone(),
        });
    }

    // Close the overlays, show the main window and announce that recording started
    close_region_selectors(&app);
    set_accessory_activation_policy(&app, false);
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.set_focus();
    }
    let _ = app.emit("recording-started", ());

    Ok(path)
}

/// Stops recording and returns the path of the finalized .mov.
/// screencapture's finalize takes from a few hundred ms to several seconds, so the wait runs in a
/// blocking task and does not tie up the command thread
#[tauri::command]
pub async fn stop_video_recording(
    state: tauri::State<'_, RecordingState>,
) -> Result<VideoResult, String> {
    // From taking it out until the export finishes, keep captures / recordings from the menu bar
    // stopped. Set it inside the same lock as the take (with a gap, is_recording returns false)
    let (rec, _finalizing) = {
        let mut guard = state.0.lock().map_err(|e| e.to_string())?;
        let finalizing = FinalizingGuard::start();
        (guard.take(), finalizing)
    };
    let Some(mut rec) = rec else {
        return Err("No active recording".to_string());
    };
    let path = rec.path.clone();

    tokio::task::spawn_blocking(move || {
        send_sigint(rec.child.id());
        // After SIGINT, wait for screencapture to finalize and exit
        let _ = rec.child.wait();
    })
    .await
    .map_err(|e| format!("Failed to wait for recording process: {}", e))?;

    if !Path::new(&path).exists() {
        return Err("Recording file was not created".to_string());
    }

    // Cleanup is best-effort. The recording itself has succeeded even if this fails, so keep the
    // result and only give up on the cleanup
    if let Ok(dir) = video_temp_dir() {
        cleanup_old_recordings(&dir, Path::new(&path));
    }

    Ok(VideoResult { file_path: path })
}

/// Normalizes pad_color to a safe ffmpeg color (0xRRGGBB)
/// Only 6 hex digits are allowed to prevent filter string injection; invalid values become black
fn sanitize_color(hex: &str) -> String {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("0x{}", h)
    } else {
        "0x000000".to_string()
    }
}

/// Builds the ffmpeg scale filter string from the size preset + resize mode
/// Every result has even dimensions (an h264 requirement)
fn build_scale_filter(
    size_preset: &str,
    resize_mode: &str,
    pad: bool,
    pad_color: &str,
) -> Result<String, String> {
    match size_preset {
        // 1x is pixel-for-pixel: scale would resample the whole frame with interpolation for odd
        // dimensions, so only crop to even dimensions (zero interpolation)
        "original" => Ok("crop=trunc(iw/2)*2:trunc(ih/2)*2:0:0".to_string()),
        "half" => Ok("scale=trunc(iw/4)*2:trunc(ih/4)*2".to_string()),
        "hd" | "720p" | "square512" => {
            let (w, h) = match size_preset {
                "hd" => (1920, 1080),
                "720p" => (1280, 720),
                _ => (512, 512),
            };
            match resize_mode {
                "fill" => Ok(format!(
                    "scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}"
                )),
                "fit" => {
                    if pad {
                        let color = sanitize_color(pad_color);
                        Ok(format!(
                            "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:{color}"
                        ))
                    } else {
                        Ok(format!(
                            "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2"
                        ))
                    }
                }
                other => Err(format!("Invalid resize_mode: {}", other)),
            }
        }
        other => Err(format!("Invalid size_preset: {}", other)),
    }
}

/// Runs ffmpeg and, on failure, returns the tail of stderr.
/// For debugging, the command and the stderr on failure are also printed to the terminal
async fn run_ffmpeg(ffmpeg: &str, args: &[String]) -> Result<(), String> {
    eprintln!("[flashcap] ffmpeg {}", args.join(" "));
    let output = tokio::process::Command::new(ffmpeg)
        .args(args)
        .output()
        .await
        .map_err(|e| format!("Failed to run ffmpeg: {}", e))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(12).collect();
        let tail = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
        eprintln!("[flashcap] ffmpeg FAILED ({}):\n{}", output.status, tail);
        return Err(format!("ffmpeg failed:\n{}", tail));
    }
    Ok(())
}

/// The real path of a recording, which has to be in the temp working directory (`temp_dir`, canonicalized)
fn resolve_recording(temp_dir: &Path, input: &str) -> Result<PathBuf, String> {
    let input_canon = std::fs::canonicalize(input)
        .map_err(|e| format!("Failed to resolve input '{}': {}", input, e))?;
    if !input_canon.starts_with(temp_dir) {
        return Err("Input video is outside the working directory".to_string());
    }
    if !is_recording_file(&input_canon) {
        return Err("The input is not a recording".to_string());
    }
    Ok(input_canon)
}

/// Copies the raw recording to the save directory as it is, without ffmpeg (CYBERNEURA-DEV-1768).
/// No trimming or resizing. Returns the path of the copy
#[tauri::command]
pub async fn save_original_recording(
    app: tauri::AppHandle,
    input: String,
) -> Result<String, String> {
    let temp_dir = std::fs::canonicalize(video_temp_dir()?)
        .map_err(|e| format!("Failed to resolve temp dir: {}", e))?;
    let save_dir = std::fs::canonicalize(crate::prepare_save_directory(&app)?)
        .map_err(|e| format!("Failed to resolve save directory: {}", e))?;
    // A recording can be large, so the copy does not hold up the command thread
    tokio::task::spawn_blocking(move || copy_recording(&temp_dir, &save_dir, &input))
        .await
        .map_err(|e| format!("Failed to save the recording: {}", e))?
}

fn copy_recording(temp_dir: &Path, save_dir: &Path, input: &str) -> Result<String, String> {
    let source = resolve_recording(temp_dir, input)?;
    let mut file =
        std::fs::File::open(&source).map_err(|e| format!("Failed to read the recording: {}", e))?;
    if file.metadata().map_or(true, |m| m.len() == 0) {
        return Err("The recording is empty".to_string());
    }
    let stem = format!("flashcap-{}", Local::now().format("%Y%m%d-%H%M%S"));
    let saved = crate::write_new_file(save_dir, &stem, "mov", &mut file)
        .map_err(|e| format!("Failed to save the recording: {}", e))?;
    Ok(saved.to_string_lossy().to_string())
}

/// Trims, converts and resizes the raw recording and exports it to the save directory
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn export_video(
    app: tauri::AppHandle,
    input: String,
    start_sec: f64,
    end_sec: f64,
    format: String,
    size_preset: String,
    resize_mode: String,
    pad: bool,
    pad_color: String,
    fps: u32,
) -> Result<String, String> {
    let ffmpeg = find_ffmpeg()
        .ok_or_else(|| "ffmpeg not found. Install it with `brew install ffmpeg`.".to_string())?;

    // Validate the format
    if format != "mp4" && format != "gif" {
        return Err(format!("Invalid format: {}", format));
    }

    // Validate the trim range
    if !start_sec.is_finite() || !end_sec.is_finite() || start_sec < 0.0 || end_sec <= start_sec {
        return Err(format!(
            "Invalid trim range: start={}, end={}",
            start_sec, end_sec
        ));
    }
    let duration = end_sec - start_sec;

    let temp_dir = std::fs::canonicalize(video_temp_dir()?)
        .map_err(|e| format!("Failed to resolve temp dir: {}", e))?;
    let input_canon = resolve_recording(&temp_dir, &input)?;
    let input_str = input_canon.to_string_lossy().to_string();

    // Build the scale filter. setsar=1 normalizes the SAR and prevents
    // display scaling in players (treating the pixels as non-square)
    let vf_base = format!(
        "{},setsar=1",
        build_scale_filter(&size_preset, &resize_mode, pad, &pad_color)?
    );

    // Output destination (inside the save directory)
    // The export destination is prepared the same way as for captures. Using get_save_directory()
    // directly here alone would put the video in a directory an older version created as 0755
    // without tightening it
    let save_dir = crate::prepare_save_directory(&app)?;
    let save_dir_canon = std::fs::canonicalize(&save_dir)
        .map_err(|e| format!("Failed to resolve save directory: {}", e))?;
    // Include milliseconds so that consecutive exports within the same second do not collide
    let timestamp = Local::now().format("%Y%m%d-%H%M%S-%3f");
    let ext = if format == "gif" { "gif" } else { "mp4" };
    let output_path = save_dir_canon
        .join(format!("flashcap-{}.{}", timestamp, ext))
        .to_string_lossy()
        .to_string();

    let start = format!("{:.3}", start_sec);
    let dur = format!("{:.3}", duration);

    // -ss/-t go right before the input as input options.
    // On the output side, with several inputs (the gif palette) they apply to the wrong input
    if format == "mp4" {
        let args: Vec<String> = vec![
            "-y".into(),
            "-ss".into(), start,
            "-t".into(), dur,
            "-i".into(), input_str,
            "-vf".into(), vf_base,
            "-c:v".into(), "libx264".into(),
            "-crf".into(), "20".into(),
            "-preset".into(), "veryfast".into(),
            "-pix_fmt".into(), "yuv420p".into(),
            "-movflags".into(), "+faststart".into(),
            "-an".into(),
            output_path.clone(),
        ];
        run_ffmpeg(&ffmpeg, &args).await?;
    } else {
        // gif: two passes, palettegen → paletteuse
        let fps = fps.clamp(1, 50);
        let palette_path = temp_dir
            .join(format!(
                "palette-{}-{}.png",
                std::process::id(),
                Local::now().format("%H%M%S%3f")
            ))
            .to_string_lossy()
            .to_string();

        // -update 1: single image output (avoids ffmpeg 8's image2 warning)
        let pass1: Vec<String> = vec![
            "-y".into(),
            "-ss".into(), start.clone(),
            "-t".into(), dur.clone(),
            "-i".into(), input_str.clone(),
            "-vf".into(), format!("{},fps={},palettegen=stats_mode=diff", vf_base, fps),
            "-update".into(), "1".into(),
            "-frames:v".into(), "1".into(),
            palette_path.clone(),
        ];
        run_ffmpeg(&ffmpeg, &pass1).await?;

        let pass2: Vec<String> = vec![
            "-y".into(),
            "-ss".into(), start,
            "-t".into(), dur,
            "-i".into(), input_str,
            "-i".into(), palette_path.clone(),
            "-lavfi".into(),
            format!(
                "{},fps={}[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=3",
                vf_base, fps
            ),
            output_path.clone(),
        ];
        let result = run_ffmpeg(&ffmpeg, &pass2).await;
        let _ = std::fs::remove_file(&palette_path);
        if result.is_err() {
            // On failure, do not leave a 0-byte output file in the save folder
            let _ = std::fs::remove_file(&output_path);
        }
        result?;
    }

    Ok(output_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_is_copied_as_it_is_and_only_from_the_working_directory() {
        let base = std::fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("flashcap-test-recording-{}", std::process::id()));
        let (temp, save) = (base.join("temp"), base.join("save"));
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::create_dir_all(&save).unwrap();
        let recording = temp.join("rec-1.mov");
        std::fs::write(&recording, b"movie").unwrap();

        let input = recording.to_string_lossy().to_string();
        let first = copy_recording(&temp, &save, &input).unwrap();
        // Saved again within the same second: a second file
        let second = copy_recording(&temp, &save, &input).unwrap();
        assert_ne!(first, second);
        for saved in [&first, &second] {
            assert!(Path::new(saved).starts_with(&save) && saved.ends_with(".mov"));
            assert_eq!(std::fs::read(saved).unwrap(), b"movie");
        }
        assert!(recording.exists(), "the recording stays for the export");

        let err = copy_recording(&temp, &save, &first).unwrap_err();
        assert!(err.contains("outside the working directory"), "{err}");

        // The shell command log and other files are in the same directory
        for (name, contents, reason) in [
            ("shell.log", &b"log"[..], "not a recording"),
            ("rec-2.mov", b"", "empty"),
        ] {
            let path = temp.join(name);
            std::fs::write(&path, contents).unwrap();
            let err = copy_recording(&temp, &save, &path.to_string_lossy()).unwrap_err();
            assert!(err.contains(reason), "{name}: {err}");
        }
        std::fs::remove_dir_all(&base).unwrap();
    }
}
