// Penguin Citizen - Star Citizen Linux Manager
// Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

//! Looks for a newer version of Penguin Citizen.
//!
//! The AUR package is compared with the AUR: it has its own release number
//! (`0.7.1-2` can follow `0.7.1-1` without a new app version), and it can come
//! later than the GitHub release. Everything else is compared with GitHub.
//!
//! It only informs: how to update depends on how the app was installed (AUR,
//! `.deb`, AppImage or portable), so nothing is downloaded.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::util::{clean_appimage_env, http_client};

/// GitHub leaves out drafts and pre-releases here.
const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/TomRhodan/penguin-citizen/releases/latest";
const RELEASE_PAGE_URL: &str = "https://github.com/TomRhodan/penguin-citizen/releases/tag";
const AUR_PACKAGE: &str = "penguin-citizen-bin";
const AUR_INFO_URL: &str = "https://aur.archlinux.org/rpc/v5/info?arg[]=penguin-citizen-bin";
const AUR_PAGE_URL: &str = "https://aur.archlinux.org/packages/penguin-citizen-bin";
const TIMEOUT: Duration = Duration::from_secs(15);

/// A release or package that is newer than the installed one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppUpdate {
    /// Version without the leading `v`, e.g. "0.7.2"; with the package's
    /// release number for the AUR, e.g. "0.7.2-1"
    pub version: String,
    /// The release page, or the package page in the AUR
    pub url: String,
}

#[derive(Deserialize)]
struct LatestRelease {
    tag_name: String,
}

#[derive(Deserialize)]
struct AurInfo {
    results: Vec<AurPackage>,
}

#[derive(Deserialize)]
struct AurPackage {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Version")]
    version: String,
}

/// Returns the latest version if it is newer than the installed one, else `None`.
/// `None` without a request when the check is switched off in the settings.
#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> Result<Option<AppUpdate>, String> {
    if !crate::config::check_for_updates() {
        return Ok(None);
    }
    let installed = tauri::async_runtime::spawn_blocking(installed_aur_version)
        .await
        .map_err(|e| format!("Failed to look for the installed package: {e}"))?;
    let update = match installed {
        Some(installed) => {
            let info: AurInfo = fetch(AUR_INFO_URL).await?;
            newer_package(&installed, &info, vercmp)
        }
        None => {
            let release: LatestRelease = fetch(LATEST_RELEASE_URL).await?;
            newer_release(&app.package_info().version, &release.tag_name)
        }
    };
    if let Some(update) = &update {
        log::info!("Penguin Citizen {} is available", update.version);
    }
    Ok(update)
}

async fn fetch<T: serde::de::DeserializeOwned>(url: &str) -> Result<T, String> {
    http_client()
        .get(url)
        .timeout(TIMEOUT)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|e| format!("Failed to look for a new version: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse the latest version: {e}"))
}

/// Version of the AUR package, e.g. "0.7.1-1", if the running program belongs
/// to it. `None` for every other installation, also for an AppImage or a
/// development build on a system that has the package as well.
fn installed_aur_version() -> Option<String> {
    let exe = without_deleted_mark(std::env::current_exe().ok()?);
    let owner = output(Command::new("pacman").arg("-Qqo").arg(exe))?;
    if owner.trim() != AUR_PACKAGE {
        return None;
    }
    package_version(&output(Command::new("pacman").args(["-Q", AUR_PACKAGE]))?)
}

/// Linux appends " (deleted)" to the program's path once an update replaced the file.
fn without_deleted_mark(exe: PathBuf) -> PathBuf {
    match exe.to_str().and_then(|path| path.strip_suffix(" (deleted)")) {
        Some(path) => Path::new(path).to_path_buf(),
        None => exe,
    }
}

/// The version in a line of `pacman -Q`: "penguin-citizen-bin 0.7.1-1".
fn package_version(line: &str) -> Option<String> {
    let (name, version) = line.trim().split_once(' ')?;
    (name == AUR_PACKAGE && is_version(version)).then(|| version.to_owned())
}

/// The package in the AUR if `compare` finds it newer than `installed`.
fn newer_package(
    installed: &str,
    info: &AurInfo,
    compare: impl Fn(&str, &str) -> Option<Ordering>,
) -> Option<AppUpdate> {
    let latest = &info.results.iter().find(|p| p.name == AUR_PACKAGE)?.version;
    (is_version(latest) && compare(latest, installed)? == Ordering::Greater).then(|| AppUpdate {
        version: latest.clone(),
        url: AUR_PAGE_URL.to_owned(),
    })
}

/// Whether `text` looks like a package version. It is shown and passed to `vercmp`.
fn is_version(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_alphanumeric() || ".:_+~-".contains(c))
}

/// Compares two package versions by pacman's own rules; `vercmp` is part of pacman.
fn vercmp(a: &str, b: &str) -> Option<Ordering> {
    let result: i32 = output(Command::new("vercmp").args([a, b]))?.trim().parse().ok()?;
    Some(result.cmp(&0))
}

/// Standard output of a command that succeeded; `None` if it failed or is not installed.
fn output(command: &mut Command) -> Option<String> {
    clean_appimage_env(command);
    let out = command.output().ok().filter(|out| out.status.success())?;
    String::from_utf8(out.stdout).ok()
}

/// The release `tag` (e.g. "v0.7.2") if it is newer than `current`. The page's
/// address is built from the parsed version, not taken from the response.
fn newer_release(current: &Version, tag: &str) -> Option<AppUpdate> {
    let latest = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
    (latest > *current).then(|| AppUpdate {
        version: latest.to_string(),
        url: format!("{RELEASE_PAGE_URL}/v{latest}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn newer(current: &str, tag: &str) -> Option<String> {
        newer_release(&Version::parse(current).unwrap(), tag).map(|u| u.version)
    }

    #[test]
    fn only_a_newer_release_counts() {
        assert_eq!(newer("0.7.1", "v0.7.2").as_deref(), Some("0.7.2"));
        assert_eq!(newer("0.7.1", "v0.7.1"), None);
        assert_eq!(newer("0.7.2", "v0.7.1"), None, "a development build is ahead");
        assert_eq!(newer("0.9.9", "v0.10.0").as_deref(), Some("0.10.0"), "numbers, not text");
        assert_eq!(newer("0.8.0-rc.1", "v0.8.0").as_deref(), Some("0.8.0"));
    }

    #[test]
    fn unknown_tags_are_ignored() {
        for tag in ["", "v", "latest", "v0.8", "v0.8.0/../../../evil"] {
            assert_eq!(newer("0.7.1", tag), None, "{tag}");
        }
    }

    #[test]
    fn links_to_the_release_page() {
        let update = newer_release(&Version::new(0, 7, 1), "v0.7.2").unwrap();
        assert_eq!(update.url, "https://github.com/TomRhodan/penguin-citizen/releases/tag/v0.7.2");
    }

    fn aur(version: &str) -> AurInfo {
        serde_json::from_value(serde_json::json!({
            "resultcount": 1, "type": "multiinfo", "version": 5,
            "results": [{ "Name": AUR_PACKAGE, "Version": version, "OutOfDate": null }],
        }))
        .unwrap()
    }

    #[test]
    fn reads_the_installed_package_version() {
        assert_eq!(package_version("penguin-citizen-bin 0.7.1-1\n").as_deref(), Some("0.7.1-1"));
        for line in ["", "penguin-citizen-bin", "penguin-citizen 0.7.1-1", "penguin-citizen-bin --help"] {
            assert_eq!(package_version(line), None, "{line}");
        }
    }

    #[test]
    fn a_newer_package_links_to_the_aur() {
        let update = newer_package("0.7.1-1", &aur("0.7.1-2"), |_, _| Some(Ordering::Greater)).unwrap();
        assert_eq!((update.version.as_str(), update.url.as_str()), ("0.7.1-2", AUR_PAGE_URL));
        for result in [None, Some(Ordering::Equal), Some(Ordering::Less)] {
            assert_eq!(newer_package("0.7.1-1", &aur("0.7.1-1"), |_, _| result), None);
        }
        let newer = |_: &str, _: &str| Some(Ordering::Greater);
        assert_eq!(newer_package("0.7.1-1", &aur("--help"), newer), None);
        assert_eq!(newer_package("0.7.1-1", &AurInfo { results: vec![] }, newer), None, "package not in the AUR");
    }

    /// Needs pacman's `vercmp`; does nothing elsewhere (e.g. on the Ubuntu CI).
    #[test]
    fn package_releases_count_as_updates() {
        if vercmp("1", "1").is_none() {
            return;
        }
        let newer = |installed: &str, latest: &str| newer_package(installed, &aur(latest), vercmp).is_some();
        assert!(newer("0.7.1-1", "0.7.1-2"), "only the package changed");
        assert!(newer("0.7.1-9", "0.7.1-10"), "numbers, not text");
        assert!(newer("0.7.1-3", "0.7.2-1"), "a new version starts at 1 again");
        assert!(!newer("0.7.1-1", "0.7.1-1"));
        assert!(!newer("0.7.2-1", "0.7.1-5"), "built ahead of the AUR");
    }

    #[test]
    fn a_replaced_program_keeps_its_path() {
        for path in ["/usr/bin/penguin-citizen", "/usr/bin/penguin-citizen (deleted)"] {
            assert_eq!(without_deleted_mark(path.into()), Path::new("/usr/bin/penguin-citizen"));
        }
    }
}
