/*
 * Penguin Citizen - Star Citizen Linux Manager
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

/**
 * Loading the launch state, starting and stopping the game, the launch log
 * and the pre-launch translation update. Moved from the old launch page;
 * behaviour and backend calls are unchanged.
 *
 * @module pages/play/launch-control
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { showNotification } from '../../utils/dialogs.js';
import { t } from '../../i18n.js';
import { S, requestRender, loadRunners } from './state.js';
import { detectMonitors, maybeMigrateMonitorConfig } from './monitors.js';

let unlistenLog = null;
let unlistenStarted = null;
let unlistenExited = null;
let unlistenWarning = null;

/** Detects hardware once per app run; repeated calls are cheap no-ops. */
let hardwareDetected = false;
function detectHardware() {
  if (hardwareDetected) return;
  hardwareDetected = true;
  detectMonitors();
  invoke('detect_gpu_vendor').then((gpu) => {
    S.gpuVendor = gpu?.vendor || 'unknown';
    S.gpuName = gpu?.name || '';
    requestRender();
  }).catch(() => {});
  invoke('detect_vulkan_devices').then((d) => { S.vulkanDevices = d || []; }).catch(() => {});
  invoke('check_gamescope_installed').then((v) => { S.gamescopeInstalled = !!v; }).catch(() => {});
  invoke('check_gamemode_installed').then((v) => { S.gamemodeInstalled = !!v; }).catch(() => {});
}

/**
 * Loads config, runners and installation state, then the readiness facts
 * (shader cache, translation, servers) in the background.
 */
export async function loadAndCheck() {
  if (S.status !== 'launching' && S.status !== 'running') S.status = 'checking';
  detectHardware();

  try {
    const config = await invoke('load_config');
    if (!config) {
      S.status = 'not_installed';
      S.installStatus = { installed: false, message: t('play:launch.error.noConfig') };
      requestRender();
      return;
    }
    S.config = config;
    maybeMigrateMonitorConfig();
    await loadRunners();

    const status = await invoke('check_installation', { config });
    S.installStatus = status;
    if (status.installed) {
      if (S.status !== 'launching') {
        const running = await invoke('is_game_running');
        if (running) {
          S.status = 'running';
          listenForExit();
        } else {
          S.status = 'ready';
        }
      }
      loadReadinessFacts();
    } else {
      S.status = 'not_installed';
    }
  } catch (err) {
    S.status = 'error';
    S.installStatus = { installed: false, message: String(err) };
  }
  requestRender();
}

/** Shader cache, translation and server status for the readiness table. */
async function loadReadinessFacts() {
  const path = S.config?.install_path;
  if (path) {
    try {
      const versions = await invoke('detect_sc_versions', { gp: path });
      S.primaryVersion = versions?.[0]?.version || null;
    } catch {
      S.primaryVersion = null;
    }
  }
  if (path && S.primaryVersion) {
    const version = S.primaryVersion;
    invoke('check_shader_cache_exists', { installPath: path, scVersion: version })
      .then((exists) => { S.shaderMissing = !exists; requestRender(); })
      .catch(() => { S.shaderMissing = null; });
    invoke('get_localization_status', { gamePath: path, version })
      .then(async (loc) => {
        S.loc = loc;
        if (loc?.installed) {
          try {
            S.locUpdate = await invoke('check_localization_update', { gamePath: path, version });
          } catch { S.locUpdate = null; }
        }
        requestRender();
      })
      .catch(() => { S.loc = null; });
  }
  invoke('fetch_server_status')
    .then((r) => { S.servers = r?.components || []; S.serversError = !!r?.error && !S.servers.length; requestRender(); })
    .catch(() => { S.servers = []; S.serversError = true; requestRender(); });
}

function listenForExit() {
  unlistenLaunchEvents();
  listen('launch-exited', () => {
    S.status = 'ready';
    unlistenLaunchEvents();
    requestRender();
  }).then((fn) => { unlistenExited = fn; }).catch(() => {});
  listen('launch-log', (event) => {
    S.log.push(event.payload);
    appendLogLine(event.payload);
  }).then((fn) => { unlistenLog = fn; }).catch(() => {});
}

/** Starts the game with the current working state. */
export async function launch() {
  if (S.status !== 'ready' || !S.config) return;
  S.status = 'launching';
  S.log = [];
  requestRender();

  try {
    await invoke('save_config', { config: S.config });
  } catch (_e) {
    // not critical: the game can still start
  }

  await checkAndUpdateLocalization();
  unlistenLaunchEvents();

  try {
    unlistenLog = await listen('launch-log', (event) => {
      S.log.push(event.payload);
      appendLogLine(event.payload);
    });
    unlistenStarted = await listen('launch-started', () => {
      S.status = 'running';
      requestRender();
    });
    unlistenExited = await listen('launch-exited', () => {
      S.status = 'ready';
      unlistenLaunchEvents();
      requestRender();
    });
    // Backend warnings that would otherwise only sit in the log, e.g. a
    // runner that never shows the launcher window under Wayland.
    unlistenWarning = await listen('launch-warning', (event) => {
      showNotification(String(event.payload), 'warning');
    });
  } catch (e) {
    console.error('Failed to register launch event listeners:', e);
  }

  try {
    await invoke('launch_game', { config: S.config });
    if (S.status === 'launching') {
      S.status = 'running';
      requestRender();
    }
  } catch (err) {
    S.status = 'error';
    S.installStatus = { installed: true, message: String(err) };
    S.log.push(`ERROR: ${err}`);
    unlistenLaunchEvents();
    requestRender();
  }
}

export async function stop() {
  if (S.status !== 'running') return;
  try {
    await invoke('stop_game');
  } catch (err) {
    S.log.push(`ERROR stopping: ${err}`);
    appendLogLine(`ERROR stopping: ${err}`);
  }
}

/** Appends a line to the visible log without repainting the page. */
export function appendLogLine(text) {
  const code = document.querySelector('#play-log-output code');
  if (!code) return;
  if (code.dataset.placeholder === '1') {
    code.textContent = '';
    code.dataset.placeholder = '0';
  }
  code.textContent += (code.textContent ? '\n' : '') + text;
  const pre = code.parentElement;
  if (pre) pre.scrollTop = pre.scrollHeight;
}

export function unlistenLaunchEvents() {
  if (unlistenLog) { unlistenLog(); unlistenLog = null; }
  if (unlistenStarted) { unlistenStarted(); unlistenStarted = null; }
  if (unlistenExited) { unlistenExited(); unlistenExited = null; }
  if (unlistenWarning) { unlistenWarning(); unlistenWarning = null; }
}

// ── Pre-launch translation update ────────────────────────────

function showOverlay(text) {
  let overlay = document.getElementById('pre-launch-overlay');
  if (!overlay) {
    overlay = document.createElement('div');
    overlay.id = 'pre-launch-overlay';
    overlay.className = 'pre-launch-overlay';
    overlay.innerHTML = '<div class="pre-launch-dialog" role="status" aria-live="polite"><div class="pre-launch-spinner"></div><span class="pre-launch-message"></span></div>';
    document.body.appendChild(overlay);
  }
  overlay.querySelector('.pre-launch-message').textContent = text;
}

function removeOverlay() {
  document.getElementById('pre-launch-overlay')?.remove();
}

/**
 * Before the game starts: updates every installed translation that has a
 * newer version upstream. Shows a small overlay while it works.
 */
async function checkAndUpdateLocalization() {
  const path = S.config?.install_path;
  if (!path) return;

  let versions;
  try {
    versions = await invoke('detect_sc_versions', { gp: path });
  } catch { return; }
  if (!versions?.length) return;

  const installed = [];
  for (const v of versions) {
    try {
      const status = await invoke('get_localization_status', { gamePath: path, version: v.version });
      if (status?.installed) installed.push({ version: v.version, status });
    } catch { /* skip */ }
  }
  if (installed.length === 0) return;

  showOverlay(t('play:launch.notification.localizationChecking'));
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));

  let updated = 0;
  let failed = false;
  for (const { version, status } of installed) {
    const langName = status.language_name || status.language_code || '?';
    let needsUpdate = false;
    try {
      const check = await invoke('check_localization_update', { gamePath: path, version });
      needsUpdate = check?.update_available === true;
    } catch { /* skip */ }
    if (!needsUpdate) continue;

    showOverlay(t('play:launch.notification.localizationUpdating', { langName, version }));
    try {
      const languages = await invoke('get_available_languages', { version });
      const sameSource = languages.filter(
        (l) => l.language_code === status.language_code && l.source_label === status.source_label
      );
      const source = sameSource.find((l) => (l.variant || null) === (status.variant || null))
        || sameSource[0]
        || languages.find((l) => l.language_code === status.language_code);
      if (source) {
        await invoke('install_localization', {
          gamePath: path,
          version,
          languageCode: source.language_code,
          sourceRepo: source.source_repo,
          languageName: source.language_name,
          sourceLabel: source.source_label,
          // An update keeps what was installed, as in the Language tab
          variant: source.variant || null,
          injectBlueprints: !!status.blueprints,
          uiLanguage: navigator.language || 'en',
        });
        S.log.push(`[Localization] Updated ${langName} for ${version}`);
        updated++;
      }
    } catch (e) {
      S.log.push(`[Localization] Update failed for ${version}: ${e}`);
      failed = true;
      showNotification(t('environments:notification.installFailed', { error: e }), 'error');
    }
  }

  if (updated > 0) {
    showOverlay(t('play:launch.notification.localizationUpdated', { count: updated }));
    S.locUpdate = null;
    await new Promise((r) => setTimeout(r, 1200));
  } else if (!failed) {
    showOverlay(t('play:launch.notification.localizationUpToDate'));
    await new Promise((r) => setTimeout(r, 800));
  }
  removeOverlay();
}
