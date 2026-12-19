//! Editable reopen (CYBERNEURA-DEV-1403)
//!
//! When the setting `editable_reopen` is ON, saving an image that sits directly inside the save folder
//! also keeps "the base image before annotations + the annotations as JSON" (a *project*) in
//! `<save folder>/flashcap-projects/<image file name>/`. When that image is opened again (sidebar /
//! Open With), the project is handed back so the annotations can be moved again.
//!
//! - **Default OFF** (human decision). The base image is kept *without* masks / redaction, so what
//!   was hidden in the shared PNG stays readable in the project folder.
//! - **Restore only when the PNG is exactly what we wrote**: its size and modification time (ns) must
//!   match what was recorded right after writing it. If another app changed the PNG, the image opens
//!   flat as before.
//! - **Retention**: a project is deleted when its image is gone, when the image no longer matches,
//!   when it is older than [`MAX_AGE`] (30 days from the last save), or when the image is written
//!   without a project (no annotations left, or the setting is OFF). Cleanup runs at startup for the
//!   current save folder and after every project save.
//! - Only images directly inside the (canonical) save folder get projects. Images opened from
//!   elsewhere and overwritten with ⌘S do not.
//! - The thumbnail browser lists only regular files directly inside the save folder, so the
//!   project folder never shows up there.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};

/// Config key (bool, missing = OFF)
pub(crate) const ENABLED_KEY: &str = "editable_reopen";
/// Folder created inside the save folder
pub(crate) const PROJECTS_DIR_NAME: &str = "flashcap-projects";
const PROJECT_FILE: &str = "project.json";
const ORIGINAL_FILE: &str = "original.png";
const FORMAT_VERSION: u32 = 1;
/// Projects not saved again within this period are deleted
pub(crate) const MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// Upper bound for reading project.json (annotations only; the image is a separate file)
const PROJECT_JSON_LIMIT: u64 = 16 * 1024 * 1024;
/// Upper bound for annotation_scale (Retina captures are 2)
const MAX_ANNOTATION_SCALE: u32 = 4;

/// Serializes save / load / cleanup so a startup cleanup never sees a half-written project
static LOCK: Mutex<()> = Mutex::new(());

/// What the frontend sends along with the composite PNG
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectInput {
    /// Base image (PNG, no annotations) as base64
    pub original_base64: String,
    pub width: u32,
    pub height: u32,
    pub annotation_scale: u32,
    /// `{ arrows, strokes, masks, shapes, texts, steps, magnifiers }`. Validated by the frontend when restoring
    pub annotations: serde_json::Value,
}

/// project.json
#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct ProjectFile {
    version: u32,
    image_name: String,
    image_size: u64,
    image_modified_ns: u64,
    saved_at_ms: u64,
    width: u32,
    height: u32,
    annotation_scale: u32,
    annotations: serde_json::Value,
}

/// What `load_image_project` returns to the frontend (snake_case like ScreenshotResult)
#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct ImageProject {
    /// Base image (PNG) as base64
    pub data: String,
    pub width: u32,
    pub height: u32,
    pub annotation_scale: u32,
    pub annotations: serde_json::Value,
}

#[derive(Debug, PartialEq, Clone, Copy)]
struct Fingerprint {
    size: u64,
    modified_ns: u64,
}

pub(crate) fn is_enabled() -> bool {
    crate::config::get(ENABLED_KEY)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn to_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Size + mtime of a regular file (symlinks are not followed and give None)
fn fingerprint(image: &Path) -> Option<Fingerprint> {
    let meta = std::fs::symlink_metadata(image).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(Fingerprint {
        size: meta.len(),
        modified_ns: u64::try_from(modified.as_nanos()).ok()?,
    })
}

fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_dir())
        .unwrap_or(false)
}

fn is_expired(saved_at_ms: u64, now: SystemTime) -> bool {
    let age_ms = to_millis(now).saturating_sub(saved_at_ms);
    age_ms > MAX_AGE.as_millis() as u64
}

fn file_name_of(image: &Path) -> Result<&str, String> {
    image
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("'{}' has no usable file name", image.display()))
}

fn projects_root(save_dir: &Path) -> PathBuf {
    save_dir.join(PROJECTS_DIR_NAME)
}

/// Create a directory (0700 on Unix when new) and make sure it is a real directory, not a symlink.
///
/// On Unix an existing directory must also be owned by us and closed to group / other: it holds base
/// images without masks, so a pre-existing shared folder of the same name is refused rather than used
/// (we do not chmod a folder we did not create). Windows relies on the ACL inherited from the save folder.
fn ensure_real_dir(dir: &Path) -> Result<(), String> {
    crate::create_private_dir(dir)
        .map_err(|e| format!("Failed to create '{}': {}", dir.display(), e))?;
    if !is_real_dir(dir) {
        return Err(format!("'{}' is not a real directory", dir.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::symlink_metadata(dir)
            .map_err(|e| format!("Failed to read '{}': {}", dir.display(), e))?;
        // SAFETY: getuid always succeeds and has no side effects
        let self_uid = unsafe { libc::getuid() };
        if meta.uid() != self_uid || meta.mode() & 0o077 != 0 {
            return Err(format!(
                "'{}' must be a folder only you can access (mode 0700)",
                dir.display()
            ));
        }
    }
    Ok(())
}

/// The only names Flashcap writes inside a project folder (incl. the temporaries of `write_atomic`)
const OWN_FILES: [&str; 4] = [
    PROJECT_FILE,
    ORIGINAL_FILE,
    ".project.json.tmp",
    ".original.png.tmp",
];

/// Whether `dir` holds nothing but regular files Flashcap writes. Cleanup and removal only touch
/// such folders, so a folder the user put under `flashcap-projects` is never deleted
fn looks_like_project_dir(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.into_iter().all(|entry| {
        let Ok(entry) = entry else { return false };
        let own_name = entry
            .file_name()
            .to_str()
            .is_some_and(|n| OWN_FILES.contains(&n));
        own_name
            && std::fs::symlink_metadata(entry.path())
                .map(|m| m.is_file())
                .unwrap_or(false)
    })
}

/// Delete a project folder file by file (no recursive delete)
fn remove_project_dir(dir: &Path) -> Result<(), String> {
    for name in OWN_FILES {
        match std::fs::remove_file(dir.join(name)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(format!(
                    "Failed to remove '{}': {}",
                    dir.join(name).display(),
                    e
                ))
            }
        }
    }
    std::fs::remove_dir(dir).map_err(|e| format!("Failed to remove '{}': {}", dir.display(), e))
}

/// Write `dir/name` through a temporary file + rename (the temporary file is written without following symlinks)
fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let tmp = dir.join(format!(".{name}.tmp"));
    let _ = std::fs::remove_file(&tmp);
    crate::write_without_following_symlinks(&tmp, bytes)
        .map_err(|e| format!("Failed to write '{}': {}", tmp.display(), e))?;
    std::fs::rename(&tmp, dir.join(name)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Failed to write '{}': {}", dir.join(name).display(), e)
    })
}

/// Read a regular file (not a symlink) up to `limit` bytes
fn read_regular_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > limit {
        return None;
    }
    std::fs::read(path).ok()
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if image::guess_format(bytes).ok()? != image::ImageFormat::Png {
        return None;
    }
    image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png)
        .into_dimensions()
        .ok()
}

/// Save the project for `image` (already written, directly inside `save_dir`)
fn save(
    save_dir: &Path,
    image: &Path,
    input: &ProjectInput,
    now: SystemTime,
) -> Result<(), String> {
    let name = file_name_of(image)?;
    if !(1..=MAX_ANNOTATION_SCALE).contains(&input.annotation_scale) {
        return Err(format!(
            "Invalid annotation scale {}",
            input.annotation_scale
        ));
    }
    if !input.annotations.is_object() {
        return Err("Annotations must be a JSON object".to_string());
    }
    let original = STANDARD
        .decode(&input.original_base64)
        .map_err(|e| format!("Failed to decode the original image: {}", e))?;
    match png_dimensions(&original) {
        Some(dims) if dims == (input.width, input.height) => {}
        Some(dims) => {
            return Err(format!(
                "The original image is {}x{}, expected {}x{}",
                dims.0, dims.1, input.width, input.height
            ))
        }
        None => return Err("The original image is not a PNG".to_string()),
    }
    let print = fingerprint(image)
        .ok_or_else(|| format!("Failed to read '{}' after writing it", image.display()))?;

    let root = projects_root(save_dir);
    ensure_real_dir(&root)?;
    let dir = root.join(name);
    ensure_real_dir(&dir)?;
    if !looks_like_project_dir(&dir) {
        return Err(format!(
            "'{}' contains files Flashcap did not create; left as is",
            dir.display()
        ));
    }

    // Drop the old project.json first: if writing the new image fails half-way, no project.json
    // pairs an old record with a new base image
    match std::fs::remove_file(dir.join(PROJECT_FILE)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Failed to replace the project: {}", e)),
    }
    write_atomic(&dir, ORIGINAL_FILE, &original)?;
    let record = ProjectFile {
        version: FORMAT_VERSION,
        image_name: name.to_string(),
        image_size: print.size,
        image_modified_ns: print.modified_ns,
        saved_at_ms: to_millis(now),
        width: input.width,
        height: input.height,
        annotation_scale: input.annotation_scale,
        annotations: input.annotations.clone(),
    };
    let json =
        serde_json::to_vec(&record).map_err(|e| format!("Failed to encode the project: {}", e))?;
    // project.json is the commit marker: a directory without it is removed by cleanup
    write_atomic(&dir, PROJECT_FILE, &json)
}

/// Read and validate project.json for the image named `name`. None when unusable for any reason
fn read_live_record(
    save_dir: &Path,
    dir: &Path,
    name: &str,
    now: SystemTime,
) -> Option<ProjectFile> {
    let bytes = read_regular_file(&dir.join(PROJECT_FILE), PROJECT_JSON_LIMIT)?;
    let record: ProjectFile = serde_json::from_slice(&bytes).ok()?;
    if record.version != FORMAT_VERSION
        || record.image_name != name
        || is_expired(record.saved_at_ms, now)
    {
        return None;
    }
    let current = fingerprint(&save_dir.join(name))?;
    if current
        != (Fingerprint {
            size: record.image_size,
            modified_ns: record.image_modified_ns,
        })
    {
        return None;
    }
    Some(record)
}

/// The project for `image` (directly inside `save_dir`) if it still matches the image on disk
fn load(save_dir: &Path, image: &Path, now: SystemTime) -> Option<ImageProject> {
    let name = file_name_of(image).ok()?;
    if image.parent() != Some(save_dir) {
        return None;
    }
    let root = projects_root(save_dir);
    let dir = root.join(name);
    if !is_real_dir(&root) || !is_real_dir(&dir) {
        return None;
    }
    let record = read_live_record(save_dir, &dir, name, now)?;
    if !(1..=MAX_ANNOTATION_SCALE).contains(&record.annotation_scale)
        || !record.annotations.is_object()
    {
        return None;
    }
    // The image itself may be large; no extra cap beyond what fits a PNG of these dimensions
    let original = read_regular_file(&dir.join(ORIGINAL_FILE), u64::MAX)?;
    if png_dimensions(&original)? != (record.width, record.height) {
        return None;
    }
    Some(ImageProject {
        data: STANDARD.encode(&original),
        width: record.width,
        height: record.height,
        annotation_scale: record.annotation_scale,
        annotations: record.annotations,
    })
}

/// Delete the project of the image named `name` (if any). Symlinks are never followed
fn remove(save_dir: &Path, name: &str) -> Result<(), String> {
    let root = projects_root(save_dir);
    if !is_real_dir(&root) {
        return Ok(());
    }
    let dir = root.join(name);
    if !is_real_dir(&dir) {
        return Ok(());
    }
    if !looks_like_project_dir(&dir) {
        return Err(format!(
            "'{}' contains files Flashcap did not create; left as is",
            dir.display()
        ));
    }
    remove_project_dir(&dir)
}

/// Delete the project of an image that was just moved to the Trash (CYBERNEURA-DEV-1590), right
/// away instead of at the next cleanup. `image` is the path it had directly inside `save_dir`
pub(crate) fn remove_for_trashed_image(save_dir: &Path, image: &Path) -> Result<(), String> {
    if image.parent() != Some(save_dir) {
        return Ok(());
    }
    let name = file_name_of(image)?;
    let _guard = lock();
    remove(save_dir, name)
}

/// Delete projects that can no longer be restored (see the module docs). Returns how many were removed.
/// Only directories directly inside `<save_dir>/flashcap-projects` that hold nothing but Flashcap's own
/// files are touched; stray files, symlinks and folders with other content are left alone
fn cleanup(save_dir: &Path, now: SystemTime) -> usize {
    let root = projects_root(save_dir);
    if !is_real_dir(&root) {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(&root) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if !is_real_dir(&path) || !looks_like_project_dir(&path) {
            continue;
        }
        let live = entry
            .file_name()
            .to_str()
            .and_then(|name| read_live_record(save_dir, &path, name, now))
            .is_some();
        if !live && remove_project_dir(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Called after an image has been written. Saves (or removes) its project.
/// Returns a warning for the user when the project could not be saved (the image itself was saved)
fn after_image_write_with(
    save_dir: &Path,
    image: &Path,
    project: Option<&ProjectInput>,
    enabled: bool,
    now: SystemTime,
) -> Option<String> {
    if image.parent() != Some(save_dir) {
        return None;
    }
    let name = file_name_of(image).ok()?;
    let _guard = lock();
    match project {
        Some(input) if enabled => match save(save_dir, image, input, now) {
            Ok(()) => {
                cleanup(save_dir, now);
                None
            }
            Err(e) => {
                let _ = remove(save_dir, name);
                Some(format!("The annotations could not be kept editable: {}", e))
            }
        },
        // The image now differs from whatever an old project recorded; do not leave the old base
        // image (which may contain masked content) behind
        _ => remove(save_dir, name)
            .err()
            .map(|e| format!("Could not remove the old project: {}", e)),
    }
}

pub(crate) fn after_image_write(
    save_dir: &Path,
    image: &Path,
    project: Option<&ProjectInput>,
) -> Option<String> {
    after_image_write_with(save_dir, image, project, is_enabled(), SystemTime::now())
}

/// Startup cleanup for the current save folder. Runs even when the setting is OFF so that
/// projects left from when it was ON still expire. Does not create the save folder
pub(crate) fn cleanup_current_save_dir() {
    let Ok(save_dir) = dunce::canonicalize(crate::get_save_directory()) else {
        return;
    };
    let _guard = lock();
    let removed = cleanup(&save_dir, SystemTime::now());
    if removed > 0 {
        eprintln!("[flashcap] removed {removed} stale editable project(s)");
    }
}

/// Returns the project of an image directly inside the save folder, if the setting is ON and the
/// image still matches. Otherwise null (open it flat)
#[tauri::command]
pub(crate) async fn load_image_project(path: String) -> Result<Option<ImageProject>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !is_enabled() {
            return None;
        }
        let save_dir = dunce::canonicalize(crate::get_save_directory()).ok()?;
        let image = dunce::canonicalize(&path).ok()?;
        let _guard = lock();
        let now = SystemTime::now();
        // Reopening is also a good moment to drop what can no longer be restored (expired, image
        // changed or gone), so a long-running instance does not keep stale originals until the next save
        let project = load(&save_dir, &image, now);
        cleanup(&save_dir, now);
        project
    })
    .await
    .map_err(|e| format!("Failed to read the project: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "flashcap-projects-{}-{}-{}",
                tag,
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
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

    fn png_bytes(width: u32, height: u32, red: u8) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(width, height, image::Rgba([red, 0, 0, 255]));
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        buf.into_inner()
    }

    fn set_mtime(path: &Path, secs: u64) {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }

    fn input(width: u32, height: u32) -> ProjectInput {
        ProjectInput {
            original_base64: STANDARD.encode(png_bytes(width, height, 10)),
            width,
            height,
            annotation_scale: 2,
            annotations: serde_json::json!({
                "arrows": [{ "id": "a1", "x1": 1, "y1": 2, "x2": 3, "y2": 4 }],
                "strokes": [], "masks": [], "shapes": [], "texts": [], "steps": []
            }),
        }
    }

    /// Writes the "composite" image directly inside the save folder, as write_image_to_file would
    fn write_image(dir: &Path, name: &str, red: u8) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, png_bytes(4, 3, red)).unwrap();
        path
    }

    fn project_dir(save: &Path, name: &str) -> PathBuf {
        save.join(PROJECTS_DIR_NAME).join(name)
    }

    #[test]
    fn saves_and_restores_the_original_and_annotations() {
        let save = TempDir::new("roundtrip");
        let image = write_image(&save.0, "shot.png", 200);
        let now = SystemTime::now();
        let project = input(4, 3);

        assert_eq!(
            after_image_write_with(&save.0, &image, Some(&project), true, now),
            None
        );
        assert!(project_dir(&save.0, "shot.png")
            .join(PROJECT_FILE)
            .is_file());
        assert!(project_dir(&save.0, "shot.png")
            .join(ORIGINAL_FILE)
            .is_file());

        let restored = load(&save.0, &image, now).expect("project should be restored");
        assert_eq!(restored.data, project.original_base64);
        assert_eq!((restored.width, restored.height), (4, 3));
        assert_eq!(restored.annotation_scale, 2);
        assert_eq!(restored.annotations, project.annotations);
    }

    #[test]
    fn saving_again_replaces_the_project() {
        let save = TempDir::new("resave");
        let image = write_image(&save.0, "shot.png", 200);
        let now = SystemTime::now();
        after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now);

        std::fs::write(&image, png_bytes(4, 3, 50)).unwrap();
        let mut second = input(4, 3);
        second.annotations = serde_json::json!({ "arrows": [], "steps": [{ "id": "s1" }] });
        assert_eq!(
            after_image_write_with(&save.0, &image, Some(&second), true, now),
            None
        );
        assert_eq!(
            load(&save.0, &image, now).unwrap().annotations,
            second.annotations
        );
    }

    #[test]
    fn nothing_is_written_when_the_setting_is_off() {
        let save = TempDir::new("off");
        let image = write_image(&save.0, "shot.png", 200);
        assert_eq!(
            after_image_write_with(
                &save.0,
                &image,
                Some(&input(4, 3)),
                false,
                SystemTime::now()
            ),
            None
        );
        assert!(!save.0.join(PROJECTS_DIR_NAME).exists());
    }

    #[test]
    fn writing_without_a_project_removes_the_old_one() {
        let save = TempDir::new("remove");
        let image = write_image(&save.0, "shot.png", 200);
        let now = SystemTime::now();
        after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now);
        assert!(project_dir(&save.0, "shot.png").exists());

        after_image_write_with(&save.0, &image, None, true, now);
        assert!(!project_dir(&save.0, "shot.png").exists());

        // Turning the setting OFF and saving again also drops it
        after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now);
        after_image_write_with(&save.0, &image, Some(&input(4, 3)), false, now);
        assert!(!project_dir(&save.0, "shot.png").exists());
    }

    #[test]
    fn images_outside_the_save_folder_get_no_project() {
        let save = TempDir::new("outside");
        let sub = save.0.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let image = write_image(&sub, "shot.png", 200);
        let now = SystemTime::now();
        assert_eq!(
            after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now),
            None
        );
        assert!(!save.0.join(PROJECTS_DIR_NAME).exists());
        assert!(load(&save.0, &image, now).is_none());
    }

    #[test]
    fn rejects_an_original_that_does_not_match_the_dimensions() {
        let save = TempDir::new("dims");
        let image = write_image(&save.0, "shot.png", 200);
        let mut bad = input(4, 3);
        bad.width = 5;
        let warning = after_image_write_with(&save.0, &image, Some(&bad), true, SystemTime::now());
        assert!(warning.unwrap().contains("expected 5x3"));
        assert!(!project_dir(&save.0, "shot.png").exists());

        let mut not_png = input(4, 3);
        not_png.original_base64 = STANDARD.encode(b"not a png");
        assert!(
            after_image_write_with(&save.0, &image, Some(&not_png), true, SystemTime::now())
                .is_some()
        );
    }

    #[test]
    fn does_not_restore_when_the_image_was_changed_by_another_app() {
        let save = TempDir::new("changed");
        let now = SystemTime::now();

        // Different content (size changes)
        let image = write_image(&save.0, "a.png", 200);
        after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now);
        std::fs::write(&image, png_bytes(40, 30, 1)).unwrap();
        assert!(load(&save.0, &image, now).is_none());

        // Same size, different modification time
        let image = write_image(&save.0, "b.png", 200);
        after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now);
        set_mtime(&image, 1_000_000);
        assert!(load(&save.0, &image, now).is_none());

        // Image deleted
        let image = write_image(&save.0, "c.png", 200);
        after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now);
        std::fs::remove_file(&image).unwrap();
        assert!(load(&save.0, &image, now).is_none());
    }

    #[test]
    fn does_not_restore_an_expired_or_broken_project() {
        let save = TempDir::new("expired");
        let image = write_image(&save.0, "shot.png", 200);
        let now = SystemTime::now();
        after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now);
        let later = now + MAX_AGE + Duration::from_secs(60);
        assert!(load(&save.0, &image, later).is_none());
        assert!(load(&save.0, &image, now + MAX_AGE - Duration::from_secs(60)).is_some());

        // Broken JSON
        std::fs::write(project_dir(&save.0, "shot.png").join(PROJECT_FILE), b"{").unwrap();
        assert!(load(&save.0, &image, now).is_none());
    }

    #[test]
    fn cleanup_removes_projects_that_can_no_longer_be_restored() {
        let save = TempDir::new("cleanup");
        let now = SystemTime::now();
        let live = write_image(&save.0, "live.png", 200);
        let gone = write_image(&save.0, "gone.png", 200);
        let changed = write_image(&save.0, "changed.png", 200);
        for image in [&live, &gone, &changed] {
            after_image_write_with(&save.0, image, Some(&input(4, 3)), true, now);
        }
        std::fs::remove_file(&gone).unwrap();
        std::fs::write(&changed, png_bytes(40, 30, 1)).unwrap();
        // A half-written project (no project.json) is removed as well
        let partial = project_dir(&save.0, "partial.png");
        std::fs::create_dir_all(&partial).unwrap();
        std::fs::write(partial.join(ORIGINAL_FILE), png_bytes(4, 3, 1)).unwrap();
        // Stray files and folders with other content are left alone
        let stray = save.0.join(PROJECTS_DIR_NAME).join("note.txt");
        std::fs::write(&stray, b"keep").unwrap();
        let archive = save.0.join(PROJECTS_DIR_NAME).join("archive");
        std::fs::create_dir(&archive).unwrap();
        std::fs::write(archive.join("mine.txt"), b"keep").unwrap();

        assert_eq!(cleanup(&save.0, now), 3);
        assert!(project_dir(&save.0, "live.png").exists());
        assert!(!project_dir(&save.0, "gone.png").exists());
        assert!(!project_dir(&save.0, "changed.png").exists());
        assert!(!partial.exists());
        assert!(stray.exists());
        assert!(archive.join("mine.txt").exists());

        // After 30 days the live one goes too
        assert_eq!(cleanup(&save.0, now + MAX_AGE + Duration::from_secs(1)), 1);
        assert!(!project_dir(&save.0, "live.png").exists());
    }

    #[test]
    fn cleanup_without_a_projects_folder_does_nothing() {
        let save = TempDir::new("empty");
        assert_eq!(cleanup(&save.0, SystemTime::now()), 0);
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_a_symlinked_projects_folder() {
        let save = TempDir::new("symlink");
        let elsewhere = TempDir::new("symlink-target");
        std::os::unix::fs::symlink(&elsewhere.0, save.0.join(PROJECTS_DIR_NAME)).unwrap();
        let victim = elsewhere.0.join("shot.png");
        std::fs::create_dir(&victim).unwrap();
        std::fs::write(victim.join("keep.txt"), b"keep").unwrap();

        let image = write_image(&save.0, "shot.png", 200);
        let now = SystemTime::now();
        let warning = after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now);
        assert!(warning.unwrap().contains("not a real directory"));
        assert!(load(&save.0, &image, now).is_none());
        assert_eq!(cleanup(&save.0, now), 0);
        after_image_write_with(&save.0, &image, None, true, now);
        assert!(victim.join("keep.txt").exists());
        assert!(!victim.join(PROJECT_FILE).exists());
    }

    #[test]
    fn never_writes_into_or_removes_a_folder_with_other_content() {
        let save = TempDir::new("foreign");
        let image = write_image(&save.0, "shot.png", 200);
        let dir = project_dir(&save.0, "shot.png");
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for d in [save.0.join(PROJECTS_DIR_NAME), dir.clone()] {
                std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
            }
        }
        std::fs::write(dir.join("mine.txt"), b"keep").unwrap();
        let now = SystemTime::now();
        let warning = after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, now);
        assert!(warning.unwrap().contains("did not create"));
        assert!(!dir.join(PROJECT_FILE).exists());
        assert!(after_image_write_with(&save.0, &image, None, true, now).is_some());
        assert!(dir.join("mine.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_an_existing_projects_folder_others_can_read() {
        use std::os::unix::fs::PermissionsExt;
        let save = TempDir::new("shared");
        let root = save.0.join(PROJECTS_DIR_NAME);
        std::fs::create_dir(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        let image = write_image(&save.0, "shot.png", 200);
        let warning =
            after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, SystemTime::now());
        assert!(warning.unwrap().contains("only you can access"));
        assert!(!project_dir(&save.0, "shot.png").exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_projects_folder_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let save = TempDir::new("mode");
        let image = write_image(&save.0, "shot.png", 200);
        after_image_write_with(&save.0, &image, Some(&input(4, 3)), true, SystemTime::now());
        for dir in [
            save.0.join(PROJECTS_DIR_NAME),
            project_dir(&save.0, "shot.png"),
        ] {
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "{}", dir.display());
        }
    }
}
