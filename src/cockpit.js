/*
 * Penguin Citizen - Cockpit window
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * Display-only view of Star Citizen game telemetry. Renders the backend events
 * `telemetry-status` and `telemetry-frame`. Value tiles are shown only while
 * the status is "connected" and only for non-null values, so stale values are
 * never displayed.
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { initI18n, t, translateStaticHtml } from './i18n.js';

const STATUS_KEYS = {
  off: 'off',
  waiting: 'waiting',
  connected: 'connected',
  stale: 'stale',
  wrong_passphrase: 'wrongPassphrase',
  error: 'error',
};

const pct = (v) => `${Math.round(v * 100)} %`;

/** Tile definitions in display order. `format` receives a non-null value. */
const TILES = [
  { field: 'vehicle_name', key: 'vehicle', wide: true, format: (v) => v },
  { field: 'speed_mps', key: 'speed', format: (v) => `${Math.round(v)} m/s` },
  { field: 'hydrogen_fuel', key: 'hydrogen', format: pct },
  { field: 'quantum_fuel', key: 'quantum', format: pct },
  { field: 'shield_level', key: 'shields', format: pct },
  { field: 'health', key: 'health', format: pct },
  { field: 'oxygen', key: 'oxygen', format: pct },
  { field: 'location', key: 'location', wide: true, format: (v) => v },
];

let status = 'waiting';
let snapshot = null;

function log(level, message) {
  invoke('app_log', { level, category: 'cockpit', message }).catch(() => {});
}

function render() {
  const pill = document.getElementById('cockpit-status');
  const tiles = document.getElementById('cockpit-tiles');
  const hint = document.getElementById('cockpit-hint');

  pill.dataset.status = status;
  pill.textContent = t(`cockpit:status.${STATUS_KEYS[status] || 'off'}`);

  tiles.replaceChildren();
  // Never show values unless connected (backend sends no frame on session end).
  if (status === 'connected' && snapshot) {
    for (const def of TILES) {
      const value = snapshot[def.field];
      if (value === null || value === undefined) continue;
      const tile = document.createElement('div');
      tile.className = 'cockpit-tile' + (def.wide ? ' wide' : '');
      const label = document.createElement('span');
      label.className = 'cockpit-tile-label';
      label.textContent = t(`cockpit:tile.${def.key}`);
      const val = document.createElement('span');
      val.className = 'cockpit-tile-value';
      val.textContent = def.format(value);
      tile.append(label, val);
      tiles.append(tile);
    }
  }

  if (status === 'off') {
    hint.textContent = t('cockpit:hint.off');
  } else if (status === 'error') {
    hint.textContent = t('cockpit:hint.error');
  } else if (status === 'connected' && tiles.childElementCount === 0) {
    hint.textContent = t('cockpit:hint.noData');
  } else {
    hint.textContent = '';
  }
}

async function init() {
  await initI18n();
  document.title = t('cockpit:title');
  translateStaticHtml();

  // Register listeners BEFORE reading the initial state so no event can slip
  // through the gap. Any event seen first wins over the (older) state read.
  let eventSeen = false;
  await Promise.all([
    listen('telemetry-status', (event) => {
      eventSeen = true;
      status = event.payload;
      if (status !== 'connected') snapshot = null;
      render();
    }),
    listen('telemetry-frame', (event) => {
      eventSeen = true;
      // The backend only emits frames while connected.
      status = 'connected';
      snapshot = event.payload;
      render();
    }),
  ]);

  try {
    const state = await invoke('telemetry_get_state');
    if (!eventSeen) {
      status = state.status;
      snapshot = state.snapshot;
    }
  } catch (e) {
    log('error', `telemetry_get_state failed: ${e}`);
    if (!eventSeen) {
      status = 'error';
      snapshot = null;
    }
  }
  render();
}

init().catch((e) => log('error', `cockpit init failed: ${e}`));
