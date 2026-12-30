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

use std::path::{ Path, PathBuf };

/// Everything the app, Wine, winetricks or a graphics driver creates at the top
/// of the installation folder. Something missing here is left behind by a
/// reset; something wrong here deletes a user's file. When in doubt, leave it out.
/// In `runners`, only the runners this app downloaded count (see [`own_paths`]).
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

const RUNNERS: &str = "runners";

/// Everything in `dir` that belongs to an installation, relative to `dir`.
/// Other launchers use a `runners` folder too, so runners without the marker file
/// of this app are somebody else's; then the own ones are listed one by one.
pub(crate) fn own_paths(dir: &Path) -> Vec<PathBuf> {
    let mut own = Vec::new();
    for name in OWN_ENTRIES {
        let Ok(meta) = std::fs::symlink_metadata(dir.join(name)) else { continue };
        if name == RUNNERS && meta.is_dir() {
            let (ours, others) = split_runners(dir);
            if !others.is_empty() {
                own.extend(ours);
                continue;
            }
        }
        own.push(PathBuf::from(name));
    }
    own
}

/// The entries of `runners`, relative to `dir`: (downloaded by this app, others).
fn split_runners(dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    std::fs::read_dir(dir.join(RUNNERS))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| Path::new(RUNNERS).join(e.file_name()))
        .partition(|runner| crate::runners::is_own_runner(&dir.join(runner)))
}

/// Names in `dir` that do not belong to an installation, sorted.
pub(crate) fn foreign_entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !OWN_ENTRIES.contains(&name.as_str()))
        .collect();
    if std::fs::symlink_metadata(dir.join(RUNNERS)).is_ok_and(|m| m.is_dir()) {
        names.extend(split_runners(dir).1.iter().map(|p| p.to_string_lossy().into_owned()));
    }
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
    !own_paths(dir).is_empty()
}

/// Deletes the installation in `dir` and keeps everything else. The folder
/// itself goes only when nothing is left in it.
pub(crate) fn remove_installation(dir: &Path) -> std::io::Result<()> {
    for path in own_paths(dir) {
        let path = dir.join(path);
        // A link is not a folder here: only the link itself is removed.
        if std::fs::symlink_metadata(&path)?.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
    let _ = std::fs::remove_dir(dir); // fails when it is not empty
    Ok(())
}

/// Folders that Wine, winetricks, the RSI Launcher and the game create in
/// `drive_c` and its two program folders. Lower case.
const KNOWN_IN_DRIVE_C: [&str; 7] =
    ["program files", "program files (x86)", "programdata", "users", "windows", "openxr", "vrclient"];
const KNOWN_PROGRAMS: [&str; 13] = [
    "common files",
    "internet explorer",
    "windows media player",
    "windows nt",
    "windows defender",
    "windowspowershell",
    "powershell",
    "reference assemblies",
    "msbuild",
    "microsoft",
    "roberts space industries",
    "easyanticheat",
    "easyanticheat_eos",
];

/// Other programs in the Wine environment in `dir`, sorted. They are part of
/// `drive_c`, so they go with it: whoever deletes it has to name them first.
pub(crate) fn other_programs(dir: &Path) -> Vec<String> {
    let drive_c = dir.join("drive_c");
    let unknown = |folder: PathBuf, known: &[&str]| -> Vec<String> {
        std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.') && !known.contains(&name.to_lowercase().as_str()))
            .collect()
    };
    let mut names = unknown(drive_c.clone(), &KNOWN_IN_DRIVE_C);
    names.extend(unknown(drive_c.join("Program Files"), &KNOWN_PROGRAMS));
    names.extend(unknown(drive_c.join("Program Files (x86)"), &KNOWN_PROGRAMS));
    names.sort();
    names.dedup();
    names
}

/// A better folder when `path` is in use by something else and has no
/// installation: a subfolder next to other files, the default folder instead of
/// the Wine environment of another program.
pub(crate) fn suggested_path(path: &str) -> Option<String> {
    let expanded = crate::util::expand_tilde(path);
    let dir = Path::new(&expanded);
    if crate::util::has_existing_install(&expanded) {
        return None;
    }
    if !other_programs(dir).is_empty() {
        let default = dirs::home_dir()?.join("Games/star-citizen");
        return (default != dir).then(|| default.to_string_lossy().into_owned());
    }
    // Runners from elsewhere can be used by the installation.
    let used = foreign_entries_to_mention(dir).iter().any(|name| !name.starts_with("runners/"));
    used.then(|| format!("{}/star-citizen", path.trim_end_matches('/')))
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
        "drive_c/users/me/a.txt", "dosdevices/x", "runners/lug-1/.penguin-citizen-runner.json", "system.reg", "user.reg",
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
        let suggest = |tmp: &tempfile::TempDir| suggested_path(&format!("{}/", tmp.path().display()));
        let used = folder(&["b.txt"]);
        assert_eq!(suggest(&used), Some(format!("{}/star-citizen", used.path().display())));
        assert_eq!(suggest(&folder(&INSTALLED)), None);
        assert_eq!(suggest(&folder(&["lost+found/x", ".directory"])), None, "an empty disk");
        // Adopted installations bring files of their own, e.g. sc-launch.sh.
        let adopted = folder(&["sc-launch.sh", "drive_c/Program Files/Roberts Space Industries/RSI Launcher/RSI Launcher.exe"]);
        assert_eq!(suggest(&adopted), None);
        assert_eq!(suggested_path("/does/not/exist"), None);
    }

    #[test]
    fn only_runners_of_this_app_are_removed() {
        let tmp = folder(&INSTALLED);
        std::fs::create_dir(tmp.path().join("runners/.tmp-lug-2")).unwrap(); // aborted download
        for file in ["runners/my-own/bin/wine", "runners/notes.txt"] {
            std::fs::create_dir_all(tmp.path().join(file).parent().unwrap()).unwrap();
            std::fs::write(tmp.path().join(file), "mine").unwrap();
        }
        assert_eq!(foreign_entries(tmp.path()), ["runners/my-own", "runners/notes.txt"]);
        remove_installation(tmp.path()).unwrap();
        assert!(tmp.path().join("runners/my-own/bin/wine").exists() && tmp.path().join("runners/notes.txt").exists());
        assert!(!tmp.path().join("runners/lug-1").exists() && !has_own_entries(tmp.path()));
        // Existing runners can be used, so they are no reason for a subfolder.
        assert_eq!(suggested_path(&tmp.path().display().to_string()), None);
    }

    #[test]
    fn the_powershell_marker_belongs_to_the_installation() {
        let tmp = folder(&[".powershell_installed"]);
        assert!(foreign_entries(tmp.path()).is_empty());
    }

    #[test]
    fn other_programs_in_the_same_wine_environment_are_named() {
        let own = folder(&[
            "drive_c/windows/x", "drive_c/users/x", "drive_c/ProgramData/x", "drive_c/Program Files/Common Files/x",
            "drive_c/Program Files/PowerShell/x", "drive_c/Program Files (x86)/EasyAntiCheat_EOS/x",
            "drive_c/Program Files/Roberts Space Industries/RSI Launcher/RSI Launcher.exe",
        ]);
        assert!(other_programs(own.path()).is_empty());
        let shared = folder(&["drive_c/Program Files/OtherApp/save.dat", "drive_c/Games/Old/x", "drive_c/windows/x"]);
        assert_eq!(other_programs(shared.path()), ["Games", "OtherApp"]);
        let suggested = suggested_path(&shared.path().display().to_string()).unwrap();
        assert!(suggested.ends_with("/Games/star-citizen") && !suggested.starts_with(shared.path().to_str().unwrap()));
    }
}
