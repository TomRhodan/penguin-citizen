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
 * Settings tab "Cockpit": game telemetry status, the active profile's switch
 * (read-only here, it is changed on the Starten page), the setup, Cockpit
 * window and reset buttons, and the "Tablet & Cockpit" card (server, pairing, devices).
 *
 * State comes from `cockpit_get_state`, kept live by the `cockpit-state` and
 * `telemetry-status` events.
 *
 * @module pages/settings/cockpit-tab
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { confirm, showNotification } from '../../utils/dialogs.js';
import { logError } from '../../utils/error-handler.js';
import { t } from '../../i18n.js';
import { deckErrorText } from './deck-util.js';
import { renderDeckCard } from './deck-card.js';
import { openCockpitWizard } from '../cockpit-wizard.js';

function skeletonHtml() {
  return `
    <div class="card ruled cockpit-settings">
      <h3>${t('settings:section.telemetry')}</h3>
      <p class="setting-hint">${t('settings:telemetry.description')}</p>
      <p class="setting-hint">${t('settings:telemetry.limitations')}</p>
      <div class="settings-group">
        <div class="setting-row">
          <span class="setting-label">${t('cockpit:profile.label')}</span>
          <div class="setting-input path-input-row">
            <span id="cockpit-profile" role="status" aria-live="polite">…</span>
            <a href="#" id="cockpit-profile-link" class="cockpit-link">${t('cockpit:profile.changeLink')}</a>
          </div>
          <span id="cockpit-pending" class="setting-hint" hidden>${t('cockpit:profile.pendingRestart')}</span>
        </div>
        <div class="setting-row">
          <span class="setting-label">${t('cockpit:telemetry.label')}</span>
          <div class="setting-input">
            <span id="cockpit-telemetry" role="status" aria-live="polite">${t('cockpit:telemetry.status.off')}</span>
          </div>
        </div>
        <div class="setting-row cockpit-settings__buttons">
          <button class="btn btn-secondary" id="cockpit-setup">${t('cockpit:button.setup')}</button>
          <button class="btn btn-ghost" id="cockpit-window">${t('cockpit:button.window')}</button>
          <button class="btn btn-danger" id="cockpit-reset" hidden>${t('cockpit:button.reset')}</button>
        </div>
      </div>
    </div>
    <div id="deck-card-mount"></div>
  `;
}

/**
 * Renders the tab into `container`.
 *
 * @param {HTMLElement} container - Content area of the tab; its content is replaced
 * @param {Object} [_params] - Router parameters (`section` is handled by the page)
 * @returns {Function} Cleanup: unlistens and cleans up the deck card.
 */
export function renderCockpitTab(container, _params = {}) {
  container.innerHTML = skeletonHtml();
  const $ = (id) => container.querySelector(`#${id}`);
  const el = {
    profile: $('cockpit-profile'),
    link: $('cockpit-profile-link'),
    pending: $('cockpit-pending'),
    telemetry: $('cockpit-telemetry'),
    setup: $('cockpit-setup'),
    window: $('cockpit-window'),
    reset: $('cockpit-reset'),
  };

  let alive = true;
  /** @type {Function[]} */
  const unlisteners = [];
  /** Set once an event delivered newer data than a pending state read. */
  let eventSeen = false;

  function setTelemetry(status) {
    const known = ['off', 'waiting', 'connected', 'stale', 'wrong_passphrase'].includes(status) ? status : 'off';
    el.telemetry.textContent = t(`cockpit:telemetry.status.${known}`);
    el.telemetry.dataset.status = known;
  }

  /** @param {Object} s - CockpitState */
  function applyState(s) {
    if (!alive || !s) return;
    // textContent: the profile name is user data.
    const usable = s.setup_done || s.demo;
    el.profile.textContent = usable
      ? t(s.enabled ? 'cockpit:profile.on' : 'cockpit:profile.off', { name: s.profile_name, interpolation: { escapeValue: false } })
      : t('cockpit:profile.notSetUp');
    el.link.hidden = !usable;
    el.pending.hidden = !(usable && s.pending_restart);
    el.reset.hidden = !s.setup_done || s.demo;
    setTelemetry(s.telemetry);
  }

  el.link.addEventListener('click', (e) => {
    e.preventDefault();
    import('../../router.js').then(({ router }) => router.navigate('launch'));
  });
  el.setup.addEventListener('click', () => {
    openCockpitWizard({
      onDone: async () => {
        try {
          const state = await invoke('cockpit_get_state');
          if (state && alive) applyState(state);
        } catch (e) {
          logError(e, 'settings:cockpit_get_state after wizard');
        }
      },
    });
  });
  el.window.addEventListener('click', async () => {
    try {
      await invoke('open_cockpit_window');
    } catch (e) {
      showNotification(t('cockpit:windowFailed', { error: deckErrorText(e) }), 'error');
    }
  });

  el.reset.addEventListener('click', async () => {
    const ok = await confirm(t('cockpit:reset.confirm'), {
      title: t('cockpit:reset.title'),
      kind: 'danger',
      okLabel: t('cockpit:reset.ok'),
    });
    if (!ok || !alive) return;
    el.reset.disabled = true;
    try {
      applyState(await invoke('cockpit_reset'));
      showNotification(t('cockpit:reset.done'), 'success');
    } catch (e) {
      logError(e, 'settings:cockpit_reset');
      showNotification(deckErrorText(e), 'error');
    } finally {
      el.reset.disabled = false;
    }
    if (!alive) return;
    // The card reads its state on render: this updates the actions switch and the devices.
    cleanupCard();
    cleanupCard = renderDeckCard(mount);
  });

  // The listeners are registered BEFORE the state is read; an event seen first wins.
  (async () => {
    const subs = [
      listen('cockpit-state', (event) => {
        eventSeen = true;
        applyState(event.payload);
      }),
      listen('telemetry-status', (event) => {
        if (alive) setTelemetry(event.payload);
      }),
    ];
    for (const sub of subs) {
      try {
        const unlisten = await sub;
        if (alive) unlisteners.push(unlisten);
        else unlisten();
      } catch (e) {
        logError(e, 'settings:cockpit listen');
      }
    }
    if (!alive) return;
    try {
      const state = await invoke('cockpit_get_state');
      if (!eventSeen) applyState(state);
    } catch (e) {
      logError(e, 'settings:cockpit_get_state');
      if (alive && !eventSeen) el.profile.textContent = t('cockpit:profile.loadFailed', { error: deckErrorText(e) });
    }
  })();

  const mount = $('deck-card-mount');
  let cleanupCard = renderDeckCard(mount);

  return function cleanupCockpitTab() {
    alive = false;
    for (const unlisten of unlisteners.splice(0)) unlisten();
    cleanupCard();
  };
}
