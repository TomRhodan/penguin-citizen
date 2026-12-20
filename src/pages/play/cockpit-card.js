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
 * "Tablet & Cockpit" card on the Starten page: the active profile's switch,
 * a status line, and the setup / Cockpit window / device buttons.
 *
 * The switch saves immediately in the backend (`cockpit_set_profile_enabled`);
 * it is not part of the launch page's working state or dirty check.
 * State comes from `cockpit_get_state` and is kept live by `cockpit-state`,
 * `telemetry-status`, `deck-server` and `deck-devices`.
 *
 * @module pages/play/cockpit-card
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { showNotification } from '../../utils/dialogs.js';
import { logError } from '../../utils/error-handler.js';
import { t } from '../../i18n.js';
import { deckErrorText } from '../settings/deck-util.js';
import { openCockpitWizard } from '../cockpit-wizard.js';

function cardHtml() {
  return `
    <div class="card cockpit-card">
      <div class="cockpit-card__head">
        <div>
          <h3>${t('cockpit:card.title')}</h3>
          <p class="cockpit-card__status" id="cockpit-card-status" role="status" aria-live="polite">…</p>
        </div>
        <label class="switch cockpit-card__switch">
          <input type="checkbox" id="cockpit-card-switch" disabled>
          <span class="switch-track"></span>
          <span>${t('cockpit:card.switch')}</span>
        </label>
      </div>
      <p class="cockpit-card__error" id="cockpit-card-error" role="alert" hidden></p>
      <div class="cockpit-card__buttons">
        <button class="btn btn-secondary btn-sm" id="cockpit-card-setup" hidden>${t('cockpit:button.setup')}</button>
        <button class="btn btn-ghost btn-sm" id="cockpit-card-window">${t('cockpit:button.window')}</button>
        <a href="#" class="link-go" id="cockpit-card-manage">${t('cockpit:card.button.manage')}</a>
      </div>
    </div>
  `;
}

/**
 * Renders the card into `container`.
 *
 * @param {HTMLElement} container - Mount point; its content is replaced
 * @returns {Function} Cleanup: unlistens and stops late async results from writing
 */
export function renderCockpitCard(container) {
  container.innerHTML = cardHtml();
  const $ = (id) => container.querySelector(`#${id}`);
  const el = {
    toggle: $('cockpit-card-switch'),
    status: $('cockpit-card-status'),
    error: $('cockpit-card-error'),
    setup: $('cockpit-card-setup'),
    window: $('cockpit-card-window'),
    manage: $('cockpit-card-manage'),
  };

  let alive = true;
  /** @type {Function[]} */
  const unlisteners = [];
  /** @type {Object|null} Last CockpitState */
  let state = null;
  /** Set once an event delivered newer data than a pending state read. */
  let eventSeen = false;
  let busy = false;

  /** The switch works after setup, and in demo mode also without it. */
  function switchUsable(s) {
    return !!(s && (s.setup_done || s.demo));
  }

  /** Status line text (textContent for the dynamic parts; error text is localized, not HTML). */
  function renderStatus() {
    el.status.replaceChildren();
    el.status.dataset.state = '';
    if (!state) return;
    if (!switchUsable(state)) {
      el.status.textContent = t('cockpit:card.status.notSetUp');
      return;
    }
    if (!state.enabled) {
      el.status.textContent = t('cockpit:card.status.off');
      return;
    }
    if (state.deck?.running && !state.deck.running.ok && state.deck.running.error) {
      el.status.dataset.state = 'error';
      el.status.append(t('cockpit:card.status.serverError', { error: deckErrorText(state.deck.running.error) }), ' ');
      const link = document.createElement('a');
      link.href = '#';
      link.className = 'cockpit-link';
      link.textContent = t('cockpit:card.status.settingsLink');
      link.addEventListener('click', (e) => {
        e.preventDefault();
        goToSettings();
      });
      el.status.append(link);
      return;
    }
    const parts = [t(state.telemetry === 'connected' ? 'cockpit:card.status.gameOn' : 'cockpit:card.status.gameOff')];
    const online = (state.deck?.devices || []).filter((d) => d.online).length;
    if (online > 0) parts.push(t('cockpit:card.status.devices', { count: online }));
    if (!state.actions_enabled) parts.push(t('cockpit:card.status.displayOnly'));
    if (state.pending_restart) parts.push(t('cockpit:card.status.pendingRestart'));
    el.status.dataset.state = state.telemetry === 'connected' ? 'ok' : '';
    el.status.textContent = parts.join(' · ');
  }

  function showError(text) {
    el.error.textContent = text || '';
    el.error.hidden = !text;
  }

  /** @param {Object} s - CockpitState */
  function applyState(s) {
    if (!alive || !s) return;
    state = s;
    el.toggle.checked = switchUsable(s) && !!s.enabled;
    el.toggle.disabled = busy || !switchUsable(s);
    el.setup.hidden = !!s.setup_done;
    // A good state replaces an earlier load/switch error.
    showError('');
    renderStatus();
  }

  async function readState() {
    try {
      const s = await invoke('cockpit_get_state');
      if (alive) applyState(s);
    } catch (e) {
      logError(e, 'launch:cockpit_get_state');
      if (alive) showError(t('cockpit:card.loadFailed', { error: deckErrorText(e) }));
    }
  }

  function goToSettings() {
    import('../../router.js').then(({ router }) => {
      if (alive) router.navigate('settings', { tab: 'cockpit' });
    });
  }

  function openWizard() {
    openCockpitWizard({ onDone: () => { if (alive) readState(); } });
  }

  el.toggle.addEventListener('change', async () => {
    const wanted = el.toggle.checked;
    busy = true;
    el.toggle.disabled = true;
    showError('');
    try {
      const s = await invoke('cockpit_set_profile_enabled', { enabled: wanted });
      if (alive) {
        busy = false;
        applyState(s);
      }
    } catch (e) {
      busy = false;
      if (!alive) return;
      el.toggle.checked = !wanted;
      el.toggle.disabled = !switchUsable(state);
      if (String(e) === 'setup_required') {
        openWizard();
      } else {
        logError(e, 'launch:cockpit_set_profile_enabled');
        showError(deckErrorText(e));
      }
    }
  });
  el.setup.addEventListener('click', openWizard);
  el.window.addEventListener('click', async () => {
    try {
      await invoke('open_cockpit_window');
    } catch (e) {
      showNotification(t('cockpit:windowFailed', { error: deckErrorText(e) }), 'error');
    }
  });
  el.manage.addEventListener('click', (e) => {
    e.preventDefault();
    import('../../router.js').then(({ router }) => {
      if (alive) router.navigate('settings', { tab: 'cockpit', section: 'devices' });
    });
  });

  // Listeners are registered BEFORE the state is read; an event seen first wins.
  (async () => {
    const subs = [
      listen('cockpit-state', (event) => {
        eventSeen = true;
        applyState(event.payload);
      }),
      listen('telemetry-status', (event) => {
        if (!alive || !state) return;
        state = { ...state, telemetry: event.payload };
        renderStatus();
      }),
      listen('deck-devices', (event) => {
        if (!alive || !state) return;
        state = { ...state, deck: { ...state.deck, devices: Array.isArray(event.payload) ? event.payload : [] } };
        renderStatus();
      }),
      listen('deck-server', () => {
        if (alive) readState();
      }),
    ];
    for (const sub of subs) {
      try {
        const unlisten = await sub;
        if (alive) unlisteners.push(unlisten);
        else unlisten();
      } catch (e) {
        logError(e, 'launch:cockpit listen');
      }
    }
    if (!alive) return;
    try {
      const s = await invoke('cockpit_get_state');
      if (alive && !eventSeen) applyState(s);
    } catch (e) {
      logError(e, 'launch:cockpit_get_state');
      if (alive && !eventSeen) showError(t('cockpit:card.loadFailed', { error: deckErrorText(e) }));
    }
  })();

  return function cleanupCockpitCard() {
    alive = false;
    for (const unlisten of unlisteners.splice(0)) unlisten();
  };
}
