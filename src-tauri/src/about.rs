//! About (アプリ情報) に出すバージョンとビルド日時 (CYBERNEURA-DEV-1463)
//!
//! 書式は全デスクトップアプリ共通の 2 行 (`Version N.N.N` と `(YYYY-mm-dd HH:MM <略称>)`)。
//! 日時は表示するマシンのローカルタイムゾーンで出すので、ここが返すのは Unix 秒と、
//! その日時でのタイムゾーン略称だけで、整形はページ側 (`src/lib/built.ts`) が行う。
//!
//! macOS 標準の About パネル (`PredefinedMenuItem::about`) は `Version X (Y)` の 1 行しか
//! 出せないので使わず、アプリメニューの About Flashcap から自前の `about` ウインドウ
//! (`src/routes/about/+page.svelte`) を開く。Windows はアプリメニューが無いので、
//! Preferences の About 節に同じ 2 行を出す。

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// アプリメニューの項目 ID (lib.rs の `app.on_menu_event` で振り分ける)
pub(crate) const MENU_ID: &str = "about";

/// このバイナリのビルド日時 (Unix 秒、UTC)。build.rs が埋め込む
const BUILT_AT: &str = env!("FLASHCAP_BUILT_AT");

/// [`BUILT_AT`] を数値で。ページがローカル時刻に直して出す
fn built_at() -> i64 {
    BUILT_AT.parse().unwrap_or_default()
}

/// `epoch` の時点でのローカルのタイムゾーン略称を、システムの tzdata から取る
/// (`JST`、夏時間なら `PDT`、文字の略称が無い地域は `+04`)。
///
/// WebView の `Intl` に聞かないのは、`Intl` が表示言語でよく使う略称しか持たないため
/// (英語表示の Mac で Asia/Tokyo だと `GMT+9` になる)。
#[cfg(unix)]
fn zone_abbreviation(epoch: i64) -> Option<String> {
    let time = epoch as libc::time_t;
    // SAFETY: `tm` は全ビット 0 が正しい値になる素のデータで、`localtime_r` は書き込むだけ
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: 2 つのポインターは呼び出しの間ずっと有効
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() || tm.tm_zone.is_null() {
        return None;
    }
    // SAFETY: `tm_zone` は C ライブラリのタイムゾーンデータ内の NUL 終端の名前を指す。
    // そのバッファは解放されない固定長の静的領域で常に NUL で終わるので、読む範囲はバッファの中に
    // 収まる。別スレッドがちょうどタイムゾーンを読み直すと (TZ や /etc/localtime が変わった時の
    // tzset) 中身が書き換わりうり、厳密にはデータ競合になるが、その時も誤った名前か `to_str` が
    // 弾く値になるだけで、About を開く一瞬に重なることも実質無い。すぐに複製する
    let name = unsafe { std::ffi::CStr::from_ptr(tm.tm_zone) }
        .to_str()
        .ok()?
        .trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Windows のタイムゾーンには略称が無い。ページが WebView の `Intl` の名前で補う
#[cfg(not(unix))]
fn zone_abbreviation(_epoch: i64) -> Option<String> {
    None
}

#[derive(serde::Serialize)]
pub struct AboutInfo {
    /// tauri.conf.json の version
    version: String,
    /// ビルド日時 (Unix 秒、UTC)
    built_at: i64,
    /// その日時でのローカルのタイムゾーン略称。OS が持たない時 (Windows) は None
    zone: Option<String>,
}

/// About ウインドウと Preferences の About 節が出す情報
#[tauri::command]
pub fn about_info(app: tauri::AppHandle) -> AboutInfo {
    let built_at = built_at();
    AboutInfo {
        version: app.package_info().version.to_string(),
        built_at,
        zone: zone_abbreviation(built_at),
    }
}

/// About ウインドウを開く (既に開いていればフォーカス)。作り方は Third-Party Licenses と同じ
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
        // ページ (bg-[#1a1a1a]) が描かれる前の白い画面を出さない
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
        // どの略称になるかはマシン次第。長い名前 ("Japan Standard Time") なら略称ではない
        assert!(
            !zone.is_empty() && !zone.contains(char::is_whitespace),
            "{zone}"
        );
    }
}
