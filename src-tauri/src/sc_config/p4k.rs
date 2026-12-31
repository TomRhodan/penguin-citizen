use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Reads a text file from the Data.p4k archive and returns the content as a string.
#[tauri::command]
pub async fn read_p4k(
    game_path: String,
    version: String,
    file_path: String
) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&read_p4k_file(&game_path, &version, &file_path)?).into_owned())
}
/// Lists files in the P4K archive, optionally filtered by a pattern.
/// Searches the Central Directory and returns all filenames
/// that contain the filter pattern (case-insensitive).
#[tauri::command]
pub async fn list_p4k(
    game_path: String,
    version: String,
    pattern: Option<String>
) -> Result<Vec<String>, String> {
    let p = sc_base_dir(&game_path, &version)?.join("Data.p4k");
    if !p.exists() {
        return Err("No P4K".into());
    }

    let mut file = File::open(&p).map_err(|e| e.to_string())?;
    let file_length = file
        .metadata()
        .map_err(|e| e.to_string())?
        .len();
    let (cd_offset, cd_size) = find_central_directory(&mut file, file_length)?;

    file
        .seek(SeekFrom::Start(cd_offset))
        .map_err(|e| format!("Failed to seek to central directory: {}", e))?;
    let mut central_dir = vec![0u8; cd_size as usize];
    file
        .read_exact(&mut central_dir)
        .map_err(|e| format!("Failed to read central directory: {}", e))?;

    let filter = pattern.unwrap_or_default().to_lowercase();
    let mut results = vec![];
    let mut pos = 0;

    while pos + 46 <= central_dir.len() {
        if &central_dir[pos..pos + 4] != b"PK\x01\x02" {
            pos += 1;
            continue;
        }
        let name_length = u16::from_le_bytes([
            central_dir[pos + 28],
            central_dir[pos + 29],
        ]) as usize;
        if pos + 46 + name_length > central_dir.len() {
            break;
        }
        let name = String::from_utf8_lossy(&central_dir[pos + 46..pos + 46 + name_length]);
        if name.to_lowercase().contains(&filter) {
            results.push(name.to_string());
        }
        let extra_length = u16::from_le_bytes([
            central_dir[pos + 30],
            central_dir[pos + 31],
        ]) as usize;
        let comment_length = u16::from_le_bytes([
            central_dir[pos + 32],
            central_dir[pos + 33],
        ]) as usize;
        pos += 46 + name_length + extra_length + comment_length;
    }

    Ok(results)
}

/// Returns the file size of Data.p4k for an SC version.
/// Tries multiple possible base paths.
#[tauri::command]
pub async fn get_data_p4k_size(gp: String, version: String) -> Result<u64, String> {
    let exp = expand_tilde(&gp);

    // Try multiple possible paths
    let base_paths: Vec<PathBuf> = vec![
        Path::new(&exp).join("drive_c/Program Files/Roberts Space Industries/StarCitizen"),
        Path::new(&exp).join("StarCitizen"),
        Path::new(&exp).to_path_buf()
    ];

    let mut base = None;
    for p in &base_paths {
        if p.exists() && p.is_dir() {
            base = Some(p.clone());
            break;
        }
    }

    let base = base.ok_or_else(|| "StarCitizen directory not found".to_string())?;

    let data_p4k_path = base.join(&version).join("Data.p4k");

    if !data_p4k_path.exists() {
        return Err("Data.p4k not found".to_string());
    }

    let metadata = fs::metadata(&data_p4k_path).map_err(|e| e.to_string())?;
    Ok(metadata.len())
}

/// What `create_p4k_placeholders` actually did.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct P4kPlaceholderResult {
    /// Whether an empty Data.p4k.part was created (false = it was already there)
    pub created_part: bool,
    /// Whether an empty Data.p4k was created (false = a real download is present)
    pub created_p4k: bool,
}

/// Creates the empty placeholder files that unstick the RSI Launcher when it
/// hangs while calculating disk space.
///
/// The launcher then reports error 3004/3005/5006/5008 and its log shows
/// "Phase compute_size timed out". Pre-creating `Data.p4k.part` - and, on a
/// first install, `Data.p4k` - lets it get past that phase. Workaround from
/// the LUG knowledge base (news item of 2026-04-25, still active).
///
/// An existing `Data.p4k` is never touched: it holds the full ~100 GB download.
#[tauri::command]
pub async fn create_p4k_placeholders(
    gp: String,
    version: String
) -> Result<P4kPlaceholderResult, String> {
    tokio::task
        ::spawn_blocking(move || {
            let dir = sc_base_dir(&expand_tilde(&gp), &version)?;
            if !dir.is_dir() {
                return Err(format!("Version directory not found: {}", dir.display()));
            }

            let part = dir.join("Data.p4k.part");
            let created_part = if part.exists() {
                false
            } else {
                fs::write(&part, b"").map_err(|e|
                    format!("Failed to create {}: {}", part.display(), e)
                )?;
                true
            };

            // Only for a first install - an existing Data.p4k is the real game
            // data and must never be truncated.
            let p4k = dir.join("Data.p4k");
            let created_p4k = if fs::symlink_metadata(&p4k).is_ok() {
                false
            } else {
                fs::write(&p4k, b"").map_err(|e|
                    format!("Failed to create {}: {}", p4k.display(), e)
                )?;
                true
            };

            log::info!(
                "P4K placeholders in {}: part created={}, p4k created={}",
                dir.display(),
                created_part,
                created_p4k
            );

            Ok(P4kPlaceholderResult { created_part, created_p4k })
        }).await
        .map_err(|e| format!("Task failed: {}", e))?
}

/// Copies Data.p4k from a source version to a target version with progress reporting.
/// Sends "data-p4k-progress" events to the frontend (percent, copied bytes, speed).
/// At the end, a "data-p4k-copy-complete" event is sent.
///
/// The data goes to a temporary file first. An existing target is only replaced
/// (`replace_existing`) once that file is complete, so a cancelled or failed
/// copy leaves it untouched. Errors the UI translates start with a code:
/// `same_file`, `no_space`, `copy_running`, `cancelled`.
#[tauri::command]
pub async fn copy_data_p4k(
    gp: String,
    source_version: String,
    target_version: String,
    replace_existing: bool,
    _window: tauri::Window,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let base = get_sc_base_path(&gp)?;
    let source = base.join(&source_version).join("Data.p4k");
    let target = base.join(&target_version).join("Data.p4k");

    if !source.exists() {
        return Err(format!("Source Data.p4k not found at {}", source.display()));
    }
    copy_in_background(source, target, replace_existing, target_version.clone(), app_handle.clone()).await?;
    log::info!("Copied Data.p4k from {} to {}", source_version, target_version);

    // Emit completion event
    let _ = app_handle.emit("data-p4k-copy-complete", serde_json::json!({
        "version": target_version,
        "success": true,
        "operation": "copy"
    }));

    Ok(())
}

/// Runs the copy on a blocking thread and emits its progress for `version`.
async fn copy_in_background(
    source: PathBuf,
    target: PathBuf,
    replace_existing: bool,
    version: String,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let running = RunningCopy::start(&version)?;
    let start_time = std::time::Instant::now();
    tokio::task::spawn_blocking(move || {
        // Held by the thread itself: abort waits until the files are cleaned up.
        let _running = running;
        copy_p4k_inner(&source, &target, replace_existing, &COPY_CANCEL, |copied, total| {
            let elapsed = start_time.elapsed().as_secs_f64();
            let speed_bps = if elapsed > 0.0 { (copied as f64 / elapsed) as u64 } else { 0 };
            let percent = (copied as f64 / total as f64 * 100.0) as u32;
            let _ = app_handle.emit("data-p4k-progress", serde_json::json!({
                "version": version,
                "percent": percent,
                "copied_bytes": copied,
                "total_bytes": total,
                "speed_bps": speed_bps
            }));
        })
    })
    .await
    .map_err(|e| format!("Task error: {}", e))?
}

/// Set to stop the running copy; checked before every chunk.
static COPY_CANCEL: AtomicBool = AtomicBool::new(false);
/// Target version of the running copy. Only one may run at a time.
static COPY_RUNNING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Version that a `Data.p4k` is being copied to right now, if any.
pub(crate) fn running_copy() -> Option<String> {
    COPY_RUNNING.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Marks a copy as running until it is dropped.
struct RunningCopy;

impl RunningCopy {
    fn start(version: &str) -> Result<Self, String> {
        let mut copy = COPY_RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if copy.is_some() {
            return Err("copy_running: another Data.p4k copy is still running".to_string());
        }
        *copy = Some(version.to_string());
        COPY_CANCEL.store(false, Ordering::SeqCst);
        Ok(Self)
    }
}

impl Drop for RunningCopy {
    fn drop(&mut self) {
        *COPY_RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Copies a file with progress tracking (synchronous, for spawn_blocking).
/// Reads in 8MB chunks and reports progress every 10MB via the callback.
/// Stops with `cancelled` as soon as `cancel` is set. The data is on disk when
/// this returns `Ok`.
fn copy_with_progress(
    from: &Path,
    to: &Path,
    total_size: u64,
    cancel: &AtomicBool,
    mut progress_callback: impl FnMut(u64, u64),
) -> Result<u64, String> {
    use std::io::{Read, Write};

    let mut input = fs::File::open(from).map_err(|e| e.to_string())?;
    let mut output = fs::File::create(to).map_err(|e| e.to_string())?;
    // Marks the file as in use, see `remove_leftover`. The system drops the lock
    // when the app ends, however it ends.
    if let Err(e) = output.try_lock() {
        log::warn!("Could not lock {}: {e}", to.display());
    }

    let mut written: u64 = 0;
    let mut last_reported: u64 = 0;
    let report_interval: u64 = 10 * 1024 * 1024; // 10MB
    let mut buffer = vec![0u8; 8 * 1024 * 1024]; // 8MB buffer on heap

    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".to_string());
        }
        let bytes_read = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if bytes_read == 0 {
            break;
        }

        output.write_all(&buffer[..bytes_read]).map_err(|e| e.to_string())?;
        written += bytes_read as u64;

        if written - last_reported >= report_interval {
            progress_callback(written, total_size);
            last_reported = written;
        }
    }

    output.sync_all().map_err(|e| e.to_string())?;
    progress_callback(written, total_size);

    Ok(written)
}

/// Stops the running copy and returns once it has removed its temporary file.
/// Never touches a `Data.p4k`; without a running copy it does nothing.
#[tauri::command]
pub async fn abort_copy_data_p4k() -> Result<(), String> {
    for _ in 0..600 {
        if running_copy().is_none() {
            return Ok(());
        }
        COPY_CANCEL.store(true, Ordering::SeqCst);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Err("The copy did not stop in time".to_string())
}

/// Moves Data.p4k from a source version to a target version.
///
/// Same-filesystem case: instant atomic rename, no progress events.
/// Cross-filesystem case: falls back to copy-with-progress (emits the same
/// `data-p4k-progress` events as `copy_data_p4k`), then deletes the source.
///
/// An existing target is replaced only when `replace_existing` is true, and
/// only in the last step: if anything fails before, it stays as it was.
#[tauri::command]
pub async fn move_data_p4k(
    gp: String,
    source_version: String,
    target_version: String,
    replace_existing: bool,
    _window: tauri::Window,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    if source_version == target_version {
        return Err("Source and target must differ".to_string());
    }

    let base = get_sc_base_path(&gp)?;
    let source = base.join(&source_version).join("Data.p4k");
    let target = base.join(&target_version).join("Data.p4k");

    match move_data_p4k_inner(&source, &target, replace_existing)? {
        MoveOutcome::Renamed => {
            log::info!("Moved Data.p4k from {} to {} (same fs)", source_version, target_version);
            let _ = app_handle.emit("data-p4k-copy-complete", serde_json::json!({
                "version": target_version,
                "success": true,
                "operation": "move"
            }));
            Ok(())
        }
        MoveOutcome::CrossFilesystem => {
            log::info!("Cross-fs move from {} to {}: falling back to copy+delete", source_version, target_version);

            copy_in_background(
                source.clone(),
                target,
                replace_existing,
                target_version.clone(),
                app_handle.clone(),
            ).await?;

            // Copy succeeded — now remove source. If this fails, we have a copy at
            // target and the original at source: surface the error so user knows.
            fs::remove_file(&source)
                .map_err(|e| format!("Copy succeeded but failed to remove source: {}", e))?;

            log::info!("Moved Data.p4k from {} to {} (cross fs)", source_version, target_version);

            let _ = app_handle.emit("data-p4k-copy-complete", serde_json::json!({
                "version": target_version,
                "success": true,
                "operation": "move"
            }));
            Ok(())
        }
    }
}

/// Outcome of attempting an in-place move.
///
/// `Renamed` means `fs::rename` succeeded (same-filesystem, atomic, instant).
/// `CrossFilesystem` means the rename failed because the paths are on
/// different filesystems and the caller must fall back to copy + delete.
#[derive(Debug)]
pub enum MoveOutcome {
    Renamed,
    CrossFilesystem,
}

/// Moves a Data.p4k file from `source` to `target`, optionally replacing an
/// existing target. Pure filesystem logic — no Tauri events, no progress.
///
/// Returns `MoveOutcome::Renamed` on same-filesystem success, or
/// `MoveOutcome::CrossFilesystem` if the caller must fall back to copy-with-progress.
///
/// The source is left intact when this returns `CrossFilesystem` — the caller
/// is responsible for deleting it after a successful copy.
///
/// With `replace_existing = true` the rename itself replaces the target, so
/// source and target are both intact when this fails or returns `CrossFilesystem`.
pub fn move_data_p4k_inner(
    source: &Path,
    target: &Path,
    replace_existing: bool,
) -> Result<MoveOutcome, String> {
    // Follows links: a dead link must not replace a real file.
    if !source.exists() {
        return Err(format!("Source Data.p4k not found at {}", source.display()));
    }
    prepare_target(source, target, replace_existing)?;

    match fs::rename(source, target) {
        Ok(()) => Ok(MoveOutcome::Renamed),
        // EXDEV: cross-device rename not permitted
        Err(e) if e.raw_os_error() == Some(libc::EXDEV) => Ok(MoveOutcome::CrossFilesystem),
        Err(e) => Err(format!("Failed to move Data.p4k: {}", e)),
    }
}

/// Checks that `target` may be written from `source` and creates its folder.
/// Deletes nothing.
fn prepare_target(source: &Path, target: &Path, replace_existing: bool) -> Result<(), String> {
    // symlink_metadata so a link counts as present too
    if fs::symlink_metadata(target).is_ok() {
        if source_runs_through(source, target) {
            return Err("same_file: source and target use the same Data.p4k".to_string());
        }
        if !replace_existing {
            return Err("Target already has Data.p4k".to_string());
        }
    }
    match target.parent() {
        Some(parent) => fs::create_dir_all(parent).map_err(|e| format!("Failed to create target parent: {}", e)),
        None => Ok(()),
    }
}

/// Whether `source` is `target` or reaches its data through it (a chain of
/// links). Replacing `target` would then destroy the source as well.
///
/// The other direction is fine: a `target` that merely links to `source` can be
/// replaced without losing data.
fn source_runs_through(source: &Path, target: &Path) -> bool {
    // The file's own location, with links resolved in its folder but not in itself.
    let place = |p: &Path| Some(fs::canonicalize(p.parent()?).ok()?.join(p.file_name()?));
    let Some(target) = place(target) else {
        return false;
    };
    let mut hop = place(source);
    // Same limit as the kernel; a longer chain would not open anyway.
    for _ in 0..40 {
        let Some(current) = hop else {
            return false;
        };
        if current == target {
            return true;
        }
        let Ok(next) = fs::read_link(&current) else {
            return false;
        };
        hop = current.parent().and_then(|dir| place(&dir.join(next)));
    }
    false
}

/// Where new content is prepared, next to the target so the final rename is
/// atomic. Not `.part`: that name belongs to the RSI Launcher.
fn temp_path(target: &Path) -> PathBuf {
    target.with_file_name("Data.p4k.copying")
}

/// Removes a temporary file that a killed app left behind. A running copy holds
/// a lock on its file, so one from a second open app is reported, not removed.
fn remove_leftover(temp: &Path) -> Result<(), String> {
    let Ok(meta) = fs::symlink_metadata(temp) else {
        return Ok(());
    };
    // A link has no lock of its own, and opening it would reach the real file.
    // The lock ends with `_file`; a filesystem without locks counts as free.
    let _file = if meta.is_file() { fs::File::open(temp).ok() } else { None };
    if let Some(Err(fs::TryLockError::WouldBlock)) = _file.as_ref().map(fs::File::try_lock) {
        return Err("copy_running: another Data.p4k copy is still running".to_string());
    }
    fs::remove_file(temp).map_err(|e| format!("Failed to remove {}: {e}", temp.display()))?;
    log::info!("Removed unfinished copy {} ({} bytes)", temp.display(), meta.len());
    Ok(())
}

/// Removes the unfinished `Data.p4k` copies of all versions. Runs at app start:
/// they can be over 100 GB and nothing else would mention them.
pub(crate) fn remove_leftover_copies(gp: &str) {
    let Some(versions) = get_sc_base_path(gp).ok().and_then(|base| fs::read_dir(base).ok()) else {
        return;
    };
    for version in versions.flatten() {
        if let Err(e) = remove_leftover(&temp_path(&version.path().join("Data.p4k"))) {
            log::warn!("Unfinished Data.p4k copy kept: {e}");
        }
    }
}

/// Copies `source` to `target` through a temporary file. Whatever goes wrong,
/// an existing target stays as it was and the temporary file is removed.
fn copy_p4k_inner(
    source: &Path,
    target: &Path,
    replace_existing: bool,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    prepare_target(source, target, replace_existing)?;
    let total = fs::metadata(source).map_err(|e| e.to_string())?.len();
    let temp = temp_path(target);
    // It would count as used space.
    remove_leftover(&temp)?;
    if let Some(free) = target.parent().and_then(free_bytes) {
        check_space(total, free)?;
    }

    let result = copy_with_progress(source, &temp, total, cancel, progress).and_then(|written| {
        if cancel.load(Ordering::SeqCst) {
            return Err("cancelled".to_string());
        }
        if written != total {
            return Err(format!("Copy is incomplete: {written} of {total} bytes"));
        }
        fs::rename(&temp, target).map_err(|e| format!("Failed to put the copy in place: {}", e))
    });
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Makes `target` a symlink to `source`. An existing target is replaced only
/// after the link was created.
pub(super) fn link_p4k_inner(source: &Path, target: &Path, replace_existing: bool) -> Result<(), String> {
    prepare_target(source, target, replace_existing)?;
    let temp = temp_path(target);
    remove_leftover(&temp)?;
    std::os::unix::fs::symlink(source, &temp)
        .and_then(|()| fs::rename(&temp, target))
        .map_err(|e| {
            let _ = fs::remove_file(&temp);
            format!("Failed to create symlink: {}", e)
        })
}

/// Rejects a copy that does not fit. The old file is kept until the new one is
/// complete, so its space does not count.
fn check_space(needed: u64, free: u64) -> Result<(), String> {
    if free < needed {
        return Err(format!("no_space: {needed} bytes needed, {free} bytes free"));
    }
    Ok(())
}

/// Bytes available to the user on the filesystem of `dir`; `None` if unknown.
fn free_bytes(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: `path` is a valid NUL-terminated string and `stat` is only read
    // after statvfs reported success.
    unsafe {
        let mut stat: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut stat) == 0).then(|| stat.f_bavail * stat.f_frsize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    fn make_p4k(path: &Path, contents: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut f = std::fs::File::create(path).unwrap();
        f.write_all(contents).unwrap();
    }

    #[test]
    fn move_inner_same_fs_succeeds_when_target_empty() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("LIVE/Data.p4k");
        let dst = dir.path().join("PTU/Data.p4k");
        make_p4k(&src, b"payload");
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();

        let outcome = move_data_p4k_inner(&src, &dst, false).unwrap();

        assert!(matches!(outcome, MoveOutcome::Renamed));
        assert!(!src.exists(), "source should be gone");
        assert!(dst.exists(), "target should exist");
        assert_eq!(std::fs::read(&dst).unwrap(), b"payload");
    }

    #[test]
    fn move_inner_rejects_when_target_exists_without_replace() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("LIVE/Data.p4k");
        let dst = dir.path().join("PTU/Data.p4k");
        make_p4k(&src, b"new");
        make_p4k(&dst, b"old");

        let err = move_data_p4k_inner(&src, &dst, false).unwrap_err();

        assert!(err.contains("already"), "error: {}", err);
        assert_eq!(std::fs::read(&src).unwrap(), b"new", "source untouched");
        assert_eq!(std::fs::read(&dst).unwrap(), b"old", "target untouched");
    }

    #[test]
    fn move_inner_replaces_when_flag_set() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("LIVE/Data.p4k");
        let dst = dir.path().join("PTU/Data.p4k");
        make_p4k(&src, b"new");
        make_p4k(&dst, b"old");

        let outcome = move_data_p4k_inner(&src, &dst, true).unwrap();

        assert!(matches!(outcome, MoveOutcome::Renamed));
        assert!(!src.exists());
        assert_eq!(std::fs::read(&dst).unwrap(), b"new");
    }

    #[test]
    fn move_inner_rejects_missing_source() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("LIVE/Data.p4k");
        let dst = dir.path().join("PTU/Data.p4k");

        let err = move_data_p4k_inner(&src, &dst, false).unwrap_err();
        assert!(err.contains("not found"), "error: {}", err);
    }

    #[test]
    fn move_inner_creates_target_parent_dir() {
        let dir = tempdir().unwrap();
        let src = dir.path().join("LIVE/Data.p4k");
        let dst = dir.path().join("BRAND_NEW/Data.p4k");
        make_p4k(&src, b"payload");

        move_data_p4k_inner(&src, &dst, false).unwrap();

        assert!(dst.exists());
    }

    #[test]
    fn placeholders_never_truncate_an_existing_download() {
        let dir = tempdir().unwrap();
        let live = dir.path().join("drive_c/Program Files/Roberts Space Industries/StarCitizen/LIVE");
        std::fs::create_dir_all(&live).unwrap();
        std::fs::write(live.join("Data.p4k"), b"the real 100GB download").unwrap();

        let gp = dir.path().to_string_lossy().into_owned();
        let result = tokio::runtime::Runtime
            ::new()
            .unwrap()
            .block_on(create_p4k_placeholders(gp, "LIVE".into()))
            .unwrap();

        assert!(result.created_part, "the .part placeholder is what unsticks the launcher");
        assert!(!result.created_p4k, "an existing Data.p4k must be left alone");
        assert_eq!(std::fs::read(live.join("Data.p4k")).unwrap(), b"the real 100GB download");
    }

    #[test]
    fn placeholders_create_both_files_on_a_first_install() {
        let dir = tempdir().unwrap();
        let live = dir.path().join("drive_c/Program Files/Roberts Space Industries/StarCitizen/LIVE");
        std::fs::create_dir_all(&live).unwrap();

        let gp = dir.path().to_string_lossy().into_owned();
        let result = tokio::runtime::Runtime
            ::new()
            .unwrap()
            .block_on(create_p4k_placeholders(gp, "LIVE".into()))
            .unwrap();

        assert!(result.created_part);
        assert!(result.created_p4k);
        assert_eq!(std::fs::metadata(live.join("Data.p4k")).unwrap().len(), 0);
    }

    #[test]
    fn placeholders_fail_when_the_version_does_not_exist() {
        let dir = tempdir().unwrap();
        let gp = dir.path().to_string_lossy().into_owned();
        let result = tokio::runtime::Runtime
            ::new()
            .unwrap()
            .block_on(create_p4k_placeholders(gp, "PTU".into()));
        assert!(result.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn move_inner_moves_symlink_without_following() {
        let dir = tempdir().unwrap();
        let real = dir.path().join("real.p4k");
        let src = dir.path().join("LIVE/Data.p4k");
        let dst = dir.path().join("PTU/Data.p4k");
        make_p4k(&real, b"underlying");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&real, &src).unwrap();

        move_data_p4k_inner(&src, &dst, false).unwrap();

        assert!(std::fs::symlink_metadata(&src).is_err(), "source symlink gone");
        assert!(std::fs::symlink_metadata(&dst).unwrap().file_type().is_symlink(), "target is symlink");
        assert!(real.exists(), "underlying file untouched");
        assert_eq!(std::fs::read(&dst).unwrap(), b"underlying", "symlink resolves");
    }

    // ── Never lose the only real copy (#16, #17) ──

    use std::os::unix::fs::symlink;

    /// LIVE holds the real file, PTU links to it, EPTU links to PTU.
    fn linked_versions(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let [live, ptu, eptu] = ["LIVE", "PTU", "EPTU"].map(|v| dir.join(v).join("Data.p4k"));
        make_p4k(&live, b"real");
        for p in [&ptu, &eptu] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        }
        symlink(&live, &ptu).unwrap();
        symlink(&ptu, &eptu).unwrap();
        (live, ptu, eptu)
    }

    fn copy(source: &Path, target: &Path) -> Result<(), String> {
        copy_p4k_inner(source, target, true, &AtomicBool::new(false), |_, _| {})
    }

    fn is_link(p: &Path) -> bool {
        std::fs::symlink_metadata(p).unwrap().file_type().is_symlink()
    }

    fn only_data_p4k_in(dir: &Path) -> bool {
        std::fs::read_dir(dir).unwrap().flatten().all(|e| e.file_name() == "Data.p4k")
    }

    #[test]
    fn a_link_is_never_shared_back_to_its_source() {
        type Op = fn(&Path, &Path) -> Result<(), String>;
        let ops: [(&str, Op); 3] = [
            ("copy", copy),
            ("link", |s, t| link_p4k_inner(s, t, true)),
            ("move", |s, t| move_data_p4k_inner(s, t, true).map(|_| ())),
        ];
        for (name, op) in ops {
            let dir = tempdir().unwrap();
            let (live, ptu, eptu) = linked_versions(dir.path());
            for (source, target) in [(&ptu, &live), (&eptu, &live), (&eptu, &ptu), (&live, &live)] {
                let err = op(source, target).expect_err(name);
                assert!(err.starts_with("same_file"), "{name}: {err}");
            }
            assert!(!is_link(&live), "{name}");
            for p in [&live, &ptu, &eptu] {
                assert_eq!(std::fs::read(p).unwrap(), b"real", "{name}");
            }
        }
    }

    #[test]
    fn a_linked_version_folder_counts_as_the_same_file() {
        let dir = tempdir().unwrap();
        let live = dir.path().join("LIVE/Data.p4k");
        make_p4k(&live, b"real");
        symlink(dir.path().join("LIVE"), dir.path().join("PTU")).unwrap();
        assert!(copy(&dir.path().join("PTU/Data.p4k"), &live).is_err());
        assert_eq!(std::fs::read(&live).unwrap(), b"real");
    }

    #[test]
    fn a_link_can_become_an_independent_copy() {
        let dir = tempdir().unwrap();
        let (live, ptu, _) = linked_versions(dir.path());
        copy(&live, &ptu).unwrap();
        assert!(!is_link(&ptu) && !is_link(&live));
        assert_eq!(std::fs::read(&ptu).unwrap(), b"real");
        assert!(only_data_p4k_in(ptu.parent().unwrap()));
    }

    #[test]
    fn moving_the_real_file_over_its_link_works() {
        let dir = tempdir().unwrap();
        let (live, ptu, _) = linked_versions(dir.path());
        move_data_p4k_inner(&live, &ptu, true).unwrap();
        assert!(!live.exists() && !is_link(&ptu));
        assert_eq!(std::fs::read(&ptu).unwrap(), b"real");
    }

    #[test]
    fn a_dead_link_never_replaces_a_real_file() {
        let dir = tempdir().unwrap();
        let (live, ptu) = (dir.path().join("LIVE/Data.p4k"), dir.path().join("PTU/Data.p4k"));
        make_p4k(&live, b"real");
        std::fs::create_dir_all(ptu.parent().unwrap()).unwrap();
        symlink(dir.path().join("gone"), &ptu).unwrap();
        assert!(move_data_p4k_inner(&ptu, &live, true).is_err());
        assert_eq!(std::fs::read(&live).unwrap(), b"real");
    }

    #[test]
    fn a_cancelled_copy_keeps_the_old_file() {
        let dir = tempdir().unwrap();
        let (src, dst) = (dir.path().join("LIVE/Data.p4k"), dir.path().join("PTU/Data.p4k"));
        make_p4k(&src, b"new");
        make_p4k(&dst, b"old");
        // Cancelled at the very last moment: after everything was written.
        let cancel = AtomicBool::new(false);
        let err = copy_p4k_inner(&src, &dst, true, &cancel, |_, _| cancel.store(true, Ordering::SeqCst)).unwrap_err();
        assert_eq!(err, "cancelled");
        assert_eq!(std::fs::read(&dst).unwrap(), b"old");
        assert!(only_data_p4k_in(dst.parent().unwrap()), "the temporary file is gone");
    }

    #[test]
    fn a_failed_copy_keeps_the_old_file() {
        let dir = tempdir().unwrap();
        let (src, dst) = (dir.path().join("LIVE/Data.p4k"), dir.path().join("PTU/Data.p4k"));
        std::fs::create_dir_all(&src).unwrap(); // reading a folder fails
        make_p4k(&dst, b"old");
        assert!(copy(&src, &dst).is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), b"old");
        assert!(only_data_p4k_in(dst.parent().unwrap()));
    }

    #[test]
    fn a_copy_needs_room_for_the_whole_file() {
        assert!(check_space(100, 100).is_ok());
        assert!(check_space(100, 99).unwrap_err().starts_with("no_space"));
    }

    /// An installation with a half-finished copy in PTU, as a killed app leaves it.
    fn killed_copy(dir: &Path) -> (String, PathBuf) {
        let sc = dir.join("drive_c/Program Files/Roberts Space Industries/StarCitizen");
        make_p4k(&sc.join("LIVE/Data.p4k"), b"real");
        make_p4k(&sc.join("LIVE/Data.p4k.part"), b"launcher");
        make_p4k(&sc.join("PTU/Data.p4k"), b"old");
        make_p4k(&sc.join("PTU/Data.p4k.copying"), b"half");
        symlink(dir.join("not mounted"), sc.join("EPTU")).unwrap();
        (dir.to_string_lossy().into_owned(), sc)
    }

    #[test]
    fn a_killed_copy_is_cleaned_up_at_the_next_start() {
        let dir = tempdir().unwrap();
        let (gp, sc) = killed_copy(dir.path());
        remove_leftover_copies(&gp);
        assert!(!sc.join("PTU/Data.p4k.copying").exists());
        assert_eq!(std::fs::read(sc.join("PTU/Data.p4k")).unwrap(), b"old");
        assert_eq!(std::fs::read(sc.join("LIVE/Data.p4k")).unwrap(), b"real");
        assert!(sc.join("LIVE/Data.p4k.part").exists(), "belongs to the RSI Launcher");
    }

    /// The app can be open twice; the second one must not take the file away.
    #[test]
    fn a_copy_running_in_another_window_is_left_alone() {
        let dir = tempdir().unwrap();
        let (gp, sc) = killed_copy(dir.path());
        let (live, ptu) = (sc.join("LIVE/Data.p4k"), sc.join("PTU/Data.p4k"));
        let mut checked = false;
        copy_p4k_inner(&live, &ptu, true, &AtomicBool::new(false), |_, _| {
            remove_leftover_copies(&gp);
            assert!(sc.join("PTU/Data.p4k.copying").exists());
            assert!(copy(&live, &ptu).unwrap_err().starts_with("copy_running"));
            assert!(link_p4k_inner(&live, &ptu, true).unwrap_err().starts_with("copy_running"));
            checked = true;
        })
        .unwrap();
        assert!(checked);
        assert_eq!(std::fs::read(&ptu).unwrap(), b"real");
    }

    /// One test for the shared flags, so parallel tests cannot disturb it.
    #[tokio::test]
    async fn abort_stops_a_running_copy_and_nothing_else() {
        // Nothing runs: nothing happens.
        abort_copy_data_p4k().await.unwrap();
        assert_eq!(running_copy(), None);

        let dir = tempdir().unwrap();
        let (src, dst) = (dir.path().join("LIVE/Data.p4k"), dir.path().join("PTU/Data.p4k"));
        make_p4k(&src, b"new");
        make_p4k(&dst, b"old");
        let running = RunningCopy::start("PTU").unwrap();
        assert_eq!(running_copy().as_deref(), Some("PTU"));
        assert!(RunningCopy::start("EPTU").is_err_and(|e| e.starts_with("copy_running")));
        let (s, d) = (src.clone(), dst.clone());
        let copy = std::thread::spawn(move || {
            let _running = running;
            // Stands for a long copy: it only goes on once the abort arrived.
            copy_p4k_inner(&s, &d, true, &COPY_CANCEL, |_, _| {
                while !COPY_CANCEL.load(Ordering::SeqCst) {
                    std::thread::yield_now();
                }
            })
        });
        abort_copy_data_p4k().await.unwrap();
        assert!(only_data_p4k_in(dst.parent().unwrap()), "cleaned up before abort returns");
        assert_eq!(running_copy(), None, "closing the app is possible again");
        assert_eq!(copy.join().unwrap().unwrap_err(), "cancelled");
        assert_eq!(std::fs::read(&dst).unwrap(), b"old");
        // A cancelled copy does not cancel the next one.
        let _next = RunningCopy::start("PTU").unwrap();
        assert!(!COPY_CANCEL.load(Ordering::SeqCst));
    }
}
