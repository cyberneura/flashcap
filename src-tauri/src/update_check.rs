//! "Check for Updates…" (CYBERNEURA-DEV-1127. A port of queryfolio's CYBERNEURA-DEV-1079)
//!
//! Runs only when the user chooses it. There is no check at startup or on a schedule, so nothing
//! is sent to GitHub unless asked.
//!
//! - Gets the latest published Release from GitHub's releases API (drafts / prereleases do not
//!   appear in `releases/latest`) and compares its tag with our own version.
//! - If the app was installed with the Homebrew cask, it suggests `brew upgrade --cask flashcap`
//!   and a restart. Otherwise it opens the Release page for a manual install.
//!
//! tauri-plugin-updater is not used. It needs the update signing key registered as a CI secret,
//! which is human work. Homebrew verifies the download with the cask's sha256, so updating via
//! brew works without that key.
//!
//! The entry points are the macOS app menu (directly below About / Third-Party Licenses) and a
//! button in the About section of Preferences. Windows has no app menu (set_app_menu in lib.rs),
//! so only the latter is available on Windows.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::AppHandle;
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/cyberneura/flashcap/releases/latest";
/// Open this rather than the API's `html_url`, so the only page the app opens is this fixed one
const RELEASES_PAGE: &str = "https://github.com/cyberneura/flashcap/releases/latest";
const CASK: &str = "flashcap";

pub(crate) const MENU_ID: &str = "check-for-updates";

const UPDATE_WITH_BREW: &str = "Update with Homebrew";
const OPEN_RELEASE_PAGE: &str = "Open Release Page";
const LATER: &str = "Later";
const RESTART_NOW: &str = "Restart Now";

/// Set only while the check, brew upgrade or one of their dialogs is in progress
static IN_PROGRESS: AtomicBool = AtomicBool::new(false);

#[derive(Debug, serde::Deserialize)]
struct LatestRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Turns `v1.2.3` / `1.2.3` into (major, minor, patch). Anything else (a pre-release suffix,
/// missing parts) is rejected. flashcap's Releases are always a plain `v<major>.<minor>.<patch>`.
fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let s = s.strip_prefix('v').unwrap_or(s);
    let mut parts = s.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns the latest version (without the `v`) only when it is newer than `current`.
fn newer_version(current: &str, latest: &LatestRelease) -> Option<String> {
    if latest.draft || latest.prerelease {
        return None;
    }
    let latest_v = parse_version(&latest.tag_name)?;
    let current_v = parse_version(current)?;
    (latest_v > current_v).then(|| format!("{}.{}.{}", latest_v.0, latest_v.1, latest_v.2))
}

async fn fetch_latest() -> Result<LatestRelease, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let res = client
        .get(LATEST_RELEASE_API)
        // GitHub rejects API requests without a User-Agent
        .header("User-Agent", "Flashcap update check")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let status = res.status();
    if !status.is_success() {
        return Err(format!("GitHub returned HTTP {}", status.as_u16()));
    }
    res.json::<LatestRelease>().await.map_err(|e| e.to_string())
}

/// The `brew` of each Homebrew prefix whose Caskroom has the cask (a GUI app does not inherit
/// the shell's PATH, so `brew` is called by its full path).
fn brew_candidates(prefixes: &[&Path]) -> Vec<PathBuf> {
    prefixes
        .iter()
        .filter(|prefix| prefix.join("Caskroom").join(CASK).is_dir())
        .map(|prefix| prefix.join("bin/brew"))
        .filter(|brew| brew.is_file())
        .collect()
}

/// The `.app` containing the running executable
/// (`/Applications/Flashcap.app/Contents/MacOS/flashcap` -> `/Applications/Flashcap.app`)。
fn running_app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|ext| ext == "app"))
        .map(Path::to_path_buf)
}

/// The cask's appdir (where the app is put). `Caskroom/flashcap/.metadata/config.json` is the
/// configuration Homebrew writes at install time, applied in the order `explicit` (`--appdir`) >
/// `env` (`HOMEBREW_CASK_OPTS`) > `default` (Homebrew's `Cask::Config`). If it cannot be read,
/// Homebrew's default `/Applications`.
fn cask_appdir(config_json: Option<&str>, home: Option<&Path>) -> PathBuf {
    let config = config_json.and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok());
    let appdir = config.as_ref().and_then(|config| {
        ["explicit", "env", "default"].iter().find_map(|level| {
            config
                .get(level)?
                .get("appdir")?
                .as_str()
                .filter(|dir| !dir.is_empty())
        })
    });
    match appdir {
        Some(dir) => match (dir.strip_prefix("~/"), home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => PathBuf::from(dir),
        },
        None => PathBuf::from("/Applications"),
    }
}

/// Whether the appdir was determined only by `HOMEBREW_CASK_OPTS` (`env`).
///
/// `brew upgrade` carries over only `explicit` from the saved configuration and takes `env`
/// afresh from the environment upgrade runs in (Homebrew's `Cask::Upgrade` / `Config#merge`). A
/// GUI app does not inherit the shell's environment variables, so upgrading from here would
/// reinstall into the default `/Applications`, and the new version would not land where the app
/// is running (it would still be the old version after a restart).
/// In this case brew is not suggested; the user is sent to the Release page.
fn appdir_set_only_by_env(config_json: Option<&str>) -> bool {
    let Some(config) =
        config_json.and_then(|json| serde_json::from_str::<serde_json::Value>(json).ok())
    else {
        return false;
    };
    let appdir = |level: &str| {
        config
            .get(level)
            .and_then(|c| c.get("appdir"))
            .and_then(|v| v.as_str())
            .filter(|dir| !dir.is_empty())
    };
    appdir("explicit").is_none() && appdir("env").is_some_and(|env| Some(env) != appdir("default"))
}

/// Gets where the cask put the app from `brew info --cask --json=v2 flashcap`.
///
/// Current Homebrew attaches to the `app` artifact the absolute path resolved with the install-time
/// configuration, as `target` (`{"app":["Flashcap.app"],"target":"/Applications/Flashcap.app"}`).
/// For older brew without it, the path is built from the appdir and the artifact's name
/// (for `app "Foo.app", target: "Bar.app"` the installed name is `Bar.app`).
///
/// The artifact list of `brew list --cask flashcap` (`/Applications/Flashcap.app (...)`) is only
/// printed when stdout is a terminal (through a pipe you get a find listing of the Caskroom), so
/// it is not used.
fn cask_app_paths(info_json: &str, appdir: &Path, home: Option<&Path>) -> Vec<PathBuf> {
    let Ok(info) = serde_json::from_str::<serde_json::Value>(info_json) else {
        return Vec::new();
    };
    let artifacts = info["casks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|cask| cask["token"] == CASK)
        .filter_map(|cask| cask["artifacts"].as_array())
        .flatten();
    let mut paths = Vec::new();
    for artifact in artifacts {
        let Some(args) = artifact["app"].as_array() else {
            continue;
        };
        if let Some(target) = artifact["target"].as_str().map(Path::new) {
            if target.is_absolute() {
                paths.push(target.to_path_buf());
                continue;
            }
        }
        // The same resolution as Homebrew's Relocated: the target if there is one (`~/` expanded,
        // under the appdir if relative), otherwise the source's basename under the appdir
        let source = args.first().and_then(|v| v.as_str()).map(Path::new);
        let renamed = args
            .iter()
            .find_map(|v| v.get("target").and_then(|t| t.as_str()));
        let path = match (renamed, source) {
            (Some(target), _) => match (target.strip_prefix("~/"), home) {
                (Some(rest), Some(home)) => home.join(rest),
                (Some(_), None) => continue,
                _ => appdir.join(target),
            },
            (None, Some(source)) => match source.file_name() {
                Some(name) => appdir.join(name),
                None => continue,
            },
            (None, None) => continue,
        };
        paths.push(path);
    }
    paths
}

/// Whether any of the places the cask put the app is `bundle`.
///
/// Paths are compared exactly, including letter case. In 0.8.3 the .app name changed from
/// `flashcap.app` to `Flashcap.app`, and APFS is case-insensitive by default, so a loose comparison
/// could run brew for an old version running under the old name too (brew info reads the tap's
/// latest cask, so a bundle with the old name does not match = updates from old versions go to the
/// Release page).
/// The running path is canonicalized (= the spelling on disk).
fn cask_installs_bundle(app_paths: &[PathBuf], bundle: &Path) -> bool {
    app_paths.iter().any(|path| path == bundle)
}

/// The newest version in the output of `brew list --cask --versions flashcap` (`flashcap 0.8.3`)
fn parse_cask_version(output: &str) -> Option<(u64, u64, u64)> {
    output
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            (words.next()? == CASK).then_some(words)
        })
        .flat_map(|words| words.filter_map(parse_version))
        .max()
}

/// Runs brew without a terminal (so it never waits for input). Returns stdout on success, and the
/// tail of the output on failure.
fn run_brew(brew: &Path, args: &[&str], envs: &[(&str, &str)]) -> Result<String, String> {
    let output = std::process::Command::new(brew)
        .args(args)
        .envs(envs.iter().copied())
        .env("HOMEBREW_NO_ENV_HINTS", "1")
        // Recent Homebrew defaults to ask mode (it asks for confirmation) and aborts when stdin is
        // closed. An environment variable is used rather than `--no-ask` because older brew fails
        // on an unknown flag but ignores an unknown environment variable
        .env("HOMEBREW_NO_ASK", "1")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("could not run {}: {e}", brew.display()))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let mut text = String::from_utf8_lossy(&output.stderr).into_owned();
    if text.trim().is_empty() {
        text = String::from_utf8_lossy(&output.stdout).into_owned();
    }
    Err(tail_lines(&text, 10))
}

/// The `brew` that manages the running app (if any). Being in the Caskroom is not enough.
/// If what is running is a copy placed elsewhere by hand, upgrading the cask would only update a
/// different app. So the condition is that the place the cask installed to is our own bundle.
/// Blocks (runs `brew info`).
fn homebrew_brew_for_running_app() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let bundle = running_app_bundle()?;
    let home = dirs::home_dir();
    brew_candidates(&[Path::new("/opt/homebrew"), Path::new("/usr/local")])
        .into_iter()
        .find(|brew| {
            // brew_candidates returns <prefix>/bin/brew
            let Some(prefix) = brew.parent().and_then(Path::parent) else {
                return false;
            };
            let config = std::fs::read_to_string(
                prefix
                    .join("Caskroom")
                    .join(CASK)
                    .join(".metadata/config.json"),
            )
            .ok();
            if appdir_set_only_by_env(config.as_deref()) {
                return false;
            }
            let appdir = cask_appdir(config.as_deref(), home.as_deref());
            run_brew(brew, &["info", "--cask", "--json=v2", CASK], &[]).is_ok_and(|out| {
                cask_installs_bundle(&cask_app_paths(&out, &appdir, home.as_deref()), &bundle)
            })
        })
}

fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.trim_end().lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Shows a dialog and waits until it is closed. The wait runs on a blocking thread so that an
/// async runtime worker is not tied up while the user reads the dialog.
async fn ask(
    app: &AppHandle,
    kind: MessageDialogKind,
    text: String,
    buttons: MessageDialogButtons,
) -> MessageDialogResult {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .message(text)
            .title("Check for Updates")
            .kind(kind)
            .buttons(buttons)
            .blocking_show_with_result()
    })
    .await
    .unwrap_or_default()
}

async fn message(app: &AppHandle, kind: MessageDialogKind, text: String) {
    ask(app, kind, text, MessageDialogButtons::Ok).await;
}

fn open_release_page() {
    if let Err(e) = tauri_plugin_opener::open_url(RELEASES_PAGE, None::<&str>) {
        eprintln!("[update] failed to open the release page: {e}");
    }
}

/// The Check for Updates… button in Preferences (the only entry point on Windows)
#[tauri::command]
pub fn check_for_updates(app: AppHandle) {
    start(&app);
}

/// Entry point from the menu / Preferences. Returns at once; the check and the dialogs run in a
/// background task.
pub(crate) fn start(app: &AppHandle) {
    // Keep it set until the last dialog closes, so repeated clicks do not stack up dialogs
    if IN_PROGRESS.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        run(&app).await;
        IN_PROGRESS.store(false, Ordering::SeqCst);
    });
}

async fn run(app: &AppHandle) {
    let current = app.package_info().version.to_string();
    let latest = match fetch_latest().await {
        Ok(latest) => latest,
        Err(e) => {
            let text = format!("Could not check for updates.\n\n{e}");
            message(app, MessageDialogKind::Error, text).await;
            return;
        }
    };
    let Some(newer) = newer_version(&current, &latest) else {
        let text = format!("Flashcap {current} is the latest version.");
        message(app, MessageDialogKind::Info, text).await;
        return;
    };

    let brew = tauri::async_runtime::spawn_blocking(homebrew_brew_for_running_app)
        .await
        .ok()
        .flatten();
    let buttons = if brew.is_some() {
        MessageDialogButtons::YesNoCancelCustom(
            UPDATE_WITH_BREW.into(),
            OPEN_RELEASE_PAGE.into(),
            LATER.into(),
        )
    } else {
        MessageDialogButtons::OkCancelCustom(OPEN_RELEASE_PAGE.into(), LATER.into())
    };
    let text = format!("Flashcap {newer} is available. You have {current}.");
    let choice = ask(app, MessageDialogKind::Info, text, buttons).await;

    match (choice, brew) {
        (MessageDialogResult::Custom(label), Some(brew)) if label == UPDATE_WITH_BREW => {
            upgrade_with_brew(app, brew, newer).await;
        }
        (MessageDialogResult::Custom(label), _) if label == OPEN_RELEASE_PAGE => {
            open_release_page();
        }
        _ => {}
    }
}

async fn upgrade_with_brew(app: &AppHandle, brew: PathBuf, newer: String) {
    let result = tauri::async_runtime::spawn_blocking(move || {
        // brew does not reread the tap unless HOMEBREW_AUTO_UPDATE_SECS (default 1 day) has passed
        // since the last update. Set it to 0 so it looks at the current tap.
        // brew quits the running cask app before upgrading, so this process would be killed before
        // it checks the result and suggests a restart. HOMEBREW_NO_UPGRADE_QUIT_CASKS
        // (= --no-quit; an environment variable for the same reason as HOMEBREW_NO_ASK) stops that
        run_brew(
            &brew,
            &["upgrade", "--cask", CASK],
            &[
                ("HOMEBREW_AUTO_UPDATE_SECS", "0"),
                ("HOMEBREW_NO_UPGRADE_QUIT_CASKS", "1"),
            ],
        )?;
        // A successful upgrade does not mean the new version was installed. If the tap has not
        // picked up the Release yet, brew treats the cask as up to date and skips it
        run_brew(&brew, &["list", "--cask", "--versions", CASK], &[])
            .map(|out| parse_cask_version(&out))
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));

    let installed = match result {
        Ok(installed) => installed,
        Err(e) => {
            let text = format!(
                "brew upgrade failed.\n\n{e}\n\nRun `brew upgrade --cask {CASK}` in a terminal to see the details."
            );
            message(app, MessageDialogKind::Error, text).await;
            return;
        }
    };
    if installed.is_none() || installed < parse_version(&newer) {
        let text = format!(
            "Homebrew does not offer Flashcap {newer} yet. The tap follows new releases within an hour; try again later, or download it from the Release page."
        );
        let buttons = MessageDialogButtons::OkCancelCustom(OPEN_RELEASE_PAGE.into(), LATER.into());
        let choice = ask(app, MessageDialogKind::Info, text, buttons).await;
        if matches!(&choice, MessageDialogResult::Custom(label) if label == OPEN_RELEASE_PAGE) {
            open_release_page();
        }
        return;
    }
    let text = format!("Flashcap {newer} was installed. Restart Flashcap to use it.");
    let buttons = MessageDialogButtons::OkCancelCustom(RESTART_NOW.into(), LATER.into());
    let choice = ask(app, MessageDialogKind::Info, text, buttons).await;
    if matches!(&choice, MessageDialogResult::Custom(label) if label == RESTART_NOW) {
        app.restart();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> LatestRelease {
        LatestRelease {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
        }
    }

    #[test]
    fn test_parse_version() {
        assert_eq!(parse_version("v0.9.0"), Some((0, 9, 0)));
        assert_eq!(parse_version("1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version(" v0.10.1 "), Some((0, 10, 1)));
        assert_eq!(parse_version("v1.2"), None);
        assert_eq!(parse_version("v1.2.3.4"), None);
        assert_eq!(parse_version("v1.2.3-beta.1"), None);
        assert_eq!(parse_version("latest"), None);
    }

    #[test]
    fn test_newer_version_compares_numerically() {
        assert_eq!(
            newer_version("0.9.0", &release("v0.10.0")),
            Some("0.10.0".into())
        );
        assert_eq!(
            newer_version("0.9.0", &release("v0.9.1")),
            Some("0.9.1".into())
        );
        assert_eq!(
            newer_version("0.9.9", &release("v1.0.0")),
            Some("1.0.0".into())
        );
    }

    #[test]
    fn test_newer_version_none_when_same_or_older() {
        assert_eq!(newer_version("0.9.0", &release("v0.9.0")), None);
        assert_eq!(newer_version("0.10.0", &release("v0.9.5")), None);
    }

    #[test]
    fn test_newer_version_ignores_drafts_prereleases_and_bad_tags() {
        let mut r = release("v9.0.0");
        r.draft = true;
        assert_eq!(newer_version("0.9.0", &r), None);
        let mut r = release("v9.0.0");
        r.prerelease = true;
        assert_eq!(newer_version("0.9.0", &r), None);
        assert_eq!(newer_version("0.9.0", &release("nightly")), None);
    }

    #[test]
    fn test_latest_release_deserializes_github_payload() {
        let json = r#"{"tag_name":"v0.9.0","name":"Flashcap v0.9.0","draft":false,"prerelease":false,"html_url":"https://github.com/cyberneura/flashcap/releases/tag/v0.9.0"}"#;
        let r: LatestRelease = serde_json::from_str(json).unwrap();
        assert_eq!(r.tag_name, "v0.9.0");
        assert!(!r.draft && !r.prerelease);
    }

    #[test]
    fn test_brew_candidates_require_the_cask_and_brew() {
        let dir = std::env::temp_dir().join(format!("flashcap-brew-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let with_cask = dir.join("with-cask");
        let without_cask = dir.join("without-cask");
        let without_brew = dir.join("without-brew");
        for prefix in [&with_cask, &without_cask] {
            std::fs::create_dir_all(prefix.join("bin")).unwrap();
            std::fs::write(prefix.join("bin/brew"), "").unwrap();
        }
        std::fs::create_dir_all(with_cask.join("Caskroom/flashcap")).unwrap();
        std::fs::create_dir_all(without_brew.join("Caskroom/flashcap")).unwrap();

        assert!(brew_candidates(&[&without_cask, &without_brew]).is_empty());
        assert_eq!(
            brew_candidates(&[&without_cask, &with_cask, &without_brew]),
            vec![with_cask.join("bin/brew")]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_cask_appdir() {
        let home = Path::new("/Users/me");
        // explicit > env > default
        let json = r#"{"default":{"appdir":"/Applications"},"env":{"appdir":"/Env"},"explicit":{"appdir":"/Explicit"}}"#;
        assert_eq!(
            cask_appdir(Some(json), Some(home)),
            PathBuf::from("/Explicit")
        );
        let json = r#"{"default":{"appdir":"/Applications"},"env":{"appdir":"~/Applications"},"explicit":{}}"#;
        assert_eq!(
            cask_appdir(Some(json), Some(home)),
            PathBuf::from("/Users/me/Applications")
        );
        let json = r#"{"default":{"appdir":"/Applications"},"env":{},"explicit":{}}"#;
        assert_eq!(
            cask_appdir(Some(json), Some(home)),
            PathBuf::from("/Applications")
        );
        // Homebrew's default when it cannot be read or is broken
        assert_eq!(
            cask_appdir(None, Some(home)),
            PathBuf::from("/Applications")
        );
        assert_eq!(
            cask_appdir(Some("{"), Some(home)),
            PathBuf::from("/Applications")
        );
    }

    // Homebrew is macOS only, and the /Users/... paths here are not absolute on Windows
    #[cfg(unix)]
    #[test]
    fn test_cask_app_paths() {
        let appdir = Path::new("/Applications");
        // Current brew: use the resolved target
        let json = r#"{"formulae":[],"casks":[{"token":"flashcap","artifacts":[{"uninstall":[{"quit":"com.cyberneura.flashcap"}]},{"app":["Flashcap.app"],"target":"/Users/me/Applications/Flashcap.app"},{"zap":[{"trash":["~/.config/flashcap"]}]}]}]}"#;
        assert_eq!(
            cask_app_paths(json, appdir, Some(Path::new("/Users/me"))),
            vec![PathBuf::from("/Users/me/Applications/Flashcap.app")]
        );
        // Older brew without target: appdir + name
        let json = r#"{"casks":[{"token":"flashcap","artifacts":[{"app":["Flashcap.app"]}]}]}"#;
        assert_eq!(
            cask_app_paths(json, appdir, Some(Path::new("/Users/me"))),
            vec![PathBuf::from("/Applications/Flashcap.app")]
        );
        let json = r#"{"casks":[{"token":"flashcap","artifacts":[{"app":["flashcap.app",{"target":"Renamed.app"}]}]}]}"#;
        assert_eq!(
            cask_app_paths(json, appdir, Some(Path::new("/Users/me"))),
            vec![PathBuf::from("/Applications/Renamed.app")]
        );
        // The source's directory is not part of the install location (only the basename)
        let json =
            r#"{"casks":[{"token":"flashcap","artifacts":[{"app":["dist/Flashcap.app"]}]}]}"#;
        assert_eq!(
            cask_app_paths(json, appdir, Some(Path::new("/Users/me"))),
            vec![PathBuf::from("/Applications/Flashcap.app")]
        );
        // ~/ in target expands to the home folder
        let json = r#"{"casks":[{"token":"flashcap","artifacts":[{"app":["Flashcap.app",{"target":"~/Apps/Flashcap.app"}]}]}]}"#;
        assert_eq!(
            cask_app_paths(json, appdir, Some(Path::new("/Users/me"))),
            vec![PathBuf::from("/Users/me/Apps/Flashcap.app")]
        );
        // Artifacts of another cask are ignored
        let json = r#"{"casks":[{"token":"other","artifacts":[{"app":["Flashcap.app"]}]}]}"#;
        assert!(cask_app_paths(json, appdir, Some(Path::new("/Users/me"))).is_empty());
        assert!(cask_app_paths("not json", appdir, None).is_empty());
    }

    #[test]
    fn test_appdir_set_only_by_env() {
        let env_only = r#"{"default":{"appdir":"/Applications"},"env":{"appdir":"/Users/me/Applications"},"explicit":{}}"#;
        assert!(appdir_set_only_by_env(Some(env_only)));
        // explicit (--appdir) is carried over by upgrade
        let explicit = r#"{"default":{"appdir":"/Applications"},"env":{"appdir":"/Users/me/Applications"},"explicit":{"appdir":"/Users/me/Applications"}}"#;
        assert!(!appdir_set_only_by_env(Some(explicit)));
        // If env equals the default, upgrade installs to the same place
        let same = r#"{"default":{"appdir":"/Applications"},"env":{"appdir":"/Applications"},"explicit":{}}"#;
        assert!(!appdir_set_only_by_env(Some(same)));
        let plain = r#"{"default":{"appdir":"/Applications"},"env":{},"explicit":{}}"#;
        assert!(!appdir_set_only_by_env(Some(plain)));
        assert!(!appdir_set_only_by_env(None));
    }

    #[test]
    fn test_cask_installs_bundle() {
        let paths = vec![PathBuf::from("/Applications/Flashcap.app")];
        assert!(cask_installs_bundle(
            &paths,
            Path::new("/Applications/Flashcap.app")
        ));
        // A copy placed elsewhere by hand is not the cask's
        assert!(!cask_installs_bundle(
            &paths,
            Path::new("/Users/me/Apps/Flashcap.app")
        ));
        assert!(!cask_installs_bundle(
            &paths,
            Path::new("/Applications/Flashcap.app.old")
        ));
        // When running under the old name (flashcap.app) of 0.8.2 and earlier, the spelling
        // differs from the tap's cask (Flashcap.app), so it does not match (brew is not run)
        assert!(!cask_installs_bundle(
            &paths,
            Path::new("/Applications/flashcap.app")
        ));
        assert!(!cask_installs_bundle(
            &[],
            Path::new("/Applications/Flashcap.app")
        ));
    }

    #[test]
    fn test_parse_cask_version() {
        assert_eq!(parse_cask_version("flashcap 0.10.0\n"), Some((0, 10, 0)));
        assert_eq!(
            parse_cask_version("flashcap 0.9.0 0.10.0\n"),
            Some((0, 10, 0))
        );
        assert_eq!(parse_cask_version("other 1.0.0\n"), None);
        assert_eq!(parse_cask_version(""), None);
    }

    #[test]
    fn test_tail_lines() {
        assert_eq!(tail_lines("a\nb\nc\n", 2), "b\nc");
        assert_eq!(tail_lines("a", 5), "a");
    }
}
