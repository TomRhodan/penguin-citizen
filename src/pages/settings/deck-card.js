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
 * Settings card "Tablet & Cockpit" (tablet control / Remote Deck).
 *
 * Game-actions switch, status line, pairing button (the panel itself is
 * deck-pairing.js), network row (address + port), paired devices, firewall hint
 * and the optional reverse-proxy section. There is no on/off switch here: the
 * server follows the active launch profile's switch (Starten page). All state
 * comes from the deck commands (`deck_*`) and events (`deck-server`,
 * `deck-devices`).
 *
 * Safety: only static translations go through innerHTML. Everything that comes
 * from the backend or a device (names, hosts, URLs, commands, error codes) is set
 * with textContent. The one exception is the QR SVG, which our own backend
 * generates (qrcode crate) from our own URL.
 *
 * @module pages/settings/deck-card
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { confirm, prompt, showNotification } from '../../utils/dialogs.js';
import { logError } from '../../utils/error-handler.js';
import { t, getCurrentLanguage } from '../../i18n.js';
import { k, deckErrorText, copyWithFeedback } from './deck-util.js';
import { renderPairingPanel } from './deck-pairing.js';
import { fixMessageText } from '../../utils/system-check.js';

export { deckErrorText };

/** Support / privacy contact required by the SDK licence (same as the telemetry card). */
const CONTACT_URL = 'https://github.com/TomRhodan/penguin-citizen/issues';

/** Text for a `ProxyCheck` result. */
function proxyResultText(result) {
  const code = String(result ?? '');
  if (/^[a-z_]+$/.test(code)) {
    const text = t(k(`proxy.result.${code}`), { defaultValue: '' });
    if (text) return text;
  }
  return t(k('error.unknown'), { code });
}

function formatTime(rfc3339) {
  const d = new Date(rfc3339);
  if (Number.isNaN(d.getTime())) return '';
  return d.toLocaleString(getCurrentLanguage(), { dateStyle: 'short', timeStyle: 'short' });
}

/** Skeleton: static translations only. */
function skeletonHtml() {
  return `
    <div class="card ruled deck-settings">
      <h3>${t(k('title'))}</h3>
      <p class="setting-hint">${t(k('description'))}</p>
      <div class="settings-group">
        <div class="setting-row">
          <label class="perf-toggle">
            <input type="checkbox" id="deck-actions" disabled />
            <span class="toggle-label">${t(k('actions'))}</span>
            <span class="toggle-hint">${t(k('actionsHint'))}</span>
          </label>
        </div>
        <div class="setting-row">
          <span class="setting-label">${t(k('statusLabel'))}</span>
          <div class="deck-settings-status">
            <span id="deck-status" class="deck-settings-status__text" role="status" aria-live="polite">${t(k('status.loading'))}</span>
            <button class="btn btn-secondary btn-sm" id="deck-retry" hidden>${t(k('retry'))}</button>
          </div>
          <span id="deck-status-lan" class="setting-hint" hidden></span>
        </div>

        <div id="deck-firewall" class="deck-settings-firewall" hidden>
          <p id="deck-firewall-text"></p>
          <div class="deck-settings-cmd">
            <code id="deck-firewall-cmd"></code>
            <button class="btn btn-secondary btn-sm" id="deck-firewall-copy">${t(k('copy'))}</button>
            <button class="btn btn-secondary btn-sm" id="deck-firewall-open" hidden>${t(k('firewall.open'))}</button>
          </div>
        </div>

        <div class="setting-row">
          <div>
            <button class="btn btn-primary" id="deck-pair" disabled>${t(k('pair.button'))}</button>
          </div>
          <span id="deck-pair-hint" class="setting-hint" hidden>${t(k('pair.needsServer'))}</span>
          <div id="deck-pair-mount"></div>
        </div>

        <div class="setting-row">
          <span class="setting-label">${t(k('network.label'))}</span>
          <div class="deck-settings-network">
            <select class="input" id="deck-address" aria-label="${t(k('network.address'))}" hidden></select>
            <input type="number" class="input deck-settings-network__port" id="deck-port" min="1024" max="65535" step="1"
                   aria-label="${t(k('network.port'))}" placeholder="2943" disabled />
            <button class="btn btn-secondary btn-sm" id="deck-port-apply" disabled>${t(k('network.apply'))}</button>
          </div>
          <span id="deck-network-error" class="deck-settings-error" role="alert" hidden></span>
          <span class="setting-hint">${t(k('network.hint'))}</span>
        </div>

        <div class="setting-row">
          <span class="setting-label">${t(k('devices.label'))}</span>
          <ul id="deck-devices" class="deck-settings-devices"></ul>
          <span id="deck-devices-empty" class="setting-hint" hidden>${t(k('devices.empty'))}</span>
        </div>

        <details class="deck-settings-proxy" id="deck-proxy">
          <summary>${t(k('proxy.title'))}</summary>
          <div class="deck-settings-proxy__body">
            <p class="setting-hint">${t(k('proxy.intro'))}</p>
            <div class="deck-settings-proxy__warning">${t(k('proxy.lanOnly'))}</div>
            <div class="setting-row">
              <span class="setting-label">${t(k('proxy.hostLabel'))}</span>
              <div class="setting-input">
                <input type="text" class="input" id="deck-proxy-host" placeholder="deck.example.de"
                       autocomplete="off" spellcheck="false" aria-label="${t(k('proxy.hostLabel'))}" />
                <button class="btn btn-secondary btn-sm" id="deck-proxy-save">${t(k('proxy.save'))}</button>
              </div>
              <span id="deck-proxy-error" class="deck-settings-error" role="alert" hidden></span>
            </div>
            <div id="deck-proxy-values" hidden>
              <p class="setting-hint">${t(k('proxy.valuesIntro'))}</p>
              <dl class="deck-settings-proxy__values">
                <dt>${t(k('proxy.forwardHost'))}</dt>
                <dd><code id="deck-proxy-fwd-host"></code><button class="btn btn-secondary btn-sm" data-copy="fwd-host">${t(k('copy'))}</button></dd>
                <dt>${t(k('proxy.forwardPort'))}</dt>
                <dd><code id="deck-proxy-fwd-port"></code><button class="btn btn-secondary btn-sm" data-copy="fwd-port">${t(k('copy'))}</button></dd>
                <dt>${t(k('proxy.scheme'))}</dt>
                <dd><code>http</code><button class="btn btn-secondary btn-sm" data-copy="scheme">${t(k('copy'))}</button></dd>
                <dt>${t(k('proxy.websockets'))}</dt>
                <dd><code>${t(k('proxy.websocketsOn'))}</code><button class="btn btn-secondary btn-sm" data-copy="websockets">${t(k('copy'))}</button></dd>
              </dl>
              <p class="setting-hint">${t(k('proxy.nginxHint'))}</p>
              <div class="deck-settings-proxy__test">
                <button class="btn btn-secondary btn-sm" id="deck-proxy-test">${t(k('proxy.test'))}</button>
                <span id="deck-proxy-result" role="status" aria-live="polite"></span>
              </div>
            </div>
          </div>
        </details>
      </div>
      <p class="setting-hint">${t(k('dataNotice'))}</p>
      <p class="setting-hint">${t('settings:telemetry.contact')}
        <a href="#" class="deck-settings-link">${t('settings:telemetry.contactLink')}</a></p>
      <p class="setting-hint">${t('settings:telemetry.disclaimer')}</p>
    </div>
  `;
}

/**
 * Renders the card into `container` (the card's mount point) and wires it up.
 *
 * @param {HTMLElement} container - Mount point; its content is replaced
 * @returns {Function} Cleanup: unlistens, cancels an open pairing.
 */
export function renderDeckCard(container) {
  container.innerHTML = skeletonHtml();
  const $ = (id) => container.querySelector(`#${id}`);

  const el = {
    actions: $('deck-actions'),
    status: $('deck-status'),
    statusLan: $('deck-status-lan'),
    retry: $('deck-retry'),
    firewall: $('deck-firewall'),
    firewallText: $('deck-firewall-text'),
    firewallCmd: $('deck-firewall-cmd'),
    firewallCopy: $('deck-firewall-copy'),
    firewallOpen: $('deck-firewall-open'),
    pair: $('deck-pair'),
    pairHint: $('deck-pair-hint'),
    pairMount: $('deck-pair-mount'),
    address: $('deck-address'),
    port: $('deck-port'),
    portApply: $('deck-port-apply'),
    networkError: $('deck-network-error'),
    devices: $('deck-devices'),
    devicesEmpty: $('deck-devices-empty'),
    proxyHost: $('deck-proxy-host'),
    proxySave: $('deck-proxy-save'),
    proxyError: $('deck-proxy-error'),
    proxyValues: $('deck-proxy-values'),
    proxyFwdHost: $('deck-proxy-fwd-host'),
    proxyFwdPort: $('deck-proxy-fwd-port'),
    proxyTest: $('deck-proxy-test'),
    proxyResult: $('deck-proxy-result'),
  };

  let alive = true;
  const pairing = renderPairingPanel(el.pairMount);
  /** @type {Function[]} */
  const unlisteners = [];
  /** Latest DeckState, null until the first read. */
  let state = null;
  /** Latest device list (an event may be newer than a state read). */
  let devices = [];
  /** Counts `deck-devices` events, so a state read can tell it is older than one. */
  let deviceEvents = 0;
  /** The firewall command currently shown (for the copy button). */
  let firewallCommand = '';

  // ---------------------------------------------------------------------------
  // Rendering helpers (patch the skeleton)

  function setError(node, text) {
    node.textContent = text || '';
    node.hidden = !text;
  }

  function renderStatus() {
    el.retry.hidden = true;
    el.statusLan.hidden = true;
    el.status.dataset.state = '';
    if (!state) return;
    if (state.running?.ok) {
      const online = devices.filter((d) => d.online).length;
      el.status.textContent = t(k('status.running'), { url: state.url, count: online });
      el.status.dataset.state = 'ok';
      if (state.public_host && state.lan_url) {
        el.statusLan.textContent = t(k('status.lanToo'), { url: state.lan_url });
        el.statusLan.hidden = false;
      }
    } else if (state.running?.error) {
      el.status.textContent = t(k('status.failed'), { error: deckErrorText(state.running.error) });
      el.status.dataset.state = 'error';
      el.retry.hidden = false;
    } else {
      // Stopped without an error: the active profile's Cockpit switch is off.
      el.status.textContent = t(k('status.off'));
      el.status.dataset.state = 'off';
    }
  }

  function renderPairButton() {
    const ready = Boolean(state?.running?.ok);
    el.pair.disabled = !ready;
    el.pairHint.hidden = ready || !state;
    if (!ready && pairing.isOpen()) pairing.close(true);
  }

  function renderNetwork() {
    if (!state) return;
    const addresses = state.addresses || [];
    el.address.replaceChildren();
    if (addresses.length > 1) {
      const auto = document.createElement('option');
      auto.value = '';
      const best = addresses.find((a) => a.default_route) || addresses[0];
      auto.textContent = t(k('network.auto'), { ip: best.ip });
      el.address.appendChild(auto);
      for (const a of addresses) {
        const opt = document.createElement('option');
        opt.value = a.ip;
        opt.textContent = `${a.ip} (${a.iface})`;
        el.address.appendChild(opt);
      }
      el.address.value = state.bind_addr ?? '';
      el.address.hidden = false;
    } else {
      el.address.hidden = true;
    }
    if (document.activeElement !== el.port) el.port.value = String(state.port);
    el.port.disabled = false;
    el.portApply.disabled = false;
  }

  function renderDevices() {
    el.devices.replaceChildren();
    el.devicesEmpty.hidden = devices.length > 0;
    for (const d of devices) {
      const li = document.createElement('li');
      li.className = 'deck-settings-device';

      const dot = document.createElement('span');
      dot.className = `deck-settings-device__dot${d.online ? ' is-online' : ''}`;
      dot.title = d.online ? t(k('devices.online')) : t(k('devices.offline'));

      const info = document.createElement('div');
      info.className = 'deck-settings-device__info';
      const name = document.createElement('span');
      name.className = 'deck-settings-device__name';
      name.textContent = d.name;
      const meta = document.createElement('span');
      meta.className = 'setting-hint';
      if (d.online) meta.textContent = t(k('devices.online'));
      else if (d.last_seen) meta.textContent = t(k('devices.lastSeen'), { time: formatTime(d.last_seen) });
      else meta.textContent = t(k('devices.neverSeen'));
      info.append(name, meta);

      const actions = document.createElement('div');
      actions.className = 'deck-settings-device__actions';
      const rename = document.createElement('button');
      rename.className = 'btn btn-secondary btn-sm';
      rename.textContent = t(k('devices.rename'));
      rename.addEventListener('click', () => renameDevice(d));
      const remove = document.createElement('button');
      remove.className = 'btn btn-secondary btn-sm deck-settings-device__remove';
      remove.textContent = t(k('devices.remove'));
      remove.addEventListener('click', () => removeDevice(d));
      actions.append(rename, remove);

      li.append(dot, info, actions);
      el.devices.appendChild(li);
    }
  }

  function renderProxy() {
    if (!state) return;
    if (document.activeElement !== el.proxyHost) el.proxyHost.value = state.public_host ?? '';
    const hasHost = Boolean(state.public_host);
    el.proxyValues.hidden = !hasHost;
    el.proxyFwdHost.textContent = state.advertised_ip ?? '–';
    el.proxyFwdPort.textContent = String(state.port);
    el.proxyTest.disabled = !(hasHost && state.running?.ok);
    el.proxyTest.title = el.proxyTest.disabled ? t(k('proxy.testNeedsServer')) : '';
  }

  /**
   * @param {Object} next - DeckState
   * @param {boolean} [keepDevices] - a `deck-devices` event arrived while it was read
   */
  function applyState(next, keepDevices = false) {
    if (!alive || !next) return;
    state = next;
    if (!keepDevices) devices = next.devices || [];
    el.actions.checked = next.actions_enabled;
    el.actions.disabled = false;
    renderStatus();
    renderPairButton();
    renderNetwork();
    renderDevices();
    renderProxy();
  }

  async function refreshState() {
    const eventsBefore = deviceEvents;
    try {
      const next = await invoke('deck_get_state');
      applyState(next, deviceEvents !== eventsBefore);
    } catch (e) {
      logError(e, 'settings:deck_get_state');
      if (alive) showLoadError(e);
    }
  }

  function showLoadError(e) {
    el.status.textContent = t(k('status.loadFailed'), { error: deckErrorText(e) });
    el.status.dataset.state = 'error';
  }

  // ---------------------------------------------------------------------------
  // Firewall

  async function refreshFirewall() {
    if (!state?.running?.ok) {
      el.firewall.hidden = true;
      return;
    }
    let fw;
    try {
      fw = await invoke('deck_firewall_status');
    } catch (e) {
      logError(e, 'settings:deck_firewall_status');
      return;
    }
    if (!alive) return;
    if (!state?.running?.ok || (fw.state !== 'blocked' && fw.state !== 'unknown')) {
      el.firewall.hidden = true;
      return;
    }
    firewallCommand = fw.fix_command || '';
    el.firewallCmd.textContent = firewallCommand;
    const blocked = fw.state === 'blocked';
    el.firewall.dataset.kind = blocked ? 'blocked' : 'unknown';
    el.firewallText.textContent = blocked
      ? t(k('firewall.blocked'), { tool: fw.tool, port: state.port })
      : t(k('firewall.unknown'));
    el.firewallOpen.hidden = !blocked;
    el.firewall.hidden = false;
  }

  // ---------------------------------------------------------------------------
  // Actions

  async function setNetwork(bindAddr, port) {
    setError(el.networkError, '');
    el.port.disabled = true;
    el.portApply.disabled = true;
    el.address.disabled = true;
    try {
      const next = await invoke('deck_set_network', { bindAddr: bindAddr || null, port });
      applyState(next);
      refreshFirewall();
      // The open QR code and URL point at the old address/port: show fresh ones.
      if (alive && pairing.isOpen()) {
        if (pairing.isActive()) pairing.open();
        else pairing.close(true);
      }
      return true;
    } catch (e) {
      logError(e, 'settings:deck_set_network');
      if (alive) setError(el.networkError, deckErrorText(e));
      return false;
    } finally {
      el.port.disabled = false;
      el.portApply.disabled = false;
      el.address.disabled = false;
      if (state) el.address.value = state.bind_addr ?? '';
    }
  }

  function portFromField() {
    const raw = el.port.value.trim();
    if (raw === '') return -1;
    const n = Number(raw);
    return Number.isInteger(n) ? n : -1;
  }

  async function renameDevice(device) {
    const name = await prompt(t(k('devices.renamePrompt')), {
      title: t(k('devices.renameTitle')),
      defaultValue: device.name,
      okLabel: t(k('devices.renameOk')),
    });
    if (name === null || !alive) return;
    try {
      applyState(await invoke('deck_rename_device', { id: device.id, name }));
    } catch (e) {
      logError(e, 'settings:deck_rename_device');
      showNotification(deckErrorText(e), 'error');
      refreshState();
    }
  }

  async function removeDevice(device) {
    const ok = await confirm(t(k('devices.removeConfirm'), { name: device.name }), {
      title: t(k('devices.removeTitle')),
      kind: 'danger',
      okLabel: t(k('devices.remove')),
    });
    if (!ok || !alive) return;
    try {
      applyState(await invoke('deck_remove_device', { id: device.id }));
    } catch (e) {
      logError(e, 'settings:deck_remove_device');
      showNotification(deckErrorText(e), 'error');
      refreshState();
    }
  }

  // ---------------------------------------------------------------------------
  // Handlers (attached before any await)

  el.actions.addEventListener('change', async () => {
    const wanted = el.actions.checked;
    el.actions.disabled = true;
    try {
      applyState(await invoke('deck_set_actions_enabled', { enabled: wanted }));
    } catch (e) {
      logError(e, 'settings:deck_set_actions_enabled');
      if (!alive) return;
      el.actions.checked = !wanted;
      showNotification(t(k('toggleFailed'), { error: deckErrorText(e) }), 'error');
    } finally {
      if (alive) el.actions.disabled = false;
    }
  });

  // Saving the same port again retries a failed server start.
  el.retry.addEventListener('click', () => {
    if (state) setNetwork(state.bind_addr, state.port);
  });

  el.pair.addEventListener('click', async () => {
    el.pair.disabled = true;
    try {
      if (!(await pairing.open()) && alive) refreshState();
    } finally {
      if (alive) renderPairButton();
    }
  });

  el.address.addEventListener('change', () => {
    if (state) setNetwork(el.address.value, state.port);
  });
  el.portApply.addEventListener('click', () => setNetwork(state?.bind_addr, portFromField()));
  el.port.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') setNetwork(state?.bind_addr, portFromField());
  });

  el.firewallCopy.addEventListener('click', () => copyWithFeedback(firewallCommand));
  el.firewallOpen.addEventListener('click', async () => {
    el.firewallOpen.disabled = true;
    try {
      const result = await invoke('deck_open_firewall');
      if (!alive) return;
      if (result.success) {
        showNotification(t(k('firewall.opened')), 'success');
      } else {
        showNotification(t(k('firewall.openFailed'), { error: fixMessageText(result) }), 'error');
      }
      refreshFirewall();
    } catch (e) {
      logError(e, 'settings:deck_open_firewall');
      showNotification(t(k('firewall.openFailed'), { error: deckErrorText(e) }), 'error');
    } finally {
      el.firewallOpen.disabled = false;
    }
  });

  const saveProxyHost = async () => {
    setError(el.proxyError, '');
    el.proxyResult.textContent = '';
    el.proxySave.disabled = true;
    try {
      const host = el.proxyHost.value.trim();
      applyState(await invoke('deck_set_public_host', { host: host || null }));
      el.proxyHost.value = state?.public_host ?? '';
      showNotification(t(k('proxy.saved')), 'success');
    } catch (e) {
      logError(e, 'settings:deck_set_public_host');
      if (alive) setError(el.proxyError, deckErrorText(e));
    } finally {
      el.proxySave.disabled = false;
    }
  };
  el.proxySave.addEventListener('click', saveProxyHost);
  el.proxyHost.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') saveProxyHost();
  });

  container.querySelectorAll('[data-copy]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const values = {
        'fwd-host': state?.advertised_ip ?? '',
        'fwd-port': state ? String(state.port) : '',
        scheme: 'http',
        websockets: t(k('proxy.websocketsOn')),
      };
      copyWithFeedback(values[btn.dataset.copy]);
    });
  });

  el.proxyTest.addEventListener('click', async () => {
    el.proxyTest.disabled = true;
    el.proxyResult.dataset.result = 'pending';
    el.proxyResult.textContent = t(k('proxy.testing'));
    try {
      const result = await invoke('deck_check_proxy');
      if (!alive) return;
      el.proxyResult.dataset.result = result === 'ok' ? 'ok' : 'bad';
      el.proxyResult.textContent = proxyResultText(result);
    } catch (e) {
      logError(e, 'settings:deck_check_proxy');
      if (!alive) return;
      el.proxyResult.dataset.result = 'bad';
      el.proxyResult.textContent = deckErrorText(e);
    } finally {
      if (alive) renderProxy();
    }
  });

  container.querySelector('.deck-settings-link')?.addEventListener('click', (e) => {
    e.preventDefault();
    invoke('open_browser', { url: CONTACT_URL }).catch((err) => logError(err, 'settings:open_browser'));
  });

  // ---------------------------------------------------------------------------
  // Events first, then the state read.

  (async () => {
    const subscriptions = [
      listen('deck-server', () => {
        refreshState().then(refreshFirewall);
      }),
      listen('deck-devices', (event) => {
        deviceEvents++;
        devices = Array.isArray(event.payload) ? event.payload : [];
        renderDevices();
        renderStatus();
      }),
    ];
    for (const sub of subscriptions) {
      try {
        const unlisten = await sub;
        if (alive) unlisteners.push(unlisten);
        else unlisten();
      } catch (e) {
        logError(e, 'settings:deck listen');
      }
    }
    if (!alive) return;
    await refreshState();
    if (alive) refreshFirewall();
  })();

  return function cleanupDeckCard() {
    alive = false;
    pairing.cleanup();
    for (const unlisten of unlisteners.splice(0)) unlisten();
  };
}
