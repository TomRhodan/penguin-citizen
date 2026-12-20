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
 * Monitor detection for the Wayland option (moved from the old launch page).
 *
 * Tauri's own monitor list reports display *models* ("LG HDR 4K"), which are
 * not valid Wayland connectors; when the backend finds nothing the UI offers
 * a free-text field for the connector name (DP-1 …) instead.
 *
 * @module pages/play/monitors
 */

import { invoke } from '@tauri-apps/api/core';
import { S, requestRender, saveNow } from './state.js';

export async function detectMonitors() {
  try {
    S.monitors = (await invoke('detect_monitors')) || [];
  } catch (err) {
    console.warn('Monitor detection failed:', err);
    S.monitors = [];
  }
  S.monitorsReady = true;
  maybeMigrateMonitorConfig();
  requestRender();
}

/**
 * Replaces a saved `primary_monitor` that matches no detected connector
 * (an old display-model name) with the primary connector. Idempotent.
 */
export function maybeMigrateMonitorConfig() {
  const p = S.config?.launch_working_state?.performance;
  if (!p?.primary_monitor || S.monitors.length === 0) return;
  if (S.monitors.some((m) => m.name === p.primary_monitor)) return;
  const primary = S.monitors.find((m) => m.primary) || S.monitors[0];
  console.warn(`primary_monitor "${p.primary_monitor}" matches no connector — migrating to "${primary.name}"`);
  p.primary_monitor = primary.name;
  saveNow();
}

/** Wayland cannot run on monitors with fractional scaling (1.25×, 1.5×). */
export function hasFractionalScaling() {
  return S.monitors.some((m) => m.scale != null && m.scale > 0 && Math.abs(m.scale - Math.round(m.scale)) > 0.01);
}
