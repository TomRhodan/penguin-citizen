use crate::config::AppConfig;
use crate::runners::resolve_wine_bin;
use crate::util::expand_tilde;
use std::path::Path;
use std::process::{ Command, Stdio };
use tauri::{ AppHandle, Emitter };

use super::{ configure_wine_env, InstallationStatus, GAME_PID, LAST_RUNNER_DIR };

/// Runner directories whose wineserver may still be running for our prefix.
///
/// The locally installed runners plus the runner of the last launch - the latter
/// may be a system runner outside `<install_path>/runners/`.
pub(super) fn wineserver_cleanup_dirs(install_path: &str) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = std::fs
        ::read_dir(Path::new(install_path).join("runners"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();

    if let Some(last) = LAST_RUNNER_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if !dirs.contains(&last) {
            dirs.push(last);
        }
    }

    dirs
}

/// Graphics driver the prefix should use for the requested display mode.
///
/// `wayland,x11` keeps Wine's Wayland driver with an X11 fallback, `x11` forces
/// XWayland. Wine reads this from `HKCU\Software\Wine\Drivers`.
fn wanted_graphics_driver(wayland: bool) -> &'static str {
    if wayland { "wayland,x11" } else { "x11" }
}

/// Reads the currently configured graphics driver out of the prefix registry.
///
/// Parses `user.reg` directly instead of running `wine reg query`, so the common
/// case (value already correct) costs no subprocess at all.
fn current_graphics_driver(install_path: &str) -> Option<String> {
    let contents = std::fs::read_to_string(Path::new(install_path).join("user.reg")).ok()?;
    let section = contents.find("[Software\\\\Wine\\\\Drivers]")?;
    let rest = &contents[section..];
    // Stop at the next section so a "Graphics" value elsewhere cannot match
    let end = rest[1..].find("\n[").map(|i| i + 1).unwrap_or(rest.len());
    rest[..end]
        .lines()
        .find_map(|line| line.strip_prefix("\"Graphics\"=\""))
        .map(|value| value.trim_end_matches('"').to_string())
}

/// Extracts `(major, minor)` from a `wine --version` string like
/// `wine-11.15.r0.g2df1ee28039 ( TkG Plain )`.
fn parse_wine_version(version: &str) -> Option<(u32, u32)> {
    let digits = version.trim_start_matches("wine-");
    let mut parts = digits.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts
        .next()?
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()?;
    Some((major, minor))
}

/// Wine versions whose Wayland driver never maps the RSI Launcher's windows.
///
/// In 11.14 and 11.15, winewayland.drv creates the launcher's surfaces, clears
/// their xdg role again and never receives a configure event - the launcher runs
/// but stays invisible. 11.13 and older are fine, and 11.16 is verified fixed.
///
/// This is a closed range on purpose: a warning on suspicion for every future
/// version would be worse than no warning at all.
fn wayland_launcher_is_broken(version: Option<&str>) -> bool {
    match version.and_then(parse_wine_version) {
        Some((11, minor)) => (14..=15).contains(&minor),
        _ => false,
    }
}

/// Puts the prefix on the graphics driver the display mode needs, and warns when
/// the requested combination is known not to show the launcher.
fn apply_graphics_driver(
    app: &AppHandle,
    wine: &Path,
    install_path: &str,
    wayland: bool,
    wine_version: Option<&str>
) {
    let wanted = wanted_graphics_driver(wayland);

    if current_graphics_driver(install_path).as_deref() != Some(wanted) {
        let status = Command::new(wine.to_string_lossy().as_ref())
            .arg("reg")
            .arg("add")
            .arg("HKCU\\Software\\Wine\\Drivers")
            .arg("/v")
            .arg("Graphics")
            .arg("/d")
            .arg(wanted)
            .arg("/f")
            .env("WINEPREFIX", install_path)
            .env("WINEDEBUG", "-all")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match status {
            Ok(s) if s.success() => {
                let _ = app.emit("launch-log", &format!("Driver:     {} (set in prefix)", wanted));
            }
            _ => {
                log::warn!("Could not set the graphics driver to {}", wanted);
                let _ = app.emit(
                    "launch-log",
                    &format!("Driver:     could not set {} - keeping the prefix as it is", wanted)
                );
            }
        }
    } else {
        let _ = app.emit("launch-log", &format!("Driver:     {}", wanted));
    }

    if wayland && wayland_launcher_is_broken(wine_version) {
        let msg = concat!(
            "Wayland + this runner: Wine 11.14 and 11.15 never show the RSI Launcher window - the ",
            "launcher runs but stays invisible. Best fix: use a runner with Wine 11.16 or newer, ",
            "where this is repaired. Alternative: tick \"Render via XWayland\" in the Wayland ",
            "settings - the launcher shows up, but the mouse can react offset in the game."
        );
        log::warn!("{}", msg);
        let _ = app.emit("launch-log", msg);
        let _ = app.emit("launch-warning", msg);
    }
}

/// Whether any process is still alive in `prefix`.
///
/// `wineserver -w` waits for the last process in a prefix to terminate, so a
/// short-timeout run distinguishes "session still running" (times out) from
/// "prefix is empty" (returns at once). Used to tell a detached RSI Launcher
/// apart from one that really exited.
fn wineserver_session_alive(wineserver: &Path, prefix: &str) -> bool {
    let mut child = match
        Command::new(wineserver.to_string_lossy().as_ref())
            .arg("-w")
            .env("WINEPREFIX", prefix)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    {
        Ok(c) => c,
        // Without a wineserver we cannot tell - assume the session is gone and
        // keep the old behaviour of reporting the exit.
        Err(e) => {
            log::warn!("Could not probe the wine session: {}", e);
            return false;
        }
    };

    // Give it a moment: an empty prefix makes `-w` return practically instantly.
    for _ in 0..10 {
        match child.try_wait() {
            Ok(Some(_)) => {
                return false;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(200)),
            Err(_) => {
                return false;
            }
        }
    }

    // Still waiting after 2s - something is alive. The probe is no longer needed,
    // the caller starts its own blocking wait.
    let _ = child.kill();
    let _ = child.wait();
    true
}

/// Checks whether a runner directory contains a usable wine binary.
fn runner_is_installed(install_path: &str, runner_name: &str) -> bool {
    if runner_name.is_empty() {
        return false;
    }
    let dir = crate::runners::runner_dir(install_path, runner_name);
    resolve_wine_bin(&dir).is_some()
}

/// Resolves which runner to actually launch with.
///
/// 1. If the active profile's runner (`working_runner`) is installed, use it.
/// 2. Else if a `fallback` is configured AND installed, use the fallback
///    (caller is expected to emit a `runner-fallback-used` event so the
///    user knows their profile's chosen runner has been substituted).
/// 3. Else return a user-facing error string.
///
/// Returns `(resolved_runner_name, used_fallback)`.
pub(super) fn resolve_runner_for_launch(
    install_path: &str,
    working_runner: &str,
    fallback: Option<&str>,
) -> Result<(String, bool), String> {
    if runner_is_installed(install_path, working_runner) {
        return Ok((working_runner.to_string(), false));
    }
    if let Some(fb) = fallback.filter(|s| !s.is_empty()) {
        if runner_is_installed(install_path, fb) {
            return Ok((fb.to_string(), true));
        }
    }
    if working_runner.is_empty() {
        Err(
            "No runner selected for the active profile. Choose one on the Launch page or set a fallback in Settings.".to_string()
        )
    } else {
        Err(format!(
            "No usable runner. Profile runner '{}' is not installed and no usable fallback is set.",
            working_runner
        ))
    }
}

/// Checks the current installation status of Star Citizen.
///
/// Verifies whether a Wine runner is present and whether the RSI Launcher .exe
/// exists in the Wine prefix. Returns a detailed status that the frontend
/// uses for display and the "install vs. launch" decision.
#[tauri::command]
pub fn check_installation(config: AppConfig) -> InstallationStatus {
    let install_path = expand_tilde(&config.install_path);

    // Use the live working state's runner. None == empty string here.
    let working_runner = &config.launch_working_state.runner_name;
    let runner_name = if working_runner.is_empty() {
        None
    } else {
        Some(working_runner.clone())
    };
    let has_runner = runner_name
        .as_ref()
        .is_some_and(|name| runner_is_installed(&install_path, name));

    // Check whether the RSI Launcher .exe exists at the expected path within the Wine prefix
    let launcher_exe = Path::new(&install_path)
        .join("drive_c")
        .join("Program Files")
        .join("Roberts Space Industries")
        .join("RSI Launcher")
        .join("RSI Launcher.exe");
    let launcher_exe_exists = launcher_exe.exists();

    // Build status message based on the installation state
    let message = if runner_name.is_none() {
        "No runner selected".to_string()
    } else if !has_runner {
        format!("Runner '{}' not found", runner_name.as_deref().unwrap_or(""))
    } else if !launcher_exe_exists {
        "RSI Launcher not found - please run installation first".to_string()
    } else {
        "Ready to launch".to_string()
    };

    // Only considered "installed" when both runner and launcher are present
    let installed = has_runner && launcher_exe_exists;

    InstallationStatus {
        installed,
        has_runner,
        runner_name,
        install_path,
        launcher_exe_exists,
        message,
    }
}

/// Launches Star Citizen via the RSI Launcher with Wine.
///
/// This function:
/// 1. Determines Wine binary and wineserver from the selected runner
/// 2. Kills any still-running wineserver processes
/// 3. Configures all environment variables (performance, display, overlays)
/// 4. Starts the RSI Launcher as a child process
/// 5. Monitors the process in the background and reports termination to the frontend
///
/// All important information (runner, paths, variables) is sent as
/// "launch-log" events to the frontend for the live console.
#[tauri::command]
pub async fn launch_game(app: AppHandle, config: AppConfig) -> Result<(), String> {
    // Guard against double-launch: reject if a game process is already tracked
    {
        let guard = GAME_PID.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_some() {
            return Err("Game is already running".into());
        }
    }
    // Killing the old wineserver below would also end a game that was started
    // outside this app session.
    if star_citizen_running() {
        return Err("Star Citizen is already running. Quit the game first.".into());
    }

    let install_path = expand_tilde(&config.install_path);
    let working = &config.launch_working_state;
    let perf_wayland = working.performance.wayland;
    let perf_x11_fallback = working.performance.x11_fallback;
    let (runner_name, used_fallback) = resolve_runner_for_launch(
        &install_path,
        &working.runner_name,
        config.fallback_runner.as_deref(),
    )?;
    let log_level = config.log_level.as_str();
    let is_debug = log_level == "debug";

    // Resolve Wine binary from the runner directory (supports standard Wine + Proton layouts)
    let runner_dir = crate::runners::runner_dir(&install_path, &runner_name);
    let wine = resolve_wine_bin(&runner_dir)
        .ok_or_else(|| format!("Wine binary not found in {}", runner_dir.display()))?;
    *LAST_RUNNER_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(runner_dir.clone());
    let runner_bin = wine.parent()
        .ok_or_else(|| "Wine binary has no parent directory".to_string())?
        .to_path_buf();
    let wineserver = runner_bin.join("wineserver");

    let launcher_exe = Path::new(&install_path)
        .join("drive_c")
        .join("Program Files")
        .join("Roberts Space Industries")
        .join("RSI Launcher")
        .join("RSI Launcher.exe");

    if !launcher_exe.exists() {
        return Err("RSI Launcher not found - please run installation first".to_string());
    }

    // --- Game telemetry settings (Cockpit switch of the active profile): best
    // effort, must never fail or delay the launch. The lines are shown in the
    // launch console after the header below.
    let telemetry_note = crate::deck::cockpit::write_game_settings_for_launch(&install_path, &config);

    // --- Log: Header for the launch console in the frontend ---
    let _ = app.emit("launch-log", "────────────────────────────────────────");
    let _ = app.emit("launch-log", "  Penguin Citizen - Launch");
    let _ = app.emit("launch-log", "────────────────────────────────────────");

    // --- Log: Output runner and paths for diagnostics ---
    let _ = app.emit("launch-log", &format!("Runner:     {}", runner_name));
    if used_fallback {
        let _ = app.emit(
            "launch-log",
            &format!(
                "            (fallback used: profile runner '{}' is not installed)",
                working.runner_name
            ),
        );
        let _ = app.emit(
            "runner-fallback-used",
            serde_json::json!({
                "profile_runner": working.runner_name.clone(),
                "fallback_runner": runner_name.clone(),
            }),
        );
    }
    let _ = app.emit("launch-log", &format!("Wine:       {}", wine.to_string_lossy()));
    let _ = app.emit("launch-log", &format!("Prefix:     {}", install_path));
    for line in &telemetry_note {
        let _ = app.emit("launch-log", line);
    }

    // --- Log: Determine and output Wine version ---
    let wine_version = Command::new(wine.to_string_lossy().as_ref())
        .arg("--version")
        .env("WINEPREFIX", &install_path)
        .output()
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|v| !v.is_empty());
    if let Some(ref version) = wine_version {
        let _ = app.emit("launch-log", &format!("Version:    {}", version));
    }

    // --- Select the graphics driver in the prefix ---
    // Which driver Wine uses is a per-prefix registry setting; there is no
    // environment variable for it, and the LUG wayland builds load
    // winewayland.drv even when DISPLAY is set. Removing DISPLAY alone
    // therefore had no effect on them - the Wayland switch has to write the
    // registry to mean anything.
    apply_graphics_driver(
        &app,
        &wine,
        &install_path,
        perf_wayland && !perf_x11_fallback,
        wine_version.as_deref()
    );

    let _ = app.emit("launch-log", "");

    // --- Kill old wineserver processes left over from previous sessions ---
    let _ = app.emit("launch-log", "> Killing old wineserver processes...");
    let _ = Command::new(wineserver.to_string_lossy().as_ref())
        .arg("-k")
        .env("WINEPREFIX", &install_path)
        .output();

    // --- Build launch command (gamescope -> gamemoderun -> wine -> launcher) ---
    let perf_settings = &config.launch_working_state.performance;
    let launcher_path = "C:\\Program Files\\Roberts Space Industries\\RSI Launcher\\RSI Launcher.exe";

    let mut cmd = if perf_settings.gamescope.enabled {
        let mut c = Command::new("gamescope");
        if let Some(w) = perf_settings.gamescope.width {
            c.arg("-W").arg(w.to_string());
        }
        if let Some(h) = perf_settings.gamescope.height {
            c.arg("-H").arg(h.to_string());
        }
        if perf_settings.gamescope.hdr {
            c.arg("--hdr-enabled");
        }
        if perf_settings.gamescope.force_grab_cursor {
            c.arg("--force-grab-cursor");
        }
        if perf_settings.gamescope.keyboard_grab {
            c.arg("-g");
        }
        c.arg("--");
        if perf_settings.gamemode {
            c.arg("gamemoderun");
        }
        c.arg(wine.to_string_lossy().as_ref());
        c.arg(launcher_path);
        if perf_settings.in_process_gpu {
            c.arg("--in-process-gpu");
        }
        c
    } else if perf_settings.gamemode {
        let mut c = Command::new("gamemoderun");
        c.arg(wine.to_string_lossy().as_ref());
        c.arg(launcher_path);
        if perf_settings.in_process_gpu {
            c.arg("--in-process-gpu");
        }
        c
    } else {
        let mut c = Command::new(wine.to_string_lossy().as_ref());
        c.arg(launcher_path);
        if perf_settings.in_process_gpu {
            c.arg("--in-process-gpu");
        }
        c
    };

    let env_log = configure_wine_env(&mut cmd, &install_path, &config.launch_working_state.performance, log_level);

    // --- Log: List set environment variables ---
    let _ = app.emit("launch-log", "");
    let _ = app.emit("launch-log", "> Environment variables:");
    for (key, val) in &env_log {
        if val.is_empty() {
            let _ = app.emit(
                "launch-log",
                &format!("  {}=\"\" (cleared - forcing Wayland driver)", key)
            );
        } else {
            let _ = app.emit("launch-log", &format!("  {}={}", key, val));
        }
    }

    // --- Log: Summary of performance settings ---
    let perf = &config.launch_working_state.performance;
    let _ = app.emit("launch-log", "");
    let _ = app.emit("launch-log", "> Performance settings:");
    let _ = app.emit(
        "launch-log",
        &format!("  ESync={}, FSync={}, DXVK Async={}", perf.esync, perf.fsync, perf.dxvk_async)
    );
    let _ = app.emit(
        "launch-log",
        &format!("  Wayland={}, HDR={}, FSR={}", perf.wayland, perf.hdr, perf.fsr)
    );
    let _ = app.emit(
        "launch-log",
        &format!("  MangoHUD={}, DXVK HUD={}", perf.mangohud, perf.dxvk_hud)
    );
    if perf.gamemode {
        let _ = app.emit("launch-log", "  GameMode=true");
    }
    if perf.nvidia_dlss {
        let _ = app.emit("launch-log", "  NVIDIA DLSS 4.0=true");
    }
    if perf.nvidia_smooth_motion {
        let _ = app.emit("launch-log", "  NVIDIA Smooth Motion=true");
    }
    if perf.nvidia_gsync {
        let _ = app.emit("launch-log", "  NVIDIA G-Sync Optimization=true");
    }
    if perf.amd_radv_zero_vram {
        let _ = app.emit("launch-log", "  AMD radv_zero_vram=true");
    }
    if perf.amd_nogttspill {
        let _ = app.emit("launch-log", "  AMD RADV_PERFTEST=nogttspill");
    }
    if let Some(ref device) = perf.gpu_device_filter {
        let _ = app.emit("launch-log", &format!("  GPU Filter={}", device));
    }
    if perf.in_process_gpu {
        let _ = app.emit("launch-log", "  --in-process-gpu=true");
    }
    if perf.vulkan_mailbox {
        let _ = app.emit("launch-log", "  Vulkan Mailbox Mode=true");
    }
    if perf.enable_hdr_wsi {
        let _ = app.emit("launch-log", "  HDR WSI Layer=true");
    }
    if let Some(ref topology) = perf.wine_cpu_topology {
        let _ = app.emit("launch-log", &format!("  CPU Topology={}", topology));
    }
    if let Some(ref monitor) = perf.primary_monitor {
        let _ = app.emit("launch-log", &format!("  Primary Monitor={}", monitor));
    }
    if perf.gamescope.enabled {
        let mut gs_flags = vec!["enabled".to_string()];
        if let Some(w) = perf.gamescope.width { gs_flags.push(format!("-W {}", w)); }
        if let Some(h) = perf.gamescope.height { gs_flags.push(format!("-H {}", h)); }
        if perf.gamescope.hdr { gs_flags.push("--hdr-enabled".into()); }
        if perf.gamescope.force_grab_cursor { gs_flags.push("--force-grab-cursor".into()); }
        if perf.gamescope.keyboard_grab { gs_flags.push("-g".into()); }
        let _ = app.emit("launch-log", &format!("  Gamescope: {}", gs_flags.join(", ")));
    }

    // --- Log: Custom environment variables (if present) ---
    let active_custom: Vec<_> = perf.custom_env_vars.iter()
        .filter(|v| v.enabled && !v.key.trim().is_empty())
        .collect();
    if !active_custom.is_empty() {
        let _ = app.emit("launch-log", "");
        let _ = app.emit("launch-log", "> Custom environment variables:");
        for v in &active_custom {
            let _ = app.emit("launch-log", &format!("  {}={}", v.key, v.value));
        }
    }

    // --- Log: Output full command only in debug mode ---
    if is_debug {
        let _ = app.emit("launch-log", "");
        let cmd_prefix = if perf.gamescope.enabled {
            "gamescope [flags] --"
        } else if perf.gamemode {
            "gamemoderun"
        } else {
            ""
        };
        let in_proc = if perf.in_process_gpu { " --in-process-gpu" } else { "" };
        let _ = app.emit(
            "launch-log",
            &format!(
                "> Command: {} {} \"{}\"{}",
                cmd_prefix,
                wine.to_string_lossy(),
                launcher_path,
                in_proc
            )
        );
    }

    // The RSI Launcher is an Electron app - piping keeps
    // the child handles open and prevents detection of process termination.
    // Therefore redirect stdout/stderr either to /dev/null (default) or, in
    // debug mode, to a dedicated wine.log file. A file-backed Stdio::from is
    // owned by the child kernel-side, so it does not keep parent handles
    // alive (unlike Stdio::piped()).
    if is_debug {
        let wine_log_path = dirs::config_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("penguin-citizen")
            .join("logs")
            .join("wine.log");
        match std::fs::File::options()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&wine_log_path)
        {
            Ok(file) => {
                // Use the same file for both streams so output stays chronologically ordered.
                let dup = file.try_clone();
                cmd.stdout(Stdio::from(file));
                match dup {
                    Ok(d) => { cmd.stderr(Stdio::from(d)); }
                    Err(_) => { cmd.stderr(Stdio::null()); }
                }
                let _ = app.emit(
                    "launch-log",
                    &format!("> Wine output -> {}", wine_log_path.display())
                );
            }
            Err(e) => {
                let _ = app.emit(
                    "launch-log",
                    &format!("> Failed to open wine.log ({}), falling back to /dev/null", e)
                );
                cmd.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
    } else {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }

    let _ = app.emit("launch-log", "");
    let _ = app.emit("launch-log", "> Starting RSI Launcher...");

    let mut child = cmd.spawn().map_err(|e| format!("Failed to launch RSI Launcher: {}", e))?;

    let pid = child.id();
    let _ = app.emit("launch-log", &format!("> RSI Launcher started (PID: {})", pid));
    let _ = app.emit("launch-started", "RSI Launcher process started");

    // Store PID and installation path so stop_game can terminate the process
    *GAME_PID.lock().unwrap_or_else(|e| e.into_inner()) = Some((Some(pid), install_path.clone()));

    // Monitor the session in the background - when it ends, the thread sends a
    // "launch-exited" event to the frontend.
    //
    // The process we spawned is only Wine's loader. Since Wine 11.14 it exits a
    // few seconds after the RSI Launcher relaunches itself, while the launcher
    // itself keeps running inside the prefix. Reporting that as "exited" resets
    // the UI, drops the tracked PID (so Stop no longer works) and makes the next
    // Start spawn a second launcher that dies instantly against the first one's
    // single-instance lock - which looks exactly like "the runner starts and
    // dies immediately". So after the loader is gone, wait for the prefix to go
    // quiet: `wineserver -w` blocks while any process is still alive in it and
    // returns immediately once none is.
    let wineserver_wait = wineserver.clone();
    let prefix_for_wait = install_path.clone();
    std::thread::spawn(move || {
        let status = child.wait();
        let code = status.ok().and_then(|s| s.code());
        if let Some((tracked, _)) = GAME_PID.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            *tracked = None;
        }

        let session_alive = wineserver_session_alive(&wineserver_wait, &prefix_for_wait);
        if session_alive {
            let _ = app.emit(
                "launch-log",
                &format!(
                    "> Wine loader (PID {}) exited with code {:?} - the RSI Launcher is still running, waiting for it",
                    pid,
                    code
                )
            );
            // Blocks until the last process in the prefix is gone
            let _ = Command::new(wineserver_wait.to_string_lossy().as_ref())
                .arg("-w")
                .env("WINEPREFIX", &prefix_for_wait)
                .status();
        }

        // Clear stored PID since nothing is running in the prefix any more
        *GAME_PID.lock().unwrap_or_else(|e| e.into_inner()) = None;

        let _ = app.emit("launch-log", "");
        let _ = app.emit("launch-log", &format!("> RSI Launcher exited (code: {:?})", code));
        let _ = app.emit("launch-exited", code.unwrap_or(-1));
    });

    Ok(())
}

/// Stops the running game process and cleans up all Wine processes.
///
/// Procedure:
/// 1. First send SIGTERM (graceful shutdown)
/// 2. After 2 seconds send SIGKILL (forced termination)
/// 3. Kill all wineservers in the runner directory to clean up orphaned Wine processes
/// 4. Clear stored PID and notify the frontend
#[tauri::command]
pub async fn stop_game(app: AppHandle) -> Result<(), String> {
    // Retrieve PID and installation path from global storage
    let (pid, install_path) = {
        let guard = GAME_PID.lock().map_err(|e| format!("Lock error: {}", e))?;
        guard.clone().ok_or("No game process is running")?
    };

    let _ = app.emit("launch-log", "");
    let _ = app.emit("launch-log", "> Stopping game...");

    if let Some(pid) = pid {
        // SAFETY: plain libc call. The PID is only tracked until the process has
        // ended, so it cannot belong to another program.
        unsafe { libc::kill(pid as i32, libc::SIGTERM); }

        // Wait 2 seconds, then SIGKILL if the process is still alive
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        if tracked_pid() == Some(pid) {
            // SAFETY: as above
            unsafe { libc::kill(pid as i32, libc::SIGKILL); }
        }
    }

    // Kill all wineservers in all runner directories
    // to clean up orphaned Wine processes (e.g. winedevice.exe)
    for dir in wineserver_cleanup_dirs(&install_path) {
        if let Some(wine) = resolve_wine_bin(&dir) {
            let wineserver = wine.with_file_name("wineserver");
            if wineserver.exists() {
                let _ = app.emit("launch-log", "> Killing wineserver...");
                let _ = Command::new(wineserver.to_string_lossy().as_ref())
                    .arg("-k")
                    .env("WINEPREFIX", &install_path)
                    .output();
            }
        }
    }

    // Clear stored PID - the game is no longer running
    *GAME_PID.lock().unwrap_or_else(|e| e.into_inner()) = None;

    let _ = app.emit("launch-log", "> Game stopped.");
    // Exit code -1 signals to the frontend that the game was stopped manually
    let _ = app.emit("launch-exited", -1);

    Ok(())
}

/// Cleans up all child processes spawned by this application.
/// Called synchronously during app shutdown to prevent orphaned processes.
///
/// Kills the game process (if running) via SIGKILL and shuts down all
/// wineservers in the runner directory.
pub fn cleanup_child_processes() {
    let game_info = GAME_PID.lock().ok().and_then(|guard| guard.clone());

    if let Some((pid, install_path)) = game_info {
        // SIGKILL - no graceful shutdown needed during app exit
        if let Some(pid) = pid {
            let _ = Command::new("kill").arg("-9").arg(pid.to_string()).output();
        }

        // Kill all wineservers to clean up Wine process trees
        for dir in wineserver_cleanup_dirs(&install_path) {
            if let Some(wine) = resolve_wine_bin(&dir) {
                let wineserver = wine.with_file_name("wineserver");
                if wineserver.exists() {
                    let _ = Command::new(wineserver.to_string_lossy().as_ref())
                        .arg("-k")
                        .env("WINEPREFIX", &install_path)
                        .output();
                }
            }
        }
    }
}

/// PID of the process started by this app, as long as that process runs.
fn tracked_pid() -> Option<u32> {
    GAME_PID.lock().ok().and_then(|guard| guard.as_ref().and_then(|(pid, _)| *pid))
}

/// Checks whether a game process is currently running.
/// Used by the frontend to control the state of the start/stop buttons.
#[tauri::command]
pub fn is_game_running() -> bool {
    GAME_PID.lock()
        .map(|guard| guard.is_some())
        .unwrap_or(false)
}

/// True when `/proc/<pid>/cmdline` (NUL-separated) is the game process.
///
/// Rule: the basename (split on `/` and `\`) of argv[0] is `StarCitizen.exe`,
/// or argv[0]'s basename starts with `wine` (wine, wine64, wine-preloader, …)
/// and argv[1]'s basename is `StarCitizen.exe`. Anything else (editors, `tail`
/// on a log, …) does not count.
pub(crate) fn cmdline_is_star_citizen(cmdline: &[u8]) -> bool {
    cmdline_runs(cmdline, &["StarCitizen.exe"])
}

/// The same rule for the RSI Launcher and the game.
fn cmdline_is_launcher_or_game(cmdline: &[u8]) -> bool {
    cmdline_runs(cmdline, &["RSI Launcher.exe", "StarCitizen.exe"])
}

fn cmdline_runs(cmdline: &[u8], exes: &[&str]) -> bool {
    fn basename(arg: &[u8]) -> &[u8] {
        arg.rsplit(|&b| b == b'/' || b == b'\\').next().unwrap_or(arg)
    }
    let mut args = cmdline.split(|&b| b == 0);
    let is_exe = |a: &[u8]| exes.iter().any(|exe| basename(a).eq_ignore_ascii_case(exe.as_bytes()));
    let Some(argv0) = args.next() else {
        return false;
    };
    if is_exe(argv0) {
        return true;
    }
    basename(argv0).len() >= 4
        && basename(argv0)[..4].eq_ignore_ascii_case(b"wine")
        && args.next().is_some_and(is_exe)
}

/// Whether Star Citizen runs, also when it was started outside this app
/// session (`is_game_running` only knows the game this instance launched).
pub fn star_citizen_running() -> bool {
    is_game_running() || any_process(cmdline_is_star_citizen)
}

/// Like [`star_citizen_running`], but the RSI Launcher counts too.
pub(crate) fn launcher_or_game_running() -> bool {
    is_game_running() || any_process(cmdline_is_launcher_or_game)
}

/// Whether the command line of any running process matches.
fn any_process(matches: fn(&[u8]) -> bool) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()))
        .any(|e| std::fs::read(e.path().join("cmdline")).is_ok_and(|c| matches(&c)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    /// Writes an executable stand-in for `wineserver` that behaves like the
    /// real one for the `-w` probe: `sleep_secs = 0` mimics an empty prefix
    /// (returns at once), anything else mimics a live session (keeps waiting).
    fn fake_wineserver(dir: &Path, sleep_secs: u32) -> PathBuf {
        let path = dir.join("wineserver");
        std::fs::write(&path, format!("#!/bin/sh\nsleep {}\n", sleep_secs)).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        path
    }

    #[test]
    fn cmdline_detection() {
        assert!(cmdline_is_star_citizen(b"Z:\\home\\x\\StarCitizen\\LIVE\\Bin64\\StarCitizen.exe\0-arg"));
        assert!(cmdline_is_star_citizen(b"c:\\starcitizen.EXE"));
        assert!(!cmdline_is_star_citizen(b"RSI Launcher.exe\0--no-sandbox"));
        assert!(cmdline_is_star_citizen(b"/usr/bin/wine64-preloader\0Z:\\x\\StarCitizen.exe\0-a"));
        assert!(!cmdline_is_star_citizen(b"tail\0/x/StarCitizen.exe.log"));
        assert!(!cmdline_is_star_citizen(b"vim\0StarCitizen.exe"));
        assert!(!cmdline_is_star_citizen(b"wine\0RSI Launcher.exe\0StarCitizen.exe"));
        assert!(!cmdline_is_star_citizen(b""));
    }

    #[test]
    fn empty_prefix_is_reported_as_not_alive() {
        let tmp = tempfile::tempdir().unwrap();
        let server = fake_wineserver(tmp.path(), 0);
        assert!(!wineserver_session_alive(&server, &tmp.path().to_string_lossy()));
    }

    #[test]
    fn running_session_is_detected() {
        let tmp = tempfile::tempdir().unwrap();
        // Outlives the probe window, like a detached RSI Launcher would
        let server = fake_wineserver(tmp.path(), 30);
        assert!(wineserver_session_alive(&server, &tmp.path().to_string_lossy()));
    }

    #[test]
    fn wine_versions_are_parsed_from_the_version_banner() {
        assert_eq!(parse_wine_version("wine-11.15.r0.g2df1ee28039 ( TkG Plain )"), Some((11, 15)));
        assert_eq!(parse_wine_version("wine-11.7"), Some((11, 7)));
        assert_eq!(parse_wine_version("wine-10.0-20260425 (CachyOS)"), Some((10, 0)));
        assert_eq!(parse_wine_version("not a version"), None);
    }

    #[test]
    fn wayland_is_flagged_broken_only_for_11_14_and_11_15() {
        // The two releases where winewayland.drv stopped mapping the windows
        assert!(wayland_launcher_is_broken(Some("wine-11.14")));
        assert!(wayland_launcher_is_broken(Some("wine-11.15.r0.g2df1ee28039 ( TkG Plain )")));
        // Fixed again in 11.16 - warning it would send users away from the cure
        assert!(!wayland_launcher_is_broken(Some("wine-11.16")));
        assert!(!wayland_launcher_is_broken(Some("wine-12.0")));
        assert!(!wayland_launcher_is_broken(Some("wine-11.13-1")));
        assert!(!wayland_launcher_is_broken(Some("wine-11.7")));
        // Unknown version: no claim, no warning
        assert!(!wayland_launcher_is_broken(None));
        assert!(!wayland_launcher_is_broken(Some("mystery build")));
    }

    #[test]
    fn wanted_driver_follows_the_wayland_switch() {
        assert_eq!(wanted_graphics_driver(true), "wayland,x11");
        assert_eq!(wanted_graphics_driver(false), "x11");
    }

    #[test]
    fn graphics_driver_is_read_from_the_prefix_registry() {
        let tmp = tempfile::tempdir().unwrap();
        // Shaped like a real user.reg: escaped backslashes, values unindented,
        // and a same-named value in a later section that must not win.
        let reg = concat!(
            "WINE REGISTRY Version 2\n",
            "\n",
            "[Software\\\\Wine\\\\Drivers] 1787382956\n",
            "#time=1dd32061343d62a\n",
            "\"Graphics\"=\"x11\"\n",
            "\n",
            "[Software\\\\Wine\\\\Explorer] 1787382956\n",
            "\"Graphics\"=\"should-not-match\"\n"
        );
        std::fs::write(tmp.path().join("user.reg"), reg).unwrap();
        assert_eq!(
            current_graphics_driver(&tmp.path().to_string_lossy()).as_deref(),
            Some("x11")
        );
    }

    #[test]
    fn missing_registry_means_unknown_driver() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(current_graphics_driver(&tmp.path().to_string_lossy()).is_none());
    }

    #[test]
    fn missing_wineserver_falls_back_to_not_alive() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("does-not-exist");
        assert!(!wineserver_session_alive(&missing, &tmp.path().to_string_lossy()));
    }

    #[test]
    fn the_launcher_is_recognised_too() {
        assert!(cmdline_is_launcher_or_game(b"C:\\Program Files\\Roberts Space Industries\\RSI Launcher\\RSI Launcher.exe\0--type=gpu"));
        assert!(cmdline_is_launcher_or_game(b"/usr/bin/wine\0C:\\x\\RSI Launcher.exe"));
        assert!(cmdline_is_launcher_or_game(b"c:\\StarCitizen.exe"));
        assert!(!cmdline_is_launcher_or_game(b"vim\0RSI Launcher.exe"));
    }
}
