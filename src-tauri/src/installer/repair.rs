use crate::install_dir;
use crate::runners::resolve_wine_bin;
use crate::util::expand_tilde;
use serde::{ Deserialize, Serialize };
use std::path::{ Path, PathBuf };
use std::process::Command;
use tauri::{ AppHandle, Emitter };

use super::is_game_running;

// ── Launcher Repair ──────────────────────────────────────────────────

/// The game inside a Wine prefix: all channels with their data and settings.
const GAME_DIR: &str = "drive_c/Program Files/Roberts Space Industries/StarCitizen";

/// Information about an existing repair backup.
#[derive(Serialize, Deserialize, Clone)]
pub struct RepairBackupInfo {
    /// Full path to the backup directory
    pub path: String,
    /// Total size in bytes (approximate, top-level only for speed)
    pub size_bytes: u64,
    /// Timestamp extracted from the folder name (e.g. "20260406_143022")
    pub created: String,
    /// Whether the game itself is still inside
    pub has_game_data: bool,
}

/// Prepares a repair: the current Wine prefix becomes a timestamped backup, and
/// the game moves straight back to its place. After this, the frontend takes the
/// user through the normal installation wizard, which installs around the game.
///
/// Nothing is moved when the wizard could not be completed: `system_check: <ids>`
/// names the failed checks.
///
/// Returns the backup path on success.
#[tauri::command]
pub async fn repair_installation(app: AppHandle) -> Result<String, String> {
    let config = crate::config::load_config().await
        .map_err(|e| format!("Failed to load config: {}", e))?
        .ok_or("No configuration found")?;

    let install_path = expand_tilde(&config.install_path);

    if is_game_running() {
        return Err("Cannot repair while the game is running. Please stop it first.".into());
    }

    let path = install_path.clone();
    let failed = tokio::task::spawn_blocking(move || crate::system_check::failed_checks_for_repair(&path)).await
        .map_err(|e| format!("Task failed: {}", e))?;
    if !failed.is_empty() {
        return Err(format!("system_check: {}", failed.join(",")));
    }

    // Kill wineserver to clean up orphaned processes
    log::info!("Repair: killing wineserver...");
    // Use the active profile's runner from launch_working_state. If it's
    // empty (no runner picked yet), skip wineserver cleanup — there's
    // nothing meaningful to kill via that path.
    let working_runner = &config.launch_working_state.runner_name;
    let runner_name = if working_runner.is_empty() {
        None
    } else {
        Some(working_runner.as_str())
    };
    if let Some(name) = runner_name {
        let runner_dir = crate::runners::runner_dir(&install_path, name);
        if let Some(wine) = resolve_wine_bin(&runner_dir) {
            let wineserver = wine.with_file_name("wineserver");
            if wineserver.exists() {
                let _ = Command::new(wineserver.to_string_lossy().as_ref())
                    .arg("-k")
                    .env("WINEPREFIX", &install_path)
                    .output();
            }
        }
    }

    // Rename prefix to backup
    let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
    let install_dir = PathBuf::from(&install_path);
    let parent = install_dir.parent()
        .ok_or("Cannot determine parent directory of install path")?;
    let dir_name = install_dir.file_name()
        .ok_or("Cannot determine directory name of install path")?
        .to_string_lossy();
    let backup_name = format!("{}_repair_backup_{}", dir_name, timestamp);
    let backup_path = parent.join(&backup_name);

    log::info!("Repair: renaming {} -> {}", install_dir.display(), backup_path.display());
    set_prefix_aside(&install_dir, &backup_path)?;

    let _ = app.emit("repair-backup-created", backup_path.to_string_lossy().to_string());
    log::info!("Repair: prefix renamed to backup. User can now run a fresh installation.");

    Ok(backup_path.to_string_lossy().to_string())
}

/// Renames the prefix `install` to `backup` and moves the game and all files that
/// do not belong to the installation back at once, so they never depend on the
/// reinstall. If that fails, everything is put back.
fn set_prefix_aside(install: &Path, backup: &Path) -> Result<(), String> {
    std::fs::rename(install, backup).map_err(|e| format!("Failed to rename prefix to backup: {}", e))?;

    let mut stay = install_dir::foreign_entries(backup);
    if holds_game(backup) {
        stay.push(GAME_DIR.to_string());
    }
    let mut moved: Vec<String> = Vec::new();
    let result = stay.into_iter().try_for_each(|entry| {
        let target = install.join(&entry);
        target.parent().map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::rename(backup.join(&entry), &target))
            .map_err(|e| format!("Failed to keep {} in place: {}", target.display(), e))?;
        moved.push(entry);
        Ok(())
    });

    result.map_err(|e: String| {
        for entry in moved.iter().rev() {
            let _ = std::fs::rename(install.join(entry), backup.join(entry));
        }
        // Only the empty folders created for the game are left.
        for dir in Path::new(GAME_DIR).ancestors().skip(1) {
            let _ = std::fs::remove_dir(install.join(dir));
        }
        match std::fs::rename(backup, install) {
            Ok(()) => e,
            Err(undo) => format!("{} Your installation, including the game, is now at {} ({})", e, backup.display(), undo),
        }
    })
}

/// Whether the game folder is in this prefix or backup. A link counts too.
fn holds_game(prefix: &Path) -> bool {
    std::fs::symlink_metadata(prefix.join(GAME_DIR)).is_ok()
}

/// Moves the game from `backup` to `install`. Never deletes anything: a folder
/// without a game that is in the way (the launcher creates one) moves to the
/// backup, and a downloaded game stays (`target_in_use`).
fn restore_game(backup: &Path, install: &Path) -> Result<(), String> {
    let (source, target) = (backup.join(GAME_DIR), install.join(GAME_DIR));
    if crate::util::has_game_data(&install.to_string_lossy()) {
        return Err(format!("target_in_use: {} already holds a game", target.display()));
    }
    let failed = |e: std::io::Error| format!("Failed to move the game from {} to {}: {}", source.display(), target.display(), e);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(failed)?;
    }
    let replaced = holds_game(install).then(|| {
        source.with_file_name(format!("StarCitizen_replaced_{}", chrono::Local::now().format("%Y%m%d_%H%M%S")))
    });
    if let Some(replaced) = &replaced {
        std::fs::rename(&target, replaced).map_err(failed)?;
    }
    std::fs::rename(&source, &target).map_err(|e| {
        if let Some(replaced) = &replaced {
            let _ = std::fs::rename(replaced, &target);
        }
        failed(e)
    })
}

/// Moves the game out of a repair backup that still holds it: versions up to
/// 0.6.1 parked it there until the reinstall had finished.
#[tauri::command]
pub async fn restore_sc_data(backup_path: String, install_path: String) -> Result<(), String> {
    let install = PathBuf::from(expand_tilde(&install_path));
    let backup = PathBuf::from(&backup_path);
    check_is_backup(&backup, &install)?;
    if is_game_running() {
        return Err("game_running: stop the RSI Launcher and the game first".into());
    }
    restore_game(&backup, &install)?;
    log::info!("Restored the game from {} to {}", backup.display(), install.display());
    Ok(())
}

/// Checks whether a repair backup exists next to the installation directory.
/// One that still holds the game comes first, then the most recent one.
#[tauri::command]
pub async fn check_repair_backup(install_path: String) -> Result<Option<RepairBackupInfo>, String> {
    let install = PathBuf::from(expand_tilde(&install_path));
    tokio::task::spawn_blocking(move || find_backup(&install)).await
        .map_err(|e| format!("Task failed: {}", e))
}

fn find_backup(install: &Path) -> Option<RepairBackupInfo> {
    let prefix = format!("{}_repair_backup_", install.file_name()?.to_string_lossy());
    let (has_game_data, created, path) = std::fs::read_dir(install.parent()?).ok()?
        .flatten()
        // Without anything of ours, only other files are left: not a backup anymore.
        .filter(|entry| entry.path().is_dir() && install_dir::has_own_entries(&entry.path()))
        .filter_map(|entry| {
            let created = entry.file_name().to_string_lossy().strip_prefix(&prefix)?.to_string();
            Some((holds_game(&entry.path()), created, entry.path()))
        })
        .max()?;
    Some(RepairBackupInfo {
        size_bytes: dir_size_approx(&path),
        path: path.to_string_lossy().into_owned(),
        created,
        has_game_data,
    })
}

/// Deletes the old installation in a repair backup after validation. One that
/// still holds the game is only deleted with `include_game` (`contains_game`
/// otherwise). Other files, moved there by versions up to 0.6.1, are kept;
/// returns their names.
#[tauri::command]
pub async fn delete_repair_backup(backup_path: String, install_path: String, include_game: bool) -> Result<Vec<String>, String> {
    let install = PathBuf::from(expand_tilde(&install_path));
    let backup = PathBuf::from(&backup_path);
    check_deletable(&backup, &install, include_game)?;

    log::info!("Deleting repair backup: {} (game included: {})", backup.display(), holds_game(&backup));
    tokio::task::spawn_blocking(move || {
        install_dir::remove_installation(&backup)?;
        Ok(install_dir::foreign_entries_to_mention(&backup))
    }).await
        .map_err(|e| format!("Task failed: {}", e))?
        .map_err(|e: std::io::Error| format!("Failed to delete backup: {}", e))
}

fn check_deletable(backup: &Path, install: &Path, include_game: bool) -> Result<(), String> {
    check_is_backup(backup, install)?;
    if holds_game(backup) && !include_game {
        return Err("contains_game: the backup still holds the game".into());
    }
    Ok(())
}

/// Safety checks against misuse: the path must contain `_repair_backup_`, be in
/// the same parent directory as the install path, and exist.
fn check_is_backup(backup: &Path, install: &Path) -> Result<(), String> {
    let backup_name = backup.file_name()
        .ok_or("Invalid backup path")?
        .to_string_lossy();
    if !backup_name.contains("_repair_backup_") {
        return Err("Invalid backup path: does not look like a repair backup.".into());
    }
    let backup_parent = backup.parent().ok_or("Cannot determine backup parent")?;
    let install_parent = install.parent().ok_or("Cannot determine install parent")?;
    if backup_parent != install_parent {
        return Err("Invalid backup path: not in the same directory as the installation.".into());
    }
    if !backup.is_dir() {
        return Err("Backup directory does not exist.".into());
    }
    Ok(())
}

/// Calculates the approximate size of a directory (recursive).
/// Returns 0 on errors rather than failing.
fn dir_size_approx(path: &Path) -> u64 {
    let mut total: u64 = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let ft = entry.file_type();
            if let Ok(ft) = ft {
                if ft.is_file() {
                    total += entry.metadata().map(|m| m.len()).unwrap_or(0);
                } else if ft.is_dir() {
                    total += dir_size_approx(&entry.path());
                }
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{ symlink, PermissionsExt };

    const LAUNCHER: &str = "drive_c/Program Files/Roberts Space Industries/RSI Launcher/RSI Launcher.exe";
    const P4K: &str = "LIVE/Data.p4k";

    fn write(path: PathBuf, content: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn read(path: PathBuf) -> Vec<u8> {
        std::fs::read(path).unwrap_or_default()
    }

    struct Setup {
        _tmp: tempfile::TempDir,
        install: PathBuf,
        backup: PathBuf,
    }

    /// An installation with launcher and game; the backup does not exist yet.
    fn installed() -> Setup {
        let tmp = tempfile::tempdir().unwrap();
        let install = tmp.path().join("sc");
        write(install.join(LAUNCHER), b"old launcher");
        write(install.join(GAME_DIR).join(P4K), b"game");
        Setup { backup: tmp.path().join("sc_repair_backup_20260101_000000"), install, _tmp: tmp }
    }

    /// What 0.6.1 leaves behind when the reinstall never finished.
    fn stranded() -> Setup {
        let s = installed();
        std::fs::rename(&s.install, &s.backup).unwrap();
        s
    }

    #[test]
    fn repair_never_leaves_the_game_in_the_backup() {
        let s = installed();
        set_prefix_aside(&s.install, &s.backup).unwrap();
        assert_eq!(read(s.install.join(GAME_DIR).join(P4K)), b"game");
        assert!(!s.backup.join(GAME_DIR).exists());
        assert!(!s.install.join(LAUNCHER).exists(), "the prefix itself is fresh");
        assert_eq!(read(s.backup.join(LAUNCHER)), b"old launcher");
    }

    #[test]
    fn repair_works_without_a_game() {
        let s = installed();
        std::fs::remove_dir_all(s.install.join(GAME_DIR)).unwrap();
        set_prefix_aside(&s.install, &s.backup).unwrap();
        assert!(!s.install.exists() && s.backup.join(LAUNCHER).exists());
    }

    #[test]
    fn repair_puts_everything_back_when_the_game_cannot_be_moved() {
        let s = installed();
        let rsi = s.install.join(GAME_DIR).parent().unwrap().to_path_buf();
        let mode = |p: &Path, m| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        mode(&rsi, 0o555);
        let result = set_prefix_aside(&s.install, &s.backup);
        let back = rsi.exists();
        let holder = if back { &s.install } else { &s.backup };
        mode(holder.join(GAME_DIR).parent().unwrap(), 0o755);
        assert!(result.is_err() && back);
        assert!(!s.backup.exists());
        assert_eq!(read(s.install.join(GAME_DIR).join(P4K)), b"game");
        assert_eq!(read(s.install.join(LAUNCHER)), b"old launcher");
    }

    #[test]
    fn a_linked_game_folder_survives_repair_and_restore() {
        let s = installed();
        let real = s.install.parent().unwrap().join("other-disk");
        std::fs::rename(s.install.join(GAME_DIR), &real).unwrap();
        symlink(&real, s.install.join(GAME_DIR)).unwrap();
        set_prefix_aside(&s.install, &s.backup).unwrap();
        assert_eq!(read(s.install.join(GAME_DIR).join(P4K)), b"game");
        std::fs::rename(s.install.join(GAME_DIR), s.backup.join(GAME_DIR)).unwrap();
        restore_game(&s.backup, &s.install).unwrap();
        assert_eq!(read(s.install.join(GAME_DIR).join(P4K)), b"game");
    }

    #[test]
    fn restore_works_before_and_after_the_reinstall() {
        let s = stranded();
        restore_game(&s.backup, &s.install).unwrap();
        assert_eq!(read(s.install.join(GAME_DIR).join(P4K)), b"game");

        let s = stranded();
        write(s.install.join(GAME_DIR).join(P4K), b""); // our own placeholder
        write(s.install.join(GAME_DIR).join("LIVE/USER.cfg"), b"new settings");
        restore_game(&s.backup, &s.install).unwrap();
        assert_eq!(read(s.install.join(GAME_DIR).join(P4K)), b"game");
        // Nothing that was in the way is deleted.
        let rsi = s.backup.join(GAME_DIR).parent().unwrap().to_path_buf();
        let kept = std::fs::read_dir(rsi).unwrap().flatten().any(|e| read(e.path().join("LIVE/USER.cfg")) == b"new settings");
        assert!(kept);
    }

    #[test]
    fn restore_never_replaces_another_game() {
        let s = stranded();
        write(s.install.join(GAME_DIR).join("PTU/Data.p4k"), b"downloaded again");
        assert!(restore_game(&s.backup, &s.install).unwrap_err().starts_with("target_in_use"));
        assert_eq!(read(s.install.join(GAME_DIR).join("PTU/Data.p4k")), b"downloaded again");
        assert_eq!(read(s.backup.join(GAME_DIR).join(P4K)), b"game");
    }

    #[test]
    fn a_backup_with_the_game_is_found_before_a_newer_one() {
        let s = stranded();
        assert!(find_backup(&s.install).unwrap().has_game_data);
        let newer = s.install.parent().unwrap().join("sc_repair_backup_20270101_000000");
        write(newer.join(LAUNCHER), b"x");
        assert_eq!(PathBuf::from(find_backup(&s.install).unwrap().path), s.backup);
        restore_game(&s.backup, &s.install).unwrap();
        let found = find_backup(&s.install).unwrap();
        assert!(!found.has_game_data && newer == Path::new(&found.path));
    }

    #[test]
    fn a_backup_with_the_game_is_only_deleted_on_request() {
        let s = stranded();
        assert!(check_deletable(&s.backup, &s.install, false).unwrap_err().starts_with("contains_game"));
        check_deletable(&s.backup, &s.install, true).unwrap();
        restore_game(&s.backup, &s.install).unwrap();
        check_deletable(&s.backup, &s.install, false).unwrap();
        assert!(check_deletable(&s.install, &s.install, true).is_err(), "not a backup");
    }

    #[test]
    fn repair_leaves_other_files_where_they_are() {
        let s = installed();
        write(s.install.join("diary.txt"), b"mine");
        write(s.install.join("photos/1.jpg"), b"mine");
        set_prefix_aside(&s.install, &s.backup).unwrap();
        for file in ["diary.txt", "photos/1.jpg"] {
            assert_eq!(read(s.install.join(file)), b"mine");
            assert!(!s.backup.join(file).exists());
        }
        assert_eq!(read(s.install.join(GAME_DIR).join(P4K)), b"game");
        assert_eq!(read(s.backup.join(LAUNCHER)), b"old launcher");
    }

    #[test]
    fn deleting_an_old_backup_keeps_other_files() {
        let s = stranded(); // 0.6.1 moved everything into the backup
        write(s.backup.join("diary.txt"), b"mine");
        let path = |p: &Path| p.to_string_lossy().into_owned();
        let kept = tauri::async_runtime::block_on(delete_repair_backup(path(&s.backup), path(&s.install), true)).unwrap();
        assert_eq!(kept, ["diary.txt"]);
        assert_eq!(read(s.backup.join("diary.txt")), b"mine");
        assert!(!s.backup.join(LAUNCHER).exists());
        assert!(find_backup(&s.install).is_none(), "nothing of the old Wine environment is left");
    }
}
