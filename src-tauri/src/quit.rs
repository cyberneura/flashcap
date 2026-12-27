//! ⌘Q asks before quitting (macOS only; ported from cyberneura/dagscape's `quit.rs`).
//!
//! - ⌘Q shows a "Quit Flashcap?" sheet on the main window. Quit, or a second ⌘Q, quits.
//! - Choosing `Quit Flashcap` in the app menu or the menu bar icon's menu with the mouse quits
//!   without asking.
//!
//! The Dock's Quit, logging out and shutting down go through `terminate:` and are not affected.

use std::ptr::{null_mut, NonNull};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use block2::RcBlock;
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSWindow};
use tauri::menu::MenuItem;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

pub const MENU_ID: &str = "quit";

/// kVK_ANSI_Q: the Q position, which is Q in the QWERTY layer that non-Latin layouts switch to
/// while ⌘ is held
const KEY_CODE_Q: u16 = 12;

/// Replaces the predefined Quit item, which sends `terminate:` straight to NSApp and cannot tell
/// a click from ⌘Q. It has no shortcut on purpose: a ⌘Q the monitor below does not see (a menu
/// being tracked, a monitor that failed to install) then does nothing instead of quitting
/// without asking.
pub fn menu_item(app: &AppHandle) -> tauri::Result<MenuItem<tauri::Wry>> {
    let label = format!("Quit {}", app.package_info().name);
    MenuItem::with_id(app, MENU_ID, label, true, None::<&str>)
}

/// Must run on the main thread. AppKit calls local monitors from `-[NSApplication sendEvent:]`,
/// on the main thread and before key equivalents reach the menu, and returning nil drops the event.
pub fn watch_command_q(app: &AppHandle) {
    let asking = Arc::new(AtomicBool::new(false));
    let app = app.clone();
    let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit hands the monitor a valid event for the duration of the call
        let key = unsafe { event.as_ref() };
        if !is_command_q(key) {
            return event.as_ptr();
        }
        // Holding ⌘Q must not answer the question it has just asked
        if key.isARepeat() {
            return null_mut();
        }
        // While a capture / screen OCR / recording (including choosing its area and the countdown)
        // is going on, ⌘Q does nothing: showing the main window and a sheet would land in the
        // picture, and the area overlays sit above the main window and would hide the sheet.
        // Stop the operation first (or use the menu's Quit)
        if crate::is_capturing_or_recording(&app) {
            return null_mut();
        }
        // Already on the way out: the open image is being written back (leave.rs)
        if crate::leave::is_waiting(&app) {
            return null_mut();
        }
        if asking.load(Ordering::Acquire) {
            // The answer to the sheet reaches `ask`'s callback on another thread after the sheet
            // has closed. A ⌘Q in between must not count as agreeing to a sheet the user has just
            // cancelled, so the second ⌘Q quits only while the sheet is still on the window
            // Without a main window the question is a free-standing alert that cannot be told
            // apart this way; then only its Quit button quits
            if main_window_sheet(&app).unwrap_or(false) {
                // The sheet goes first (it reports Cancel): if the image cannot be saved, the toast
                // in the window has to be usable
                end_main_window_sheet(&app);
                crate::leave::quit(&app);
            }
        } else if !main_window_sheet(&app).unwrap_or(false) {
            // A sheet that is already up (a save panel) would hide this one behind it, and a
            // second ⌘Q would then quit without the question ever being seen
            asking.store(true, Ordering::Release);
            ask(&app, asking.clone());
        }
        null_mut()
    });
    // SAFETY: called on the main thread (from setup); the handler returns the event or nil
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
    };
    match monitor {
        // The monitor has to live as long as the app, so its token is never released
        Some(monitor) => std::mem::forget(monitor),
        None => eprintln!("[quit] could not watch for ⌘Q; only the Quit menu items quit"),
    }
}

/// Reads the character ⌘ produces, as the menu does: without modifiers, "Dvorak - QWERTY ⌘" gives
/// `'` on the Q key and `q` on the X key. Layouts whose ⌘ layer is not ASCII are matched by position.
fn is_command_q(event: &NSEvent) -> bool {
    let held = event.modifierFlags()
        & (NSEventModifierFlags::Command
            | NSEventModifierFlags::Shift
            | NSEventModifierFlags::Option
            | NSEventModifierFlags::Control);
    // Shift-⌘Q is the system's Log Out and Option-⌘Q is AppKit's Quit and Keep Windows
    if held != NSEventModifierFlags::Command {
        return false;
    }
    match event.characters().map(|chars| chars.to_string()) {
        Some(chars) if chars.is_ascii() => chars.eq_ignore_ascii_case("q"),
        _ => event.keyCode() == KEY_CODE_Q,
    }
}

/// Whether the main window has a sheet on it; None when there is no main window (it is destroyed
/// when closed while the menu bar icon is off)
fn main_window_sheet(app: &AppHandle) -> Option<bool> {
    with_main_window(app, |window| window.attachedSheet().is_some())
}

fn end_main_window_sheet(app: &AppHandle) {
    with_main_window(app, |window| {
        if let Some(sheet) = window.attachedSheet() {
            window.endSheet(&sheet);
        }
    });
}

fn with_main_window<T>(app: &AppHandle, f: impl FnOnce(&NSWindow) -> T) -> Option<T> {
    let pointer = app
        .get_webview_window("main")
        .and_then(|window| window.ns_window().ok())?;
    // SAFETY: ns_window() returns the window's live NSWindow, and the monitor runs on the main thread
    Some(f(unsafe { &*(pointer as *const NSWindow) }))
}

fn ask(app: &AppHandle, asking: Arc<AtomicBool>) {
    let name = app.package_info().name.clone();
    let main = app.get_webview_window("main");
    let mut dialog = app
        .dialog()
        .message(if main.is_some() {
            "Press ⌘Q again to quit."
        } else {
            "Flashcap will quit."
        })
        .title(format!("Quit {name}?"))
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Quit".into(),
            "Cancel".into(),
        ));
    // A sheet on the main window; without a parent rfd shows a system alert that is not tied to
    // the window and can open on another display. The main window may be hidden (Flashcap keeps
    // running from the menu bar icon), so it is shown first
    if let Some(window) = main {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        dialog = dialog.parent(&window);
    }
    let app = app.clone();
    dialog.show(move |quit| {
        if quit {
            crate::leave::quit(&app);
        }
        // Cleared after Quit too: when the open image cannot be saved the app goes on, and the
        // next ⌘Q has to ask again
        asking.store(false, Ordering::Release);
    });
}
