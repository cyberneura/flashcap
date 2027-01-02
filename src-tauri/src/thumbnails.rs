//! Thumbnail browser in the left sidebar (CYBERNEURA-DEV-995)
//!
//! Lists the images directly inside the save folder (the save folder in Preferences), newest
//! first, and builds and returns thumbnails. Showing, clicking and dragging are the frontend's job
//! (`src/lib/ThumbnailSidebar.svelte`); this module only reads.
//!
//! - **Thumbnails are only made for files directly inside the save folder.** Even if the frontend
//!   passes an arbitrary path, this is not a way to read and return images from elsewhere (it is
//!   kept to the same scope as the list).
//! - **Symlinks are neither listed nor thumbnailed.** So that a link placed in the save folder
//!   cannot be used to read files outside the folder.
//! - **Move to Trash (CYBERNEURA-DEV-1590)** is the only thing here that changes files: the
//!   same "directly inside the save folder, not a symlink" check (`resolve_within`) runs before
//!   anything is moved, the file goes to the OS Trash (never deleted outright, so it can be put
//!   back from there), and its editable project (`flashcap-projects/<name>/`) is removed with it.
//! - The full-size image is not shown directly through the asset protocol. That would widen the
//!   scope to the save folder (which can be any folder), and would also make the WebView load dozens
//!   of Retina screenshots at full size.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;

/// Maximum number of entries in the list. Keeps the cost of building the list down even for a
/// folder where thousands of screenshots have piled up (macOS's default save location = Desktop, etc.)
const LIST_LIMIT: usize = 300;

/// Long side of a thumbnail (px). Large enough to draw the sidebar width (224 logical px) at close to 1x on Retina
const THUMBNAIL_MAX: u32 = 400;

#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct SavedImage {
    pub path: String,
    pub name: String,
    /// Creation time (UNIX ms). The modification time on file systems where the creation time is unavailable
    pub created_ms: u64,
    /// Modification time (UNIX ms). Changes when annotations are written back, so the frontend uses it to regenerate thumbnails
    pub modified_ms: u64,
    pub size: u64,
}

fn to_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Returns up to limit image files directly inside dir, newest creation time first
///
/// Unreadable entries are skipped (one entry does not fail the whole list).
fn list_images_in(dir: &Path, limit: usize) -> Result<Vec<SavedImage>, String> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| format!("Failed to read '{}': {}", dir.display(), e))?;

    let mut images: Vec<SavedImage> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let path = entry.path();
            // DirEntry::metadata does not follow symlinks. Links are dropped here
            let meta = entry.metadata().ok()?;
            if !meta.is_file() || !crate::is_supported_image_path(&path) {
                return None;
            }
            let modified = meta.modified().ok()?;
            let created = meta.created().unwrap_or(modified);
            Some(SavedImage {
                name: entry.file_name().to_string_lossy().to_string(),
                path: path.to_string_lossy().to_string(),
                created_ms: to_millis(created),
                modified_ms: to_millis(modified),
                size: meta.len(),
            })
        })
        .collect();

    // Use reverse name order as the secondary key so captures taken in the same second keep a
    // stable order (flashcap-<datetime>.png sorts by name = capture order)
    images.sort_by(|a, b| {
        b.created_ms
            .cmp(&a.created_ms)
            .then_with(|| b.name.cmp(&a.name))
    });
    images.truncate(limit);
    Ok(images)
}

/// If path is a regular file (not a symlink) directly inside save_dir, returns its real path
///
/// save_dir must already be canonicalized.
fn resolve_within(save_dir: &Path, path: &str) -> Result<PathBuf, String> {
    let given = Path::new(path);
    let meta = std::fs::symlink_metadata(given)
        .map_err(|e| format!("Failed to read '{}': {}", path, e))?;
    if !meta.is_file() {
        return Err(format!("'{}' is not a regular file", path));
    }
    let target =
        dunce::canonicalize(given).map_err(|e| format!("Failed to resolve '{}': {}", path, e))?;
    if target.parent() != Some(save_dir) {
        return Err(format!(
            "'{}' is not in the save directory '{}'",
            target.display(),
            save_dir.display()
        ));
    }
    Ok(target)
}

/// Returns, as a data URL, a PNG of the image shrunk to fit within THUMBNAIL_MAX on its long side
fn make_thumbnail(path: &Path) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();

    let img = if ext == "heic" || ext == "heif" {
        let (png, _, _) = crate::convert_heic_to_png(&path.to_string_lossy())?;
        image::load_from_memory(&png)
    } else {
        image::ImageReader::open(path)
            .map_err(|e| format!("Failed to open image: {}", e))?
            .with_guessed_format()
            .map_err(|e| format!("Failed to read image: {}", e))?
            .decode()
    }
    .map_err(|e| format!("Failed to decode image: {}", e))?;

    // Do not enlarge images that are already small
    let thumb = if img.width() > THUMBNAIL_MAX || img.height() > THUMBNAIL_MAX {
        img.thumbnail(THUMBNAIL_MAX, THUMBNAIL_MAX)
    } else {
        img
    };

    let mut buf = std::io::Cursor::new(Vec::new());
    thumb
        .write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|e| format!("Failed to encode thumbnail: {}", e))?;
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(buf.into_inner())
    ))
}

/// Returns the images in the save folder, newest first
#[tauri::command]
pub(crate) async fn list_saved_images(app: tauri::AppHandle) -> Result<Vec<SavedImage>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Return the real path. load_image_file canonicalizes the path of the image it opens, so if
        // the save folder contains a symlink or .., the lexical path would not match "the image open
        // now" (the write back before a drag is skipped, and the file without annotations is handed over)
        let dir = dunce::canonicalize(crate::prepare_save_directory(&app)?)
            .map_err(|e| format!("Failed to resolve save directory: {}", e))?;
        list_images_in(&dir, LIST_LIMIT)
    })
    .await
    .map_err(|e| format!("Failed to list saved images: {}", e))?
}

/// Returns a thumbnail, as a data URL, of an image directly inside the save folder
#[tauri::command]
pub(crate) async fn saved_image_thumbnail(
    app: tauri::AppHandle,
    path: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let save_dir = dunce::canonicalize(crate::prepare_save_directory(&app)?)
            .map_err(|e| format!("Failed to resolve save directory: {}", e))?;
        let target = resolve_within(&save_dir, &path)?;
        make_thumbnail(&target)
    })
    .await
    .map_err(|e| format!("Failed to make a thumbnail: {}", e))?
}

/// What happened to each path given to [`trash_saved_images`]
#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct TrashOutcome {
    /// Paths that are now in the Trash (as given, so the frontend can match them)
    pub trashed: Vec<String>,
    /// One line per path that was refused or could not be moved
    pub errors: Vec<String>,
    /// Images that went to the Trash but whose editable project could not be removed
    pub warnings: Vec<String>,
}

/// Moves each path to the Trash with `move_to_trash`, after checking it is a regular file directly
/// inside `save_dir` (canonical). A refused path is never handed to `move_to_trash`. One failure
/// does not stop the others
fn trash_within(
    save_dir: &Path,
    paths: &[String],
    mut move_to_trash: impl FnMut(&Path) -> Result<(), String>,
) -> TrashOutcome {
    let mut outcome = TrashOutcome {
        trashed: vec![],
        errors: vec![],
        warnings: vec![],
    };
    for path in paths {
        let target = match resolve_within(save_dir, path) {
            Ok(target) => target,
            Err(e) => {
                outcome.errors.push(e);
                continue;
            }
        };
        if !crate::is_supported_image_path(&target) {
            outcome.errors.push(format!(
                "'{}' is not an image Flashcap lists",
                target.display()
            ));
            continue;
        }
        if let Err(e) = move_to_trash(&target) {
            outcome.errors.push(format!(
                "Could not move '{}' to the Trash: {}",
                target.display(),
                e
            ));
            continue;
        }
        outcome.trashed.push(path.clone());
        if let Err(e) = crate::projects::remove_for_trashed_image(save_dir, &target) {
            outcome.warnings.push(e);
        }
    }
    outcome
}

/// macOS: NSFileManager's trashItemAtURL, which moves the file into the Trash. Apple documents
/// only the move; whether Finder offers "Put Back" for it is not guaranteed
#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use objc::runtime::{Object, BOOL, NO};
    use objc::{class, msg_send, sel, sel_impl};
    use std::ffi::CStr;

    let path = path
        .to_str()
        .ok_or_else(|| "the path is not valid UTF-8".to_string())?;
    // UTF-8 = NSUTF8StringEncoding
    const UTF8: usize = 4;
    unsafe {
        // Called from a blocking worker thread, which has no autorelease pool of its own
        let pool: *mut Object = msg_send![class!(NSAutoreleasePool), new];
        let ns_path: *mut Object = msg_send![class!(NSString), alloc];
        let ns_path: *mut Object =
            msg_send![ns_path, initWithBytes: path.as_ptr() length: path.len() encoding: UTF8];
        let result = if ns_path.is_null() {
            Err("the path could not be converted".to_string())
        } else {
            let url: *mut Object = msg_send![class!(NSURL), fileURLWithPath: ns_path];
            let manager: *mut Object = msg_send![class!(NSFileManager), defaultManager];
            let mut error: *mut Object = std::ptr::null_mut();
            let resulting: *mut *mut Object = std::ptr::null_mut();
            let ok: BOOL = msg_send![manager, trashItemAtURL: url resultingItemURL: resulting error: &mut error];
            let _: () = msg_send![ns_path, release];
            if ok != NO {
                Ok(())
            } else if error.is_null() {
                Err("unknown error".to_string())
            } else {
                let description: *mut Object = msg_send![error, localizedDescription];
                let utf8: *const std::os::raw::c_char = msg_send![description, UTF8String];
                Err(if utf8.is_null() {
                    "unknown error".to_string()
                } else {
                    CStr::from_ptr(utf8).to_string_lossy().into_owned()
                })
            }
        };
        let _: () = msg_send![pool, drain];
        result
    }
}

/// Windows: the Recycle Bin through the shell's SHFileOperationW, the call Explorer's Delete makes.
/// `FOF_ALLOWUNDO` asks for the Recycle Bin, but the shell deletes for good when the item cannot
/// be recycled (a drive without a Recycle Bin, a network folder, a file larger than the bin).
/// **`FOF_WANTNUKEWARNING` makes it ask first in that case** (it overrides `FOF_NOCONFIRMATION`
/// for exactly that question), as Explorer does; answering No leaves the file, which is reported
/// as not moved. Other dialogs and progress are off. Not compiled on the Linux dev host; the
/// Windows CI job is its compiler
#[cfg(windows)]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    // shellapi.h. 64-bit layout; 32-bit Windows packs the struct to 1 byte
    #[cfg_attr(target_pointer_width = "32", repr(C, packed(1)))]
    #[cfg_attr(not(target_pointer_width = "32"), repr(C))]
    // Fields keep the shell's names; most are only written, for the shell to read
    #[allow(non_snake_case, dead_code)]
    struct SHFILEOPSTRUCTW {
        hwnd: *mut c_void,
        wFunc: u32,
        pFrom: *const u16,
        pTo: *const u16,
        fFlags: u16,
        fAnyOperationsAborted: i32,
        hNameMappings: *mut c_void,
        lpszProgressTitle: *const u16,
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(op: *mut SHFILEOPSTRUCTW) -> i32;
    }
    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;
    const FOF_WANTNUKEWARNING: u16 = 0x4000;

    // The path is canonical (`\\?\C:\...`); the shell does not take the verbatim prefix
    let text = path.as_os_str().to_string_lossy();
    let plain = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text.into_owned()
    };
    // pFrom is a list of paths, each ending in NUL, closed by one more NUL
    let mut from: Vec<u16> = std::ffi::OsStr::new(&plain).encode_wide().collect();
    if from.contains(&0) {
        return Err("the path contains a NUL character".to_string());
    }
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: FOF_ALLOWUNDO
            | FOF_NOCONFIRMATION
            | FOF_SILENT
            | FOF_NOERRORUI
            | FOF_WANTNUKEWARNING,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let code = unsafe { SHFileOperationW(&mut op) };
    let aborted = op.fAnyOperationsAborted;
    if code != 0 {
        Err(format!("the shell refused it (code {code:#x})"))
    } else if aborted != 0 {
        Err("cancelled (it could not go to the Recycle Bin)".to_string())
    } else if path.exists() {
        Err("the file is still there".to_string())
    } else {
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn move_to_trash(_path: &Path) -> Result<(), String> {
    Err("moving to the Trash is only supported on macOS and Windows".to_string())
}

/// Moves images of the sidebar to the OS Trash (macOS Trash / Windows Recycle Bin) and removes
/// their editable projects. Only regular files directly inside the save folder; anything else is
/// refused and reported in `errors`
#[tauri::command]
pub(crate) async fn trash_saved_images(
    app: tauri::AppHandle,
    paths: Vec<String>,
) -> Result<TrashOutcome, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let save_dir = dunce::canonicalize(crate::prepare_save_directory(&app)?)
            .map_err(|e| format!("Failed to resolve save directory: {}", e))?;
        Ok(trash_within(&save_dir, &paths, move_to_trash))
    })
    .await
    .map_err(|e| format!("Failed to move images to the Trash: {}", e))?
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "flashcap-thumbs-{}-{}-{}",
                tag,
                std::process::id(),
                to_millis(SystemTime::now())
            ));
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dunce::canonicalize(&dir).unwrap())
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_png(path: &Path, width: u32, height: u32) {
        image::RgbaImage::from_pixel(width, height, image::Rgba([255, 0, 0, 255]))
            .save(path)
            .unwrap();
    }

    fn set_mtime(path: &Path, secs: u64) {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn lists_only_images_directly_inside_newest_first() {
        let dir = TempDir::new("list");
        write_png(&dir.0.join("a.png"), 2, 2);
        write_png(&dir.0.join("b.PNG"), 2, 2);
        std::fs::write(dir.0.join("notes.txt"), "x").unwrap();
        // Save Original puts recordings into the save folder (CYBERNEURA-DEV-1768)
        std::fs::write(dir.0.join("flashcap-1.mov"), "x").unwrap();
        std::fs::create_dir(dir.0.join("sub.png")).unwrap();
        write_png(&dir.0.join("sub.png").join("nested.png"), 2, 2);
        std::os::unix::fs::symlink(dir.0.join("a.png"), dir.0.join("link.png")).unwrap();

        let images = list_images_in(&dir.0, 10).unwrap();
        let names: Vec<_> = images.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names.len(), 2, "{:?}", names);
        assert!(names.contains(&"a.png") && names.contains(&"b.PNG"));
        assert!(images.iter().all(|i| i.size > 0));
        // Newest first
        assert!(images[0].created_ms >= images[1].created_ms);
    }

    #[test]
    fn ignores_the_editable_projects_folder() {
        // CYBERNEURA-DEV-1403: <save>/flashcap-projects/<name>/original.png holds the base images
        // (unmasked). They must not appear in the sidebar or be readable as thumbnails
        let dir = TempDir::new("projects");
        write_png(&dir.0.join("shot.png"), 2, 2);
        let project = dir
            .0
            .join(crate::projects::PROJECTS_DIR_NAME)
            .join("shot.png");
        std::fs::create_dir_all(&project).unwrap();
        write_png(&project.join("original.png"), 2, 2);

        let images = list_images_in(&dir.0, 10).unwrap();
        let names: Vec<_> = images.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["shot.png"]);
        assert!(resolve_within(&dir.0, &project.join("original.png").to_string_lossy()).is_err());
    }

    #[test]
    fn falls_back_to_name_order_for_the_same_timestamp_and_respects_the_limit() {
        // Where the creation time (birth time) is unavailable, the order uses the modification
        // time. Either way, only check that entries with the same time come in reverse name order
        let dir = TempDir::new("order");
        for name in ["flashcap-1.png", "flashcap-2.png", "flashcap-3.png"] {
            let path = dir.0.join(name);
            write_png(&path, 1, 1);
            set_mtime(&path, 1_000_000);
        }
        let images = list_images_in(&dir.0, 2).unwrap();
        assert_eq!(images.len(), 2);
        if images[0].created_ms == images[1].created_ms {
            assert_eq!(images[0].name, "flashcap-3.png");
            assert_eq!(images[1].name, "flashcap-2.png");
        }
    }

    #[test]
    fn thumbnails_are_limited_to_regular_files_directly_inside_the_save_dir() {
        let dir = TempDir::new("resolve");
        let outside = TempDir::new("outside");
        write_png(&dir.0.join("in.png"), 2, 2);
        write_png(&outside.0.join("secret.png"), 2, 2);
        std::fs::create_dir(dir.0.join("sub")).unwrap();
        write_png(&dir.0.join("sub").join("nested.png"), 2, 2);
        std::os::unix::fs::symlink(outside.0.join("secret.png"), dir.0.join("link.png")).unwrap();

        let ok = resolve_within(&dir.0, &dir.0.join("in.png").to_string_lossy()).unwrap();
        assert_eq!(ok, dir.0.join("in.png"));

        for bad in [
            outside.0.join("secret.png"),
            dir.0.join("link.png"),
            dir.0.join("sub").join("nested.png"),
            dir.0
                .join("sub")
                .join("..")
                .join("..")
                .join(outside.0.file_name().unwrap())
                .join("secret.png"),
            dir.0.join("missing.png"),
            dir.0.join("sub"),
        ] {
            assert!(
                resolve_within(&dir.0, &bad.to_string_lossy()).is_err(),
                "{} should be refused",
                bad.display()
            );
        }
    }

    #[test]
    fn trash_moves_only_images_directly_inside_and_removes_their_projects() {
        let dir = TempDir::new("trash");
        let outside = TempDir::new("trash-outside");
        write_png(&dir.0.join("a.png"), 2, 2);
        write_png(&dir.0.join("b.png"), 2, 2);
        write_png(&outside.0.join("secret.png"), 2, 2);
        std::fs::write(dir.0.join("notes.txt"), "x").unwrap();
        std::os::unix::fs::symlink(outside.0.join("secret.png"), dir.0.join("link.png")).unwrap();
        // The editable project of a.png (only Flashcap's own files, so it may be removed)
        let project = dir.0.join(crate::projects::PROJECTS_DIR_NAME).join("a.png");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("project.json"), "{}").unwrap();
        write_png(&project.join("original.png"), 2, 2);

        let path = |p: PathBuf| p.to_string_lossy().to_string();
        let given = vec![
            path(dir.0.join("a.png")),
            path(outside.0.join("secret.png")),
            path(dir.0.join("link.png")),
            path(dir.0.join("notes.txt")),
            path(project.join("original.png")),
            path(dir.0.join("missing.png")),
        ];
        let mut moved = vec![];
        let outcome = trash_within(&dir.0, &given, |p| {
            moved.push(p.to_path_buf());
            std::fs::remove_file(p).map_err(|e| e.to_string())
        });

        // Only a.png reached the mover; everything else was refused before it
        assert_eq!(moved, [dir.0.join("a.png")]);
        assert_eq!(outcome.trashed, [path(dir.0.join("a.png"))]);
        assert_eq!(outcome.errors.len(), 5, "{:?}", outcome.errors);
        assert!(outcome.warnings.is_empty(), "{:?}", outcome.warnings);
        assert!(!project.exists(), "the project goes with the image");
        // Nothing else was touched
        assert!(dir.0.join("b.png").is_file());
        assert!(outside.0.join("secret.png").is_file());
        assert!(dir.0.join("notes.txt").is_file());
    }

    #[test]
    fn trash_reports_a_failed_move_and_keeps_going() {
        let dir = TempDir::new("trash-fail");
        write_png(&dir.0.join("a.png"), 2, 2);
        write_png(&dir.0.join("b.png"), 2, 2);
        let project = dir.0.join(crate::projects::PROJECTS_DIR_NAME).join("a.png");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("project.json"), "{}").unwrap();

        let given = vec![
            dir.0.join("a.png").to_string_lossy().to_string(),
            dir.0.join("b.png").to_string_lossy().to_string(),
        ];
        let outcome = trash_within(&dir.0, &given, |p| {
            if p.ends_with("a.png") {
                Err("no Trash here".to_string())
            } else {
                std::fs::remove_file(p).map_err(|e| e.to_string())
            }
        });
        assert_eq!(outcome.trashed, [given[1].clone()]);
        assert_eq!(outcome.errors.len(), 1);
        assert!(outcome.errors[0].contains("no Trash here"));
        // The image stayed, so its project stays too
        assert!(dir.0.join("a.png").is_file());
        assert!(project.join("project.json").is_file());
    }

    #[test]
    fn thumbnails_shrink_large_images_and_keep_small_ones() {
        let dir = TempDir::new("thumb");
        let big = dir.0.join("big.png");
        let small = dir.0.join("small.png");
        write_png(&big, 1600, 800);
        write_png(&small, 40, 30);

        let decode = |url: String| {
            let b64 = url.strip_prefix("data:image/png;base64,").unwrap();
            image::load_from_memory(&STANDARD.decode(b64).unwrap()).unwrap()
        };
        let t = decode(make_thumbnail(&big).unwrap());
        assert_eq!((t.width(), t.height()), (400, 200));
        let t = decode(make_thumbnail(&small).unwrap());
        assert_eq!((t.width(), t.height()), (40, 30));
    }
}
