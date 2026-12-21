//! An overlay for selecting the capture region as a rectangle (used for capture on Windows,
//! CYBERNEURA-DEV-882)
//!
//! On macOS `screencapture -i` takes care of the region selection too, but Windows has no
//! equivalent command. So we "capture the whole monitor first, show that still image in a
//! borderless window filling the monitor, and let the user select a rectangle on top of it"
//! (the same design as Greenshot / ShareX). The selected region is cut out of the image already
//! captured, so even if the screen changes during the selection, the result shows the screen at
//! the moment the capture button was pressed.
//!
//! We did not call the Windows Snipping Tool (`ms-screenclip:`). Its result only comes back via
//! the clipboard (overwriting the user's clipboard), the app has no way to learn that the user
//! quit with Esc (it can only keep waiting or time out), the Snipping Tool itself can be
//! uninstalled, and its behavior varies between Windows 10 / 11 and tool versions.
//!
//! Flow:
//! 1. `select_region` turns the captured image into a PNG data URL, puts it in
//!    `RegionCaptureState`, opens a hidden overlay (the `capture-region-<n>` window) and waits
//! 2. The overlay (`src/routes/capture-region/+page.svelte`) receives the image with
//!    `capture_region_preview` and, once it has drawn it, asks to be shown with
//!    `capture_region_ready` (showing it earlier flashes the WebView's white background over the
//!    whole monitor)
//! 3. When the selection is done, it passes the rectangle in image pixels (null if cancelled) to
//!    `capture_region_finish`
//! 4. `select_region` rounds the rectangle to fit inside the image and cuts it out
//!
//! When the window is closed with Alt+F4 or the like, `Destroyed` drops the sender and treats it
//! as cancelled, so the waiting side is not left behind.
//!
//! This module itself compiles on every OS (so the Linux cargo check / test can check it). Only
//! the Windows `capture_screen_to` calls it.
#![cfg_attr(not(windows), allow(dead_code))]

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Deserialize;
use std::sync::Mutex;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::oneshot;

/// The prefix of the overlay's window label. The actual label gets a number per capture
/// (`capture-region-<n>`), so it is not mistaken for the previous window that is still closing
const OVERLAY_LABEL_PREFIX: &str = "capture-region-";

static NEXT_OVERLAY_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How long to wait before showing the overlay ourselves when it does not report that it has
/// finished drawing
///
/// Waiting forever while it is hidden would show nothing on screen (the main window is hidden
/// too), and Esc could not get out of it either. Once it is shown, Esc / Alt+F4 can cancel
const READY_FALLBACK: std::time::Duration = std::time::Duration::from_secs(3);

/// The rectangle returned from the overlay (in captured image pixels, origin at the top left)
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct Selection {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The position and size of the monitor to put the overlay on (physical pixels, virtual desktop
/// coordinates)
#[derive(Debug, Clone, Copy)]
pub(crate) struct OverlayGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

struct Pending {
    /// The label of the overlay used for this selection. The commands accept calls only from this
    /// window
    label: String,
    /// The image shown in the overlay (data:image/png;base64,...)
    preview: String,
    tx: oneshot::Sender<Option<Selection>>,
}

/// The region selection in progress. Only one at a time
#[derive(Default)]
pub(crate) struct RegionCaptureState(Mutex<Option<Pending>>);

/// Converts the selected rectangle to an integer region (x, y, width, height) inside the image
///
/// Fractions are rounded outwards (so not even 1px of the selection is lost). Parts outside the
/// image are cut off. A rectangle whose width or height becomes 0, or that contains NaN /
/// infinity, gives None (no capture).
pub(crate) fn crop_bounds(
    sel: Selection,
    image_width: u32,
    image_height: u32,
) -> Option<(u32, u32, u32, u32)> {
    let values = [sel.x, sel.y, sel.width, sel.height];
    if values.iter().any(|v| !v.is_finite()) || sel.width <= 0.0 || sel.height <= 0.0 {
        return None;
    }
    let clamp_x = |v: f64| v.clamp(0.0, f64::from(image_width));
    let clamp_y = |v: f64| v.clamp(0.0, f64::from(image_height));
    let left = clamp_x(sel.x.floor());
    let top = clamp_y(sel.y.floor());
    let right = clamp_x((sel.x + sel.width).ceil());
    let bottom = clamp_y((sel.y + sel.height).ceil());
    if right <= left || bottom <= top {
        return None;
    }
    Some((
        left as u32,
        top as u32,
        (right - left) as u32,
        (bottom - top) as u32,
    ))
}

/// Lets the user select a region on the captured image, and cuts out and returns the selection
///
/// When cancelled (Esc / right click / the window was closed), returns an error containing
/// "cancelled" (the frontend tells cancellation from errors by this string, the same as with
/// macOS screencapture).
pub(crate) async fn select_region(
    app: &tauri::AppHandle,
    image: image::RgbaImage,
    geometry: OverlayGeometry,
) -> Result<image::RgbaImage, String> {
    let (image, preview) = tauri::async_runtime::spawn_blocking(move || {
        let mut png = std::io::Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).map(|_| {
            let url = format!(
                "data:image/png;base64,{}",
                STANDARD.encode(png.into_inner())
            );
            (image, url)
        })
    })
    .await
    .map_err(|e| format!("Screen capture task failed: {}", e))?
    .map_err(|e| format!("Failed to encode the screenshot: {}", e))?;

    let label = format!(
        "{}{}",
        OVERLAY_LABEL_PREFIX,
        NEXT_OVERLAY_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    );
    let rx = {
        let state = app.state::<RegionCaptureState>();
        let mut pending = state.0.lock().unwrap_or_else(|e| e.into_inner());
        if pending.is_some() {
            return Err("An area selection is already in progress".to_string());
        }
        let (tx, rx) = oneshot::channel();
        *pending = Some(Pending {
            label: label.clone(),
            preview,
            tx,
        });
        rx
    };

    let window = match open_overlay(app, &label, geometry) {
        Ok(window) => window,
        Err(e) => {
            take_pending(app, &label);
            return Err(e);
        }
    };

    // Show it after a while even if the drawing-finished report never arrives (see READY_FALLBACK)
    let fallback = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(READY_FALLBACK).await;
        if matches!(fallback.is_visible(), Ok(false)) {
            show_overlay(&fallback);
        }
    });

    // When the sender was dropped (the window was closed) this is Err. Both mean "cancelled"
    let selection = rx.await.ok().flatten();
    take_pending(app, &label);
    let _ = window.close();

    let selection = selection.ok_or_else(|| "Screenshot was cancelled".to_string())?;
    let (x, y, width, height) = crop_bounds(selection, image.width(), image.height())
        .ok_or_else(|| "Screenshot was cancelled: the selected area is empty".to_string())?;
    Ok(image::imageops::crop_imm(&image, x, y, width, height).to_image())
}

/// Takes the selection if one is in progress for the overlay `label` (does not touch another
/// overlay's selection)
fn take_pending(app: &tauri::AppHandle, label: &str) -> Option<Pending> {
    let state = app.state::<RegionCaptureState>();
    let mut pending = state.0.lock().unwrap_or_else(|e| e.into_inner());
    if pending.as_ref().is_some_and(|p| p.label == label) {
        pending.take()
    } else {
        None
    }
}

fn open_overlay(
    app: &tauri::AppHandle,
    label: &str,
    geometry: OverlayGeometry,
) -> Result<tauri::WebviewWindow, String> {
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("/capture-region".into()))
        .title("Flashcap")
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .visible(false)
        .build()
        .map_err(|e| format!("Failed to open the area selection: {}", e))?;

    // Overlay it in the monitor's physical coordinates (logical coordinates are off when monitors
    // with different scale factors sit side by side). Set the size after the position, because
    // Windows adjusts the size when the window moves to a monitor with another scale factor
    let _ = window.set_position(tauri::PhysicalPosition::new(geometry.x, geometry.y));
    let _ = window.set_size(tauri::PhysicalSize::new(geometry.width, geometry.height));

    let handle = app.clone();
    let label = label.to_string();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Destroyed = event {
            // Dropping the sender makes the waiting select_region return as cancelled
            take_pending(&handle, &label);
        }
    });
    Ok(window)
}

fn show_overlay(window: &tauri::WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

const NOT_THE_OVERLAY: &str = "No area selection is in progress for this window";

fn is_current_overlay(state: &RegionCaptureState, window: &tauri::WebviewWindow) -> bool {
    let pending = state.0.lock().unwrap_or_else(|e| e.into_inner());
    pending.as_ref().is_some_and(|p| p.label == window.label())
}

/// Returns the image (data URL) to show in the overlay
#[tauri::command]
pub fn capture_region_preview(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, RegionCaptureState>,
) -> Result<String, String> {
    let pending = state.0.lock().unwrap_or_else(|e| e.into_inner());
    pending
        .as_ref()
        .filter(|p| p.label == window.label())
        .map(|p| p.preview.clone())
        .ok_or_else(|| NOT_THE_OVERLAY.to_string())
}

/// Shows the overlay that has finished drawing the image and brings it to the front
#[tauri::command]
pub fn capture_region_ready(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, RegionCaptureState>,
) -> Result<(), String> {
    if !is_current_overlay(&state, &window) {
        return Err(NOT_THE_OVERLAY.to_string());
    }
    show_overlay(&window);
    Ok(())
}

/// Returns the selected rectangle (in image pixels). null cancels
#[tauri::command]
pub fn capture_region_finish(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, RegionCaptureState>,
    selection: Option<Selection>,
) -> Result<(), String> {
    let pending = {
        let mut pending = state.0.lock().unwrap_or_else(|e| e.into_inner());
        if !pending.as_ref().is_some_and(|p| p.label == window.label()) {
            return Err(NOT_THE_OVERLAY.to_string());
        }
        pending.take()
    };
    if let Some(pending) = pending {
        // If the receiver is already gone (stopped waiting), there is nothing to do
        let _ = pending.tx.send(selection);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel(x: f64, y: f64, width: f64, height: f64) -> Selection {
        Selection {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn whole_pixels_are_kept_as_is() {
        assert_eq!(
            crop_bounds(sel(10.0, 20.0, 30.0, 40.0), 100, 100),
            Some((10, 20, 30, 40))
        );
    }

    #[test]
    fn fractions_are_rounded_outwards() {
        // Selecting 10.4..40.6 captures 10..41 (the edges of the selection are not lost)
        assert_eq!(
            crop_bounds(sel(10.4, 20.5, 30.2, 10.1), 100, 100),
            Some((10, 20, 31, 11))
        );
    }

    #[test]
    fn the_selection_is_clamped_to_the_image() {
        assert_eq!(
            crop_bounds(sel(-5.0, -5.0, 20.0, 20.0), 100, 100),
            Some((0, 0, 15, 15))
        );
        assert_eq!(
            crop_bounds(sel(90.0, 95.0, 50.0, 50.0), 100, 100),
            Some((90, 95, 10, 5))
        );
        assert_eq!(
            crop_bounds(sel(0.0, 0.0, 100.0, 100.0), 100, 100),
            Some((0, 0, 100, 100))
        );
    }

    #[test]
    fn empty_or_outside_selections_are_refused() {
        assert_eq!(crop_bounds(sel(10.0, 10.0, 0.0, 10.0), 100, 100), None);
        assert_eq!(crop_bounds(sel(10.0, 10.0, 10.0, -1.0), 100, 100), None);
        assert_eq!(crop_bounds(sel(150.0, 10.0, 10.0, 10.0), 100, 100), None);
        assert_eq!(crop_bounds(sel(-20.0, 10.0, 10.0, 10.0), 100, 100), None);
    }

    #[test]
    fn non_finite_values_are_refused() {
        assert_eq!(crop_bounds(sel(f64::NAN, 0.0, 10.0, 10.0), 100, 100), None);
        assert_eq!(
            crop_bounds(sel(0.0, 0.0, f64::INFINITY, 10.0), 100, 100),
            None
        );
    }
}
