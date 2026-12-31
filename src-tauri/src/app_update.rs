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

//! Looks for a newer release of Penguin Citizen on GitHub.
//!
//! It only informs: how to update depends on how the app was installed (AUR,
//! `.deb`, AppImage or portable), so nothing is downloaded.

use std::time::Duration;

use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::util::http_client;

/// GitHub leaves out drafts and pre-releases here.
const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/TomRhodan/penguin-citizen/releases/latest";
const RELEASE_PAGE_URL: &str = "https://github.com/TomRhodan/penguin-citizen/releases/tag";
const TIMEOUT: Duration = Duration::from_secs(15);

/// A release that is newer than the running app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppUpdate {
    /// Version without the leading `v`, e.g. "0.7.2"
    pub version: String,
    /// The release page
    pub url: String,
}

#[derive(Deserialize)]
struct LatestRelease {
    tag_name: String,
}

/// Returns the latest release if it is newer than the running app, else `None`.
/// `None` without a request when the check is switched off in the settings.
#[tauri::command]
pub async fn check_app_update(app: AppHandle) -> Result<Option<AppUpdate>, String> {
    if !crate::config::check_for_updates() {
        return Ok(None);
    }
    let release: LatestRelease = http_client()
        .get(LATEST_RELEASE_URL)
        .timeout(TIMEOUT)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|e| format!("Failed to look for a new version: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse the latest release: {e}"))?;
    let update = newer_release(&app.package_info().version, &release.tag_name);
    if let Some(update) = &update {
        log::info!("Penguin Citizen {} is available", update.version);
    }
    Ok(update)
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
}
