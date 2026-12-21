//! License notices for dependencies (Third-Party Licenses)
//!
//! Embeds THIRD-PARTY-NOTICES.txt at the repository root (the output of `pnpm notices` =
//! scripts/generate-third-party-notices.sh) at build time and shows it in the `licenses` window
//! (`src/routes/licenses/+page.svelte`).
//! It is opened from the macOS app menu (right below About) and from a button in the About section
//! of Preferences (Windows has no app menu).

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// The app menu item ID (dispatched in `app.on_menu_event` in lib.rs)
pub(crate) const MENU_ID: &str = "third-party-licenses";

/// The licenses of the dependencies included in the distributed app
const THIRD_PARTY_NOTICES: &str = include_str!("../../THIRD-PARTY-NOTICES.txt");

/// The text shown in the window
#[tauri::command]
pub fn third_party_notices() -> &'static str {
    THIRD_PARTY_NOTICES
}

/// Opened from the button in Preferences.
/// Kept async: creating a window inside a synchronous command deadlocks on Windows
/// (per the WebviewWindowBuilder documentation)
#[tauri::command]
pub async fn open_third_party_licenses(app: tauri::AppHandle) -> Result<(), String> {
    open_window(&app).map_err(|e| format!("Failed to open Third-Party Licenses: {}", e))
}

/// Opens the Third-Party Licenses window (focuses it if already open).
/// Built the same way as Preferences
pub(crate) fn open_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("licenses") {
        let _ = window.set_focus();
        return Ok(());
    }

    WebviewWindowBuilder::new(app, "licenses", WebviewUrl::App("/licenses".into()))
        .title("Third-Party Licenses")
        .inner_size(640.0, 560.0)
        .min_inner_size(400.0, 300.0)
        .resizable(true)
        .theme(Some(tauri::Theme::Dark))
        // Do not show a white screen before the page (bg-[#1a1a1a]) is drawn
        .background_color(tauri::window::Color(0x1a, 0x1a, 0x1a, 0xff))
        .center()
        .build()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Picks the names of the direct dependency crates that ship in the app from Cargo.toml. Only
    /// looks at the one-line `name = ...` form in `[dependencies]` and
    /// `[target.'cfg(..)'.dependencies]` (the `[dependencies.foo]` form is not picked up). Build /
    /// dev dependencies do not ship, so they are excluded.
    /// Adding a target dependency only for a target we do not distribute (Linux) puts it outside
    /// the targets in about.toml, so it is not in the notices and this test fails. Exclude it here
    /// in that case.
    fn direct_rust_dependencies(manifest: &str) -> Vec<String> {
        let mut section = String::new();
        let mut names = Vec::new();
        for line in manifest.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                section = line.to_string();
                continue;
            }
            let shipped = section == "[dependencies]"
                || (section.starts_with("[target.") && section.ends_with(".dependencies]"));
            if !shipped || line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((name, _)) = line.split_once('=') {
                names.push(name.trim().to_string());
            }
        }
        names
    }

    /// The names of the dependencies in package.json (runtime dependencies that vite bundles)
    fn direct_npm_dependencies() -> Vec<String> {
        let package: serde_json::Value =
            serde_json::from_str(include_str!("../../package.json")).expect("package.json parses");
        package["dependencies"]
            .as_object()
            .expect("package.json has dependencies")
            .keys()
            .cloned()
            .collect()
    }

    /// A Windows checkout has CRLF from autocrlf, so normalize line endings before reading
    /// (otherwise searches that include newlines, like `"\nimporters:\n"`, miss)
    fn lf(text: &str) -> String {
        text.replace("\r\n", "\n")
    }

    /// The (package name, version) pairs in the "Used by:" blocks of THIRD-PARTY-NOTICES.txt.
    /// Generated entries go separator line → `License: ...` → blank line → "Used by:", so only
    /// that sequence is read as a block (the same text inside a license body is not counted).
    /// The npm and Rust parts are separated by the "# Rust crates" heading
    fn packages_in_notices(notices: &str, section: &str) -> Vec<(String, String)> {
        let text = match section {
            "npm" => notices.split("# Rust crates").next(),
            "rust" => notices.split("# Rust crates").nth(1),
            _ => None,
        }
        .expect("the notices file has a Rust crates heading");
        let separator = "=".repeat(80);
        let mut packages = Vec::new();
        let mut in_block = false;
        let mut after_separator = false;
        let mut after_license = false;
        for line in text.lines() {
            if in_block {
                let mut words = line.strip_prefix("  ").unwrap_or("").split(' ');
                match (words.next(), words.next()) {
                    (Some(name), Some(version)) if !name.is_empty() => {
                        packages.push((name.to_string(), version.to_string()));
                    }
                    _ => in_block = false,
                }
                continue;
            }
            in_block = after_license && line == "Used by:";
            after_license = (after_separator && line.starts_with("License: "))
                || (after_license && line.is_empty());
            after_separator = line == separator;
        }
        packages
    }

    /// The [[package]] blocks of Cargo.lock: (name, version, dependencies lines)
    fn locked_rust_packages(lock: &str) -> Vec<(String, String, Vec<String>)> {
        lock.split("[[package]]")
            .skip(1)
            .map(|block| {
                let field = |key: &str| {
                    block
                        .lines()
                        .find_map(|line| line.strip_prefix(key))
                        .map(|rest| rest.trim().trim_matches('"').to_string())
                        .unwrap_or_default()
                };
                let deps = block
                    .lines()
                    .filter_map(|line| line.strip_prefix(" \""))
                    .map(|line| line.trim_end_matches("\",").to_string())
                    .collect();
                (field("name = "), field("version = "), deps)
            })
            .collect()
    }

    /// The version Cargo.lock chose for flashcap's direct dependency `name`. When the same crate is
    /// present in two or more versions, the root's dependencies list it as `name version`
    fn resolved_rust_version(lock: &[(String, String, Vec<String>)], name: &str) -> String {
        let root = lock
            .iter()
            .find(|(crate_name, _, _)| crate_name == "flashcap")
            .expect("Cargo.lock has the flashcap package");
        let entry = root
            .2
            .iter()
            .find(|dep| *dep == name || dep.starts_with(&format!("{name} ")))
            .unwrap_or_else(|| panic!("{name} is not a dependency of flashcap in Cargo.lock"));
        // Same name and version with a different source gives `name version (source)`, so take only
        // the second word
        match entry.split(' ').nth(1) {
            Some(version) => version.to_string(),
            None => {
                let mut versions = lock
                    .iter()
                    .filter(|(crate_name, _, _)| crate_name == name)
                    .map(|(_, version, _)| version.clone());
                let version = versions.next().expect("the crate is in Cargo.lock");
                assert!(
                    versions.next().is_none(),
                    "{name} has several versions in Cargo.lock"
                );
                version
            }
        }
    }

    /// The (name, version) pairs that `.` (this project) in the importers of pnpm-lock.yaml chose
    /// for `section` (`dependencies` / `devDependencies`).
    /// They come as three lines: `name:` → `specifier:` → `version:`
    fn resolved_npm_versions(lock: &str, section: &str) -> Vec<(String, String)> {
        let heading = format!("    {section}:");
        let importer = lock
            .split("\nimporters:\n")
            .nth(1)
            .expect("pnpm-lock.yaml has an importers section")
            .split("\npackages:\n")
            .next()
            .expect("importers come before packages");
        let mut resolved = Vec::new();
        let mut name = String::new();
        let mut in_dependencies = false;
        for line in importer.lines() {
            if line.starts_with("    ") && !line.starts_with("     ") {
                in_dependencies = line == heading;
                continue;
            }
            if !in_dependencies {
                continue;
            }
            if let Some(key) = line
                .strip_prefix("      ")
                .filter(|rest| !rest.starts_with(' '))
            {
                name = key.trim_end_matches(':').trim_matches('\'').to_string();
            } else if let Some(version) = line.strip_prefix("        version: ") {
                // The parentheses for peer dependencies are not in the notices' versions
                let version = version.split('(').next().unwrap_or(version).trim();
                resolved.push((name.clone(), version.to_string()));
            }
        }
        resolved
    }

    /// The (name, version) pairs in the packages section of pnpm-lock.yaml: lines of the form
    /// `  name@version:` or `  'name@version':`. devDependencies and transitive dependencies
    /// (BUNDLED_RUNTIME in the generator script) are also checked against this
    fn locked_npm_packages(lock: &str) -> Vec<(String, String)> {
        let packages = lock
            .split("\npackages:\n")
            .nth(1)
            .expect("pnpm-lock.yaml has a packages section")
            .split("\nsnapshots:\n")
            .next()
            .expect("packages come before snapshots");
        packages
            .lines()
            .filter_map(|line| line.strip_prefix("  "))
            .filter(|rest| !rest.starts_with(' '))
            .filter_map(|key| {
                let key = key.trim_end_matches(':').trim_matches('\'');
                // Scoped names also start with @, so split at the last @
                let (name, version) = key.rsplit_once('@')?;
                (!name.is_empty()).then(|| (name.to_string(), version.to_string()))
            })
            .collect()
    }

    /// Whether each direct dependency is listed with the version Cargo.lock chose. Checking only
    /// the name would pass when the old version of an upgraded dependency remains as a transitive
    /// dependency
    #[test]
    fn third_party_notices_list_every_direct_rust_dependency() {
        // Arrange
        let deps = direct_rust_dependencies(&lf(include_str!("../Cargo.toml")));
        assert!(deps.contains(&"tauri".to_string()), "parsed deps: {deps:?}");
        assert!(deps.contains(&"xcap".to_string()), "parsed deps: {deps:?}");
        let lock = locked_rust_packages(&lf(include_str!("../Cargo.lock")));
        let listed = packages_in_notices(&lf(THIRD_PARTY_NOTICES), "rust");
        assert!(listed.len() > 100, "parsed notices: {listed:?}");

        // Act
        let missing: Vec<(String, String)> = deps
            .iter()
            .map(|name| (name.clone(), resolved_rust_version(&lock, name)))
            .filter(|entry| !listed.contains(entry))
            .collect();

        // Assert
        assert!(
            missing.is_empty(),
            "not in THIRD-PARTY-NOTICES.txt (run `pnpm notices`): {missing:?}"
        );
    }

    /// If a listed crate's version disagrees with Cargo.lock, a dependency was upgraded without
    /// running `pnpm notices`
    #[test]
    fn third_party_notices_match_cargo_lock_versions() {
        // Arrange
        let lock = locked_rust_packages(&lf(include_str!("../Cargo.lock")));
        let listed = packages_in_notices(&lf(THIRD_PARTY_NOTICES), "rust");
        assert!(listed.len() > 100, "parsed notices: {listed:?}");

        // Act
        let stale: Vec<&(String, String)> = listed
            .iter()
            .filter(|(name, version)| !lock.iter().any(|(n, v, _)| n == name && v == version))
            .collect();

        // Assert
        assert!(
            stale.is_empty(),
            "not in Cargo.lock (run `pnpm notices`): {stale:?}"
        );
    }

    /// Whether each direct dependency is listed with the version resolved in pnpm-lock.yaml, and
    /// whether every listed package is in the lock. The npm part of the notices is written from the
    /// package.json files in node_modules, so updating the lock without installing and regenerating
    /// leaves the old versions
    #[test]
    fn third_party_notices_match_pnpm_lock() {
        // Arrange
        let deps = direct_npm_dependencies();
        assert!(
            deps.contains(&"@tauri-apps/api".to_string()),
            "parsed deps: {deps:?}"
        );
        let lock = lf(include_str!("../../pnpm-lock.yaml"));
        let resolved = resolved_npm_versions(&lock, "dependencies");
        assert_eq!(
            resolved.len(),
            deps.len(),
            "parsed lock importer: {resolved:?}"
        );
        let locked = locked_npm_packages(&lock);
        let listed = packages_in_notices(&lf(THIRD_PARTY_NOTICES), "npm");
        // BUNDLED_RUNTIME in the generator script (devDependencies / transitive dependencies that
        // still end up in the bundle). devDependencies are compared with the importer's resolved
        // version. Transitive dependencies are compared with the single version in the lock,
        // assuming there is only one (with two or more this fails, so check which version gets
        // bundled and fix the test)
        let dev_resolved = resolved_npm_versions(&lock, "devDependencies");
        let bundled: Vec<(String, String)> = ["svelte", "@sveltejs/kit", "tailwindcss", "esm-env"]
            .iter()
            .map(|name| {
                let version = match dev_resolved.iter().find(|(n, _)| n == name) {
                    Some((_, version)) => version.clone(),
                    None => {
                        let versions: Vec<&String> = locked
                            .iter()
                            .filter(|(n, _)| n == name)
                            .map(|(_, v)| v)
                            .collect();
                        assert_eq!(
                            versions.len(),
                            1,
                            "{name} has several versions in pnpm-lock.yaml: {versions:?}"
                        );
                        versions[0].clone()
                    }
                };
                (name.to_string(), version)
            })
            .collect();

        // VENDORED in the generator script (pulled in as a git submodule and bundled). It is not in
        // pnpm-lock.yaml, so compare with the version in the submodule's own package.json
        let vendored: Vec<(String, String)> = [(
            "beckwell-ai-chat",
            include_str!("../../vendor/beckwell-ai-chat/package.json"),
        )]
        .iter()
        .map(|(name, package_json)| {
            let package: serde_json::Value = serde_json::from_str(package_json).unwrap();
            (name.to_string(), package["version"].as_str().unwrap().to_string())
        })
        .collect();

        // Act
        let missing: Vec<&(String, String)> = resolved
            .iter()
            .chain(bundled.iter())
            .chain(vendored.iter())
            .filter(|entry| !listed.contains(entry))
            .collect();
        let unknown: Vec<&(String, String)> = listed
            .iter()
            .filter(|entry| !locked.contains(entry) && !vendored.contains(entry))
            .collect();

        // Assert
        assert!(
            missing.is_empty(),
            "not in THIRD-PARTY-NOTICES.txt (run `pnpm notices`): {missing:?}"
        );
        assert!(
            unknown.is_empty(),
            "not in pnpm-lock.yaml (run `pnpm notices`): {unknown:?}"
        );
    }

    /// A Windows checkout (CRLF) gives the same results
    #[test]
    fn notices_parsers_accept_crlf() {
        // Arrange
        let notices = "x\r\n# Rust crates\r\n\r\n".to_string()
            + &"=".repeat(80)
            + "\r\nLicense: MIT\r\n\r\nUsed by:\r\n  serde 1.0.0 (u)\r\n\r\ntext\r\n";
        let lock = "lockfileVersion: '9.0'\r\nimporters:\r\n  .:\r\n    dependencies:\r\n      '@a/b':\r\n        specifier: ^5\r\n        version: 5.3.0\r\npackages:\r\n  '@a/b@5.3.0':\r\n    resolution: {}\r\n  c@1.0.0:\r\n    resolution: {}\r\nsnapshots:\r\n";

        // Act
        let listed = packages_in_notices(&lf(&notices), "rust");
        let resolved = resolved_npm_versions(&lf(lock), "dependencies");
        let locked = locked_npm_packages(&lf(lock));

        // Assert
        assert_eq!(listed, vec![("serde".to_string(), "1.0.0".to_string())]);
        assert_eq!(resolved, vec![("@a/b".to_string(), "5.3.0".to_string())]);
        assert_eq!(
            locked,
            vec![
                ("@a/b".to_string(), "5.3.0".to_string()),
                ("c".to_string(), "1.0.0".to_string())
            ]
        );
    }
}
