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
 * Notice about a newer version of Penguin Citizen, next to the version number
 * in the sidebar. It opens the release page (or the AUR page for the AUR
 * package) and installs nothing.
 *
 * @module utils/app-update
 */

import { invoke } from '@tauri-apps/api/core';

/** @type {string|null} Release or AUR page of the version the notice names */
let releaseUrl = null;
/** Number of the newest check; an older one that ends later is ignored. */
let latestCheck = 0;

/**
 * Looks for a newer version and shows or hides the notice. The backend answers
 * `null` when the app is up to date or the check is switched off. A failed
 * check (e.g. offline) shows nothing.
 */
export async function refreshUpdateNotice() {
  const notice = document.getElementById('update-notice');
  if (!notice) return;
  const check = ++latestCheck;
  let update = null;
  try {
    update = await invoke('check_app_update');
  } catch (err) {
    console.warn('Update check failed:', err);
  }
  if (check !== latestCheck) return;
  releaseUrl = update?.url ?? null;
  notice.querySelector('.update-notice-version').textContent = update?.version ?? '';
  notice.hidden = !update;
}

/** Attaches the notice's click and looks for a newer version once. */
export function initUpdateNotice() {
  document.getElementById('update-notice')?.addEventListener('click', (e) => {
    e.preventDefault();
    if (releaseUrl) invoke('open_browser', { url: releaseUrl }).catch((err) => console.error(err));
  });
  refreshUpdateNotice();
}
