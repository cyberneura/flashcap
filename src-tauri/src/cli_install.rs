//! The `flashcap` command on the PATH (macOS only).
//!
//! Install Command Line Tools… in the app menu puts a symlink to the executable inside the `.app`
//! at [`CLI_LINK_PATH`]. When launched through that symlink, the GUI is not run in the terminal;
//! LaunchServices is asked to launch it again instead ([`launch_app`]).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const CLI_LINK_PATH: &str = "/usr/local/bin/flashcap";

/// Launched through a symlink such as [`CLI_LINK_PATH`] = launched from the command line.
/// Running the `.app` executable as is leaves the GUI attached to the terminal (closing it kills
/// the app), so in that case LaunchServices launches it
pub fn invoked_via_symlink() -> bool {
    std::env::current_exe()
        .and_then(|path| path.symlink_metadata())
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
}

/// How to hand the launch to LaunchServices
#[derive(Debug, PartialEq)]
enum Launch {
    /// No arguments. If already running, just bring it to the front
    Plain,
    /// Every argument is an existing file. Passed with `open -a`, they arrive as `RunEvent::Opened`
    /// whether the app is running or cold-starting (the same route as Finder's "Open With")
    Files(Vec<String>),
    /// Contains `--capture` etc. Passed to a new process with `open -n --args`, and if the app is
    /// running, single-instance forwards them to that instance
    Args(Vec<String>),
}

/// The relaunched process's cwd is `/`, so existing paths are made absolute here.
/// Arguments starting with `-` are treated as options, not paths (even if the working folder has a
/// file named `--capture`, it is passed as the capture instruction. An image whose name starts
/// with `-` can be opened by writing `./-a.png`)
fn plan_launch(args: &[String], cwd: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Launch {
    if args.is_empty() {
        return Launch::Plain;
    }
    let absolute = |arg: &String| -> Option<String> {
        if arg.starts_with('-') {
            return None;
        }
        let path = Path::new(arg);
        let full = match cwd {
            Some(cwd) if path.is_relative() => cwd.join(path),
            _ => path.to_path_buf(),
        };
        exists(&full).then(|| full.to_string_lossy().into_owned())
    };
    let files: Vec<Option<String>> = args.iter().map(absolute).collect();
    if files.iter().all(Option::is_some) {
        return Launch::Files(files.into_iter().flatten().collect());
    }
    Launch::Args(
        args.iter()
            .zip(files)
            .map(|(arg, file)| file.unwrap_or_else(|| arg.clone()))
            .collect(),
    )
}

/// Returns the exit code
pub fn run_client() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().ok();
    let launch = plan_launch(&args, cwd.as_deref(), Path::exists);
    match launch_app(launch) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("flashcap: {e}");
            1
        }
    }
}

/// Starts a new process of this app without arguments, for Check for Updates…. `-n` because this
/// process is still running (exiting), and without it `open` would only bring it to the front
pub fn relaunch() -> Result<(), String> {
    launch_app(Launch::Args(Vec::new()))
}

/// Automation must run as a LaunchServices application, even when the client used the full
/// executable path. `-g` leaves the target app in front; `-n` forwards argv via single-instance.
#[cfg(target_os = "macos")]
pub(crate) fn launch_automation(request: &Path) -> Result<(), String> {
    let bundle = running_app_bundle().ok_or("Automation requires a built Flashcap.app bundle")?;
    let mut child = Command::new("/usr/bin/open")
        .args(["-g", "-n"]).arg(bundle).arg("--args")
        .arg("--automation-request").arg(request)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|e| format!("Failed to launch Flashcap: {e}"))?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return if status.success() { Ok(()) } else { Err(format!("open exited with {status}")) },
            Ok(None) if start.elapsed() < std::time::Duration::from_secs(10) => std::thread::sleep(std::time::Duration::from_millis(50)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match result { Err(e) => format!("Failed to wait for open: {e}"), _ => "LaunchServices did not respond within 10 seconds".into() });
            }
        }
    }
}

fn launch_app(launch: Launch) -> Result<(), String> {
    let executable = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|e| format!("Failed to locate the application: {e}"))?;

    let Some(bundle) = app_bundle(&executable) else {
        // A development build (outside a .app). If already running, single-instance hands over
        // the arguments and this ends
        let args = match launch {
            Launch::Plain => Vec::new(),
            Launch::Files(args) | Launch::Args(args) => args,
        };
        Command::new(&executable)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to start {}: {e}", executable.display()))?;
        return Ok(());
    };

    let mut command = Command::new("/usr/bin/open");
    match launch {
        Launch::Plain => {
            command.arg(&bundle);
        }
        Launch::Files(files) => {
            command.arg("-a").arg(&bundle).args(files);
        }
        // open does not pass arguments to a running app, it only brings it to the front, so use -n
        // for a new process
        Launch::Args(args) => {
            command.arg("-n").arg(&bundle).arg("--args").args(args);
        }
    }
    let status = command
        .status()
        .map_err(|e| format!("Failed to run open: {e}"))?;
    if !status.success() {
        return Err(format!("open exited with {status}"));
    }
    Ok(())
}

/// The `.app` this process runs from; None for a development build
pub fn running_app_bundle() -> Option<PathBuf> {
    let executable = std::env::current_exe().and_then(|path| path.canonicalize()).ok()?;
    app_bundle(&executable)
}

/// The `<name>.app` of `<name>.app/Contents/MacOS/<executable>`
fn app_bundle(executable: &Path) -> Option<PathBuf> {
    let macos = executable.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app";
    is_bundle.then(|| bundle.to_path_buf())
}

/// Install Command Line Tools… in the app menu. /usr/local/bin is often owned by root, so if it
/// cannot be written, the administrator password is asked for to create the link
pub fn install() -> Result<String, String> {
    let executable = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|e| format!("Failed to locate the application: {e}"))?;
    check_install_source(&executable)?;
    let link = Path::new(CLI_LINK_PATH);
    // Do not overwrite something else (a symlink is replaced, as one we created earlier)
    if let Ok(metadata) = link.symlink_metadata() {
        if !metadata.file_type().is_symlink() {
            return Err(format!(
                "{CLI_LINK_PATH} already exists and is not a symlink."
            ));
        }
    }

    let script = install_script(&executable, link);
    let as_user = Command::new("/bin/sh")
        .arg("-c")
        .arg(&script)
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("Failed to run sh: {e}"))?;
    // It was replaced by something else after the check above. Asking for the password would not
    // change the result
    if as_user.code() == Some(EXISTS_EXIT_CODE) {
        return Err(format!(
            "{CLI_LINK_PATH} already exists and is not a symlink."
        ));
    }
    if !as_user.success() {
        let output = Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(format!(
                "do shell script \"{}\" with administrator privileges",
                applescript_escape(&script)
            ))
            .output()
            .map_err(|e| format!("Failed to run osascript: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
    }
    Ok(format!(
        "{CLI_LINK_PATH} -> {}\n\nRun `flashcap <image>` to open an image, or `flashcap --capture` to start a capture.",
        executable.display()
    ))
}

/// An app launched while still carrying the quarantine attribute (App Translocation: opened
/// directly from where it was downloaded or from the dmg) runs from a random read-only location on
/// every launch, so the link would break the next time
fn check_install_source(executable: &Path) -> Result<(), String> {
    if executable.to_string_lossy().contains("/AppTranslocation/") {
        return Err(
            "Move Flashcap to the Applications folder, open it from there, and try again."
                .to_string(),
        );
    }
    Ok(())
}

const EXISTS_EXIT_CODE: i32 = 3;

/// The script itself also checks that nothing other than a symlink is there. The check in
/// `install` runs before the script (long before, with the password prompt in between), so root's
/// `ln -sf` would delete a file created in the meantime (or create the link inside it, for a
/// directory). A free path is linked without `-f`, so if something appears after the check, `ln`
/// fails instead of deleting it. Only an existing symlink is replaced with `-f`.
/// Only root can swap in a file between that check and the replacement (microseconds)
/// (the script runs as root only when the user cannot write to /usr/local/bin), and POSIX has no
/// "replace only if it is a symlink" operation, so this gap cannot be closed
fn install_script(executable: &Path, link: &Path) -> String {
    let link = link.to_string_lossy();
    let directory = Path::new(link.as_ref())
        .parent()
        .unwrap()
        .to_string_lossy()
        .to_string();
    format!(
        "if [ -L {link_q} ]; then ln -sfn {target_q} {link_q}; elif [ -e {link_q} ]; then echo {message} >&2; exit {EXISTS_EXIT_CODE}; else mkdir -p {dir_q} && ln -s {target_q} {link_q}; fi",
        dir_q = sh_quote(&directory),
        target_q = sh_quote(&executable.to_string_lossy()),
        link_q = sh_quote(&link),
        message = sh_quote(&format!("{link} already exists and is not a symlink.")),
    )
}

fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn applescript_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

// macOS-only code. The tests use Unix paths, symlinks and /bin/sh, so they do not run on Windows
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    // a.png, /tmp/b.png and a file named --capture in the working folder exist
    fn exists(path: &Path) -> bool {
        path == Path::new("/work/a.png")
            || path == Path::new("/tmp/b.png")
            || path == Path::new("/work/--capture")
    }

    #[test]
    fn plan_launch_opens_existing_files_through_launch_services() {
        // Arrange
        let cwd = Path::new("/work");

        // Act
        let launch = plan_launch(&args(&["a.png", "/tmp/b.png"]), Some(cwd), exists);

        // Assert: relative paths become absolute against the caller's cwd
        assert_eq!(launch, Launch::Files(args(&["/work/a.png", "/tmp/b.png"])));
    }

    #[test]
    fn plan_launch_passes_options_as_arguments_with_absolute_paths() {
        // Arrange
        let cwd = Path::new("/work");

        // Act
        let launch = plan_launch(&args(&["--capture", "a.png"]), Some(cwd), exists);

        // Assert: --capture stays an option even if a file has the same name
        assert_eq!(launch, Launch::Args(args(&["--capture", "/work/a.png"])));
        assert_eq!(
            plan_launch(&args(&["--capture"]), Some(cwd), exists),
            Launch::Args(args(&["--capture"]))
        );
    }

    #[test]
    fn plan_launch_without_arguments_just_launches() {
        assert_eq!(
            plan_launch(&[], Some(Path::new("/work")), exists),
            Launch::Plain
        );
        // A missing file is passed with --args (collect_image_args drops it after launch)
        assert_eq!(
            plan_launch(&args(&["missing.png"]), Some(Path::new("/work")), exists),
            Launch::Args(args(&["missing.png"]))
        );
    }

    #[test]
    fn app_bundle_finds_the_enclosing_app() {
        assert_eq!(
            app_bundle(Path::new(
                "/Applications/Flashcap.app/Contents/MacOS/flashcap"
            )),
            Some(PathBuf::from("/Applications/Flashcap.app"))
        );
        assert_eq!(
            app_bundle(Path::new("/repo/src-tauri/target/debug/flashcap")),
            None
        );
    }

    #[test]
    fn check_install_source_rejects_a_translocated_app() {
        let translocated = Path::new(
            "/private/var/folders/x/AppTranslocation/1234/d/Flashcap.app/Contents/MacOS/flashcap",
        );
        let installed = Path::new("/Applications/Flashcap.app/Contents/MacOS/flashcap");

        assert!(check_install_source(translocated).is_err());
        assert!(check_install_source(installed).is_ok());
    }

    #[test]
    fn install_script_quotes_paths_for_applescript_and_sh() {
        // Arrange: the path has spaces and quotes
        let executable =
            Path::new("/Applications/My \"Cap\" Tools's/Flashcap.app/Contents/MacOS/flashcap");

        // Act
        let script = install_script(executable, Path::new(CLI_LINK_PATH));
        let escaped = applescript_escape(&script);

        // Assert: inside the AppleScript string, " and \ are not read as a terminator or an escape
        assert!(script.ends_with(
            "else mkdir -p '/usr/local/bin' && ln -s '/Applications/My \"Cap\" Tools'\\''s/Flashcap.app/Contents/MacOS/flashcap' '/usr/local/bin/flashcap'; fi"
        ));
        assert!(!escaped
            .replace("\\\\", "")
            .replace("\\\"", "")
            .contains(['"', '\\']));
    }

    fn run_install_script(link: &Path) -> std::process::ExitStatus {
        Command::new("/bin/sh")
            .arg("-c")
            .arg(install_script(Path::new("/target/flashcap"), link))
            .stderr(Stdio::null())
            .status()
            .unwrap()
    }

    /// An empty directory per test (tempfile is not used, to avoid adding a dev-dependency)
    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "flashcap-cli-install-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn read_link(path: &Path) -> String {
        std::fs::read_link(path)
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn install_script_creates_or_replaces_a_symlink() {
        // Arrange: one path is empty, the other has the link from an earlier install
        let dir = temp_dir("replace");
        let fresh = dir.join("bin").join("flashcap");
        let earlier = dir.join("earlier");
        std::os::unix::fs::symlink("/old/flashcap", &earlier).unwrap();

        // Act
        let fresh_status = run_install_script(&fresh);
        let earlier_status = run_install_script(&earlier);

        // Assert
        assert!(fresh_status.success());
        assert!(earlier_status.success());
        assert_eq!(read_link(&fresh), "/target/flashcap");
        assert_eq!(read_link(&earlier), "/target/flashcap");
    }

    #[test]
    fn install_script_leaves_a_file_or_directory_alone() {
        // Arrange: a regular file and a real directory exist
        let dir = temp_dir("keep");
        let file = dir.join("file");
        std::fs::write(&file, "keep").unwrap();
        let directory = dir.join("directory");
        std::fs::create_dir(&directory).unwrap();

        // Act
        let file_status = run_install_script(&file);
        let directory_status = run_install_script(&directory);

        // Assert: neither is replaced, and no link is created inside the directory
        assert_eq!(file_status.code(), Some(EXISTS_EXIT_CODE));
        assert_eq!(directory_status.code(), Some(EXISTS_EXIT_CODE));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep");
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
    }
}
