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

//! What belongs to an installation, and what is somebody else's.
//!
//! The installation folder is chosen by the user and may hold other files, e.g.
//! when it is `~/Games`. Whatever deletes or moves an installation goes through
//! here, so it only ever touches files that the app, Wine or a driver created.

use std::path::Path;

/// Everything the app, Wine, winetricks or a graphics driver creates at the top
/// of the installation folder. Something missing here is left behind by a
/// reset; something wrong here deletes a user's file. When in doubt, leave it out.
const OWN_ENTRIES: [&str; 19] = [
    // Wine prefix
    "drive_c",
    "dosdevices",
    "system.reg",
    "user.reg",
    "userdef.reg",
    ".update-timestamp",
    // winetricks
    "winetricks.log",
    "no_win64_warnings",
    // Penguin Citizen
    "runners",
    ".tmp",
    ".dxvk_version",
    ".powershell_installed",
    // Shader caches: the drivers are pointed at this folder (configure_wine_env)
    "GLCache",
    "mesa_shader_cache",
    "mesa_shader_cache_db",
    "mesa_shader_cache_sf",
    "radv_builtin_shaders",
    "radv_builtin_shaders32",
    "radv_builtin_shaders64",
];

/// Created by the system at the top of a disk or by file managers: nobody's
/// files, so not worth a hint. They are not deleted either.
const SYSTEM_ENTRIES: [&str; 3] = ["lost+found", ".directory", ".Trash-"];

/// Names in `dir` that do not belong to an installation, sorted.
pub(crate) fn foreign_entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !OWN_ENTRIES.contains(&name.as_str()))
        .collect();
    names.sort();
    names
}

/// [`foreign_entries`] without what the system creates, for messages.
pub(crate) fn foreign_entries_to_mention(dir: &Path) -> Vec<String> {
    let mut names = foreign_entries(dir);
    names.retain(|name| !SYSTEM_ENTRIES.iter().any(|system| name.starts_with(system)));
    names
}

/// Whether `dir` holds anything that belongs to an installation.
pub(crate) fn has_own_entries(dir: &Path) -> bool {
    OWN_ENTRIES.iter().any(|name| std::fs::symlink_metadata(dir.join(name)).is_ok())
}

/// Deletes the installation in `dir` and keeps everything else. The folder
/// itself goes only when nothing is left in it.
pub(crate) fn remove_installation(dir: &Path) -> std::io::Result<()> {
    for name in OWN_ENTRIES {
        let path = dir.join(name);
        match std::fs::symlink_metadata(&path) {
            // A link is not a folder here: only the link itself is removed.
            Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&path)?,
            Ok(_) => std::fs::remove_file(&path)?,
            Err(_) => {}
        }
    }
    let _ = std::fs::remove_dir(dir); // fails when it is not empty
    Ok(())
}

/// A subfolder to suggest when `path` holds other files but no installation.
pub(crate) fn suggested_subfolder(path: &str) -> Option<String> {
    let expanded = crate::util::expand_tilde(path);
    let used = !foreign_entries_to_mention(Path::new(&expanded)).is_empty();
    (used && !crate::util::has_existing_install(&expanded))
        .then(|| format!("{}/star-citizen", path.trim_end_matches('/')))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(entries: &[&str]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        for e in entries {
            let path = tmp.path().join(e);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, e).unwrap();
        }
        tmp
    }

    const INSTALLED: [&str; 9] = [
        "drive_c/users/me/a.txt", "dosdevices/x", "runners/lug-1/bin/wine", "system.reg", "user.reg",
        ".tmp/x", ".dxvk_version", ".powershell_installed", "mesa_shader_cache/index",
    ];

    #[test]
    fn removing_an_installation_keeps_other_files() {
        let tmp = folder(&INSTALLED);
        std::fs::write(tmp.path().join("diary.txt"), "mine").unwrap();
        std::fs::create_dir_all(tmp.path().join("other-game/drive_c")).unwrap();
        assert_eq!(foreign_entries_to_mention(tmp.path()), ["diary.txt", "other-game"]);
        remove_installation(tmp.path()).unwrap();
        let mut left: Vec<_> = std::fs::read_dir(tmp.path()).unwrap().flatten().map(|e| e.file_name()).collect();
        left.sort();
        assert_eq!(left, ["diary.txt", "other-game"]);
        assert!(tmp.path().join("other-game/drive_c").exists());
    }

    #[test]
    fn removing_an_installation_removes_its_own_folder() {
        let tmp = folder(&INSTALLED);
        remove_installation(tmp.path()).unwrap();
        assert!(!tmp.path().exists());
        remove_installation(tmp.path()).unwrap(); // already gone
    }

    #[test]
    fn removing_an_installation_does_not_follow_links() {
        let (tmp, other) = (folder(&["system.reg"]), folder(&["save.dat"]));
        std::os::unix::fs::symlink(other.path(), tmp.path().join("drive_c")).unwrap();
        remove_installation(tmp.path()).unwrap();
        assert!(!tmp.path().exists() && other.path().join("save.dat").exists());
    }

    #[test]
    fn other_files_are_told_apart() {
        let tmp = folder(&INSTALLED);
        assert!(foreign_entries(tmp.path()).is_empty() && has_own_entries(tmp.path()));
        let tmp = folder(&["b.txt", "a/x"]);
        assert_eq!(foreign_entries(tmp.path()), ["a", "b.txt"]);
        assert!(!has_own_entries(tmp.path()));
        assert!(foreign_entries(Path::new("/does/not/exist")).is_empty());
    }

    #[test]
    fn a_subfolder_is_suggested_only_next_to_other_files() {
        let suggest = |tmp: &tempfile::TempDir| suggested_subfolder(&format!("{}/", tmp.path().display()));
        let used = folder(&["b.txt"]);
        assert_eq!(suggest(&used), Some(format!("{}/star-citizen", used.path().display())));
        assert_eq!(suggest(&folder(&INSTALLED)), None);
        assert_eq!(suggest(&folder(&["lost+found/x", ".directory"])), None, "an empty disk");
        // Adopted installations bring files of their own, e.g. sc-launch.sh.
        let adopted = folder(&["sc-launch.sh", "drive_c/Program Files/Roberts Space Industries/RSI Launcher/RSI Launcher.exe"]);
        assert_eq!(suggest(&adopted), None);
        assert_eq!(suggested_subfolder("/does/not/exist"), None);
    }
}
