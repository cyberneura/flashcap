//! Check for Updates… (tauri-plugin-updater; everything runs in Rust, the webview has no updater
//! permission).
//!
//! Entry points: the macOS app menu (below Third-Party Licenses) and the button in the About section
//! of Preferences (`check_for_updates`; the only one on Windows, which has no app menu). Nothing is
//! checked unless one of them is chosen.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::menu::MenuItem;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, Wry};
use tauri_plugin_dialog::{DialogExt, MessageDialogBuilder, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::UpdaterExt;

use crate::leave::{self, Leave};

pub const MENU_ID: &str = "check-for-updates";
const IDLE_LABEL: &str = "Check for Updates…";
/// Received by Preferences, whose button is the progress display on Windows
const STATUS_EVENT: &str = "update-status";
// The plugin has no timeout by default, so a stalled connection leaves the menu disabled for good.
// reqwest's timeout covers the whole request until the body is read, so the download one is long
// enough to finish on a slow line
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const IDLE_POLL: Duration = Duration::from_millis(500);
const LOST_NOTE: &str = "The open image is saved first. Flashcap asks about a recording that is not saved yet.";

/// Set right before exiting for the new version; `relaunch_if_requested` acts on it in
/// `RunEvent::Exit`
static RELAUNCH: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Serialize)]
struct Status {
    label: String,
    busy: bool,
}

/// The menu item and the Preferences button double as the progress display: nothing else is on
/// screen during the download, and keeping them disabled stops a second run from starting
#[derive(Default)]
pub struct UpdateState {
    item: Mutex<Option<MenuItem<Wry>>>,
    status: Mutex<Option<Status>>,
    busy: AtomicBool,
}

impl UpdateState {
    fn show(&self, app: &AppHandle, text: &str, enabled: bool) {
        if let Some(item) = self.item.lock().ok().and_then(|item| item.clone()) {
            let _ = item.set_text(text);
            let _ = item.set_enabled(enabled);
        }
        let status = Status {
            label: text.to_string(),
            busy: !enabled,
        };
        // Emitted under the lock, so a `resend` cannot deliver an older status after this one
        if let Ok(mut current) = self.status.lock() {
            let _ = app.emit_to("preferences", STATUS_EVENT, status.clone());
            *current = Some(status);
        }
    }

    /// Preferences opened during a run starts with the idle label; a click there sends it the
    /// current one
    fn resend(&self, app: &AppHandle) {
        if let Ok(current) = self.status.lock() {
            if let Some(status) = current.as_ref() {
                let _ = app.emit_to("preferences", STATUS_EVENT, status.clone());
            }
        }
    }
}

pub fn menu_item(app: &AppHandle) -> tauri::Result<MenuItem<Wry>> {
    let item = MenuItem::with_id(app, MENU_ID, IDLE_LABEL, true, None::<&str>)?;
    if let Ok(mut slot) = app.state::<UpdateState>().item.lock() {
        *slot = Some(item.clone());
    }
    Ok(item)
}

/// The Check for Updates… button in Preferences
#[tauri::command]
pub fn check_for_updates(app: AppHandle) {
    check(&app);
}

pub fn check(app: &AppHandle) {
    let state = app.state::<UpdateState>();
    // Clicks queued before the item was disabled must not start a second run
    if state.busy.swap(true, Ordering::AcqRel) {
        state.resend(app);
        return;
    }
    // A dialog now would land in the capture or recording, the same reason ⌘Q and the menu bar
    // icon's menu do nothing then
    if crate::is_capturing_or_recording(app) {
        state.busy.store(false, Ordering::Release);
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // The run stays busy until its error is dismissed, so it cannot pop up over a later run
        if let Err(text) = run(&app).await {
            wait_until_idle(&app).await;
            let dialog = message(&app, text)
                .title("Could not update Flashcap")
                .kind(MessageDialogKind::Error);
            let _ = tauri::async_runtime::spawn_blocking(move || dialog.blocking_show()).await;
        }
        let state = app.state::<UpdateState>();
        state.show(&app, IDLE_LABEL, true);
        state.busy.store(false, Ordering::Release);
    });
}

async fn run(app: &AppHandle) -> Result<(), String> {
    // Outside a .app the plugin would replace the executable's folder (target/debug) with the
    // new bundle
    #[cfg(target_os = "macos")]
    if crate::cli_install::running_app_bundle().is_none() {
        return Err("Check for Updates… works only in Flashcap installed as an app.".to_string());
    }
    let state = app.state::<UpdateState>();
    state.show(app, "Checking for Updates…", false);

    let update = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        .build()
        .map_err(|e| format!("Could not check for updates: {e}"))?
        .check()
        .await
        .map_err(|e| format!("Could not check for updates: {e}"))?;
    // A capture may have started from the menu bar icon or a launcher while checking
    wait_until_idle(app).await;
    let Some(mut update) = update else {
        let current = app.package_info().version.to_string();
        message(app, format!("Flashcap {current} is the newest version."))
            .title("You're up to date")
            .kind(MessageDialogKind::Info)
            .show(|_| {});
        return Ok(());
    };

    let question = format!(
        "Flashcap {} is available. You have {}.\n\nDownload it, install it and restart Flashcap now? {LOST_NOTE}",
        update.version, update.current_version
    );
    // Restarting ends a recording and closes a finished one that has not been exported yet. The
    // user agrees with what is on screen now; anything started after this has to be asked about
    // again before installing and before restarting
    let mut since = crate::activity_generation();
    if !ask(app, "A new version of Flashcap is available", question, "Install and Restart").await {
        return Ok(());
    }

    update.timeout = Some(DOWNLOAD_TIMEOUT);
    state.show(app, "Downloading Update…", false);
    let mut received: u64 = 0;
    let mut shown_percent = None;
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                let Some(total) = total.filter(|t| *t > 0) else {
                    return;
                };
                let percent = (received * 100 / total).min(100);
                if shown_percent != Some(percent) {
                    shown_percent = Some(percent);
                    state.show(app, &format!("Downloading Update… {percent}%"), false);
                }
            },
            || {},
        )
        .await
        .map_err(|e| format!("Could not download Flashcap {}: {e}", update.version))?;

    let question = format!(
        "Flashcap {} has been downloaded.\n\nInstall it and restart Flashcap now? {LOST_NOTE}",
        update.version
    );
    // On Windows installing exits the process, so the open image is written back here; elsewhere
    // before the restart below
    if !confirm_when_quiet(
        app,
        &mut since,
        "Waiting to Install Update…",
        "The update is ready",
        &question,
        "Install and Restart",
        cfg!(windows),
    )
    .await
    {
        return Ok(());
    }
    if cfg!(windows) {
        // The process ends on its own from here on, installed or not: an annotation added while the
        // installer is being unpacked could no longer be saved
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_enabled(false);
        }
    }

    state.show(app, "Installing Update…", false);
    // On Windows this does not return when it works: the plugin starts the NSIS installer (which
    // relaunches Flashcap with the launch arguments when it is done) and exits the process
    if let Err(e) = update.install(bytes) {
        let text = format!("Could not install Flashcap {}: {e}", update.version);
        // The plugin runs cleanup_before_exit before it starts the installer, so the tray icon and
        // the single-instance lock are already gone and this process cannot go on as before
        #[cfg(windows)]
        {
            let dialog = message(app, format!("{text}\n\nFlashcap closes now. Open it again."))
                .title("Could not update Flashcap")
                .kind(MessageDialogKind::Error);
            let _ = tauri::async_runtime::spawn_blocking(move || dialog.blocking_show()).await;
            app.exit(0);
            return Ok(());
        }
        #[cfg(not(windows))]
        return Err(text);
    }

    // The new version is in place and runs from the next launch, so the restart can wait or be
    // skipped
    let question = format!(
        "Flashcap {} has been installed and runs from the next launch.\n\nRestart Flashcap now? {LOST_NOTE}",
        update.version
    );
    if !confirm_when_quiet(
        app,
        &mut since,
        "Waiting to Restart…",
        "Restart Flashcap?",
        &question,
        "Restart Now",
        true,
    )
    .await
    {
        return Ok(());
    }

    restart(app);
    Ok(())
}

/// True at once when nothing runs and nothing has started since `since`. Otherwise waits until
/// nothing runs and asks, again for whatever starts while the question is open; false for Later.
/// With `save` the open image is written back last (leave.rs), and what starts during that is asked
/// about too; false when it could not be saved and the user stays
async fn confirm_when_quiet(
    app: &AppHandle,
    since: &mut u64,
    waiting_label: &str,
    title: &str,
    question: &str,
    yes: &str,
    save: bool,
) -> bool {
    loop {
        if is_quiet(app, *since) {
            if !save {
                return true;
            }
            if !leave::save_first(app, Leave::Restart).await {
                return false;
            }
            if is_quiet(app, *since) {
                return true;
            }
        }
        app.state::<UpdateState>().show(app, waiting_label, false);
        wait_until_idle(app).await;
        *since = crate::activity_generation();
        if !ask(app, title, question.to_string(), yes).await {
            return false;
        }
    }
}

fn is_quiet(app: &AppHandle, since: u64) -> bool {
    !crate::is_capturing_or_recording(app) && crate::activity_generation() == since
}

/// restart() relaunches with the launch arguments: after a cold start with `--capture` the new
/// version would open with a capture. The new process is started without arguments instead, from
/// `RunEvent::Exit` (`relaunch_if_requested`)
#[cfg(target_os = "macos")]
fn restart(app: &AppHandle) {
    RELAUNCH.store(true, Ordering::Release);
    app.exit(0);
}

#[cfg(not(target_os = "macos"))]
fn restart(app: &AppHandle) {
    app.restart();
}

/// Called from `RunEvent::Exit`, once the chat agents are stopped. The single-instance lock is
/// released first: while its socket exists the new process hands itself over to this one and
/// exits, and released later (the plugin does it in `cleanup_before_exit`) it would delete the
/// socket the new process has just bound
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn relaunch_if_requested(app: &AppHandle) {
    if RELAUNCH.load(Ordering::Acquire) {
        tauri_plugin_single_instance::destroy(app);
        if let Err(e) = crate::cli_install::relaunch() {
            eprintln!("[update] could not start the new version: {e}");
        }
    }
}

async fn wait_until_idle(app: &AppHandle) {
    while crate::is_capturing_or_recording(app) {
        tokio::time::sleep(IDLE_POLL).await;
    }
}

async fn ask(app: &AppHandle, title: &str, text: String, yes: &str) -> bool {
    let dialog = message(app, text)
        .title(title)
        .buttons(MessageDialogButtons::OkCancelCustom(yes.into(), "Later".into()));
    tauri::async_runtime::spawn_blocking(move || dialog.blocking_show())
        .await
        .unwrap_or(false)
}

/// Without a parent, macOS shows a CFUserNotification system alert at a place unrelated to the
/// Flashcap windows (sometimes on another display). A sheet makes clear which app it is about
fn message(app: &AppHandle, text: String) -> MessageDialogBuilder<Wry> {
    let builder = app.dialog().message(text);
    match parent_window(app) {
        Some(window) => builder.parent(&window),
        None => builder,
    }
}

/// The main window or Preferences, whichever is focused, else whichever is on screen. The main
/// window is hidden while Flashcap stays in the menu bar, and a sheet on a hidden or minimized
/// window would never be seen
fn parent_window(app: &AppHandle) -> Option<WebviewWindow> {
    let shown: Vec<WebviewWindow> = ["main", "preferences"]
        .into_iter()
        .filter_map(|label| app.get_webview_window(label))
        .filter(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
        .collect();
    shown
        .iter()
        .find(|w| w.is_focused().unwrap_or(false))
        .or_else(|| shown.first())
        .cloned()
}
