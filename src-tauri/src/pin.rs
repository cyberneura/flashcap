//! Pin to Screen (CYBERNEURA-DEV-1483).
//!
//! The main window hands over the current composite (annotations burned in) and Rust opens it in a
//! frameless, always-on-top `pin-<n>` window (`src/routes/pin/+page.svelte`). Several pins can be open;
//! each keeps its own copy and does not follow later edits. The image is held here, keyed by window label.
//!
//! **Every pin command acts on the calling window only** (`pin_image`, `pin_start_drag`, `pin_zoom`,
//! `pin_show_menu`). The pin capability has no generic `core:window:*` or clipboard permission: those take the
//! target window / a file path as an argument, so a pin page could close the main window or put any readable
//! image file on the clipboard. Copying goes through the native menu here and only copies the pin's own image.
//!
//! While a capture runs (`take_screenshot_*`, screen OCR), the pins are hidden so they do not end up in the
//! picture ([`PinsHidden`]), and shown again afterwards. When the main window is destroyed, the pins close
//! too (otherwise they would keep the app running with no way back to the editor).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_clipboard_manager::ClipboardExt;

/// Label prefix of pin windows (capabilities/pin.json matches `pin-*`)
pub(crate) const LABEL_PREFIX: &str = "pin-";

/// Upper bound of what is pinned (base64 of a PNG). A Retina 6K screenshot is far below this
const MAX_DATA_LEN: usize = 200 * 1024 * 1024;

/// A pin window never opens larger than this share of the monitor's logical size
const MAX_SCREEN_SHARE: f64 = 0.6;
/// ... nor smaller than this (logical px) on its shorter side, as far as the limit allows
const MIN_SIDE: f64 = 80.0;
/// Each new pin is shifted by this much from the previous one so they do not stack exactly
const CASCADE: f64 = 24.0;
/// One wheel step grows / shrinks the window by this factor
const WHEEL_STEP: f64 = 1.1;
/// The wheel never shrinks a side below this (physical px)
const WHEEL_MIN_SIDE: f64 = 40.0;
/// Time for the window server to take hidden pins off screen before a capture starts
const HIDE_SETTLE: Duration = Duration::from_millis(120);

/// Opacity choices in the pin menu (percent)
const OPACITIES: [u8; 3] = [100, 70, 40];
/// Event the menu sends to the pin page when an opacity is chosen (payload: 0.0–1.0)
const OPACITY_EVENT: &str = "pin-opacity";
/// Menu item id prefix. Ids are `pin:<action>:<label>`
const MENU_PREFIX: &str = "pin:";

#[derive(Clone, serde::Serialize)]
pub struct PinImage {
    /// PNG as base64
    data: String,
    width: u32,
    height: u32,
}

struct PinEntry {
    image: PinImage,
    /// Opacity in percent, for the check marks in the menu
    opacity: u8,
}

#[derive(Default)]
pub(crate) struct PinStore {
    pins: Mutex<HashMap<String, PinEntry>>,
    /// How many captures are running, and the pins they hid. Never held across a window call
    hidden: Mutex<(usize, Vec<String>)>,
}

static NEXT_PIN: AtomicU64 = AtomicU64::new(1);

pub(crate) fn is_pin_label(label: &str) -> bool {
    label
        .strip_prefix(LABEL_PREFIX)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Logical window size for an image of `width` x `height` px shown at `scale` (2 for Retina captures),
/// fitted inside `max_w` x `max_h` with the aspect ratio kept. A tiny image grows to [`MIN_SIDE`] on its short
/// side, but never past the limit (a long thin strip stays inside the screen; the page letterboxes it)
pub(crate) fn fit_size(width: u32, height: u32, scale: f64, max_w: f64, max_h: f64) -> (f64, f64) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let w = (width.max(1) as f64) / scale;
    let h = (height.max(1) as f64) / scale;
    let shrink = (max_w / w).min(max_h / h).min(1.0);
    let (mut w, mut h) = (w * shrink, h * shrink);
    let short = w.min(h);
    if short < MIN_SIDE {
        let grow = MIN_SIDE / short;
        w *= grow;
        h *= grow;
    }
    (w.min(max_w).round(), h.min(max_h).round())
}

/// The window size after one wheel step: the image's aspect ratio (the width follows the current width), larger
/// when `grow`, never below [`WHEEL_MIN_SIDE`]
pub(crate) fn wheel_size(current_w: u32, image_w: u32, image_h: u32, grow: bool) -> (u32, u32) {
    let aspect = image_w.max(1) as f64 / image_h.max(1) as f64;
    let factor = if grow { WHEEL_STEP } else { 1.0 / WHEEL_STEP };
    let mut w = current_w.max(1) as f64 * factor;
    let mut h = w / aspect;
    let short = w.min(h);
    if short < WHEEL_MIN_SIDE {
        w *= WHEEL_MIN_SIDE / short;
        h *= WHEEL_MIN_SIDE / short;
    }
    (w.round() as u32, h.round() as u32)
}

/// Open a pin window with the given composite. Called by the main window (Pin to Screen).
/// Async: creating a webview window from a synchronous command can deadlock on Windows (WebView2)
#[tauri::command]
pub async fn open_pin_window(
    app: tauri::AppHandle,
    data_base64: String,
    width: u32,
    height: u32,
    scale: f64,
) -> Result<(), String> {
    if data_base64.is_empty() || data_base64.len() > MAX_DATA_LEN || width == 0 || height == 0 {
        return Err("Nothing to pin".to_string());
    }
    let n = NEXT_PIN.fetch_add(1, Ordering::SeqCst);
    let label = format!("{LABEL_PREFIX}{n}");

    // Size against the monitor that shows the main window (or the primary one)
    let monitor = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let (max_w, max_h) = monitor
        .as_ref()
        .map(|m| {
            let s = m.scale_factor();
            let size = m.size();
            (
                size.width as f64 / s * MAX_SCREEN_SHARE,
                size.height as f64 / s * MAX_SCREEN_SHARE,
            )
        })
        .unwrap_or((1200.0, 800.0));
    let (w, h) = fit_size(width, height, scale, max_w, max_h);

    let store = app.state::<PinStore>();
    store.pins.lock().map_err(|e| e.to_string())?.insert(
        label.clone(),
        PinEntry {
            image: PinImage {
                data: data_base64,
                width,
                height,
            },
            opacity: 100,
        },
    );

    // A pin made while a capture is running starts hidden and is shown when the capture ends,
    // like the pins that were already open
    let start_hidden = {
        let mut hidden = store.hidden.lock().map_err(|e| e.to_string())?;
        if hidden.0 > 0 {
            hidden.1.push(label.clone());
            true
        } else {
            false
        }
    };

    let built = WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("/pin".into()))
        .title("Flashcap Pin")
        .inner_size(w, h)
        .min_inner_size(40.0, 40.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .minimizable(false)
        .maximizable(false)
        .shadow(true)
        .theme(Some(tauri::Theme::Dark))
        .visible(!start_hidden)
        .center()
        .build();
    let window = match built {
        Ok(w) => w,
        Err(e) => {
            forget(&app, &label);
            return Err(e.to_string());
        }
    };
    // Cascade from the centered position so a second pin does not hide the first exactly
    let open = app
        .webview_windows()
        .keys()
        .filter(|l| is_pin_label(l))
        .count();
    if open > 1 {
        if let (Ok(pos), Ok(factor)) = (window.outer_position(), window.scale_factor()) {
            let offset = (CASCADE * factor * ((open - 1) % 10) as f64) as i32;
            let _ =
                window.set_position(tauri::PhysicalPosition::new(pos.x + offset, pos.y + offset));
        }
    }
    Ok(())
}

fn caller_label(window: &tauri::WebviewWindow) -> Result<String, String> {
    let label = window.label();
    if is_pin_label(label) {
        Ok(label.to_string())
    } else {
        Err("Not a pin window".to_string())
    }
}

/// The image of the calling pin window
#[tauri::command]
pub fn pin_image(
    window: tauri::WebviewWindow,
    store: tauri::State<'_, PinStore>,
) -> Result<PinImage, String> {
    let label = caller_label(&window)?;
    store
        .pins
        .lock()
        .map_err(|e| e.to_string())?
        .get(&label)
        .map(|p| p.image.clone())
        .ok_or_else(|| "The pinned image is gone".to_string())
}

/// Start moving the calling pin window with the pointer
#[tauri::command]
pub fn pin_start_drag(window: tauri::WebviewWindow) -> Result<(), String> {
    caller_label(&window)?;
    window.start_dragging().map_err(|e| e.to_string())
}

/// One wheel step on the calling pin window: resize it keeping the image's aspect ratio
#[tauri::command]
pub fn pin_zoom(
    window: tauri::WebviewWindow,
    store: tauri::State<'_, PinStore>,
    grow: bool,
) -> Result<(), String> {
    let label = caller_label(&window)?;
    let (iw, ih) = {
        let pins = store.pins.lock().map_err(|e| e.to_string())?;
        let pin = pins.get(&label).ok_or("The pinned image is gone")?;
        (pin.image.width, pin.image.height)
    };
    let current = window.inner_size().map_err(|e| e.to_string())?;
    let (w, h) = wheel_size(current.width, iw, ih, grow);
    window
        .set_size(tauri::PhysicalSize::new(w, h))
        .map_err(|e| e.to_string())
}

/// Close the calling pin window (double-click / Esc)
#[tauri::command]
pub fn pin_close(window: tauri::WebviewWindow) -> Result<(), String> {
    caller_label(&window)?;
    window.close().map_err(|e| e.to_string())
}

/// The right-click menu of the calling pin, as a native popup (an HTML menu would be clipped by a small pin)
#[tauri::command]
pub fn pin_show_menu(
    window: tauri::WebviewWindow,
    store: tauri::State<'_, PinStore>,
) -> Result<(), String> {
    let label = caller_label(&window)?;
    let current = store
        .pins
        .lock()
        .map_err(|e| e.to_string())?
        .get(&label)
        .map(|p| p.opacity)
        .ok_or("The pinned image is gone")?;
    let app = window.app_handle();
    let id = |action: &str| format!("{MENU_PREFIX}{action}:{label}");
    let copy = MenuItem::with_id(app, id("copy"), "Copy Image", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let sep1 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let mut opacity_items = Vec::new();
    for percent in OPACITIES {
        opacity_items.push(
            CheckMenuItem::with_id(
                app,
                id(&format!("opacity-{percent}")),
                format!("Opacity {percent}%"),
                true,
                percent == current,
                None::<&str>,
            )
            .map_err(|e| e.to_string())?,
        );
    }
    let sep2 = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let close = MenuItem::with_id(app, id("close"), "Close", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let mut items: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = vec![&copy, &sep1];
    for item in &opacity_items {
        items.push(item);
    }
    items.push(&sep2);
    items.push(&close);
    let menu = Menu::with_items(app, &items).map_err(|e| e.to_string())?;
    window.popup_menu(&menu).map_err(|e| e.to_string())
}

/// Menu events of the pin popups (`app.on_menu_event` in lib.rs). Returns false for other ids
pub(crate) fn handle_menu_event(app: &tauri::AppHandle, id: &str) -> bool {
    let Some(rest) = id.strip_prefix(MENU_PREFIX) else {
        return false;
    };
    let Some((action, label)) = rest.split_once(':') else {
        return true;
    };
    if !is_pin_label(label) {
        return true;
    }
    let Some(window) = app.get_webview_window(label) else {
        return true;
    };
    match action {
        "copy" => copy_image(app, label),
        "close" => {
            let _ = window.close();
        }
        _ => {
            if let Some(percent) = action
                .strip_prefix("opacity-")
                .and_then(|p| p.parse::<u8>().ok())
                .filter(|p| OPACITIES.contains(p))
            {
                if let Ok(mut pins) = app.state::<PinStore>().pins.lock() {
                    if let Some(pin) = pins.get_mut(label) {
                        pin.opacity = percent;
                    }
                }
                let _ = app.emit_to(label, OPACITY_EVENT, f64::from(percent) / 100.0);
            }
        }
    }
    true
}

/// Put the pin's own image on the clipboard (decoding off the main thread)
fn copy_image(app: &tauri::AppHandle, label: &str) {
    let data = app
        .state::<PinStore>()
        .pins
        .lock()
        .ok()
        .and_then(|pins| pins.get(label).map(|p| p.image.data.clone()));
    let Some(data) = data else { return };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result = STANDARD
            .decode(&data)
            .map_err(|e| e.to_string())
            .and_then(|png| tauri::image::Image::from_bytes(&png).map_err(|e| e.to_string()))
            .and_then(|image| {
                app.clipboard()
                    .write_image(&image)
                    .map_err(|e| e.to_string())
            });
        if let Err(e) = result {
            crate::ocr::notify("Flashcap", &format!("Failed to copy the image: {e}"));
        }
    });
}

/// Forget a closed pin (from `on_window_event`)
pub(crate) fn forget(app: &tauri::AppHandle, label: &str) {
    if !is_pin_label(label) {
        return;
    }
    let store = app.state::<PinStore>();
    if let Ok(mut pins) = store.pins.lock() {
        pins.remove(label);
    }
    if let Ok(mut hidden) = store.hidden.lock() {
        hidden.1.retain(|l| l != label);
    };
}

/// Close every pin (the main window is gone; pins alone would keep the app running with no editor)
pub(crate) fn close_all(app: &tauri::AppHandle) {
    for (label, window) in app.webview_windows() {
        if is_pin_label(&label) {
            let _ = window.close();
        }
    }
}

/// Hides the visible pins while a capture runs and shows them again when the last running capture ends.
/// Held for the duration of the capture, like `CaptureInProgress`. Window calls (`is_visible` / `hide` /
/// `show`) wait for the main thread, so they are never made while holding the store's lock — the main thread
/// can be waiting for that lock in `forget` (a pin closing at the same moment)
pub(crate) struct PinsHidden {
    app: tauri::AppHandle,
    hid_any: bool,
}

impl PinsHidden {
    pub(crate) fn start(app: &tauri::AppHandle) -> Self {
        let store = app.state::<PinStore>();
        let first = match store.hidden.lock() {
            Ok(mut hidden) => {
                hidden.0 += 1;
                hidden.0 == 1
            }
            Err(_) => false,
        };
        let mut hid_any = false;
        if first {
            let mut hid = Vec::new();
            for (label, window) in app.webview_windows() {
                if is_pin_label(&label) && window.is_visible().unwrap_or(false) {
                    let _ = window.hide();
                    hid.push(label);
                }
            }
            hid_any = !hid.is_empty();
            if let Ok(mut hidden) = store.hidden.lock() {
                hidden.1.extend(hid);
            }
        }
        PinsHidden {
            app: app.clone(),
            hid_any,
        }
    }

    /// Give the window server a moment to take the hidden pins off screen before capturing
    pub(crate) async fn settle(&self) {
        if self.hid_any {
            tokio::time::sleep(HIDE_SETTLE).await;
        }
    }
}

impl Drop for PinsHidden {
    fn drop(&mut self) {
        let store = self.app.state::<PinStore>();
        let to_show = match store.hidden.lock() {
            Ok(mut hidden) => {
                hidden.0 = hidden.0.saturating_sub(1);
                if hidden.0 == 0 {
                    std::mem::take(&mut hidden.1)
                } else {
                    Vec::new()
                }
            }
            Err(_) => Vec::new(),
        };
        for label in to_show {
            if let Some(window) = self.app.get_webview_window(&label) {
                let _ = window.show();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_labels_are_prefix_and_digits_only() {
        assert!(is_pin_label("pin-1"));
        assert!(is_pin_label("pin-42"));
        assert!(!is_pin_label("pin-"));
        assert!(!is_pin_label("pin-1a"));
        assert!(!is_pin_label("main"));
        assert!(!is_pin_label("xpin-1"));
    }

    #[test]
    fn retina_images_open_at_their_logical_size() {
        assert_eq!(fit_size(800, 600, 2.0, 2000.0, 2000.0), (400.0, 300.0));
        assert_eq!(fit_size(800, 600, 1.0, 2000.0, 2000.0), (800.0, 600.0));
    }

    #[test]
    fn large_images_fit_inside_the_limit_keeping_the_aspect() {
        assert_eq!(fit_size(4000, 2000, 1.0, 1000.0, 1000.0), (1000.0, 500.0));
        assert_eq!(fit_size(1000, 3000, 1.0, 1000.0, 600.0), (200.0, 600.0));
    }

    #[test]
    fn tiny_images_grow_to_a_grabbable_size() {
        assert_eq!(fit_size(20, 10, 1.0, 1000.0, 1000.0), (160.0, 80.0));
    }

    #[test]
    fn a_long_strip_never_grows_past_the_limit() {
        let (w, h) = fit_size(4000, 100, 1.0, 1152.0, 648.0);
        assert!(w <= 1152.0 && h <= 648.0, "{w} x {h}");
    }

    #[test]
    fn bad_scales_read_as_one() {
        assert_eq!(fit_size(800, 600, 0.0, 2000.0, 2000.0), (800.0, 600.0));
        assert_eq!(fit_size(800, 600, f64::NAN, 2000.0, 2000.0), (800.0, 600.0));
    }

    #[test]
    fn the_wheel_keeps_the_image_aspect_and_a_minimum() {
        assert_eq!(wheel_size(400, 800, 600, true), (440, 330));
        assert_eq!(wheel_size(400, 800, 600, false), (364, 273));
        // A window stretched by an edge drag snaps back to the image's aspect
        assert_eq!(wheel_size(400, 800, 400, true), (440, 220));
        let (w, h) = wheel_size(44, 100, 100, false);
        assert!(w >= 40 && h >= 40, "{w} x {h}");
    }

    #[test]
    fn menu_ids_carry_the_action_and_the_label() {
        let id = format!("{MENU_PREFIX}opacity-70:pin-3");
        let (action, label) = id
            .strip_prefix(MENU_PREFIX)
            .unwrap()
            .split_once(':')
            .unwrap();
        assert_eq!(action, "opacity-70");
        assert!(is_pin_label(label));
    }
}
