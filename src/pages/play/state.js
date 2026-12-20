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
 * Shared state of the "Spielen" page (tabs Start, Startprofile, Startoptionen).
 *
 * Lives at module level on purpose: the launch state (launching / running)
 * and the detected hardware survive tab switches and page navigation, as the
 * old launch page did. `requestRender()` asks the page to repaint the open tab.
 *
 * Save rule for the launch options: every change goes into the working state
 * immediately (`save_config`); "Im Profil speichern" copies it into the active
 * launch profile (`update_launch_profile`). See DESIGN.md › Speichern.
 *
 * @module pages/play/state
 */

import { invoke } from '@tauri-apps/api/core';
import { confirm as dialogConfirm, showNotification } from '../../utils/dialogs.js';
import { buildRunnerOrigins } from '../../utils.js';
import { t } from '../../i18n.js';

export const S = {
  /** @type {Object|null} AppConfig from load_config */
  config: null,
  /** idle | checking | ready | launching | running | not_installed | error */
  status: 'checking',
  /** @type {Object|null} InstallationStatus */
  installStatus: null,
  /** @type {string[]} launch log lines of the current/last start */
  log: [],
  /** @type {string[]} installed runner names */
  runners: [],
  runnerOrigins: {},
  gpuVendor: 'unknown',
  gpuName: '',
  vulkanDevices: [],
  monitors: [],
  monitorsReady: false,
  gamescopeInstalled: false,
  gamemodeInstalled: false,
  /** @type {string|null} first detected SC version (LIVE sorts first) */
  primaryVersion: null,
  /** @type {boolean|null} null = unknown */
  shaderMissing: null,
  /** @type {Object|null} LocalizationStatus for primaryVersion */
  loc: null,
  /** @type {Object|null} LocalizationUpdateCheck */
  locUpdate: null,
  /** @type {Array|null} server components */
  servers: null,
  serversError: false,
};

let renderHook = () => {};

/** Registers the page's repaint function. */
export function setRenderHook(fn) {
  renderHook = fn || (() => {});
}

/** Repaints the open tab of the Spielen page (no-op when it is not shown). */
export function requestRender() {
  renderHook();
}

export function perf() {
  return S.config?.launch_working_state?.performance || {};
}

export function getActiveProfile() {
  const c = S.config;
  if (!c?.launch_profiles) return null;
  return c.launch_profiles.find((p) => p.id === c.active_launch_profile_id) || null;
}

/** True when the working state differs from the active profile's saved body. */
export function isDirty() {
  const active = getActiveProfile();
  if (!active || !S.config) return false;
  return JSON.stringify(active.body) !== JSON.stringify(S.config.launch_working_state);
}

/** Number of start options (plus the runner) that differ from the saved profile. */
export function changeCount() {
  const active = getActiveProfile();
  const ws = S.config?.launch_working_state;
  if (!active || !ws) return 0;
  const a = active.body?.performance || {};
  const b = ws.performance || {};
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  let n = (active.body?.runner_name || '') !== (ws.runner_name || '') ? 1 : 0;
  for (const k of keys) if (JSON.stringify(a[k] ?? null) !== JSON.stringify(b[k] ?? null)) n += 1;
  return n;
}

export function isBusy() {
  return ['launching', 'running', 'checking', 'not_installed'].includes(S.status);
}

// ── Persistence ──────────────────────────────────────────────

let saveTimer = null;

/** Saves the working state after a short pause (typing in fields). */
export function saveSoon() {
  if (!S.config) return;
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    saveTimer = null;
    invoke('save_config', { config: S.config }).catch((e) => console.warn('Config save failed:', e));
  }, 400);
}

/** Saves the working state now (toggles, selects). */
export function saveNow() {
  if (!S.config) return Promise.resolve();
  clearTimeout(saveTimer);
  saveTimer = null;
  return invoke('save_config', { config: S.config }).catch((e) => console.warn('Config save failed:', e));
}

/** Writes a pending debounced save immediately (called before navigation). */
export function flushPendingSave() {
  if (saveTimer) saveNow();
}

export async function reloadConfig() {
  try {
    const fresh = await invoke('load_config');
    if (fresh) S.config = fresh;
  } catch (_e) {
    // keep the stale copy rather than blank the page
  }
}

export async function loadRunners() {
  try {
    const result = await invoke('scan_runners', { basePath: S.config?.install_path || '' });
    S.runners = (result?.runners || []).map((r) => r.name);
    S.runnerOrigins = buildRunnerOrigins(result?.runners);
  } catch (_e) {
    S.runners = [];
    S.runnerOrigins = {};
  }
}

// ── Profile actions shared by Start and Startprofile ─────────

/**
 * Makes `id` the active launch profile. When the working state has unsaved
 * changes the backend answers "DIRTY:…"; the user then decides once whether
 * to discard them. Returns true when the switch happened.
 */
export async function switchProfile(id) {
  if (!S.config || id === S.config.active_launch_profile_id) return false;
  let force = false;
  for (let attempt = 0; attempt < 2; attempt += 1) {
    try {
      await invoke('switch_launch_profile', { id, force });
      await reloadConfig();
      return true;
    } catch (e) {
      const msg = String(e);
      if (!force && msg.startsWith('DIRTY:')) {
        const active = getActiveProfile();
        const ok = await dialogConfirm(
          t('play:profile.discardMessage', { name: active?.name || '' }),
          {
            kind: 'warning',
            title: t('play:profile.discardTitle'),
            okLabel: t('play:profile.discardOk'),
          }
        );
        if (!ok) return false;
        force = true;
        continue;
      }
      showNotification(t('play:profile.errorSwitch', { error: msg }), 'error');
      return false;
    }
  }
  return false;
}

/** Copies the working state into the active profile ("Im Profil speichern"). */
export async function saveToProfile() {
  if (!S.config) return false;
  flushPendingSave();
  try {
    await invoke('update_launch_profile', { id: S.config.active_launch_profile_id });
    await reloadConfig();
    showNotification(t('play:profile.savedNotice', { name: getActiveProfile()?.name || '' }), 'success');
    return true;
  } catch (e) {
    showNotification(t('play:profile.errorSave', { error: String(e) }), 'error');
    return false;
  }
}

/** Resets the working state to the active profile ("Verwerfen"). */
export async function discardChanges() {
  const active = getActiveProfile();
  const ok = await dialogConfirm(t('play:profile.revertMessage', { name: active?.name || '' }), {
    kind: 'warning',
    title: t('play:profile.revertTitle'),
    okLabel: t('common:action.discard'),
  });
  if (!ok) return false;
  try {
    await invoke('revert_launch_working_state');
    await reloadConfig();
    return true;
  } catch (e) {
    showNotification(t('play:profile.errorRevert', { error: String(e) }), 'error');
    return false;
  }
}
