//! Local macOS CLI automation. LaunchServices runs the capture in Flashcap's TCC context.
//! No URL scheme, webview command, network listener or permission prompt is exposed here.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const INTERNAL_FLAG: &str = "--automation-request";

const HELP: &str = "Flashcap automation (macOS)\n\
  flashcap --automation-status\n\
  flashcap --list-windows\n\
  flashcap --capture-window <window-id> --output <new.png>\n\
  flashcap --capture-app <exact-owner-name> --output <new.png>\n\
All results and errors are JSON on stdout. Exit 0: success; 1: failure; 2: invalid arguments.\n\
Grant Screen & System Audio Recording to Flashcap in System Settings first.\n\
Only visible, normal windows are listed. Capture never falls back to the whole screen.\n\
The destination must not exist. No clipboard, editor or AI chat is used.\n";

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Status {},
    List {},
    Window { id: u32 },
    App { name: String },
}

#[derive(Debug, Serialize, Deserialize)]
struct Reply {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

impl Reply {
    fn success(data: Value) -> Self {
        Self {
            ok: true,
            data: Some(data),
            error: None,
        }
    }

    fn failure(code: &str, message: impl ToString) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(json!({"code": code, "message": message.to_string()})),
        }
    }
}

fn parse(args: &[String]) -> Result<(Request, Option<PathBuf>), String> {
    let mut i = 0;
    let mut request = None;
    let mut output = None;
    while i < args.len() {
        let arg = &args[i];
        let next = |i: &mut usize| -> Result<&str, String> {
            *i += 1;
            args.get(*i)
                .map(String::as_str)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("Missing value for {arg}"))
        };
        let action = match arg.as_str() {
            "--automation-status" => Some(Request::Status {}),
            "--list-windows" => Some(Request::List {}),
            "--capture-window" => {
                let id = next(&mut i)?
                    .parse::<u32>()
                    .ok()
                    .filter(|id| *id > 0)
                    .ok_or("Window ID must be a positive integer")?;
                Some(Request::Window { id })
            }
            "--capture-app" => Some(Request::App {
                name: next(&mut i)?.to_string(),
            }),
            "--output" => {
                if output.is_some() {
                    return Err("Specify --output only once".into());
                }
                output = Some(PathBuf::from(next(&mut i)?));
                None
            }
            _ => return Err(format!("Unknown automation argument: {arg}")),
        };
        if let Some(action) = action {
            if request.replace(action).is_some() {
                return Err("Specify exactly one automation action".into());
            }
        }
        i += 1;
    }
    let request = request.ok_or("Specify an automation action")?;
    let capture = matches!(request, Request::Window { .. } | Request::App { .. });
    if capture != output.is_some() {
        return Err("--output is required for captures and only valid for captures".into());
    }
    if let Some(path) = &output {
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("png"))
            != Some(true)
        {
            return Err("The destination must have a .png extension".into());
        }
    }
    Ok((request, output))
}

/// Run before the ordinary symlink launcher, also when the full .app executable path is used.
pub(crate) fn run_cli_if_requested() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--automation-help"] {
        print!("{HELP}");
        return Some(0);
    }
    if !args.iter().any(|a| {
        matches!(
            a.as_str(),
            "--automation-status" | "--list-windows" | "--capture-window" | "--capture-app"
        )
    }) {
        return None;
    }
    let (request, output) = match parse(&args) {
        Ok(plan) => plan,
        Err(e) => {
            println!(
                "{}",
                serde_json::to_string(&Reply::failure("invalid_arguments", e)).unwrap()
            );
            return Some(2);
        }
    };
    let reply = client(request, output.as_deref())
        .unwrap_or_else(|e| Reply::failure("automation_failed", e));
    let status = if reply.ok { 0 } else { 1 };
    println!("{}", serde_json::to_string(&reply).unwrap());
    Some(status)
}

fn client(request: Request, output: Option<&Path>) -> Result<Reply, String> {
    client_with_launcher(request, output, crate::cli_install::launch_automation)
}

fn client_with_launcher(
    request: Request,
    output: Option<&Path>,
    launch: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Reply, String> {
    if let Some(path) = output {
        if path.symlink_metadata().is_ok() {
            return Err("Destination already exists; choose a new file".into());
        }
        if !path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .is_dir()
        {
            return Err("Destination directory does not exist".into());
        }
    }
    // Per-request 0700 directory. The app can only write its fixed capture.png and reply files here.
    let work = private_workdir("request.json")?;
    write_new(&work.path, &serde_json::to_vec(&request).unwrap()).map_err(|e| e.to_string())?;
    launch(&work.path.canonicalize().map_err(|e| e.to_string())?)?;
    let dir = work.path.parent().unwrap();
    let reply_path = dir.join("reply.json");
    let start = Instant::now();
    while !reply_path.exists() {
        if start.elapsed() > Duration::from_secs(60) {
            return Err("Timed out waiting for Flashcap. Check that the installed app supports automation and can launch in a GUI session".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut reply: Reply =
        serde_json::from_slice(&fs::read(reply_path).map_err(|e| e.to_string())?)
            .map_err(|e| format!("Invalid Flashcap reply: {e}"))?;
    if reply.ok {
        if let Some(output) = output {
            let data = fs::read(dir.join("capture.png")).map_err(|e| e.to_string())?;
            save_capture(output, &data).map_err(|e| format!("Could not save capture: {e}"))?;
            let path = output.canonicalize().map_err(|e| e.to_string())?;
            if let Some(data) = reply.data.as_mut() {
                data["path"] = json!(path);
            }
        }
    }
    Ok(reply)
}

fn write_new(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    clear_acl(&file)?;
    file.write_all(data)
}

/// Clear inherited macOS ACLs on the open descriptor before any screenshot bytes are written.
fn clear_acl(file: &fs::File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    extern "C" {
        fn acl_init(count: libc::c_int) -> *mut libc::c_void;
        fn acl_set_fd_np(fd: libc::c_int, acl: *mut libc::c_void, kind: libc::c_int)
            -> libc::c_int;
        fn acl_free(acl: *mut libc::c_void) -> libc::c_int;
    }
    let acl = unsafe { acl_init(0) };
    if acl.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    let result = unsafe { acl_set_fd_np(file.as_raw_fd(), acl, 0x100) }; // ACL_TYPE_EXTENDED
    let error = (result != 0).then(std::io::Error::last_os_error);
    unsafe {
        acl_free(acl);
    }
    match error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Stage on the destination filesystem, then publish with macOS's exclusive rename. A failed
/// write never leaves a partial image at the final name, and a racing destination is preserved.
fn save_capture(output: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let work = crate::reserve_private_workdir(parent, ".flashcap-save", "image.png")?;
    clear_acl(&fs::File::open(work.path.parent().unwrap()).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    write_new(&work.path, bytes).map_err(|e| e.to_string())?;
    let from =
        std::ffi::CString::new(work.path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let to = std::ffi::CString::new(output.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

/// Resolve the OS-provided user temp directory, independently of the caller's TMPDIR override.
fn automation_root() -> Result<PathBuf, String> {
    use std::os::unix::ffi::OsStringExt;
    let length = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, std::ptr::null_mut(), 0) };
    if length <= 1 {
        return Err("Could not resolve the macOS user temp directory".into());
    }
    let mut bytes = vec![0u8; length];
    if unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            bytes.as_mut_ptr().cast(),
            length,
        )
    } != length
    {
        return Err("Could not resolve the macOS user temp directory".into());
    }
    bytes.pop();
    let base = PathBuf::from(std::ffi::OsString::from_vec(bytes)).join("flashcap-automation");
    crate::create_private_dir(&base).map_err(|e| e.to_string())?;
    crate::reject_if_others_can_meddle(&base).map_err(|e| e.to_string())?;
    let meta = fs::symlink_metadata(&base).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() || meta.mode() & 0o077 != 0 {
        return Err("Automation temp directory is not private".into());
    }
    clear_acl(&fs::File::open(&base).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    base.canonicalize().map_err(|e| e.to_string())
}

fn private_workdir(name: &str) -> Result<crate::PrivateWorkdir, String> {
    let work = crate::reserve_private_workdir(&automation_root()?, "automation", name)?;
    clear_acl(&fs::File::open(work.path.parent().unwrap()).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    Ok(work)
}

pub(crate) fn internal_request(args: &[String]) -> Option<PathBuf> {
    match args {
        [flag, path] if flag == INTERNAL_FLAG => Some(PathBuf::from(path)),
        _ => None,
    }
}

/// Only accept the fixed request name under our private temp root, owned by this user, with no
/// symlink components. Unknown fields and oversized requests are rejected before any capture.
fn validate_request(path: &Path) -> Result<PathBuf, String> {
    let root = automation_root()?;
    let canonical = path.canonicalize().map_err(|e| e.to_string())?;
    if path != canonical || canonical.file_name().and_then(|s| s.to_str()) != Some("request.json") {
        return Err("Invalid automation request path".into());
    }
    let dir = canonical.parent().ok_or("Invalid request directory")?;
    if dir.parent() != Some(root.as_path())
        || !dir
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("automation-")
    {
        return Err("Request is outside Flashcap's private automation directory".into());
    }
    for entry in [dir, canonical.as_path()] {
        let meta = fs::symlink_metadata(entry).map_err(|e| e.to_string())?;
        if meta.uid() != unsafe { libc::getuid() } || meta.mode() & 0o077 != 0 {
            return Err("Automation requests must be private and owned by the current user".into());
        }
    }
    if !fs::metadata(&canonical)
        .map_err(|e| e.to_string())?
        .is_file()
    {
        return Err("Request must be a regular file".into());
    }
    Ok(dir.to_path_buf())
}

pub(crate) fn serve(app: tauri::AppHandle, path: PathBuf) {
    tauri::async_runtime::spawn(async move {
        if let Ok(dir) = validate_request(&path) {
            // Claim once, including when single-instance receives the same request twice.
            if write_new(&dir.join("claimed"), b"").is_ok() {
                let reply = match read_request(&path) {
                    Ok(request) => execute(&app, request, &dir).await,
                    Err(e) => Reply::failure("invalid_request", e),
                };
                let bytes = serde_json::to_vec(&reply).unwrap();
                if write_new(&dir.join("reply.tmp"), &bytes).is_ok() {
                    let _ = fs::rename(dir.join("reply.tmp"), dir.join("reply.json"));
                }
            }
        }
    });
}

fn read_request(path: &Path) -> Result<Request, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(4097)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 4096 {
        return Err("Request exceeds 4096 bytes".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn screen_recording_granted() -> bool {
    // This function was introduced in 10.15. Do not strongly link it: Flashcap also supports
    // older macOS versions, which have no Screen Recording permission to request.
    let symbol = unsafe {
        libc::dlsym(
            libc::RTLD_DEFAULT,
            b"CGPreflightScreenCaptureAccess\0".as_ptr().cast(),
        )
    };
    if symbol.is_null() {
        return true;
    }
    let preflight: unsafe extern "C" fn() -> bool = unsafe { std::mem::transmute(symbol) };
    unsafe { preflight() }
}

async fn execute(app: &tauri::AppHandle, request: Request, dir: &Path) -> Reply {
    let granted = screen_recording_granted();
    if matches!(request, Request::Status {}) {
        return Reply::success(
            json!({"screen_recording_granted": granted, "capture_process": "Flashcap", "pid": std::process::id(), "platform": "macos"}),
        );
    }
    if !granted {
        return Reply::failure("screen_recording_denied", "Grant Screen & System Audio Recording to Flashcap in System Settings > Privacy & Security, then quit and reopen Flashcap. No permission was requested or changed.");
    }
    let windows = crate::video::list_capture_windows();
    if matches!(request, Request::List {}) {
        return Reply::success(json!({"windows": windows}));
    }
    if crate::is_capturing_or_recording(app) {
        return Reply::failure("busy", "Flashcap is already capturing or recording");
    }
    let window = match select_window(&windows, &request) {
        Ok(window) => window,
        Err(e) => return Reply::failure("window_not_found", e),
    };
    let _guard = crate::CaptureInProgress::start();
    let path = dir.join("capture.png");
    let capture = tokio::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", "-o", "-l", &window.id.to_string()])
        .arg(&path)
        .kill_on_drop(true)
        .output();
    let result = match tokio::time::timeout(Duration::from_secs(15), capture).await {
        Ok(Ok(output)) if output.status.success() => image::image_dimensions(&path)
            .map(|(width, height)| Reply::success(json!({"width": width, "height": height, "window_id": window.id, "app": window.app})))
            .unwrap_or_else(|e| Reply::failure("invalid_image", e)),
        Ok(Ok(output)) => Reply::failure("capture_failed", String::from_utf8_lossy(&output.stderr).trim()),
        Ok(Err(e)) => Reply::failure("capture_failed", e),
        Err(_) => Reply::failure("capture_timeout", "Capture did not finish within 15 seconds"),
    };
    result
}

fn select_window<'a>(
    windows: &'a [crate::video::CaptureWindow],
    request: &Request,
) -> Result<&'a crate::video::CaptureWindow, String> {
    windows.iter().filter(|w| match request {
        Request::Window { id } => w.id == *id,
        Request::App { name } => w.app.eq_ignore_ascii_case(name),
        _ => false,
    }).max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
        .ok_or_else(|| "No matching visible, normal window. Use --list-windows and choose a window ID; the full screen will not be captured".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn accepts_only_one_action_and_explicit_png_destination() {
        assert_eq!(
            parse(&args(&["--capture-window", "42", "--output", "a b.png"])).unwrap(),
            (Request::Window { id: 42 }, Some("a b.png".into()))
        );
        for bad in [
            vec!["--capture-window", "0", "--output", "x.png"],
            vec!["--capture-app", "Demo"],
            vec!["--list-windows", "--output", "x.png"],
            vec!["--automation-status", "--capture"],
            vec!["--list-windows", "--automation-status"],
            vec!["--capture-window", "1", "--output", "x.jpg"],
        ] {
            assert!(parse(&args(&bad)).is_err(), "{bad:?}");
        }
        assert!(parse(&args(&["--automation-status"])).is_ok());
    }

    #[test]
    fn internal_request_is_only_local_argv() {
        assert!(internal_request(&args(&[INTERNAL_FLAG, "/request.json"])).is_some());
        assert!(
            internal_request(&args(&["flashcap://automation-request?path=/request.json"]))
                .is_none()
        );
        assert!(internal_request(&args(&[INTERNAL_FLAG, "/request.json", "--capture"])).is_none());
        assert!(serde_json::from_str::<Request>(
            r#"{"command":"window","id":1,"output":"/elsewhere"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<Request>(r#"{"command":"status","extra":1}"#).is_err());
        assert!(serde_json::from_str::<Request>(r#"{"command":"list","extra":1}"#).is_err());
    }

    #[test]
    fn atomic_save_preserves_existing_destinations_and_clears_inherited_acl() {
        let work = private_workdir("output.png").unwrap();
        save_capture(&work.path, b"first").unwrap();
        assert!(save_capture(&work.path, b"second").is_err());
        assert_eq!(fs::read(&work.path).unwrap(), b"first");
        let link = work.path.with_file_name("link.png");
        std::os::unix::fs::symlink(&work.path, &link).unwrap();
        assert!(save_capture(&link, b"second").is_err());
        let acl_parent = work.path.with_file_name("acl-parent");
        fs::create_dir(&acl_parent).unwrap();
        let status = std::process::Command::new("/bin/chmod").args(["+a", "everyone allow read,readattr,readextattr,readsecurity,file_inherit,directory_inherit"]).arg(&acl_parent).status().unwrap();
        assert!(status.success());
        let output = acl_parent.join("private.png");
        save_capture(&output, b"private").unwrap();
        let listing = std::process::Command::new("/bin/ls")
            .args(["-le"])
            .arg(&output)
            .output()
            .unwrap();
        assert!(listing.status.success());
        assert!(!String::from_utf8_lossy(&listing.stdout).contains("everyone"));
        assert_eq!(fs::metadata(output).unwrap().mode() & 0o777, 0o600);
    }

    #[test]
    fn destination_is_private_and_never_overwritten_or_followed() {
        let work = crate::create_private_workdir("automation-test", "output.png").unwrap();
        write_new(&work.path, b"original").unwrap();
        assert!(write_new(&work.path, b"replaced").is_err());
        assert_eq!(fs::read(&work.path).unwrap(), b"original");
        assert_eq!(fs::metadata(&work.path).unwrap().mode() & 0o777, 0o600);
        let link = work.path.with_extension("link");
        std::os::unix::fs::symlink(&work.path, &link).unwrap();
        assert!(write_new(&link, b"replaced").is_err());
    }

    #[test]
    fn request_must_be_private_under_the_private_temp_root() {
        let work = private_workdir("request.json").unwrap();
        write_new(&work.path, br#"{"command":"status"}"#).unwrap();
        assert!(validate_request(&work.path.canonicalize().unwrap()).is_ok());
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&work.path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(validate_request(&work.path.canonicalize().unwrap()).is_err());
    }

    #[test]
    fn selects_exact_window_or_largest_matching_app_without_screen_fallback() {
        let window = |id, app: &str, width| crate::video::CaptureWindow {
            id,
            pid: 123,
            app: app.into(),
            title: String::new(),
            x: 0.0,
            y: 0.0,
            width,
            height: 100.0,
        };
        let windows = vec![
            window(1, "Demo", 100.0),
            window(2, "Demo", 200.0),
            window(3, "Other", 300.0),
        ];
        assert_eq!(
            select_window(&windows, &Request::Window { id: 1 })
                .unwrap()
                .id,
            1
        );
        assert_eq!(
            select_window(
                &windows,
                &Request::App {
                    name: "demo".into()
                }
            )
            .unwrap()
            .id,
            2
        );
        assert!(select_window(&windows, &Request::App { name: "Dem".into() }).is_err());
        assert!(select_window(&windows, &Request::Window { id: 999 }).is_err());
    }

    #[test]
    fn client_round_trip_saves_only_success_and_preserves_racing_destinations() {
        let work = crate::create_private_workdir("automation-test", "new image.png").unwrap();
        let reply = client_with_launcher(Request::Window { id: 42 }, Some(&work.path), |path| {
            let dir = validate_request(path)?;
            assert_eq!(read_request(path)?, Request::Window { id: 42 });
            write_new(&dir.join("capture.png"), b"test-image").unwrap();
            write_new(
                &dir.join("reply.json"),
                &serde_json::to_vec(&Reply::success(json!({"width": 10, "height": 20}))).unwrap(),
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        assert!(reply.ok);
        assert_eq!(fs::read(&work.path).unwrap(), b"test-image");
        assert_eq!(
            reply.data.unwrap()["path"],
            json!(work.path.canonicalize().unwrap())
        );

        let other = work.path.with_file_name("racing.png");
        let result = client_with_launcher(Request::Window { id: 42 }, Some(&other), |path| {
            let dir = validate_request(path)?;
            write_new(&dir.join("capture.png"), b"new-image").unwrap();
            write_new(&other, b"keep").unwrap();
            write_new(
                &dir.join("reply.json"),
                &serde_json::to_vec(&Reply::success(json!({}))).unwrap(),
            )
            .unwrap();
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(other).unwrap(), b"keep");

        let denied = work.path.with_file_name("denied.png");
        let result = client_with_launcher(
            Request::App {
                name: "Demo".into(),
            },
            Some(&denied),
            |path| {
                let dir = validate_request(path)?;
                write_new(
                    &dir.join("reply.json"),
                    &serde_json::to_vec(&Reply::failure(
                        "screen_recording_denied",
                        "permission required",
                    ))
                    .unwrap(),
                )
                .unwrap();
                Ok(())
            },
        )
        .unwrap();
        assert!(!result.ok);
        assert!(!denied.exists());
        assert_eq!(result.error.unwrap()["code"], "screen_recording_denied");
    }
}
