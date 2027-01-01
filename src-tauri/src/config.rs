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

//! Configuration module for Penguin Citizen.
//!
//! This module manages all application configuration:
//! - Performance settings (esync, fsync, DXVK, etc.)
//! - Runner sources (Wine/Proton repositories on GitHub)
//! - Installation settings (path, mode)
//! - Caching of runner and DXVK data
//!
//! Configuration is stored in `~/.config/penguin-citizen/config.json`.
//! The cache is stored in `~/.config/penguin-citizen/cache.json`.

use serde::{ Deserialize, Serialize };
use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{ Path, PathBuf };

use crate::error::AppError;

/// Returns true if `s` looks like a DRM connector name (e.g. "DP-1", "HDMI-A-1").
/// Used by `load_config` to detect stale display-model values like "LG HDR 4K".
fn looks_like_connector(s: &str) -> bool {
    if s.is_empty() || s.contains(char::is_whitespace) {
        return false;
    }
    const PREFIXES: &[&str] = &[
        "DP-", "HDMI-A-", "HDMI-B-", "DVI-D-", "DVI-I-", "DVI-",
        "eDP-", "LVDS-", "VGA-", "DSI-", "Virtual-",
    ];
    PREFIXES.iter().any(|p| s.starts_with(p))
}

/// Writes content to a file with owner-only permissions (0o600).
///
/// Config and cache files may contain sensitive data (e.g. GitHub tokens),
/// so they must not be world-readable. This replaces plain `fs::write()`
/// for all files in `~/.config/penguin-citizen/`.
///
/// The content goes to a temporary file that then replaces the target, so a
/// full disk or a crash leaves the previous file as it was.
fn write_private(path: impl AsRef<Path>, content: &str) -> std::io::Result<()> {
    let target = follow_links(path.as_ref())?;
    // A name of its own for every write: two writes at the same time, also from
    // a second open app, must not end up in the same file.
    let mut temp = target.clone().into_os_string();
    temp.push(format!(".{}.tmp", uuid::Uuid::new_v4()));
    let temp = PathBuf::from(temp);

    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    let result = file
        .write_all(content.as_bytes())
        // Without this, a power loss after the rename can leave an empty file.
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&temp, &target));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Returns the file that `path` finally points to, which may not exist yet.
///
/// Renaming onto a symlink would replace the link itself, e.g. one into a
/// dotfiles folder.
fn follow_links(path: &Path) -> std::io::Result<PathBuf> {
    let mut target = path.to_path_buf();
    // Same limit as the kernel
    for _ in 0..40 {
        let Ok(link) = fs::read_link(&target) else {
            return Ok(target);
        };
        // An absolute link replaces the whole path here
        target = target.parent().unwrap_or(Path::new("")).join(link);
    }
    Err(std::io::Error::from_raw_os_error(libc::ELOOP))
}

/// Removes the temporary files that [`write_private`] leaves next to `path` when
/// the app is killed during a write. They can contain the GitHub token.
///
/// Younger files stay, another open app may still be writing them.
fn remove_leftovers(path: &Path) {
    const MIN_AGE: std::time::Duration = std::time::Duration::from_secs(60);
    let Ok(target) = follow_links(path) else { return };
    let (Some(dir), Some(name)) = (target.parent(), target.file_name().and_then(|n| n.to_str())) else {
        return;
    };
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let is_leftover = entry
            .file_name()
            .to_str()
            .and_then(|n| n.strip_prefix(name)?.strip_prefix('.')?.strip_suffix(".tmp"))
            .is_some_and(|id| uuid::Uuid::try_parse(id).is_ok());
        let is_old = || {
            let modified = entry.metadata().and_then(|m| m.modified()).ok();
            modified.and_then(|m| m.elapsed().ok()).is_some_and(|age| age >= MIN_AGE)
        };
        if is_leftover && is_old() {
            if let Err(e) = fs::remove_file(entry.path()) {
                log::warn!("[config] Failed to remove {}: {}", entry.path().display(), e);
            }
        }
    }
}

/// A custom environment variable that is set when launching Star Citizen.
///
/// Allows the user to define custom KEY=VALUE pairs
/// that are passed as environment variables to the Wine process.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomEnvVar {
    /// Name of the environment variable (e.g. "WINEDEBUG")
    pub key: String,
    /// Value of the environment variable (e.g. "-all")
    pub value: String,
    /// Whether this variable is active - disabled variables are ignored at launch
    pub enabled: bool,
}

/// Gamescope compositor settings for wrapping the Wine launch command.
///
/// When enabled, the game is launched inside gamescope with the specified flags.
/// Gamescope provides HDR support, resolution scaling, and cursor capture.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct GamescopeSettings {
    /// Whether to wrap the launch command with gamescope
    pub enabled: bool,
    /// Output width (-W flag)
    pub width: Option<u32>,
    /// Output height (-H flag)
    pub height: Option<u32>,
    /// Enable HDR pass-through (--hdr-enabled)
    pub hdr: bool,
    /// Force cursor grab (--force-grab-cursor)
    pub force_grab_cursor: bool,
    /// Grab keyboard input (-g)
    pub keyboard_grab: bool,
    /// Set GAMESCOPE_WSI_FORCE_BYPASS=1 - fixes a black game window under
    /// gamescope (LUG knowledge base, Unexpected Behavior)
    pub wsi_force_bypass: bool,
}

/// Performance settings for Wine/Star Citizen execution.
///
/// These settings control various Wine features, overlays, and
/// graphics options. They are set as environment variables at game launch.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PerformanceSettings {
    /// Eventfd-based synchronization - reduces overhead for multithreading
    pub esync: bool,
    /// Futex-based synchronization (Linux 5.16+) - faster than esync
    pub fsync: bool,
    /// Asynchronous shader compilation via DXVK - prevents shader stuttering
    pub dxvk_async: bool,
    /// Show MangoHud overlay - displays FPS, GPU/CPU load, etc.
    pub mangohud: bool,
    /// Show DXVK's own HUD - displays basic Vulkan/DXVK statistics
    pub dxvk_hud: bool,
    /// Native Wayland execution instead of X11/XWayland
    pub wayland: bool,
    /// Keep the Wayland settings but render through XWayland.
    ///
    /// Wine picks its graphics driver per prefix, and from Wine 11.14 on the
    /// Wayland driver never shows the RSI Launcher's window. This lets a user
    /// stay on their Wayland setup and still get a visible launcher with such a
    /// runner.
    #[serde(default)]
    pub x11_fallback: bool,
    /// Enable HDR mode (experimental, requires Wayland + HDR-capable monitor)
    pub hdr: bool,
    /// AMD FidelityFX Super Resolution - upscaling for performance improvement
    pub fsr: bool,
    /// Primary monitor for fullscreen mode (e.g. "DP-1", "HDMI-A-1")
    pub primary_monitor: Option<String>,
    /// Custom environment variables that are additionally set
    pub custom_env_vars: Vec<CustomEnvVar>,

    // --- GPU Selection ---
    /// DXVK_FILTER_DEVICE_NAME - force a specific GPU on hybrid systems
    pub gpu_device_filter: Option<String>,

    // --- NVIDIA ---
    /// Enable DLSS 4.0 (sets 6 DXVK_NVAPI env vars)
    pub nvidia_dlss: bool,
    /// Enable Smooth Motion (NVPRESENT_ENABLE_SMOOTH_MOTION + QUEUE_FAMILY)
    pub nvidia_smooth_motion: bool,
    /// Enable G-Sync latency optimization (__GL_GSYNC_ALLOWED + __GL_MaxFramesAllowed)
    pub nvidia_gsync: bool,

    // --- AMD ---
    /// Fix flickering lights on panel edges (radv_zero_vram=true)
    pub amd_radv_zero_vram: bool,
    /// Fix framerate drops on <8GB VRAM cards (RADV_PERFTEST=nogttspill)
    pub amd_nogttspill: bool,

    // --- Troubleshooting ---
    /// Pass --in-process-gpu CLI arg to RSI Launcher (fixes black/white window)
    pub in_process_gpu: bool,
    /// Set MESA_VK_WSI_PRESENT_MODE=mailbox (fixes Vulkan assertion crashes)
    pub vulkan_mailbox: bool,
    /// Set ENABLE_HDR_WSI=1 (HDR layer for NVIDIA without color manager)
    pub enable_hdr_wsi: bool,
    /// WINE_CPU_TOPOLOGY for multi-die CPUs (e.g. "16:0,1,2,...,15")
    pub wine_cpu_topology: Option<String>,
    /// Set LC_ALL=en_US.utf8 - fixes EAC error 60099 ("Failed to load the
    /// embedded resources") on non-English system locales
    pub force_locale: bool,
    /// Route Wine's input through XIM instead of IBus - fixes dead AltGr and
    /// non-US keys (umlauts, accents) in the game
    pub input_method_xim: bool,
    /// LANG override for the game process, e.g. "de_DE". None = inherit
    pub wine_lang: Option<String>,
    /// Set __GL_THREADED_OPTIMIZATIONS=0 - needed on NVIDIA with gamescope
    pub gl_threaded_off: bool,
    /// Cap the VRAM the game is allowed to allocate, in MiB. None = no cap.
    /// Works around VRAM exhaustion stutter on cards with little memory.
    pub vram_limit_mb: Option<u32>,
    /// Apply `vram_limit_mb` through the Mesa VRAM report layer instead of
    /// DXVK's dxgi.maxDeviceMemory - the variant for the Vulkan renderer
    pub vram_report_limit: bool,

    // --- Performance ---
    /// Wrap launch command with gamemoderun (Feral GameMode)
    pub gamemode: bool,

    // --- Gamescope ---
    /// Gamescope compositor settings
    pub gamescope: GamescopeSettings,
}

/// Defaults: esync, fsync, dxvk_async, and Wayland are enabled,
/// as they provide the best performance for most Linux systems.
impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            esync: true,
            fsync: true,
            dxvk_async: true,
            mangohud: false,
            dxvk_hud: false,
            wayland: true,
            x11_fallback: false,
            hdr: false,
            fsr: false,
            primary_monitor: None,
            custom_env_vars: vec![],
            gpu_device_filter: None,
            nvidia_dlss: false,
            nvidia_smooth_motion: false,
            nvidia_gsync: false,
            amd_radv_zero_vram: false,
            amd_nogttspill: false,
            in_process_gpu: false,
            vulkan_mailbox: false,
            enable_hdr_wsi: false,
            wine_cpu_topology: None,
            force_locale: false,
            input_method_xim: false,
            wine_lang: None,
            gl_threaded_off: false,
            vram_limit_mb: None,
            vram_report_limit: false,
            gamemode: false,
            gamescope: GamescopeSettings::default(),
        }
    }
}

/// Configuration for a Wine/Proton runner source.
///
/// Runner sources are GitHub repositories that provide precompiled Wine builds
/// as release assets. Each source has an API URL for
/// fetching the available releases.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct RunnerSourceConfig {
    /// Display name of the source (e.g. "LUG", "Kron4ek")
    pub name: String,
    /// GitHub API URL for releases (e.g. "https://api.github.com/repos/owner/repo/releases")
    pub api_url: String,
    /// Filter mode for release assets: "all" = all assets, "kron4ek" = special filter
    /// for the Kron4ek naming scheme (e.g. only "staging-tkg" builds)
    pub filter: Option<String>,
    /// Whether this source is included when fetching the runner list
    pub enabled: bool,
}

/// Defaults: empty name and URL, no filter, enabled by default.
impl Default for RunnerSourceConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            api_url: String::new(),
            filter: None,
            enabled: true,
        }
    }
}

/// Default schema version for newly-created configurations.
///
/// v1 = pre-Launch-Profiles (top-level `performance` and `selected_runner`).
/// v2 = current — wraps launch settings into named, switchable profiles.
pub(crate) fn default_show_system_runners() -> bool {
    true
}

/// Reads `show_system_runners` straight from the config file.
///
/// Used by the blocking scan paths, which have no `AppConfig` at hand; a missing
/// or unreadable config means the default (show them).
pub(crate) fn show_system_runners() -> bool {
    let Some(path) = config_file_path() else {
        return default_show_system_runners();
    };
    let Ok(contents) = fs::read_to_string(&path) else {
        return default_show_system_runners();
    };
    serde_json
        ::from_str::<AppConfig>(&contents)
        .map(|c| c.show_system_runners)
        .unwrap_or_else(|_| default_show_system_runners())
}

fn default_check_for_updates() -> bool {
    true
}

/// Reads `check_for_updates` straight from the config file. A missing or
/// unreadable config means the default (look for updates).
pub(crate) fn check_for_updates() -> bool {
    config_file_path().map_or(default_check_for_updates(), |path| check_for_updates_in(Path::new(&path)))
}

fn check_for_updates_in(path: &Path) -> bool {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|config| config.get("check_for_updates")?.as_bool())
        .unwrap_or_else(default_check_for_updates)
}

pub(crate) fn default_schema_version() -> u32 {
    2
}

/// Body of a Launch Profile — holds the actual launch-time settings.
///
/// Wrapped by [`LaunchProfile`] for stored profiles and held directly in
/// [`AppConfig::launch_working_state`] as the live edit buffer that
/// `launch_game` consumes.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct LaunchProfileBody {
    /// Wine runner directory name. Empty = no runner chosen yet.
    pub runner_name: String,
    /// All performance / graphics / overlay / env settings.
    pub performance: PerformanceSettings,
}

/// A named, savable Launch Profile.
///
/// Profiles let the user snapshot launch configurations (e.g. "Default",
/// "Wayland Test") and switch between them. Backend enforces unique
/// `name` across the profile list.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LaunchProfile {
    /// UUID v4. Stable identity across renames.
    pub id: String,
    /// User-visible name. Unique per AppConfig.
    pub name: String,
    /// Optional free-text description shown in the management UI.
    #[serde(default)]
    pub description: Option<String>,
    /// ISO-8601 timestamp of profile creation.
    pub created_at: String,
    /// ISO-8601 timestamp of the last "Update Profile" action.
    pub updated_at: String,
    /// The actual launch settings.
    pub body: LaunchProfileBody,
}

/// Main application configuration.
///
/// Contains all settings needed to run Star Citizen.
/// Persisted as JSON in `~/.config/penguin-citizen/config.json`.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AppConfig {
    /// Schema version. Migrations run on `load_config` for v < 2.
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// Installation path for Star Citizen and Wine runners (e.g. "~/Games/star-citizen")
    pub install_path: String,
    /// Saved launch profiles. Always non-empty after a successful load.
    pub launch_profiles: Vec<LaunchProfile>,
    /// UUID of the currently active profile. Always points into `launch_profiles`.
    pub active_launch_profile_id: String,
    /// Live working state — what `launch_game` reads. Diff against active profile = dirty.
    pub launch_working_state: LaunchProfileBody,
    /// Global fallback runner when a profile's runner is uninstalled at launch time.
    pub fallback_runner: Option<String>,
    /// Whether the user has dismissed the post-migration intro banner.
    pub has_seen_profile_intro: bool,
    /// Optional GitHub token for higher API rate limits when fetching releases
    pub github_token: Option<String>,
    /// Log level for the application (e.g. "info", "debug", "warn")
    pub log_level: String,
    /// Automatic backup of game configuration before each launch
    pub auto_backup_on_launch: Option<bool>,
    /// List of configured runner sources (GitHub repositories)
    pub runner_sources: Vec<RunnerSourceConfig>,
    /// Whether runners found on the system (CachyOS packages, Steam
    /// compatibility tools) are listed alongside the installed ones.
    #[serde(default = "default_show_system_runners")]
    pub show_system_runners: bool,
    /// Whether the app looks for a newer release of itself at the start.
    #[serde(default = "default_check_for_updates")]
    pub check_for_updates: bool,
    /// Installation mode: "full" = complete installation with all steps,
    /// "quick" = quick installation without optional steps
    pub install_mode: String,
    /// UI scale factor (1.0 = 100%, 0.5 = 50%, 2.0 = 200%)
    pub ui_scale: f64,
    /// UI language override (e.g. "en", "de"). None = auto-detect from system.
    pub language: Option<String>,
    /// Deprecated: the old global telemetry switch. Read only by the one-time
    /// migration into `deck.json` (`deck::profile_switch::migrate`); the Cockpit
    /// switch per launch profile replaces it. Kept so older app versions still
    /// find their field.
    #[serde(default)]
    pub telemetry_enabled: bool,
    /// Deprecated: the old telemetry passphrase. Read only by the one-time
    /// migration; the passphrase now lives in `deck.json`.
    #[serde(default)]
    pub telemetry_passphrase: Option<String>,
}

/// Defaults: Empty installation path (must be set by the user),
/// log level "info", and full installation mode.
impl Default for AppConfig {
    fn default() -> Self {
        Self {
            schema_version: default_schema_version(),
            install_path: String::new(),
            launch_profiles: vec![],
            active_launch_profile_id: String::new(),
            launch_working_state: LaunchProfileBody::default(),
            fallback_runner: None,
            has_seen_profile_intro: false,
            github_token: None,
            log_level: "info".to_string(),
            auto_backup_on_launch: None,
            runner_sources: vec![],
            show_system_runners: default_show_system_runners(),
            check_for_updates: default_check_for_updates(),
            install_mode: "full".to_string(),
            ui_scale: 1.0,
            language: None,
            telemetry_enabled: false,
            telemetry_passphrase: None,
        }
    }
}

/// Returns the first installed runner (alphabetically) under `runners_dir`.
///
/// A runner directory must contain a wine binary in a known layout to be
/// considered installed (see `runners::resolve_wine_bin`). Returns `None`
/// if the directory doesn't exist or holds no valid runners.
pub(crate) fn first_installed_runner(runners_dir: &Path) -> Option<String> {
    if !runners_dir.is_dir() {
        return None;
    }
    let mut names: Vec<String> = fs::read_dir(runners_dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_dir() {
                return None;
            }
            crate::runners::resolve_wine_bin(&p)?;
            p.file_name().map(|n| n.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    names.into_iter().next()
}

/// Migrates a raw config JSON value from v1 to v2 in place.
///
/// **v1 layout:** top-level `performance: PerformanceSettings` +
/// `selected_runner: Option<String>`.
///
/// **v2 layout:** `launch_profiles: [LaunchProfile]` (Default profile wraps
/// the v1 data) + `launch_working_state` mirroring it + auxiliary fields
/// (`fallback_runner`, `has_seen_profile_intro`).
///
/// `runners_dir` is used to auto-pick the first installed runner when the
/// v1 config has no `selected_runner`.
///
/// Returns `true` iff a migration actually ran (i.e. the file was v1).
pub(crate) fn migrate_v1_to_v2(raw: &mut serde_json::Value, runners_dir: &Path) -> bool {
    let Some(obj) = raw.as_object_mut() else {
        return false;
    };
    let current = obj
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .unwrap_or(1);
    if current >= 2 {
        return false;
    }

    let performance = obj
        .remove("performance")
        .unwrap_or_else(|| serde_json::to_value(PerformanceSettings::default()).unwrap_or(serde_json::json!({})));
    let selected_runner = obj
        .remove("selected_runner")
        .and_then(|v| v.as_str().map(String::from));

    let runner_name = match selected_runner {
        Some(s) if !s.trim().is_empty() => s,
        _ => first_installed_runner(runners_dir).unwrap_or_default(),
    };

    let now = chrono::Utc::now().to_rfc3339();
    let profile_id = uuid::Uuid::new_v4().to_string();

    let body = serde_json::json!({
        "runner_name": runner_name,
        "performance": performance,
    });
    let profile = serde_json::json!({
        "id": profile_id.clone(),
        "name": "Default",
        "description": serde_json::Value::Null,
        "created_at": now.clone(),
        "updated_at": now,
        "body": body.clone(),
    });

    if !obj.contains_key("launch_profiles") {
        obj.insert("launch_profiles".into(), serde_json::json!([profile]));
    }
    if !obj.contains_key("active_launch_profile_id") {
        obj.insert(
            "active_launch_profile_id".into(),
            serde_json::Value::String(profile_id.clone()),
        );
    }
    if !obj.contains_key("launch_working_state") {
        obj.insert("launch_working_state".into(), body);
    }
    if !obj.contains_key("fallback_runner") {
        obj.insert("fallback_runner".into(), serde_json::Value::Null);
    }
    if !obj.contains_key("has_seen_profile_intro") {
        obj.insert(
            "has_seen_profile_intro".into(),
            serde_json::Value::Bool(false),
        );
    }
    obj.insert(
        "schema_version".into(),
        serde_json::Value::Number(serde_json::Number::from(2u64)),
    );

    log::info!(
        "[config] migrated v1 -> v2: created Default profile '{}' (runner='{}')",
        profile_id,
        runner_name
    );
    true
}

/// Restores invariants on an `AppConfig` after deserialization.
///
/// Guarantees:
///   1. `launch_profiles.len() >= 1` — synthesizes a "Default" profile
///      from `launch_working_state` if the list is empty.
///   2. `active_launch_profile_id` points at an existing profile.
///
/// Called from `load_config` (after migration) and `save_config`.
pub(crate) fn ensure_default_profile(config: &mut AppConfig) {
    if config.launch_profiles.is_empty() {
        let id = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();
        let profile = LaunchProfile {
            id: id.clone(),
            name: "Default".to_string(),
            description: None,
            created_at: now.clone(),
            updated_at: now,
            body: config.launch_working_state.clone(),
        };
        config.launch_profiles.push(profile);
        config.active_launch_profile_id = id;
        log::info!("[config] synthesized Default profile (none existed)");
    } else if !config
        .launch_profiles
        .iter()
        .any(|p| p.id == config.active_launch_profile_id)
    {
        let first_id = config.launch_profiles[0].id.clone();
        log::warn!(
            "[config] active_launch_profile_id '{}' not found; resetting to '{}'",
            config.active_launch_profile_id,
            first_id
        );
        config.active_launch_profile_id = first_id;
    }
}

/// Returns the system locale as a two-letter language code (e.g. "de", "en").
///
/// Checks environment variables in order: LANGUAGE, LC_MESSAGES, LANG.
/// Parses values like "de_DE.UTF-8" down to "de".
/// Falls back to "en" if no locale can be determined.
#[tauri::command]
pub fn get_system_locale() -> String {
    for var in &["LANGUAGE", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            let val = val.trim().to_string();
            if val.is_empty() || val == "C" || val == "POSIX" {
                continue;
            }
            // LANGUAGE can contain colon-separated list, take the first
            let first = val.split(':').next().unwrap_or(&val);
            // Parse "de_DE.UTF-8" -> "de"
            let lang = first.split('_').next().unwrap_or(first);
            let lang = lang.split('.').next().unwrap_or(lang);
            if lang.len() >= 2 {
                return lang.to_lowercase();
            }
        }
    }
    "en".to_string()
}

// --- Cached data structures (Cache) ---
// The cache stores runner and DXVK data locally so that the GitHub API
// does not need to be queried on every start. The cache is stored in
// `~/.config/penguin-citizen/cache.json`.

/// Cached information about an available runner.
///
/// Contains all data needed to display and download a runner
/// without having to query the GitHub API again.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CachedRunner {
    /// Display name of the runner
    pub name: String,
    /// Name of the source this runner originates from
    pub source: String,
    /// Version number or release tag
    pub version: String,
    /// Direct download URL for the archive
    pub download_url: String,
    /// File name of the archive (e.g. "wine-lug-9.0.tar.xz")
    pub file_name: String,
    /// File size in bytes - used for the download progress indicator
    pub size_bytes: u64,
    /// Publication timestamp of the GitHub release (ISO-8601).
    /// Preserves the sort order across cache reloads. Absent in caches
    /// written before this field existed - the frontend treats such a
    /// cache as stale and refetches once.
    #[serde(default)]
    pub published_at: Option<String>,
}

/// Cached information about an available DXVK release.
///
/// DXVK translates DirectX calls to Vulkan and is essential
/// for Star Citizen's graphics performance on Linux.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CachedDxvkRelease {
    /// Version string of the DXVK release (e.g. "2.4")
    pub version: String,
    /// Direct download URL for the archive
    pub download_url: String,
    /// File name of the archive (e.g. "dxvk-2.4.tar.gz")
    pub file_name: String,
    /// File size in bytes - used for the download progress indicator
    pub size_bytes: u64,
}

/// Cache container for runner data with timestamp.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct RunnerCache {
    /// List of cached runner entries
    pub runners: Vec<CachedRunner>,
    /// Unix timestamp of the last cache update - enables expiration checking
    pub cached_at: u64,
}

/// Cache container for DXVK release data with timestamp.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct DxvkCache {
    /// List of cached DXVK release entries
    pub releases: Vec<CachedDxvkRelease>,
    /// Unix timestamp of the last cache update
    pub cached_at: u64,
}

/// Complete application cache containing both runner and DXVK data.
///
/// Stored as a single JSON file so that when updating one part
/// (e.g. only runners), the other part (DXVK) is not lost.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct AppCache {
    /// Cached runner data (Wine/Proton builds)
    pub runners: RunnerCache,
    /// Cached DXVK release data
    pub dxvk: DxvkCache,
}

/// Returns the path to the cache file (`~/.config/penguin-citizen/cache.json`).
/// Returns `None` if the configuration directory cannot be determined.
fn cache_file_path() -> Option<String> {
    dirs::config_dir().map(|p| {
        p.join("penguin-citizen").join("cache.json").to_string_lossy().into_owned()
    })
}

/// Result of validating an installation path.
///
/// Returned to the frontend to give the user feedback about
/// the chosen path (write permissions, free disk space, etc.).
#[derive(Serialize, Deserialize)]
pub struct PathValidation {
    /// Whether the path is overall valid (writable + sufficient space or an
    /// existing installation)
    pub valid: bool,
    /// Whether write permissions exist on the path
    pub writable: bool,
    /// Free disk space in gigabytes
    pub free_space_gb: u64,
    /// Whether at least 100 GB of free space is available
    pub space_sufficient: bool,
    /// Existing folder that was checked (the path itself or its nearest parent),
    /// empty without a path
    pub location: String,
    /// Files and folders at the path that do not belong to an installation
    pub foreign_entries: Vec<String>,
    /// Other programs in the Wine environment at the path
    pub other_programs: Vec<String>,
    /// Folder to use instead when the path is in use by something else
    pub suggested_path: Option<String>,
}

/// Information about a detected runner in the local installation directory.
///
/// Created when scanning the `runners/` directory. A valid
/// runner must contain a wine binary in a known layout
/// (e.g. `bin/wine`, `files/bin/wine`, `dist/bin/wine`).
#[derive(Serialize, Deserialize, Clone)]
pub struct DetectedRunner {
    /// Directory name of the runner (e.g. "wine-lug-9.0")
    pub name: String,
    /// Path to the runner's `bin/` directory
    pub bin_path: String,
    /// Full path to the Wine executable
    pub wine_executable: String,
    /// `true` when the runner is provided by the system instead of installed
    /// by Penguin Citizen (see `crate::system_runners`).
    #[serde(default)]
    pub system: bool,
    /// Badge label of a system runner ("CachyOS", "Steam", "System").
    /// `None` for runners installed by Penguin Citizen.
    #[serde(default)]
    pub origin: Option<String>,
}

/// Result of scanning for locally installed runners.
#[derive(Serialize, Deserialize)]
pub struct ScanRunnersResult {
    /// List of found runners
    pub runners: Vec<DetectedRunner>,
    /// Path to the `runners/` directory
    pub runners_dir: String,
}

use crate::runners::resolve_wine_bin;
use crate::util::{expand_tilde, has_existing_install, validate_env_var_key};

/// Finds the first existing parent directory in a path.
///
/// Used to check disk space and write permissions even when
/// the target path does not yet exist. Walks up the path until an
/// existing directory is found.
fn find_existing_parent(path: &str) -> String {
    let mut p = Path::new(path);
    while !p.exists() {
        match p.parent() {
            Some(parent) => {
                p = parent;
            }
            None => {
                // No more parent directories found - fallback to root
                return "/".into();
            }
        }
    }
    p.to_string_lossy().into_owned()
}

/// Determines the free disk space in gigabytes for a given path.
///
/// Uses the POSIX system call `statvfs` to query filesystem statistics.
/// `f_bavail` returns the blocks available to non-privileged users,
/// `f_frsize` the block size in bytes.
fn get_free_space_gb(path: &str) -> u64 {
    use std::ffi::CString;

    let c_path = match CString::new(path) {
        Ok(p) => p,
        Err(_) => {
            return 0;
        }
    };

    // SAFETY: c_path is a valid, NUL-terminated CString. statvfs is zero-initialized
    // and only read after a successful statvfs() call.
    unsafe {
        let mut stat: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c_path.as_ptr(), &mut stat) == 0 {
            // Available bytes = available blocks x block size
            let free_bytes = stat.f_bavail * stat.f_frsize;
            free_bytes / (1024 * 1024 * 1024)
        } else {
            0
        }
    }
}

/// Checks whether the current user has write permissions on a path.
///
/// Analyzes Unix file permissions (owner/group/other) and compares
/// them with the UID/GID of the current process. Root (UID 0) always has write permissions.
fn is_writable(path: &str) -> bool {
    let p = Path::new(path);
    if !p.exists() {
        return false;
    }
    match fs::metadata(p) {
        Ok(meta) => {
            let mode = meta.mode();
            let uid = meta.uid();
            let gid = meta.gid();
            // SAFETY: getuid/getgid are always safe to call, no preconditions
            let my_uid = unsafe { libc::getuid() };
            let my_gid = unsafe { libc::getgid() };

            // Root always has write access
            if my_uid == 0 {
                return true;
            }
            // Check owner write bit (bit 7, octal 0o200)
            if uid == my_uid {
                return (mode & 0o200) != 0;
            }
            // Check group write bit (bit 4, octal 0o020)
            if gid == my_gid {
                return (mode & 0o020) != 0;
            }
            // Check other write bit (bit 1, octal 0o002)
            (mode & 0o002) != 0
        }
        Err(_) => false,
    }
}

/// Returns the path to the configuration file (`~/.config/penguin-citizen/config.json`).
/// Returns `None` if the configuration directory cannot be determined.
pub(crate) fn config_file_path() -> Option<String> {
    dirs::config_dir().map(|p| {
        p.join("penguin-citizen").join("config.json").to_string_lossy().into_owned()
    })
}

/// Result of checking whether initial setup is needed.
#[derive(Serialize, Deserialize)]
pub struct SetupCheck {
    /// Whether the setup wizard needs to be shown
    pub needs_setup: bool,
    /// Suggested default installation path
    pub default_path: String,
}

// --- Tauri commands ---
// These functions are called from the frontend via `invoke()`.
// All blocking filesystem operations are executed in `spawn_blocking`
// to avoid blocking the Tokio runtime thread.

/// Checks whether initial setup needs to be performed.
///
/// Setup is needed if no configuration file exists
/// or the stored installation path does not point to an existing
/// directory.
#[tauri::command]
pub async fn check_needs_setup() -> Result<SetupCheck, AppError> {
    tokio::task
        ::spawn_blocking(move || {
            // Default installation path: ~/Games/star-citizen, fallback to /tmp
            let default_path = if let Ok(home) = std::env::var("HOME") {
                format!("{}/Games/star-citizen", home)
            } else {
                "/tmp/star-citizen".into()
            };
            let config = config_file_path()
                .and_then(|p| fs::read_to_string(p).ok())
                .and_then(|c| serde_json::from_str::<AppConfig>(&c).ok());
            setup_check(config.as_ref().map(|c| c.install_path.as_str()), default_path)
        }).await
        .map_err(|e| AppError::Task(e.to_string()))
}

/// Whether the first setup has to run: no install path is configured, or its
/// folder is gone. With a repair backup next to it the setup is skipped and the
/// folder is created again, because the way to get the game back is in Help,
/// which the first setup would hide.
fn setup_check(configured: Option<&str>, default_path: String) -> SetupCheck {
    let Some(configured) = configured.filter(|p| !p.is_empty()) else {
        return SetupCheck { needs_setup: true, default_path };
    };
    let expanded = expand_tilde(configured);
    let install = Path::new(&expanded);
    let usable = install.exists() ||
        (crate::installer::has_repair_backup(install) && fs::create_dir_all(install).is_ok());
    SetupCheck { needs_setup: !usable, default_path: configured.to_string() }
}

/// Removes the passphrase of the old global Cockpit switch from config.json.
pub(crate) fn forget_legacy_passphrase(config: &Path) -> Result<(), String> {
    let text = match fs::read_to_string(config) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("read config: {e}")),
    };
    let mut json: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("parse config: {e}"))?;
    if json.as_object_mut().and_then(|o| o.remove("telemetry_passphrase")).is_some_and(|v| !v.is_null()) {
        let text = serde_json::to_string_pretty(&json).map_err(|e| format!("serialize config: {e}"))?;
        write_private(config, &text).map_err(|e| format!("write config: {e}"))?;
    }
    Ok(())
}

/// Creates the installation directory recursively (including all parent directories).
#[tauri::command]
pub async fn create_install_directory(path: String) -> Result<(), AppError> {
    tokio::task
        ::spawn_blocking(move || {
            let expanded = expand_tilde(&path);
            fs::create_dir_all(&expanded).map_err(|e| format!("Failed to create directory: {}", e))
        }).await
        .map_err(|e| AppError::Task(e.to_string()))?
        .map_err(Into::into)
}

/// Turns the facts about an install path into the validation result.
///
/// Too little space only rejects a new installation. With an existing one the
/// path stays valid and `space_sufficient` is false, so the UI can warn.
fn evaluate_install_path(
    location: &str,
    writable: bool,
    free_space_gb: u64,
    existing_install: bool,
) -> PathValidation {
    let space_sufficient = free_space_gb >= 100;
    PathValidation {
        valid: writable && (space_sufficient || existing_install),
        writable,
        free_space_gb,
        space_sufficient,
        location: location.to_string(),
        foreign_entries: Vec::new(),
        other_programs: Vec::new(),
        suggested_path: None,
    }
}

/// Validates an installation path for write permissions and sufficient disk space.
///
/// Checks the nearest existing parent directory, since the target path
/// may not yet exist. A new installation requires at least 100 GB of free space.
#[tauri::command]
pub async fn validate_install_path(path: String) -> Result<PathValidation, AppError> {
    tokio::task
        ::spawn_blocking(move || {
            let expanded = expand_tilde(&path);

            if expanded.is_empty() {
                return PathValidation {
                    valid: false,
                    writable: false,
                    free_space_gb: 0,
                    space_sufficient: false,
                    location: String::new(),
                    foreign_entries: Vec::new(),
                    other_programs: Vec::new(),
                    suggested_path: None,
                };
            }

            let existing_parent = find_existing_parent(&expanded);
            let writable = is_writable(&existing_parent);
            let free_space_gb = get_free_space_gb(&existing_parent);
            PathValidation {
                foreign_entries: crate::install_dir::foreign_entries_to_mention(Path::new(&expanded)),
                other_programs: crate::install_dir::other_programs(Path::new(&expanded)),
                suggested_path: crate::install_dir::suggested_path(&path),
                ..evaluate_install_path(&existing_parent, writable, free_space_gb, has_existing_install(&expanded))
            }
        }).await
        .map_err(|e| AppError::Task(e.to_string()))
}

/// Scans the `runners/` directory for locally installed Wine runners.
///
/// A valid runner is detected if it contains a wine binary in a known layout.
/// Results are returned sorted alphabetically by name.
#[tauri::command]
pub async fn scan_runners(base_path: String) -> Result<ScanRunnersResult, AppError> {
    tokio::task
        ::spawn_blocking(move || {
            let show_system_runners = show_system_runners();
            let expanded = expand_tilde(&base_path);
            let runners_dir = Path::new(&expanded).join("runners");
            let runners_dir_str = runners_dir.to_string_lossy().into_owned();

            let mut runners = Vec::new();

            // Search all subdirectories in the runners/ folder
            if runners_dir.is_dir() {
                if let Ok(entries) = fs::read_dir(&runners_dir) {
                    for entry in entries.flatten() {
                        let entry_path = entry.path();
                        // Only directories are potential runners
                        if !entry_path.is_dir() {
                            continue;
                        }

                        // Check known wine binary locations (standard Wine + Proton layouts)
                        if let Some(wine_exe) = resolve_wine_bin(&entry_path) {
                            let name = entry_path
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into_owned();
                            let bin_path = wine_exe.parent()
                                .map(|p| p.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let wine_executable = wine_exe.to_string_lossy().into_owned();

                            runners.push(DetectedRunner {
                                name,
                                bin_path,
                                wine_executable,
                                system: false,
                                origin: None,
                            });
                        } else {
                            log::warn!(
                                "Skipping {}: no wine binary in a known layout (bin/wine, files/bin/wine, dist/bin/wine)",
                                entry_path.display()
                            );
                        }
                    }
                }
            }

            runners.sort_by(|a, b| a.name.cmp(&b.name));

            // Append runners the system provides (CachyOS packages, Steam
            // compatibility tools). A local runner of the same name wins, so
            // they are only added when the name is still free.
            if show_system_runners {
                for system in crate::system_runners::scan() {
                    if runners.iter().any(|r| r.name == system.name) {
                        continue;
                    }
                    let Some(wine_exe) = crate::runners::resolve_wine_bin(&system.path) else {
                        continue;
                    };
                    runners.push(DetectedRunner {
                        name: system.name,
                        bin_path: wine_exe
                            .parent()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        wine_executable: wine_exe.to_string_lossy().into_owned(),
                        system: true,
                        origin: Some(system.origin.to_string()),
                    });
                }
            }

            ScanRunnersResult {
                runners,
                runners_dir: runners_dir_str,
            }
        }).await
        .map_err(|e| AppError::Task(e.to_string()))
}

/// Saves the configuration to the JSON file.
///
/// Performs an intelligent merge with the existing configuration
/// so that fields not managed by the frontend (e.g. github_token,
/// runner_sources) are not accidentally overwritten or deleted.
#[tauri::command]
pub async fn save_config(config: AppConfig) -> Result<(), AppError> {
    // Validate custom environment variable keys before saving — both
    // in the live working state and in every saved profile, so a
    // malformed key in any persisted location is caught.
    for env_var in &config.launch_working_state.performance.custom_env_vars {
        validate_env_var_key(&env_var.key)?;
    }
    for profile in &config.launch_profiles {
        for env_var in &profile.body.performance.custom_env_vars {
            validate_env_var_key(&env_var.key)?;
        }
    }

    tokio::task
        ::spawn_blocking(move || -> Result<(), String> {
            let path = config_file_path().ok_or("Could not determine config directory")?;
            let config_path = Path::new(&path);

            // Create configuration directory if it does not yet exist
            if let Some(parent) = config_path.parent() {
                fs
                    ::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create config directory: {}", e))?;
            }

            // Merge with existing configuration to preserve fields
            // that the frontend does not send
            let defaults = AppConfig::default();
            let mut merged = if
                let Some(existing) = config_path
                    .exists()
                    .then(|| fs::read_to_string(config_path).ok())
                    .flatten()
                    .and_then(|c| serde_json::from_str::<AppConfig>(&c).ok())
            {
                // Preserve runner sources: use existing ones if available,
                // otherwise apply defaults
                let runner_sources = if
                    existing.runner_sources.is_empty() &&
                    config.runner_sources.is_empty()
                {
                    defaults.runner_sources.clone()
                } else if config.runner_sources.is_empty() {
                    existing.runner_sources
                } else {
                    config.runner_sources
                };

                AppConfig {
                    // GitHub token: empty string = explicit deletion,
                    // Some = new value, None = keep existing token
                    github_token: match &config.github_token {
                        Some(t) if t.is_empty() => None,
                        Some(_) => config.github_token,
                        None => existing.github_token,
                    },
                    runner_sources,
                    // Never set by the frontend, whose copy may be older than a
                    // Cockpit reset that removed it.
                    telemetry_passphrase: existing.telemetry_passphrase,
                    // Empty strings mean "not sent by the frontend" -> keep existing value
                    install_mode: if config.install_mode.is_empty() {
                        existing.install_mode
                    } else {
                        config.install_mode
                    },
                    ..config
                }
            } else {
                // No existing configuration - use provided values,
                // fill in only string defaults for empty incoming values.
                AppConfig {
                    runner_sources: if config.runner_sources.is_empty() {
                        defaults.runner_sources
                    } else {
                        config.runner_sources
                    },
                    log_level: if config.log_level.is_empty() {
                        defaults.log_level
                    } else {
                        config.log_level
                    },
                    install_mode: if config.install_mode.is_empty() {
                        defaults.install_mode
                    } else {
                        config.install_mode
                    },
                    ..config
                }
            };

            // Restore launch-profile invariants (≥1 profile, valid active id)
            // before persisting, so a malformed/empty incoming config can't
            // produce a corrupt v2 file on disk.
            ensure_default_profile(&mut merged);

            let json = serde_json
                ::to_string_pretty(&merged)
                .map_err(|e| format!("Failed to serialize config: {}", e))?;

            write_private(config_path, &json).map_err(|e| format!("Failed to write config: {}", e))?;

            Ok(())
        }).await
        .map_err(|e| AppError::Task(e.to_string()))?
        .map_err(Into::into)
}

/// Loads the configuration from the JSON file.
///
/// Returns `None` if the file does not exist or cannot be read.
/// See [`load_config_from`] for what is written back.
#[tauri::command]
pub async fn load_config() -> Result<Option<AppConfig>, AppError> {
    tokio::task
        ::spawn_blocking(move || load_config_from(Path::new(&config_file_path()?))).await
        .map_err(|e| AppError::Task(e.to_string()))
}

/// Loads the configuration from `path` and brings it up to date.
///
/// If the runner sources are empty, the default sources are inserted. Changes
/// like this are written back so they are available on the next load. If that
/// fails, the loaded configuration is returned all the same.
fn load_config_from(path: &Path) -> Option<AppConfig> {
    remove_leftovers(path);
    let contents = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[config] Failed to read config file {}: {}", path.display(), e);
            return None;
        }
    };

    // Parse to a generic JSON value first so we can detect and migrate
    // pre-v2 schemas (top-level `performance` + `selected_runner`)
    // before the strict AppConfig deserialization runs.
    let mut raw: serde_json::Value = match serde_json::from_str(&contents) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[config] Failed to parse config JSON: {}", e);
            return None;
        }
    };

    let stored = raw.clone();

    // Determine runners directory for migration's auto-pick of an
    // installed runner when the legacy config has no `selected_runner`.
    let install_path_str = raw
        .get("install_path")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let runners_dir = if install_path_str.is_empty() {
        std::path::PathBuf::new()
    } else {
        Path::new(&expand_tilde(&install_path_str)).join("runners")
    };

    migrate_v1_to_v2(&mut raw, &runners_dir);

    let config: AppConfig = match serde_json::from_value(raw) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[config] Failed to deserialize migrated config: {}", e);
            return None;
        }
    };

    // If no runner sources are configured, insert defaults
    // and write to file immediately so they are persistently available
    let defaults = AppConfig::default();
    let mut config = if config.runner_sources.is_empty() {
        AppConfig {
            runner_sources: defaults.runner_sources.clone(),
            ..config
        }
    } else {
        config
    };

    // Restore launch-profile invariants (≥1 profile, valid active id).
    ensure_default_profile(&mut config);

    // Migrate stale primary_monitor values: older app versions stored
    // the display model name (e.g. "LG HDR 4K") instead of the DRM
    // connector (e.g. "DP-1"). Wine/Proton ignore the bogus value, so
    // replace it with the primary connector if a mismatch is detected.
    let stale = config
        .launch_working_state
        .performance
        .primary_monitor
        .as_ref()
        .map(|s| !s.is_empty() && (s.contains(char::is_whitespace) || !looks_like_connector(s)))
        .unwrap_or(false);
    if stale {
        let monitors = crate::system_check::detect_monitors_sync();
        if !monitors.is_empty() {
            let saved = config.launch_working_state.performance.primary_monitor.clone().unwrap_or_default();
            let still_valid = monitors.iter().any(|m| m.name == saved);
            if !still_valid {
                let primary = monitors.iter().find(|m| m.primary).unwrap_or(&monitors[0]);
                log::warn!(
                    "[config] Migrating primary_monitor {:?} -> {:?} (not a valid DRM connector)",
                    saved,
                    primary.name
                );
                config.launch_working_state.performance.primary_monitor = Some(primary.name.clone());
            }
        }
    }

    // Persist if anything changed (new defaults, migrations, profile invariants).
    // Both sides are compared as parsed JSON, so formatting does not count.
    if let Ok(json) = serde_json::to_string_pretty(&config) {
        let changed = serde_json::from_str::<serde_json::Value>(&json).ok() != Some(stored);
        if changed {
            if let Err(e) = write_private(path, &json) {
                log::error!("[config] Failed to save the updated config {}: {}", path.display(), e);
            }
        }
    }

    Some(config)
}

/// Resets the entire application to its initial state.
///
/// Deletes the installation (runners, Wine prefix, game data) but no other files
/// in the installation directory, the configuration file, and the cache. However, the GitHub token is preserved
/// since it must be manually entered and should not be lost.
#[tauri::command]
pub async fn reset_app() -> Result<(), AppError> {
    let _lock = crate::installer::lock_idle_prefix()?;
    let config_path = config_file_path().ok_or(AppError::Config("Could not determine config directory".into()))?;
    let cache_path = cache_file_path();

    // Load existing configuration to determine installation path and token
    let existing: Option<AppConfig> = fs
        ::read_to_string(&config_path)
        .ok()
        .and_then(|c| serde_json::from_str(&c).ok());

    let install_path = existing
        .as_ref()
        .map(|c| expand_tilde(&c.install_path))
        .unwrap_or_default();
    let github_token = existing.as_ref().and_then(|c| c.github_token.clone());

    // Delete the installation (runners, prefix, game data)
    if !install_path.is_empty() {
        tokio::task::spawn_blocking(move || crate::install_dir::remove_installation(Path::new(&install_path)))
            .await
            .map_err(|e| AppError::Task(e.to_string()))??;
    }

    // Remove configuration file
    let _ = fs::remove_file(&config_path);

    // Remove cache file
    if let Some(cp) = cache_path {
        let _ = fs::remove_file(&cp);
    }

    // Preserve the GitHub token in a minimal configuration
    // so the user does not have to enter it again
    if let Some(token) = github_token {
        let minimal = AppConfig {
            github_token: Some(token),
            ..AppConfig::default()
        };
        if let Ok(json) = serde_json::to_string_pretty(&minimal) {
            if let Some(parent) = Path::new(&config_path).parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Err(e) = write_private(&config_path, &json) {
                log::error!("[config] Failed to keep the GitHub token after the reset: {}", e);
            }
        }
    }

    Ok(())
}

// --- Cache commands ---
// The cache functions store and load runner and DXVK data separately,
// but in the same JSON file (AppCache). When saving, the existing file
// is loaded and only the relevant part is updated so that the other
// part (e.g. DXVK during a runner update) is not lost.

/// Loads the runner cache from the cache file.
/// Returns an empty cache if the file does not exist or is invalid.
#[tauri::command]
pub async fn load_runner_cache() -> Result<RunnerCache, AppError> {
    tokio::task
        ::spawn_blocking(move || {
            let path = match cache_file_path() {
                Some(p) => p,
                None => {
                    return RunnerCache::default();
                }
            };
            let contents = match fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => {
                    return RunnerCache::default();
                }
            };
            let cache: AppCache = match serde_json::from_str(&contents) {
                Ok(c) => c,
                Err(_) => {
                    return RunnerCache::default();
                }
            };
            cache.runners
        }).await
        .map_err(|e| AppError::Task(e.to_string()))
}

/// Saves the runner data to the cache with the current timestamp.
///
/// Loads the existing cache, updates only the runner part, and writes
/// the entire file back so the DXVK cache is preserved.
#[tauri::command]
pub async fn save_runner_cache(runners: Vec<CachedRunner>) -> Result<(), AppError> {
    // Set current Unix timestamp to record the time of caching
    let runners_cache = RunnerCache {
        runners,
        cached_at: std::time::SystemTime
            ::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };

    let result = tokio::task::spawn_blocking(move || {
        let path = match cache_file_path() {
            Some(p) => p,
            None => {
                return Err("Could not determine cache directory".to_string());
            }
        };
        let cache_path = Path::new(&path);

        if let Some(parent) = cache_path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                return Err(format!("Failed to create cache directory: {}", e));
            }
        }

        // Load existing cache to preserve the DXVK part
        let mut cache = if cache_path.exists() {
            fs::read_to_string(&path)
                .ok()
                .and_then(|c| serde_json::from_str(&c).ok())
                .unwrap_or_default()
        } else {
            AppCache::default()
        };

        // Only update the runner part
        cache.runners = runners_cache;

        let json = match serde_json::to_string_pretty(&cache) {
            Ok(j) => j,
            Err(e) => {
                return Err(format!("Failed to serialize cache: {}", e));
            }
        };

        if let Err(e) = write_private(cache_path, &json) {
            return Err(format!("Failed to write cache: {}", e));
        }

        Ok(())
    }).await;

    result.map_err(|e| AppError::Task(e.to_string()))?.map_err(Into::into)
}

/// Loads the DXVK cache from the cache file.
/// Returns an empty cache if the file does not exist or is invalid.
#[tauri::command]
pub async fn load_dxvk_cache() -> Result<DxvkCache, AppError> {
    tokio::task
        ::spawn_blocking(move || {
            let path = match cache_file_path() {
                Some(p) => p,
                None => {
                    return DxvkCache::default();
                }
            };
            let contents = match fs::read_to_string(&path) {
                Ok(c) => c,
                Err(_) => {
                    return DxvkCache::default();
                }
            };
            let cache: AppCache = match serde_json::from_str(&contents) {
                Ok(c) => c,
                Err(_) => {
                    return DxvkCache::default();
                }
            };
            cache.dxvk
        }).await
        .map_err(|e| AppError::Task(e.to_string()))
}

/// Saves the DXVK release data to the cache with the current timestamp.
///
/// Works analogously to `save_runner_cache` - loads the existing cache,
/// updates only the DXVK part, and preserves the runner cache.
#[tauri::command]
pub async fn save_dxvk_cache(releases: Vec<CachedDxvkRelease>) -> Result<(), AppError> {
    // Set current Unix timestamp
    let dxvk_cache = DxvkCache {
        releases,
        cached_at: std::time::SystemTime
            ::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    };

    let result = tokio::task::spawn_blocking(move || {
        let path = match cache_file_path() {
            Some(p) => p,
            None => {
                return Err("Could not determine cache directory".to_string());
            }
        };
        let cache_path = Path::new(&path);

        if let Some(parent) = cache_path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                return Err(format!("Failed to create cache directory: {}", e));
            }
        }

        // Load existing cache to preserve the runner part
        let mut cache = if cache_path.exists() {
            fs::read_to_string(&path)
                .ok()
                .and_then(|c| serde_json::from_str(&c).ok())
                .unwrap_or_default()
        } else {
            AppCache::default()
        };

        // Only update the DXVK part
        cache.dxvk = dxvk_cache;

        let json = match serde_json::to_string_pretty(&cache) {
            Ok(j) => j,
            Err(e) => {
                return Err(format!("Failed to serialize cache: {}", e));
            }
        };

        if let Err(e) = write_private(cache_path, &json) {
            return Err(format!("Failed to write cache: {}", e));
        }

        Ok(())
    }).await;

    result.map_err(|e| AppError::Task(e.to_string()))?.map_err(Into::into)
}

// --- Runner source management ---
// Runner sources can be added individually or imported as a predefined set
// (LUG helper sources).

/// Result of adding a new runner source.
#[derive(Serialize, Deserialize)]
pub struct AddRunnerSourceResult {
    /// Whether the addition was successful
    pub success: bool,
    /// Status message for the UI display
    pub message: String,
    /// Names of the newly added sources
    pub added_sources: Vec<String>,
}

/// Adds a new runner source from a GitHub API URL.
///
/// Validates the inputs (name not empty, valid GitHub API URL) and
/// checks for duplicates. The filter is automatically determined based on
/// the name: "kron4ek" for Kron4ek builds (special naming scheme),
/// "all" for all other sources.
#[tauri::command]
pub async fn add_runner_source_from_github(
    name: String,
    api_url: String
) -> Result<AddRunnerSourceResult, AppError> {
    let name = name.trim().to_string();
    let api_url = api_url.trim().to_string();

    // Input validation
    if name.is_empty() {
        return Err(AppError::Validation("Name cannot be empty".into()));
    }
    if api_url.is_empty() {
        return Err(AppError::Validation("API URL cannot be empty".into()));
    }

    // Check URL format - only GitHub API URLs are supported
    let parsed_url = reqwest::Url::parse(&api_url).map_err(|_| {
        AppError::Validation("URL must be a valid GitHub API URL (e.g., https://api.github.com/repos/owner/repo/releases)".into())
    })?;
    if parsed_url.host_str() != Some("api.github.com") || !parsed_url.path().starts_with("/repos/") {
        return Err(AppError::Validation(
            "URL must be a GitHub API URL (e.g., https://api.github.com/repos/owner/repo/releases)".into()
        ));
    }

    tokio::task
        ::spawn_blocking(move || {
            let config_path = match config_file_path() {
                Some(p) => Path::new(&p).to_path_buf(),
                None => {
                    return Err("Could not determine config directory".to_string());
                }
            };

            // Load existing configuration or use defaults
            let mut config = if config_path.exists() {
                let contents = fs::read_to_string(&config_path).map_err(|e| e.to_string())?;
                serde_json::from_str::<AppConfig>(&contents).map_err(|e| e.to_string())?
            } else {
                AppConfig::default()
            };

            // Check for duplicates by name
            if config.runner_sources.iter().any(|s| s.name == name) {
                return Ok(AddRunnerSourceResult {
                    success: false,
                    message: format!("Source '{}' already exists", name),
                    added_sources: vec![],
                });
            }

            // Automatically determine filter: Kron4ek builds have a special
            // naming scheme and need their own filter
            let filter = if name.to_lowercase().contains("kron4ek") {
                Some("kron4ek".into())
            } else {
                Some("all".into())
            };

            // Add new source to the list
            config.runner_sources.push(RunnerSourceConfig {
                name: name.clone(),
                api_url: api_url.clone(),
                filter,
                enabled: true,
            });

            // Save config
            let json = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
            write_private(&config_path, &json).map_err(|e| e.to_string())?;

            Ok(AddRunnerSourceResult {
                success: true,
                message: format!("Added source '{}'", name),
                added_sources: vec![name],
            })
        }).await
        .map_err(|e| AppError::Task(e.to_string()))?
        .map_err(Into::into)
}

/// Imports the predefined runner sources from the LUG helper project.
///
/// LUG (Linux Users Group) provides special Wine builds optimized for
/// Star Citizen. This function adds the three sources lug-helper ships with
/// (LUG, LUG Experimental, RawFox) and skips already existing sources
/// (duplicate check by name).
///
/// Kron4ek is deliberately not among them: lug-helper dropped it in v4.14 as
/// unsuitable for Star Citizen. Configs that already have it keep it, and it
/// can still be added by hand - the Kron4ek asset filter stays in place for
/// exactly that case.
#[tauri::command]
pub async fn import_lug_helper_sources() -> Result<AddRunnerSourceResult, AppError> {
    // Predefined LUG helper Wine runner sources
    // (based on https://github.com/starcitizen-lug/lug-helper)
    let lug_sources = vec![
        ("LUG", "https://api.github.com/repos/starcitizen-lug/lug-wine/releases"),
        (
            "LUG Experimental",
            "https://api.github.com/repos/starcitizen-lug/lug-wine-experimental/releases",
        ),
        ("RawFox", "https://api.github.com/repos/starcitizen-lug/raw-wine/releases")
    ];

    tokio::task
        ::spawn_blocking(move || {
            let config_path = match config_file_path() {
                Some(p) => Path::new(&p).to_path_buf(),
                None => {
                    return Err("Could not determine config directory".to_string());
                }
            };

            // Load existing configuration
            let mut config = if config_path.exists() {
                let contents = fs::read_to_string(&config_path).map_err(|e| e.to_string())?;
                serde_json::from_str::<AppConfig>(&contents).map_err(|e| e.to_string())?
            } else {
                AppConfig::default()
            };

            let mut added_sources = Vec::new();

            // Check each source individually and only add new ones
            for (name, api_url) in lug_sources {
                // Duplicate check: only add if the name does not yet exist
                if !config.runner_sources.iter().any(|s| s.name == name) {
                    // Determine filter based on the source name
                    let filter = if name.to_lowercase().contains("kron4ek") {
                        Some("kron4ek".into())
                    } else {
                        Some("all".into())
                    };

                    config.runner_sources.push(RunnerSourceConfig {
                        name: name.to_string(),
                        api_url: api_url.to_string(),
                        filter,
                        enabled: true,
                    });
                    added_sources.push(name.to_string());
                }
            }

            // Save configuration (even if no new sources were added)
            let json = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
            write_private(&config_path, &json).map_err(|e| e.to_string())?;

            let message = if added_sources.is_empty() {
                "All LUG sources already configured".to_string()
            } else {
                format!("Added {} new source(s)", added_sources.len())
            };

            Ok(AddRunnerSourceResult {
                success: true,
                message,
                added_sources,
            })
        }).await
        .map_err(|e| AppError::Task(e.to_string()))?
        .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_install_needs_100_gb() {
        let low = evaluate_install_path("/games", true, 99, false);
        assert!(!low.valid && !low.space_sufficient);
        let enough = evaluate_install_path("/games", true, 100, false);
        assert!(enough.valid && enough.space_sufficient);
    }

    #[test]
    fn existing_install_is_valid_with_little_space() {
        let v = evaluate_install_path("/games", true, 55, true);
        assert!(v.valid);
        assert!(!v.space_sufficient, "the UI shows its warning from this flag");
    }

    #[test]
    fn existing_install_still_needs_write_permission() {
        assert!(!evaluate_install_path("/games", false, 500, true).valid);
    }

    #[test]
    fn old_config_without_telemetry_keys_deserialises() {
        let cfg: AppConfig = serde_json::from_str(r#"{"install_path":"/x"}"#).unwrap();
        assert!(!cfg.telemetry_enabled);
        assert_eq!(cfg.telemetry_passphrase, None);
    }

    fn make_profile(name: &str, runner: &str) -> LaunchProfile {
        LaunchProfile {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            description: None,
            created_at: "2026-05-03T10:00:00+00:00".to_string(),
            updated_at: "2026-05-03T10:00:00+00:00".to_string(),
            body: LaunchProfileBody {
                runner_name: runner.to_string(),
                performance: PerformanceSettings::default(),
            },
        }
    }

    #[test]
    fn app_config_default_has_sensible_values() {
        let config = AppConfig::default();
        assert!(config.install_path.is_empty());
        assert_eq!(config.log_level, "info");
        assert_eq!(config.install_mode, "full");
        assert_eq!(config.ui_scale, 1.0);
        assert!(config.language.is_none());
        assert_eq!(config.schema_version, 2);
        assert!(config.launch_profiles.is_empty()); // populated by ensure_default_profile
        assert!(config.fallback_runner.is_none());
        assert!(!config.has_seen_profile_intro);
    }

    #[test]
    fn performance_defaults_enable_core_features() {
        let perf = PerformanceSettings::default();
        assert!(perf.esync);
        assert!(perf.fsync);
        assert!(perf.dxvk_async);
        assert!(perf.wayland);
        assert!(!perf.mangohud);
        assert!(!perf.dxvk_hud);
    }

    #[test]
    fn app_config_serialization_roundtrip() {
        let profile = make_profile("Default", "wine-ge-proton8-25");
        let active_id = profile.id.clone();
        let body = profile.body.clone();
        let config = AppConfig {
            schema_version: 2,
            install_path: "~/Games/star-citizen".into(),
            launch_profiles: vec![profile],
            active_launch_profile_id: active_id.clone(),
            launch_working_state: body,
            fallback_runner: Some("wine-ge-proton9-1".into()),
            has_seen_profile_intro: true,
            github_token: Some("ghp_test123".into()),
            log_level: "debug".into(),
            auto_backup_on_launch: Some(true),
            runner_sources: vec![RunnerSourceConfig {
                name: "LUG".into(),
                api_url: "https://api.github.com/repos/starcitizen-lug/lug-wine/releases".into(),
                filter: Some("all".into()),
                enabled: true,
            }],
            show_system_runners: false,
            check_for_updates: false,
            install_mode: "quick".into(),
            ui_scale: 1.25,
            language: Some("de".into()),
            telemetry_enabled: true,
            telemetry_passphrase: Some("abc123".into()),
        };

        let json = serde_json::to_string_pretty(&config).unwrap();
        let restored: AppConfig = serde_json::from_str(&json).unwrap();

        assert_eq!(restored.install_path, config.install_path);
        assert_eq!(restored.launch_profiles.len(), 1);
        assert_eq!(restored.active_launch_profile_id, active_id);
        assert_eq!(restored.launch_working_state.runner_name, "wine-ge-proton8-25");
        assert_eq!(restored.fallback_runner.as_deref(), Some("wine-ge-proton9-1"));
        assert!(restored.has_seen_profile_intro);
        assert!(restored.telemetry_enabled);
        assert_eq!(restored.telemetry_passphrase.as_deref(), Some("abc123"));
        assert_eq!(restored.github_token, config.github_token);
        assert_eq!(restored.log_level, "debug");
        assert_eq!(restored.runner_sources.len(), 1);
        assert_eq!(restored.runner_sources[0].name, "LUG");
        assert!(!restored.show_system_runners);
        assert!(!restored.check_for_updates);
        assert_eq!(restored.install_mode, "quick");
        assert_eq!(restored.ui_scale, 1.25);
        assert_eq!(restored.language, Some("de".into()));
    }

    #[test]
    fn update_check_is_on_until_switched_off() {
        assert!(serde_json::from_str::<AppConfig>("{}").unwrap().check_for_updates);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        assert!(check_for_updates_in(&path), "no config yet");
        for (text, expected) in [
            ("{}", true),
            (r#"{"check_for_updates": true}"#, true),
            (r#"{"check_for_updates": false}"#, false),
            ("not json", true),
        ] {
            fs::write(&path, text).unwrap();
            assert_eq!(check_for_updates_in(&path), expected, "{text}");
        }
    }

    #[test]
    fn app_config_deserializes_with_missing_fields() {
        // Pre-v2 fields-only config (no schema_version): serde fills in defaults
        // for new fields. Migration is a separate code path (load_config).
        let json = r#"{"install_path": "/tmp/sc", "log_level": "info"}"#;
        let config: AppConfig = serde_json::from_str(json).unwrap();
        assert_eq!(config.install_path, "/tmp/sc");
        assert_eq!(config.ui_scale, 1.0);
        // Defaults should fill the new fields
        assert!(config.launch_working_state.runner_name.is_empty());
        assert!(config.launch_working_state.performance.esync);
        assert!(config.launch_profiles.is_empty());
    }

    #[test]
    fn custom_env_var_roundtrip() {
        let var = CustomEnvVar {
            key: "DXVK_HUD".into(),
            value: "fps,frametimes".into(),
            enabled: false,
        };
        let json = serde_json::to_string(&var).unwrap();
        let restored: CustomEnvVar = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.key, "DXVK_HUD");
        assert!(!restored.enabled);
    }

    #[test]
    fn gamescope_settings_default() {
        let gs = GamescopeSettings::default();
        assert!(!gs.enabled);
        assert!(gs.width.is_none());
    }

    #[test]
    fn get_system_locale_returns_nonempty() {
        let locale = get_system_locale();
        assert!(!locale.is_empty());
        assert!(locale.len() >= 2);
    }

    // ── Launch-Profile schema tests ───────────────────────────────────────

    #[test]
    fn launch_profile_body_partial_eq_for_dirty_detection() {
        let a = LaunchProfileBody::default();
        let mut b = LaunchProfileBody::default();
        assert_eq!(a, b);
        b.runner_name = "wine-ge-8-25".into();
        assert_ne!(a, b);
        b = LaunchProfileBody::default();
        b.performance.mangohud = true;
        assert_ne!(a, b);
    }

    #[test]
    fn launch_profile_serialization_roundtrip() {
        let profile = LaunchProfile {
            id: "11111111-2222-3333-4444-555555555555".into(),
            name: "Wayland Test".into(),
            description: Some("Experimental Wayland with HDR".into()),
            created_at: "2026-05-03T10:00:00+00:00".into(),
            updated_at: "2026-05-03T11:00:00+00:00".into(),
            body: LaunchProfileBody {
                runner_name: "wine-ge-9-1".into(),
                performance: PerformanceSettings {
                    mangohud: true,
                    hdr: true,
                    ..Default::default()
                },
            },
        };
        let json = serde_json::to_string(&profile).unwrap();
        let back: LaunchProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(back, profile);
    }

    #[test]
    fn description_optional_serialization() {
        let mut p = make_profile("p", "r");
        p.description = None;
        let s_none = serde_json::to_string(&p).unwrap();
        let r_none: LaunchProfile = serde_json::from_str(&s_none).unwrap();
        assert!(r_none.description.is_none());

        p.description = Some("hello".into());
        let s_some = serde_json::to_string(&p).unwrap();
        let r_some: LaunchProfile = serde_json::from_str(&s_some).unwrap();
        assert_eq!(r_some.description.as_deref(), Some("hello"));
    }

    // ── ensure_default_profile tests ──────────────────────────────────────

    #[test]
    fn ensure_default_profile_synthesizes_when_empty() {
        let mut config = AppConfig::default();
        assert!(config.launch_profiles.is_empty());
        ensure_default_profile(&mut config);
        assert_eq!(config.launch_profiles.len(), 1);
        assert_eq!(config.launch_profiles[0].name, "Default");
        assert_eq!(
            config.active_launch_profile_id,
            config.launch_profiles[0].id
        );
    }

    #[test]
    fn ensure_default_profile_uses_working_state_as_body() {
        let mut config = AppConfig::default();
        config.launch_working_state.runner_name = "wine-ge-8-25".into();
        config.launch_working_state.performance.mangohud = true;
        ensure_default_profile(&mut config);
        assert_eq!(
            config.launch_profiles[0].body.runner_name,
            "wine-ge-8-25"
        );
        assert!(config.launch_profiles[0].body.performance.mangohud);
    }

    #[test]
    fn ensure_default_profile_resets_invalid_active_id() {
        let mut config = AppConfig::default();
        let p1 = make_profile("First", "r1");
        let p2 = make_profile("Second", "r2");
        let first_id = p1.id.clone();
        config.launch_profiles = vec![p1, p2];
        config.active_launch_profile_id = "non-existent-id".into();
        ensure_default_profile(&mut config);
        assert_eq!(config.active_launch_profile_id, first_id);
    }

    #[test]
    fn ensure_default_profile_keeps_valid_active() {
        let mut config = AppConfig::default();
        let p1 = make_profile("First", "r1");
        let p2 = make_profile("Second", "r2");
        let second_id = p2.id.clone();
        config.launch_profiles = vec![p1, p2];
        config.active_launch_profile_id = second_id.clone();
        ensure_default_profile(&mut config);
        assert_eq!(config.active_launch_profile_id, second_id);
        assert_eq!(config.launch_profiles.len(), 2);
    }

    // ── migrate_v1_to_v2 tests ────────────────────────────────────────────

    #[test]
    fn migration_idempotent_on_v2_input() {
        let mut v2 = serde_json::json!({
            "schema_version": 2,
            "launch_profiles": [],
        });
        let snapshot = v2.clone();
        let migrated = migrate_v1_to_v2(&mut v2, std::path::Path::new("/nonexistent"));
        assert!(!migrated, "should not run on v2 input");
        assert_eq!(v2, snapshot, "should be untouched");
    }

    #[test]
    fn migration_from_v1_with_runner_creates_default_profile() {
        let mut v1 = serde_json::json!({
            "install_path": "/tmp/sc",
            "selected_runner": "wine-ge-8-25",
            "performance": {
                "mangohud": true,
                "hdr": true,
            },
            "log_level": "info",
        });
        let migrated = migrate_v1_to_v2(&mut v1, std::path::Path::new("/nonexistent"));
        assert!(migrated);
        assert_eq!(v1["schema_version"], 2);
        assert!(v1.get("performance").is_none());
        assert!(v1.get("selected_runner").is_none());
        assert_eq!(v1["launch_profiles"][0]["name"], "Default");
        assert_eq!(
            v1["launch_profiles"][0]["body"]["runner_name"],
            "wine-ge-8-25"
        );
        assert_eq!(
            v1["launch_profiles"][0]["body"]["performance"]["mangohud"],
            true
        );
        assert_eq!(v1["launch_working_state"]["runner_name"], "wine-ge-8-25");
        assert!(v1["fallback_runner"].is_null());
        assert_eq!(v1["has_seen_profile_intro"], false);
        // Active id matches the only profile's id
        let pid = v1["launch_profiles"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(v1["active_launch_profile_id"], pid);
    }

    #[test]
    fn migration_v1_no_runner_with_empty_dir_yields_empty_runner() {
        let tmp = tempfile::tempdir().unwrap();
        let runners = tmp.path().join("runners");
        std::fs::create_dir_all(&runners).unwrap();

        let mut v1 = serde_json::json!({
            "install_path": tmp.path().to_string_lossy(),
            "performance": {},
            // selected_runner intentionally absent
        });
        let migrated = migrate_v1_to_v2(&mut v1, &runners);
        assert!(migrated);
        assert_eq!(v1["launch_working_state"]["runner_name"], "");
    }

    #[test]
    fn migration_v1_no_runner_auto_picks_first_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let runners = tmp.path().join("runners");
        // Create two runner directories; second has wine binary
        let r1 = runners.join("alpha-runner");
        let r2 = runners.join("beta-runner");
        std::fs::create_dir_all(r1.join("bin")).unwrap();
        std::fs::write(r1.join("bin").join("wine"), "fake").unwrap();
        std::fs::create_dir_all(r2.join("bin")).unwrap();
        std::fs::write(r2.join("bin").join("wine"), "fake").unwrap();

        let mut v1 = serde_json::json!({
            "performance": {},
        });
        let migrated = migrate_v1_to_v2(&mut v1, &runners);
        assert!(migrated);
        // Alphabetically first
        assert_eq!(v1["launch_working_state"]["runner_name"], "alpha-runner");
    }

    #[test]
    fn migration_v1_with_explicit_runner_overrides_auto_pick() {
        let tmp = tempfile::tempdir().unwrap();
        let runners = tmp.path().join("runners");
        let r = runners.join("alpha-runner");
        std::fs::create_dir_all(r.join("bin")).unwrap();
        std::fs::write(r.join("bin").join("wine"), "fake").unwrap();

        let mut v1 = serde_json::json!({
            "selected_runner": "explicit-runner",
            "performance": {},
        });
        let migrated = migrate_v1_to_v2(&mut v1, &runners);
        assert!(migrated);
        assert_eq!(
            v1["launch_working_state"]["runner_name"],
            "explicit-runner",
            "explicit selected_runner must win over auto-pick"
        );
    }

    #[test]
    fn migration_v1_empty_string_runner_falls_back_to_auto_pick() {
        let tmp = tempfile::tempdir().unwrap();
        let runners = tmp.path().join("runners");
        let r = runners.join("only-runner");
        std::fs::create_dir_all(r.join("bin")).unwrap();
        std::fs::write(r.join("bin").join("wine"), "fake").unwrap();

        let mut v1 = serde_json::json!({
            "selected_runner": "   ",
            "performance": {},
        });
        let migrated = migrate_v1_to_v2(&mut v1, &runners);
        assert!(migrated);
        assert_eq!(v1["launch_working_state"]["runner_name"], "only-runner");
    }

    #[test]
    fn migration_v1_preserves_other_fields() {
        let mut v1 = serde_json::json!({
            "install_path": "/tmp/sc",
            "log_level": "debug",
            "github_token": "ghp_xyz",
            "ui_scale": 1.5,
            "performance": { "esync": true },
        });
        migrate_v1_to_v2(&mut v1, std::path::Path::new("/nonexistent"));
        assert_eq!(v1["install_path"], "/tmp/sc");
        assert_eq!(v1["log_level"], "debug");
        assert_eq!(v1["github_token"], "ghp_xyz");
        assert_eq!(v1["ui_scale"], 1.5);
    }

    #[test]
    fn first_installed_runner_is_alphabetically_first() {
        let tmp = tempfile::tempdir().unwrap();
        for name in &["zulu-runner", "alpha-runner", "mike-runner"] {
            let p = tmp.path().join(name).join("bin");
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(p.join("wine"), "fake").unwrap();
        }
        // A directory without a wine binary must be skipped
        std::fs::create_dir_all(tmp.path().join("not-a-runner")).unwrap();
        assert_eq!(
            first_installed_runner(tmp.path()).as_deref(),
            Some("alpha-runner")
        );
    }

    #[test]
    fn first_installed_runner_returns_none_for_empty_dir() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(first_installed_runner(tmp.path()).is_none());
    }

    #[test]
    fn first_installed_runner_returns_none_for_nonexistent_dir() {
        assert!(first_installed_runner(std::path::Path::new("/this/does/not/exist")).is_none());
    }

    #[test]
    fn setup_is_skipped_when_the_game_waits_in_a_repair_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let install = tmp.path().join("sc");
        let check = || setup_check(install.to_str(), "/default".into());
        // Folder gone, nothing to rescue: set up again, but at the same place.
        let gone = check();
        assert!(gone.needs_setup && gone.default_path == install.to_string_lossy());
        std::fs::create_dir_all(tmp.path().join("sc_repair_backup_20260101_000000/drive_c")).unwrap();
        assert!(!check().needs_setup, "Help must be reachable");
        assert!(install.is_dir());
        assert_eq!(setup_check(Some(""), "/default".into()).default_path, "/default");
        assert!(setup_check(None, "/default".into()).needs_setup);
    }

    #[test]
    fn the_old_passphrase_is_removed_from_the_config() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("config.json");
        forget_legacy_passphrase(&file).unwrap(); // no config, nothing to do
        std::fs::write(&file, r#"{"install_path":"/x","telemetry_passphrase":"secret","unknown":1}"#).unwrap();
        forget_legacy_passphrase(&file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("secret") && text.contains("/x") && text.contains("unknown"), "{text}");
        std::fs::write(&file, "broken secret").unwrap();
        assert!(forget_legacy_passphrase(&file).is_err());
    }

    // ── Writing and reloading config.json ─────────────────────────────────

    /// A config with two launch profiles, and an active id that `load_config_from`
    /// has to correct when `valid_active_id` is false.
    fn two_profile_config(valid_active_id: bool) -> AppConfig {
        let profiles = vec![make_profile("First", "r1"), make_profile("Second", "r2")];
        AppConfig {
            install_path: "/games/sc".into(),
            active_launch_profile_id: if valid_active_id { profiles[1].id.clone() } else { "gone".into() },
            launch_profiles: profiles,
            ..AppConfig::default()
        }
    }

    /// Names of all files in `dir`.
    fn file_names(dir: &Path) -> Vec<String> {
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    }

    #[test]
    fn a_full_disk_keeps_the_old_config() {
        // The size limit counts for the whole process, so the test starts itself
        // again and the part up to `return` runs in a process of its own.
        const DIR: &str = "PENGUIN_TEST_FULL_DISK_DIR";
        if let Some(dir) = std::env::var_os(DIR) {
            // SAFETY: plain libc calls with valid arguments; writes past the
            // limit then fail half-way instead of ending the process.
            unsafe {
                libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
                let limit = libc::rlimit { rlim_cur: 1024, rlim_max: 1024 };
                assert_eq!(libc::setrlimit(libc::RLIMIT_FSIZE, &limit), 0);
            }
            let file = Path::new(&dir).join("config.json");
            let loaded = load_config_from(&file).expect("still loaded when saving fails");
            assert_eq!(loaded.active_launch_profile_id, loaded.launch_profiles[0].id);
            assert!(write_private(&file, &"x".repeat(4096)).is_err(), "the limit must apply");
            return;
        }

        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("config.json");
        let before = serde_json::to_string_pretty(&two_profile_config(false)).unwrap();
        assert!(before.len() > 1024);
        fs::write(&file, &before).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "config::tests::a_full_disk_keeps_the_old_config"])
            .env(DIR, tmp.path())
            .output()
            .unwrap();
        let output = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success() && output.contains("1 passed"), "{output}");
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        assert_eq!(file_names(tmp.path()), ["config.json"]);
    }

    #[test]
    fn loading_writes_only_real_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("config.json");
        // Other formatting than the app's own is not a change.
        let compact = serde_json::to_string(&two_profile_config(true)).unwrap();
        fs::write(&file, &compact).unwrap();
        assert_eq!(load_config_from(&file).unwrap().launch_profiles.len(), 2);
        assert_eq!(fs::read_to_string(&file).unwrap(), compact);

        // A migration is saved, or the new profile would get another id every time.
        fs::write(&file, r#"{"install_path":"/games/sc","selected_runner":"r1","performance":{}}"#).unwrap();
        let first = load_config_from(&file).unwrap();
        let saved = fs::read_to_string(&file).unwrap();
        assert!(saved.contains(&first.active_launch_profile_id));
        let inode = fs::metadata(&file).unwrap().ino();
        assert_eq!(load_config_from(&file).unwrap().launch_profiles, first.launch_profiles);
        assert_eq!(fs::metadata(&file).unwrap().ino(), inode, "written again without a change");
    }

    #[test]
    fn writing_through_a_symlink_keeps_the_link() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("dotfiles")).unwrap();
        let real = tmp.path().join("dotfiles/config.json");
        let link = tmp.path().join("config.json");
        std::os::unix::fs::symlink("dotfiles/config.json", &link).unwrap();
        // The first write finds a link to a missing file, the second one an
        // existing file that others can read.
        for content in ["one", "two"] {
            write_private(&link, content).unwrap();
            assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
            assert_eq!(fs::read_to_string(&real).unwrap(), content);
            assert_eq!(fs::metadata(&real).unwrap().mode() & 0o777, 0o600);
            fs::set_permissions(&real, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
        }
        assert_eq!(file_names(&tmp.path().join("dotfiles")), ["config.json"]);

        let circle = tmp.path().join("circle");
        std::os::unix::fs::symlink("circle", &circle).unwrap();
        assert!(write_private(&circle, "x").is_err());
    }

    #[test]
    fn loading_removes_only_old_leftovers() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("config.json");
        fs::write(&file, serde_json::to_string(&two_profile_config(true)).unwrap()).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
        let add = |name: &str, is_old: bool| {
            let f = fs::File::create(tmp.path().join(name)).unwrap();
            if is_old {
                f.set_modified(old).unwrap();
            }
        };
        let id = uuid::Uuid::new_v4();
        let being_written = format!("config.json.{}.tmp", uuid::Uuid::new_v4());
        add(&format!("config.json.{id}.tmp"), true);
        add(&being_written, false);
        // Files that are not ours, however old they are
        let foreign = ["config.json.bak", "config.json.mine.tmp", "deck.json.tmp"];
        foreign.iter().for_each(|name| add(name, true));

        load_config_from(&file).unwrap();
        let mut left = file_names(tmp.path());
        left.sort();
        let mut expected = vec!["config.json", &being_written];
        expected.extend(foreign);
        expected.sort();
        assert_eq!(left, expected);
    }

    #[test]
    fn simultaneous_writes_never_mix() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("config.json");
        let contents = ["a".repeat(200_000), "b".repeat(100_000)];
        write_private(&file, &contents[0]).unwrap();
        std::thread::scope(|scope| {
            let writers = contents.each_ref().map(|content| {
                scope.spawn(|| (0..30).for_each(|_| write_private(&file, content).unwrap()))
            });
            while writers.iter().any(|w| !w.is_finished()) {
                let seen = fs::read_to_string(&file).unwrap();
                assert!(contents.contains(&seen), "read a mix of {} bytes", seen.len());
            }
        });
        assert_eq!(file_names(tmp.path()), ["config.json"]);
    }
}
