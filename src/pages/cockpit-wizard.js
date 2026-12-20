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
 * Setup wizard "Tablet & Cockpit einrichten": a four-step modal (check, passphrase,
 * game settings, pair a device) in the style of the profile wizard.
 *
 * The backend does the work (`cockpit_wizard_check` / `cockpit_wizard_apply`); this
 * module only shows the state and the choices. The passphrase is shown only on
 * request, with textContent, never logged and never put into an attribute.
 *
 * @module pages/cockpit-wizard
 */

import { invoke } from '@tauri-apps/api/core';
import { showNotification } from '../utils/dialogs.js';
import { logError } from '../utils/error-handler.js';
import { t } from '../i18n.js';
import { deckErrorText } from './settings/deck-util.js';
import { renderPairingPanel } from './settings/deck-pairing.js';

const STEPS = ['check', 'passphrase', 'write', 'pair'];

/** Escapes nothing: every dynamic value goes in through textContent. */
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key === 'class') node.className = value;
    else if (key === 'text') node.textContent = value;
    else if (key.startsWith('on')) node.addEventListener(key.slice(2), value);
    else node.setAttribute(key, value === true ? '' : value);
  }
  for (const child of children) if (child) node.append(child);
  return node;
}

/**
 * Opens the setup wizard.
 *
 * @param {Object} [options]
 * @param {(state: Object|null) => void} [options.onDone] - Called when the wizard closes after a successful write (Fertig, Später,
 *   Escape, Abbrechen, ✕) with the last CockpitState from the write step (null if the wizard never wrote).
 * @returns {Promise<void>} Resolves when the modal has closed.
 */
export function openCockpitWizard({ onDone } = {}) {
  return new Promise((resolve) => {
    const overlay = h('div', { class: 'modal-overlay' });
    const dialog = h('div', {
      class: 'modal-container modal-kind-info cockpit-wizard',
      role: 'dialog',
      'aria-modal': 'true',
      'aria-labelledby': 'cw-title',
    });
    overlay.append(dialog);
    document.body.append(overlay);
    requestAnimationFrame(() => overlay.classList.add('show'));

    let closed = false;
    let step = 0;
    let busy = false; // the apply call is in flight
    let check = null; // WizardCheck
    let checkError = '';
    let rotate = false;
    let revealed = false;
    let actions = true;
    let actionsTouched = false;
    let reports = null; // channel reports of the last apply
    let sideError = '';
    let applyError = '';
    let doneState = null; // CockpitState from the last apply
    let pairingCtl = null;
    let pairedName = '';
    let renderToken = 0;

    function close() {
      if (closed) return;
      closed = true;
      const notify = anyOk();
      const state = doneState;
      window.removeEventListener('keydown', onKey);
      pairingCtl?.cleanup();
      pairingCtl = null;
      overlay.classList.remove('show');
      setTimeout(() => {
        overlay.remove();
        if (notify) onDone?.(state);
        resolve();
      }, 200);
    }

    function finish() {
      close();
    }

    function onKey(e) {
      if (e.key === 'Escape' && !busy) close();
    }
    window.addEventListener('keydown', onKey);
    overlay.addEventListener('mousedown', (e) => {
      if (e.target === overlay && !busy) close();
    });

    function anyOk() {
      return Boolean(reports?.some((r) => r.ok));
    }
    const canLeaveCheck = () =>
      Boolean(check?.install_found && check.channels.length > 0 && !check.game_running);

    async function runCheck() {
      checkError = '';
      try {
        check = await invoke('cockpit_wizard_check');
        if (!actionsTouched) actions = check.passphrase.source === 'none' ? true : check.actions_enabled;
      } catch (e) {
        logError(e, 'cockpit-wizard:check');
        check = null;
        checkError = deckErrorText(e);
      }
    }

    // ── Rendering ────────────────────────────────────────────────────────

    function stepIndicator() {
      const list = h('ol', { class: 'cw-steps', 'aria-label': t('cockpit:wizard.steps.aria') });
      STEPS.forEach((name, i) => {
        const li = h('li', {
          class: `cw-step${i === step ? ' is-current' : ''}${i < step ? ' is-done' : ''}`,
          'aria-current': i === step ? 'step' : null,
        });
        li.append(h('span', { class: 'cw-step__num', text: String(i + 1) }));
        li.append(h('span', { class: 'cw-step__label', text: t(`cockpit:wizard.step.${name}`) }));
        list.append(li);
      });
      return list;
    }

    /** Localized label for a channel report's raw backend text, with the detail appended. */
    function channelErrorText(channel, raw) {
      const known = [['backup failed: ', 'backup'], ['USER.cfg: ', 'userCfg'], ['attributes.xml: ', 'attributes']];
      let key = 'other';
      let detail = String(raw);
      for (const [prefix, name] of known) {
        if (detail.startsWith(prefix)) {
          key = name;
          detail = detail.slice(prefix.length);
          break;
        }
      }
      const label = t(`cockpit:wizard.channelError.${key}`);
      return t('cockpit:wizard.write.fail', { channel, error: `${label} (${detail})`, interpolation: { escapeValue: false } });
    }

    function checkRow(ok, text, extra) {
      const row = h('li', { class: `cw-check ${ok ? 'is-ok' : 'is-warn'}` });
      row.append(h('span', { class: 'cw-check__icon', 'aria-hidden': 'true', text: ok ? '✓' : '⚠' }));
      row.append(h('span', { class: 'cw-check__text', text }));
      if (extra) row.append(extra);
      return row;
    }

    function recheckButton() {
      return h('button', { class: 'btn btn-secondary btn-sm', type: 'button', id: 'cw-recheck', text: t('cockpit:wizard.check.recheck'), onclick: onRecheck });
    }

    function bodyCheck() {
      const body = h('div', { class: 'cw-body' });
      body.append(h('p', { class: 'wizard-subtitle', text: t('cockpit:wizard.check.intro') }));
      if (!check) {
        body.append(h('p', { class: 'cw-error', role: 'alert', text: t('cockpit:wizard.checkFailed', { error: checkError }) }));
        body.append(h('div', {}, recheckButton()));
        return body;
      }
      const list = h('ul', { class: 'cw-checks' });
      let installLink = null;
      if (!check.install_found) {
        installLink = h('a', {
          href: '#',
          class: 'cockpit-link',
          text: t('cockpit:wizard.check.install.link'),
          onclick: async (e) => {
            e.preventDefault();
            close();
            const { router } = await import('../router.js');
            router.navigate('installation');
          },
        });
      }
      list.append(checkRow(check.install_found, t(check.install_found ? 'cockpit:wizard.check.install.ok' : 'cockpit:wizard.check.install.missing'), installLink));
      if (check.install_found) {
        list.append(checkRow(
          check.channels.length > 0,
          check.channels.length > 0
            ? t('cockpit:wizard.check.channels.ok', { channels: check.channels.join(', '), interpolation: { escapeValue: false } })
            : t('cockpit:wizard.check.channels.none'),
        ));
        list.append(checkRow(
          !check.game_running,
          t(check.game_running ? 'cockpit:wizard.check.game.running' : 'cockpit:wizard.check.game.ok'),
          null,
        ));
      }
      body.append(list);
      if (!canLeaveCheck()) body.append(h('div', {}, recheckButton()));
      const local = h('div', { class: 'cw-note' });
      local.append(h('strong', { text: t('cockpit:wizard.check.localTitle') }));
      local.append(h('p', { class: 'setting-hint', text: t('cockpit:wizard.check.localText') }));
      body.append(local);
      body.append(h('p', { class: 'setting-hint', text: t('cockpit:wizard.check.offLater') }));
      return body;
    }

    function bodyPassphrase() {
      const body = h('div', { class: 'cw-body' });
      const info = check.passphrase;
      if (info.source === 'none') {
        body.append(h('p', { class: 'wizard-subtitle', text: t('cockpit:wizard.pass.none') }));
        return body;
      }
      if (info.source === 'game') {
        body.append(h('p', {
          class: 'wizard-subtitle',
          text: t('cockpit:wizard.pass.fromGame', { channel: info.adopted_from ?? '', interpolation: { escapeValue: false } }),
        }));
      }
      const group = h('div', { class: 'cw-choices', role: 'radiogroup', 'aria-label': t('cockpit:wizard.pass.title') });
      for (const [value, key] of [[false, 'keep'], [true, 'rotate']]) {
        const input = h('input', {
          type: 'radio',
          name: 'cw-rotate',
          id: `cw-rotate-${key}`,
          value: String(value),
          checked: rotate === value,
          disabled: anyOk(),
          onchange: () => {
            rotate = value;
            render();
          },
        });
        input.checked = rotate === value;
        group.append(h('label', { class: 'cw-choice' }, input, h('span', { text: t(`cockpit:wizard.pass.${key}`) })));
      }
      body.append(group);

      const valueRow = h('div', { class: 'cw-pass' });
      valueRow.append(h('span', { class: 'wizard-section-label', text: t('cockpit:wizard.pass.value') }));
      if (rotate) {
        valueRow.append(h('p', { class: 'setting-hint', text: t('cockpit:wizard.pass.newHidden') }));
      } else {
        const shown = h('code', { class: 'cw-pass__value', 'data-testid': 'cw-pass-value', text: revealed ? (info.value ?? '') : '••••••••••••••••' });
        const toggle = h('button', {
          class: 'btn btn-secondary btn-sm',
          type: 'button',
          id: 'cw-reveal',
          'aria-pressed': String(revealed),
          text: t(revealed ? 'cockpit:wizard.pass.hide' : 'cockpit:wizard.pass.show'),
          onclick: () => {
            revealed = !revealed;
            render();
          },
        });
        valueRow.append(h('div', { class: 'cw-pass__row' }, shown, toggle));
      }
      body.append(valueRow);

      if (!rotate) {
        for (const channel of info.disagreeing) {
          body.append(h('p', {
            class: 'cw-warn',
            text: t('cockpit:wizard.pass.disagree', { channel, interpolation: { escapeValue: false } }),
          }));
        }
      } else {
        const box = h('div', { class: 'cw-note' });
        box.append(h('strong', { text: t('cockpit:wizard.pass.rotateTitle') }));
        const ul = h('ul', { class: 'cw-list' });
        for (const key of ['rotate1', 'rotate2', 'rotate3']) ul.append(h('li', { text: t(`cockpit:wizard.pass.${key}`) }));
        box.append(ul);
        body.append(box);
      }
      return body;
    }

    function bodyWrite() {
      const body = h('div', { class: 'cw-body' });
      body.append(h('p', { class: 'wizard-subtitle', text: t('cockpit:wizard.write.intro') }));
      const channels = h('ul', { class: 'cw-channels' });
      for (const channel of check.channels) {
        const li = h('li', { class: 'cw-channel' });
        li.append(h('strong', { text: channel }));
        const items = h('ul', { class: 'cw-list' });
        items.append(h('li', { text: t('cockpit:wizard.write.item.telemetry') }));
        items.append(h('li', { text: t(actions ? 'cockpit:wizard.write.item.actions.on' : 'cockpit:wizard.write.item.actions.off') }));
        items.append(h('li', { text: t('cockpit:wizard.write.item.passphrase') }));
        li.append(items);
        channels.append(li);
      }
      body.append(channels);
      body.append(h('p', { class: 'setting-hint', text: t('cockpit:wizard.write.backup') }));

      const box = h('input', {
        type: 'checkbox',
        id: 'cw-actions',
        disabled: busy || anyOk(),
        onchange: (e) => {
          actions = e.target.checked;
          actionsTouched = true;
          render();
        },
      });
      box.checked = actions;
      body.append(h('label', { class: 'cw-choice', for: 'cw-actions' }, box, h('span', { text: t('cockpit:wizard.write.actions') })));
      body.append(h('p', { class: 'setting-hint', text: t('cockpit:wizard.write.actionsHint') }));

      const doWrite = h('button', {
        class: 'btn btn-primary',
        type: 'button',
        id: 'cw-write',
        disabled: busy || anyOk(),
        text: t(busy ? 'cockpit:wizard.write.writing' : reports ? 'cockpit:wizard.write.retry' : 'cockpit:wizard.write.button'),
        onclick: onWrite,
      });
      body.append(h('div', { class: 'cw-write-actions' }, doWrite));

      if (reports) {
        const list = h('ul', { class: 'cw-checks', role: 'status' });
        for (const r of reports) {
          const text = r.ok
            ? t('cockpit:wizard.write.ok', { channel: r.channel, interpolation: { escapeValue: false } })
            : r.error
              ? channelErrorText(r.channel, r.error)
              : t('cockpit:wizard.write.failNoText', { channel: r.channel, interpolation: { escapeValue: false } });
          list.append(checkRow(r.ok, text));
        }
        body.append(list);
        if (!anyOk()) body.append(h('p', { class: 'cw-error', role: 'alert', text: t('cockpit:wizard.write.noneOk') }));
      }
      if (sideError) body.append(h('p', { class: 'cw-error', role: 'alert', text: t('cockpit:wizard.write.sideError', { error: sideError, interpolation: { escapeValue: false } }) }));
      if (applyError) body.append(h('p', { class: 'cw-error', role: 'alert', text: applyError }));
      return body;
    }

    function bodyPair() {
      const body = h('div', { class: 'cw-body' });
      body.append(h('p', { class: 'wizard-subtitle', text: t('cockpit:wizard.pair.intro') }));
      const mount = h('div', { class: 'cw-pair-mount' });
      const status = h('div', { class: 'cw-pair-status' });
      body.append(status, mount);
      loadPair(status, mount);
      return body;
    }

    /** Fills the pairing step: server state, firewall hint, then the pairing panel. */
    async function loadPair(status, mount) {
      const token = renderToken;
      let deck;
      try {
        deck = await invoke('deck_get_state');
      } catch (e) {
        logError(e, 'cockpit-wizard:deck_get_state');
        if (closed || token !== renderToken) return;
        status.append(h('p', { class: 'cw-error', role: 'alert', text: t('cockpit:wizard.pair.serverFailed', { error: deckErrorText(e), interpolation: { escapeValue: false } }) }));
        return;
      }
      if (closed || token !== renderToken) return;
      if (!deck.running?.ok) {
        status.append(h('p', {
          class: 'cw-error',
          role: 'alert',
          text: t('cockpit:wizard.pair.serverFailed', { error: deckErrorText(deck.running?.error), interpolation: { escapeValue: false } }),
        }));
        status.append(h('a', {
          href: '#',
          class: 'cockpit-link',
          text: t('cockpit:wizard.pair.openSettings'),
          onclick: async (e) => {
            e.preventDefault();
            close();
            const { router } = await import('../router.js');
            router.navigate('settings', { tab: 'cockpit' });
          },
        }));
        return;
      }
      if (deck.public_host && deck.lan_url) {
        status.append(h('p', { class: 'setting-hint', text: t('cockpit:wizard.pair.lanToo', { url: deck.lan_url, interpolation: { escapeValue: false } }) }));
      }
      try {
        const fw = await invoke('deck_firewall_status');
        if (closed || token !== renderToken) return;
        if (fw.state === 'blocked') status.append(firewallHint(fw, deck.port));
      } catch (e) {
        logError(e, 'cockpit-wizard:deck_firewall_status');
      }
      if (closed || token !== renderToken) return;
      pairingCtl = renderPairingPanel(mount, {
        onPaired: (name) => {
          pairedName = name;
          renderFooter();
        },
        onClose: () => renderFooter(),
      });
      await pairingCtl.open();
      renderFooter();
    }

    function firewallHint(fw, port) {
      const box = h('div', { class: 'deck-settings-firewall cw-firewall', 'data-kind': 'blocked' });
      box.append(h('p', { text: t('cockpit:wizard.pair.firewall', { tool: fw.tool, port, interpolation: { escapeValue: false } }) }));
      const button = h('button', {
        class: 'btn btn-primary btn-sm',
        type: 'button',
        id: 'cw-open-port',
        text: t('cockpit:wizard.pair.openPort'),
        onclick: async () => {
          button.disabled = true;
          try {
            const result = await invoke('deck_open_firewall');
            if (result?.ok) {
              showNotification(t('cockpit:wizard.pair.portOpened'), 'success');
              box.remove();
            } else {
              showNotification(t('cockpit:wizard.pair.portFailed', { error: result?.message ?? '' }), 'error');
            }
          } catch (e) {
            logError(e, 'cockpit-wizard:deck_open_firewall');
            showNotification(t('cockpit:wizard.pair.portFailed', { error: deckErrorText(e) }), 'error');
          } finally {
            button.disabled = false;
          }
        },
      });
      box.append(button);
      return box;
    }

    let footerEl = null;

    function renderFooter() {
      if (!footerEl || closed) return;
      footerEl.replaceChildren();
      const cancel = h('button', {
        class: 'btn btn-secondary',
        type: 'button',
        id: 'cw-cancel',
        disabled: busy,
        text: t('cockpit:wizard.cancel'),
        onclick: close,
      });
      const spacer = h('div', { class: 'wizard-footer-spacer' });
      if (step < 3) {
        footerEl.append(cancel, spacer);
        if (step > 0) {
          footerEl.append(h('button', { class: 'btn btn-secondary', type: 'button', id: 'cw-back', disabled: busy, text: t('cockpit:wizard.back'), onclick: () => go(step - 1) }));
        }
        const nextOk = step === 0 ? canLeaveCheck() : step === 2 ? anyOk() && !busy : Boolean(check);
        footerEl.append(h('button', { class: 'btn btn-primary', type: 'button', id: 'cw-primary', disabled: !nextOk, text: t('cockpit:wizard.next'), onclick: () => go(step + 1) }));
      } else {
        const pairingOpen = pairingCtl?.isOpen() ?? false;
        footerEl.append(spacer);
        if (pairedName && pairingCtl && !pairingOpen) {
          footerEl.append(h('button', { class: 'btn btn-secondary', type: 'button', id: 'cw-another', text: t('cockpit:wizard.pair.another'), onclick: () => pairingCtl.open() }));
        }
        if (!pairedName) {
          footerEl.append(h('button', { class: 'btn btn-secondary', type: 'button', id: 'cw-later', text: t('cockpit:wizard.pair.later'), onclick: finish }));
        }
        footerEl.append(h('button', { class: 'btn btn-primary', type: 'button', id: 'cw-primary', text: t('cockpit:wizard.pair.done'), onclick: finish }));
      }
    }

    /** Restores focus to the control that had it; else the new step's primary button. */
    function focusAfterRender(focusId) {
      const usable = (el) => el && !el.disabled;
      const same = focusId ? dialog.querySelector(`#${focusId}`) : null;
      const fallback = ['#cw-write', '#cw-primary', '#cw-recheck', '#cw-cancel']
        .map((sel) => dialog.querySelector(sel))
        .find(usable);
      (usable(same) ? same : fallback)?.focus();
    }

    function render() {
      if (closed) return;
      renderToken += 1;
      if (step !== 3 && pairingCtl) {
        pairingCtl.cleanup();
        pairingCtl = null;
      }
      const focusId = dialog.contains(document.activeElement) ? document.activeElement.id : '';
      dialog.replaceChildren();
      const header = h('div', { class: 'modal-header' });
      const wrap = h('div', { class: 'modal-title-wrap' });
      wrap.append(h('h3', { id: 'cw-title', text: t('cockpit:wizard.title') }));
      header.append(wrap, h('button', {
        class: 'btn btn-ghost btn-sm modal-close-btn',
        type: 'button',
        id: 'cw-close',
        'aria-label': t('cockpit:wizard.close'),
        disabled: busy,
        text: '✕',
        onclick: close,
      }));
      const bodyWrap = h('div', { class: 'modal-body wizard-body' });
      bodyWrap.append(stepIndicator());
      if (!check && step === 0 && !checkError) {
        bodyWrap.append(h('p', { class: 'setting-hint', text: t('cockpit:wizard.loading') }));
      } else {
        bodyWrap.append([bodyCheck, bodyPassphrase, bodyWrite, bodyPair][step]());
      }
      footerEl = h('div', { class: 'modal-footer' });
      dialog.append(header, bodyWrap, footerEl);
      renderFooter();
      focusAfterRender(focusId);
    }

    // ── Actions ──────────────────────────────────────────────────────────

    function go(to) {
      if (busy) return;
      step = to;
      render();
    }

    async function onRecheck() {
      await runCheck();
      render();
    }

    async function onWrite() {
      if (busy) return;
      busy = true;
      sideError = '';
      applyError = '';
      render();
      try {
        const result = await invoke('cockpit_wizard_apply', { rotate, actions });
        reports = result.channels ?? [];
        doneState = result.state ?? null;
        if (result.error) sideError = deckErrorText(result.error);
      } catch (e) {
        logError(e, 'cockpit-wizard:apply');
        if (String(e) === 'game_running') {
          busy = false;
          showNotification(t('cockpit:wizard.write.backToCheck'), 'error');
          reports = null;
          await runCheck();
          step = 0;
          render();
          return;
        }
        reports = null;
        applyError = deckErrorText(e);
      }
      busy = false;
      render();
    }

    render();
    runCheck().then(render);
  });
}
