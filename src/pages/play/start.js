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
 * "Start" tab: pick a start profile, press start, see what is ready.
 *
 * Left column: profile, the one brass button, the readiness sheet (every
 * row links to where its problem gets fixed), "Beim Spielen" (cockpit) and
 * the start log. Right column: news, servers, community (news.js).
 *
 * @module pages/play/start
 */

import { escapeHtml } from '../../utils.js';
import { t } from '../../i18n.js';
import { renderCockpitCard } from './cockpit-card.js';
import { showProfileWizard } from '../profile-wizard.js';
import { bindGoLinks, go } from '../../utils/nav.js';
import { S, getActiveProfile, isDirty, switchProfile, requestRender } from './state.js';
import { launch, stop, loadAndCheck } from './launch-control.js';
import { renderNewsColumn, renderServers, serverPin, serverStateLabel } from './news.js';

/** @type {HTMLElement|null} */
let root = null;
let cleanupCockpit = null;
let cleanupNews = null;

/** True when the active profile has a runner that is installed. */
function profileUsable() {
  const p = getActiveProfile();
  const runner = S.config?.launch_working_state?.runner_name;
  return !!(p && runner && S.runners.includes(runner));
}

// ── Readiness rows ───────────────────────────────────────────

function row(label, value, action = '') {
  return `
    <div class="spec-row">
      <span class="spec-label">${escapeHtml(label)}</span>
      <span class="spec-value">${value}</span>
      <span class="spec-action">${action}</span>
    </div>`;
}

function pin(kind, text) {
  return `<span class="pin pin-${kind}">${escapeHtml(text)}</span>`;
}

function goLink(text, page, { tab, section } = {}) {
  return `<button type="button" class="link-go" data-go="${page}"${tab ? ` data-go-tab="${tab}"` : ''}${section ? ` data-go-section="${section}"` : ''}>${escapeHtml(text)}</button>`;
}

function detail(text, mono = false) {
  return text ? `<span class="spec-detail${mono ? ' mono' : ''}" title="${escapeHtml(text)}">${escapeHtml(text)}</span>` : '';
}

function readinessHtml() {
  const rows = [];
  const installed = !!S.installStatus?.installed;
  const checking = S.status === 'checking' && !S.installStatus;

  // Game
  if (checking) {
    rows.push(row(t('play:ready.game'), pin('busy', t('play:ready.checking'))));
  } else if (installed) {
    rows.push(row(t('play:ready.game'),
      pin('ok', S.primaryVersion ? t('play:ready.gameInstalledVersion', { version: S.primaryVersion }) : t('play:ready.gameInstalled'))
      + detail(S.config?.install_path, true)));
  } else {
    rows.push(row(t('play:ready.game'), pin('fault', t('play:ready.gameMissing')), goLink(t('play:ready.fixInstall'), 'installation')));
  }

  // Runner
  const runner = S.config?.launch_working_state?.runner_name || '';
  if (!runner) {
    rows.push(row(t('play:ready.runner'), pin('fault', t('play:ready.runnerNone')), goLink(t('play:ready.fixRunnerChoose'), 'play', { tab: 'options', section: 'runner' })));
  } else if (!S.runners.includes(runner)) {
    rows.push(row(t('play:ready.runner'), pin('fault', t('play:ready.runnerMissing')) + detail(runner, true), goLink(t('play:ready.fixRunnerInstall'), 'wine')));
  } else {
    rows.push(row(t('play:ready.runner'), pin('ok', runner), goLink(t('play:ready.change'), 'play', { tab: 'options', section: 'runner' })));
  }

  if (installed) {
    // Translation
    if (S.loc?.installed) {
      const lang = S.loc.language_name || S.loc.language_code || '';
      rows.push(S.locUpdate?.update_available
        ? row(t('play:ready.translation'), pin('attention', t('play:ready.translationUpdate', { lang })), goLink(t('play:ready.fixTranslation'), 'versions', { tab: 'language' }))
        : row(t('play:ready.translation'), pin('ok', lang), goLink(t('play:ready.change'), 'versions', { tab: 'language' })));
    } else {
      rows.push(row(t('play:ready.translation'), pin('idle', t('play:ready.translationNone')), goLink(t('play:ready.fixTranslationAdd'), 'versions', { tab: 'language' })));
    }

    // Shader cache
    if (S.shaderMissing === true) {
      rows.push(row(t('play:ready.shader'), pin('attention', t('play:ready.shaderMissing')) + detail(t('play:ready.shaderMissingDetail')), goLink(t('play:ready.more'), 'help', { section: 'shader' })));
    } else if (S.shaderMissing === false) {
      rows.push(row(t('play:ready.shader'), pin('ok', t('play:ready.shaderOk')), goLink(t('play:ready.manage'), 'help', { section: 'shader' })));
    } else {
      rows.push(row(t('play:ready.shader'), pin('idle', t('play:ready.unknown'))));
    }
  }

  // Servers (summary of the worst component)
  if (S.servers === null) {
    rows.push(row(t('play:ready.servers'), pin('busy', t('play:ready.checking'))));
  } else if (S.serversError || !S.servers.length) {
    rows.push(row(t('play:ready.servers'), pin('idle', t('play:ready.unknown'))));
  } else {
    const order = ['major_outage', 'degraded', 'maintenance', 'unknown', 'operational'];
    const worst = order.find((s) => S.servers.some((c) => c.status === s)) || 'unknown';
    const affected = S.servers.filter((c) => c.status === worst && worst !== 'operational').map((c) => c.name).join(', ');
    rows.push(row(t('play:ready.servers'), pin(serverPin(worst).replace('pin-', ''), worst === 'operational' ? t('play:ready.serversOk') : serverStateLabel(worst)) + detail(affected)));
  }

  return `<div class="spec">${rows.join('')}</div>`;
}

// ── Start block ──────────────────────────────────────────────

function profileSelectHtml() {
  const profiles = S.config?.launch_profiles || [];
  if (!profiles.length) return '';
  const activeId = S.config.active_launch_profile_id || '';
  const busy = S.status === 'launching' || S.status === 'running';
  return `
    <div class="start-profile">
      <label class="label-caps" for="start-profile-select">${escapeHtml(t('play:start.profile'))}</label>
      <div class="start-profile-line">
        <select id="start-profile-select" class="input" ${busy ? 'disabled' : ''}>
          ${profiles.map((p) => `<option value="${escapeHtml(p.id)}" ${p.id === activeId ? 'selected' : ''}>${escapeHtml(p.name)}</option>`).join('')}
        </select>
        ${goLink(t('play:start.editOptions'), 'play', { tab: 'options' })}
      </div>
      ${isDirty() ? `<p class="start-dirty"><span class="pin pin-attention">${escapeHtml(t('play:start.dirty'))}</span> ${escapeHtml(t('play:start.dirtyHint'))}</p>` : ''}
    </div>`;
}

function startButtonHtml() {
  const s = S.status;
  if (s === 'running') {
    return `
      <button class="btn btn-secondary btn-lg start-btn" id="start-stop">${escapeHtml(t('play:start.stop'))}</button>
      <p class="start-status"><span class="pin pin-ok">${escapeHtml(t('play:start.running'))}</span></p>`;
  }
  if (s === 'launching') {
    return `
      <button class="btn btn-primary btn-lg start-btn" disabled aria-busy="true">${escapeHtml(t('play:start.starting'))}</button>
      <p class="start-status"><span class="pin pin-busy pin-attention">${escapeHtml(t('play:start.startingHint'))}</span></p>`;
  }
  if (s === 'checking') {
    return `<button class="btn btn-primary btn-lg start-btn" disabled aria-busy="true">${escapeHtml(t('play:start.checking'))}</button>`;
  }
  if (s === 'not_installed') {
    return `
      <button class="btn btn-primary btn-lg start-btn" data-go="installation">${escapeHtml(t('play:start.toSetup'))}</button>
      <p class="start-status">${escapeHtml(S.installStatus?.message || t('play:ready.gameMissing'))}</p>`;
  }
  if (s === 'error') {
    return `
      <button class="btn btn-primary btn-lg start-btn" id="start-retry">${escapeHtml(t('common:action.retry'))}</button>
      <div class="note note-fault start-error"><span class="pin pin-fault"></span><span>${escapeHtml(S.installStatus?.message || t('launch:error.generic'))}</span></div>`;
  }
  if (!profileUsable()) {
    return `
      <button class="btn btn-primary btn-lg start-btn" id="start-wizard">${escapeHtml(t('play:start.setupProfile'))}</button>
      <p class="start-status">${escapeHtml(t('play:start.setupProfileHint'))}</p>`;
  }
  return `<button class="btn btn-primary btn-lg start-btn" id="start-launch">${escapeHtml(t('play:start.launch'))}</button>`;
}

function logHtml() {
  const open = S.status === 'launching' || S.status === 'error';
  return `
    <details class="start-log" ${open ? 'open' : ''}>
      <summary class="label-caps">${escapeHtml(t('play:start.log'))}</summary>
      <pre class="log-output" id="play-log-output"><code data-placeholder="${S.log.length ? '0' : '1'}"></code></pre>
    </details>`;
}

// ── Render ───────────────────────────────────────────────────

/**
 * First render: lays out both columns and mounts the long-lived parts
 * (cockpit card, news column) once. Later calls only repaint the start
 * block and readiness sheet, so the cockpit card keeps its listeners.
 */
export function renderStart(container) {
  root = container;
  container.innerHTML = `
    <div class="start-grid">
      <div class="start-main">
        <section class="start-block" id="start-block" aria-label="${escapeHtml(t('play:start.title'))}"></section>
        <section class="start-section" aria-labelledby="ready-h">
          <h2 class="section-title" id="ready-h">${escapeHtml(t('play:ready.title'))}</h2>
          <div id="start-ready"></div>
        </section>
        <section class="start-section" aria-labelledby="ingame-h">
          <h2 class="section-title" id="ingame-h">${escapeHtml(t('play:start.duringPlay'))}</h2>
          <div id="start-cockpit"></div>
        </section>
        <div id="start-log-wrap"></div>
      </div>
      <aside class="start-side" id="start-side" aria-label="${escapeHtml(t('play:news.asideLabel'))}"></aside>
    </div>`;

  cleanupCockpit = renderCockpitCard(container.querySelector('#start-cockpit'));
  cleanupNews = renderNewsColumn(container.querySelector('#start-side'));
  container.querySelector('#start-log-wrap').innerHTML = logHtml();
  const code = container.querySelector('#play-log-output code');
  if (code) code.textContent = S.log.length ? S.log.join('\n') : t('play:start.logEmpty');
  updateStart();
}

/** Repaints the parts that depend on S (start block, readiness, log state). */
export function updateStart() {
  if (!root) return;
  const block = root.querySelector('#start-block');
  if (block) {
    // Rebuilding the block would drop keyboard focus to <body> (e.g. right
    // after pressing "Star Citizen starten"). Put it back on the same control,
    // or on the block's main button when that control was replaced.
    const active = document.activeElement;
    const hadFocus = active && block.contains(active);
    const focusId = hadFocus ? active.id : '';
    block.innerHTML = `${profileSelectHtml()}<div class="start-action">${startButtonHtml()}</div>`;
    bindStartBlock(block);
    if (hadFocus) {
      const target = (focusId && block.querySelector('#' + CSS.escape(focusId)))
        || block.querySelector('.start-action button:not([disabled]), .start-action a');
      target?.focus({ preventScroll: true });
    }
  }
  const ready = root.querySelector('#start-ready');
  if (ready) {
    ready.innerHTML = readinessHtml();
    bindGoLinks(ready);
  }
  const details = root.querySelector('.start-log');
  if (details && (S.status === 'launching' || S.status === 'error')) details.open = true;
  renderServers();
}

function bindStartBlock(block) {
  bindGoLinks(block);
  block.querySelector('#start-launch')?.addEventListener('click', () => launch());
  block.querySelector('#start-stop')?.addEventListener('click', () => stop());
  block.querySelector('#start-retry')?.addEventListener('click', () => loadAndCheck());
  block.querySelector('#start-wizard')?.addEventListener('click', () => {
    showProfileWizard({
      onComplete: (_profile, action) => {
        if (action === 'customize') { go('play', { tab: 'options' }); return; }
        loadAndCheck();
      },
    });
  });
  const sel = block.querySelector('#start-profile-select');
  sel?.addEventListener('change', async () => {
    const ok = await switchProfile(sel.value);
    if (!ok) sel.value = S.config?.active_launch_profile_id || '';
    requestRender();
  });
}

export function cleanupStart() {
  if (cleanupCockpit) { cleanupCockpit(); cleanupCockpit = null; }
  if (cleanupNews) { cleanupNews(); cleanupNews = null; }
  root = null;
}
