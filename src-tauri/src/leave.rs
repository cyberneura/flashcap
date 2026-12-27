//! Writing the open image back before the main window closes or the app ends (CYBERNEURA-DEV-1660).
//!
//! Annotations live in the frontend until they are written back to the image file, so whatever
//! throws the page away (closing the main window while the menu bar icon is off, Quit, the restart
//! after an update) asks the page to write back first and goes on once it answers "saved". A page
//! that could not save keeps the app open and shows why, with a button to leave anyway. A page that
//! does not answer cannot keep the app open either: after `ANSWER_TIMEOUT` a native dialog asks.
//!
//! The Dock's Quit, logging out and shutting down (`terminate:`) do not come through here.

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};

/// Received by the main page (`+page.svelte`), which answers with `answer_leave_request`
const EVENT: &str = "leave-requested";

/// Far longer than drawing and encoding a large capture takes
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// The write blocks the main thread (`write_image_to_file` is a sync command), possibly for longer
/// than the timeout on a slow disk. Once the main thread is free again the page gets this long to
/// answer
const GRACE: Duration = Duration::from_secs(1);

const TRY_AGAIN: &str = "Try Again";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// Close the main window; the app ends with it unless another window is open
    Close,
    Quit,
    /// Install and Restart in Check for Updates…
    Restart,
}

impl Leave {
    fn discard_label(self) -> &'static str {
        match self {
            Leave::Close => "Close Without Saving",
            Leave::Quit => "Quit Without Saving",
            Leave::Restart => "Restart Without Saving",
        }
    }
}

/// What the page answers. After `NotSaved` it answers once more: `Discard` for the button in its
/// toast, `Cancel` when the toast is gone without it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Answer {
    Saved,
    NotSaved,
    Discard,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Waiting for the page
    Saving,
    /// The page did not answer in time and the native dialog is up; only its answer counts now
    Asking,
    /// The page could not save and shows the toast
    NotSaved,
}

struct Pending<T> {
    id: u64,
    leave: Leave,
    phase: Phase,
    proceed: T,
}

/// The request being answered; at most one. `T` is what to do once it is settled (a parameter so
/// that the transitions can be tested without an app)
struct Gate<T> {
    last_id: u64,
    pending: Option<Pending<T>>,
}

impl<T> Default for Gate<T> {
    fn default() -> Self {
        Gate {
            last_id: 0,
            pending: None,
        }
    }
}

impl<T> Gate<T> {
    /// The id to ask the page with, or None when the request running already covers this one.
    /// Quitting while the window is being closed replaces the close (its answer is then too old)
    fn begin(&mut self, leave: Leave, proceed: T) -> Option<u64> {
        if let Some(pending) = &self.pending {
            let covered = match pending.phase {
                Phase::Saving => leave == Leave::Close || leave == pending.leave,
                Phase::Asking => true,
                Phase::NotSaved => false,
            };
            if covered {
                return None;
            }
        }
        self.last_id += 1;
        self.pending = Some(Pending {
            id: self.last_id,
            leave,
            phase: Phase::Saving,
            proceed,
        });
        Some(self.last_id)
    }

    fn take(&mut self, id: u64, phase: Phase) -> Option<T> {
        self.pending
            .take_if(|pending| pending.id == id && pending.phase == phase)
            .map(|pending| pending.proceed)
    }

    /// Moves a request that is still waiting for the page to `phase`; None when it is not
    fn stop_waiting(&mut self, id: u64, phase: Phase) -> Option<Leave> {
        let pending = self
            .pending
            .as_mut()
            .filter(|pending| pending.id == id && pending.phase == Phase::Saving)?;
        pending.phase = phase;
        Some(pending.leave)
    }

    fn is_waiting(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.phase != Phase::NotSaved)
    }
}

type Proceed = Box<dyn FnOnce(&AppHandle) + Send>;

#[derive(Default)]
pub struct LeaveState(Mutex<Gate<Proceed>>);

impl LeaveState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Gate<Proceed>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LeaveRequest {
    id: u64,
    discard_label: &'static str,
}

/// Closes the main window once its image is written back
pub fn close_main(app: &AppHandle) {
    request(app, Leave::Close, |app| {
        if let Some(window) = app.get_webview_window("main") {
            // Not close(): that would come back here through CloseRequested
            let _ = window.destroy();
        }
    });
}

/// Quits once the open image is written back
pub fn quit(app: &AppHandle) {
    request(app, Leave::Quit, |app| app.exit(0));
}

/// Runs `proceed` once the open image is written back, or at once when there is no page that could
/// hold one. `proceed` is dropped unrun when the image cannot be saved and the user stays
pub fn request(app: &AppHandle, leave: Leave, proceed: impl FnOnce(&AppHandle) + Send + 'static) {
    request_boxed(app, leave, Box::new(proceed));
}

fn request_boxed(app: &AppHandle, leave: Leave, proceed: Proceed) {
    if app.get_webview_window("main").is_none() || !crate::is_frontend_ready(app) {
        proceed(app);
        return;
    }
    let begun = app.state::<LeaveState>().lock().begin(leave, proceed);
    let Some(id) = begun else {
        return;
    };
    let request = LeaveRequest {
        id,
        discard_label: leave.discard_label(),
    };
    if let Err(e) = app.emit_to("main", EVENT, request) {
        // Nobody will answer; the timeout below takes over
        eprintln!("[leave] could not ask the page to save the image: {e}");
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(ANSWER_TIMEOUT).await;
        let (free, wait) = tokio::sync::oneshot::channel();
        let _ = app.run_on_main_thread(move || {
            let _ = free.send(());
        });
        let _ = wait.await;
        tokio::time::sleep(GRACE).await;
        ask(&app, id);
    });
}

/// Like `request`, for a caller that has more to do afterwards: true once the image is written back
/// (or the user gave it up), false when the user stays
pub async fn save_first(app: &AppHandle, leave: Leave) -> bool {
    let (saved, wait) = tokio::sync::oneshot::channel();
    request(app, leave, move |_| {
        let _ = saved.send(());
    });
    // The sender is dropped with the request
    wait.await.is_ok()
}

/// Whether a request is waiting for the page or for the dialog
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn is_waiting(app: &AppHandle) -> bool {
    app.state::<LeaveState>().lock().is_waiting()
}

/// The page's answer. Returns whether the request is still open, i.e. whether the page should offer
/// to leave without saving
#[tauri::command]
pub fn answer_leave_request(app: AppHandle, id: u64, answer: Answer) -> bool {
    let state = app.state::<LeaveState>();
    // The guard is released before anything runs: `proceed` may end up here again
    let (open, proceed) = {
        let mut gate = state.lock();
        match answer {
            Answer::Saved => (false, gate.take(id, Phase::Saving)),
            Answer::NotSaved => (gate.stop_waiting(id, Phase::NotSaved).is_some(), None),
            Answer::Discard => (false, gate.take(id, Phase::NotSaved)),
            Answer::Cancel => {
                gate.take(id, Phase::NotSaved);
                (false, None)
            }
        }
    };
    if open {
        // The reason is a toast in the main window, which may be hidden (resident in the menu bar).
        // During a capture it is hidden on purpose, and showing it would put it in the picture
        if crate::is_capturing_or_recording(&app) {
            crate::ocr::notify(
                "Flashcap",
                "Still open: the current image could not be saved",
            );
        } else if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }
    if let Some(proceed) = proceed {
        proceed(&app);
    }
    open
}

/// The page did not answer in time: a native dialog, which works without the page
fn ask(app: &AppHandle, id: u64) {
    let Some(leave) = app
        .state::<LeaveState>()
        .lock()
        .stop_waiting(id, Phase::Asking)
    else {
        return;
    };
    let mut dialog = app
        .dialog()
        .message("Flashcap could not save the open image: the window does not respond. Annotations made since the last save would be lost.")
        .title("The image is not saved")
        .kind(MessageDialogKind::Warning)
        // The first button is what Return presses, and closing the dialog counts as the last one, so
        // the one that loses the annotations is neither
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            TRY_AGAIN.into(),
            leave.discard_label().into(),
            "Cancel".into(),
        ));
    // A sheet on a hidden window would never be seen
    if let Some(window) = app
        .get_webview_window("main")
        .filter(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
    {
        dialog = dialog.parent(&window);
    }
    let app = app.clone();
    dialog.show_with_result(move |result| {
        let Some(proceed) = app.state::<LeaveState>().lock().take(id, Phase::Asking) else {
            return;
        };
        match result {
            MessageDialogResult::Custom(label) if label == leave.discard_label() => proceed(&app),
            MessageDialogResult::Custom(label) if label == TRY_AGAIN => {
                request_boxed(&app, leave, proceed)
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_answer_goes_on_exactly_once() {
        let mut gate = Gate::default();
        let id = gate.begin(Leave::Close, "close").unwrap();
        assert!(gate.is_waiting());
        assert_eq!(gate.take(id, Phase::Saving), Some("close"));
        assert_eq!(gate.take(id, Phase::Saving), None);
        assert!(!gate.is_waiting());
        // The timer of an answered request finds nothing to ask about
        assert_eq!(gate.stop_waiting(id, Phase::Asking), None);
    }

    #[test]
    fn quitting_replaces_a_close_but_not_the_other_way_around() {
        let mut gate = Gate::default();
        let close = gate.begin(Leave::Close, "close").unwrap();
        assert_eq!(gate.begin(Leave::Close, "close again"), None);
        let quit = gate.begin(Leave::Quit, "quit").unwrap();
        assert_eq!(gate.begin(Leave::Close, "close"), None);
        assert_eq!(gate.begin(Leave::Quit, "quit again"), None);
        // The answer to the replaced request is too old
        assert_eq!(gate.take(close, Phase::Saving), None);
        assert_eq!(gate.take(quit, Phase::Saving), Some("quit"));
    }

    #[test]
    fn a_failed_save_waits_for_discard_and_can_be_tried_again() {
        let mut gate = Gate::default();
        let id = gate.begin(Leave::Close, "first").unwrap();
        // Discard counts only after the page said it could not save
        assert_eq!(gate.take(id, Phase::NotSaved), None);
        assert_eq!(gate.stop_waiting(id, Phase::NotSaved), Some(Leave::Close));
        assert!(!gate.is_waiting());
        // The timer does not ask on top of the toast
        assert_eq!(gate.stop_waiting(id, Phase::Asking), None);

        let retry = gate.begin(Leave::Close, "second").unwrap();
        assert_ne!(id, retry);
        assert_eq!(gate.take(id, Phase::NotSaved), None);
        gate.stop_waiting(retry, Phase::NotSaved);
        assert_eq!(gate.take(retry, Phase::NotSaved), Some("second"));
    }

    #[test]
    fn once_the_dialog_is_up_only_its_answer_counts() {
        let mut gate = Gate::default();
        let id = gate.begin(Leave::Quit, "quit").unwrap();
        assert_eq!(gate.stop_waiting(id, Phase::Asking), Some(Leave::Quit));
        assert!(gate.is_waiting());
        assert_eq!(gate.take(id, Phase::Saving), None);
        assert_eq!(gate.stop_waiting(id, Phase::NotSaved), None);
        assert_eq!(gate.begin(Leave::Restart, "restart"), None);
        assert_eq!(gate.take(id, Phase::Asking), Some("quit"));
        assert!(gate.begin(Leave::Close, "close").is_some());
    }
}
