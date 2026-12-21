//! The version and build date shown in About (CYBERNEURA-DEV-1463)
//!
//! The format is the two lines shared by all desktop apps (`Version N.N.N` and
//! `(YYYY-mm-dd HH:MM <abbreviation>)`). The date is shown in the local time zone of the machine
//! displaying it, so this only returns the Unix seconds and the time zone abbreviation at that
//! moment; the page (`src/lib/built.ts`) does the formatting.
//!
//! The standard macOS About panel (`PredefinedMenuItem::about`) can only show one line,
//! `Version X (Y)`, so it is not used; About Flashcap in the app menu opens our own `about` window
//! (`src/routes/about/+page.svelte`). Windows has no app menu, so the same two lines are shown in
//! the About section of Preferences.

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// Menu item ID in the app menu (dispatched in `app.on_menu_event` in lib.rs)
pub(crate) const MENU_ID: &str = "about";

/// Build date of this binary (Unix seconds, UTC). Embedded by build.rs
const BUILT_AT: &str = env!("FLASHCAP_BUILT_AT");

/// [`BUILT_AT`] as a number. The page converts it to local time for display
fn built_at() -> i64 {
    BUILT_AT.parse().unwrap_or_default()
}

/// Gets the local time zone abbreviation at `epoch` from the system tzdata
/// (`JST`, `PDT` during daylight saving time, `+04` in regions without a letter abbreviation).
///
/// The WebView's `Intl` is not asked because `Intl` only knows abbreviations commonly used in the
/// display language (on a Mac in English with Asia/Tokyo it gives `GMT+9`).
#[cfg(unix)]
fn zone_abbreviation(epoch: i64) -> Option<String> {
    let time = epoch as libc::time_t;
    // SAFETY: `tm` is plain data for which all-zero bits are valid, and `localtime_r` only writes to it
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers stay valid for the duration of the call
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() || tm.tm_zone.is_null() {
        return None;
    }
    // SAFETY: `tm_zone` points to a NUL-terminated name inside the C library's time zone data.
    // That buffer is a fixed-size static area that is never freed and always ends in NUL, so the
    // read stays inside the buffer. If another thread re-reads the time zone at that exact moment
    // (tzset when TZ or /etc/localtime changes) the contents can be rewritten, which is strictly a
    // data race, but even then the result is just a wrong name or a value `to_str` rejects, and it
    // practically never overlaps the instant About opens. Copy it right away
    let name = unsafe { std::ffi::CStr::from_ptr(tm.tm_zone) }
        .to_str()
        .ok()?
        .trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Windows time zones have no abbreviation. The page fills it in with the name from the WebView's `Intl`
#[cfg(not(unix))]
fn zone_abbreviation(_epoch: i64) -> Option<String> {
    None
}

#[derive(serde::Serialize)]
pub struct AboutInfo {
    /// version from tauri.conf.json
    version: String,
    /// Build date (Unix seconds, UTC)
    built_at: i64,
    /// Local time zone abbreviation at that date. None when the OS does not have one (Windows)
    zone: Option<String>,
}

/// Information shown by the About window and the About section of Preferences
#[tauri::command]
pub fn about_info(app: tauri::AppHandle) -> AboutInfo {
    let built_at = built_at();
    AboutInfo {
        version: app.package_info().version.to_string(),
        built_at,
        zone: zone_abbreviation(built_at),
    }
}

/// Opens the About window (focuses it if already open). Built the same way as Third-Party Licenses
pub(crate) fn open_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("about") {
        let _ = window.set_focus();
        return Ok(());
    }

    WebviewWindowBuilder::new(app, "about", WebviewUrl::App("/about".into()))
        .title("About Flashcap")
        .inner_size(320.0, 220.0)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .theme(Some(tauri::Theme::Dark))
        // Do not show a white screen before the page (bg-[#1a1a1a]) is painted
        .background_color(tauri::window::Color(0x1a, 0x1a, 0x1a, 0xff))
        .center()
        .build()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_script_embeds_the_build_time_as_a_number() {
        assert!(BUILT_AT.parse::<i64>().is_ok(), "{BUILT_AT}");
    }

    #[cfg(unix)]
    #[test]
    fn time_zone_has_a_short_name_without_spaces() {
        let zone =
            zone_abbreviation(1_800_000_000).expect("the C library names the local time zone");
        // The abbreviation depends on the machine. A long name ("Japan Standard Time") is not one
        assert!(
            !zone.is_empty() && !zone.contains(char::is_whitespace),
            "{zone}"
        );
    }
}
