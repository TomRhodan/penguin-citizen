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
 * "Hilfe & Diagnose": everything for when something does not work.
 *
 * Sections: system check (with one-click fixes), shader cache, repair of
 * the Wine environment, display diagnostics, further help. Collected here
 * from the former dashboard, the setup wizard and the About page.
 * Router params: { section?: 'system'|'shader'|'repair'|'display' }.
 *
 * @module pages/help
 */

import { invoke } from '@tauri-apps/api/core';
import { confirm, showNotification } from '../utils/dialogs.js';
import { escapeHtml, escapeAttr } from '../utils.js';
import { busyErrorText, nameList } from '../utils/install-path.js';
import { t } from '../i18n.js';
import { go } from '../utils/nav.js';
import { resetWizard } from './installation.js';
import { checkDetailText, fixMessageText } from '../utils/system-check.js';

/** @type {HTMLElement|null} */
let root = null;
let config = null;

const SECTIONS = ['system', 'shader', 'repair', 'display', 'more'];

function fmtBytes(bytes) {
  if (!bytes) return '—';
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
  return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
}

function pin(kind, text) {
  return `<span class="pin pin-${kind}">${escapeHtml(text)}</span>`;
}

export async function renderHelp(container, params = {}) {
  root = container;
  container.innerHTML = `
    <header class="page-header">
      <h1>${escapeHtml(t('help:title'))}</h1>
      <p class="page-subtitle">${escapeHtml(t('help:subtitle'))}</p>
    </header>
    <div class="opt-layout">
      <nav class="opt-index" aria-label="${escapeHtml(t('help:indexLabel'))}">
        <span class="label-caps">${escapeHtml(t('play:options.indexTitle'))}</span>
        ${SECTIONS.map((s) => `<a href="#help-${s}">${escapeHtml(t(`help:${s}.title`))}</a>`).join('')}
      </nav>
      <div class="opt-main">
        ${SECTIONS.map((s) => `
          <section class="opt-section" id="help-${s}" aria-labelledby="help-${s}-h">
            <h2 class="section-title" id="help-${s}-h">${escapeHtml(t(`help:${s}.title`))}</h2>
            <p class="opt-section-intro">${escapeHtml(t(`help:${s}.intro`))}</p>
            <div id="help-${s}-body"></div>
          </section>`).join('')}
      </div>
    </div>`;

  container.querySelectorAll('.opt-index a').forEach((a) => a.addEventListener('click', (e) => {
    e.preventDefault();
    container.querySelector(a.getAttribute('href'))?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }));

  try {
    config = await invoke('load_config');
  } catch { config = null; }
  if (!root) return;

  renderSystem();
  loadShader();
  loadRepair();
  loadDisplay();
  renderMore();

  if (params.section && SECTIONS.includes(params.section)) {
    requestAnimationFrame(() => container.querySelector(`#help-${params.section}`)?.scrollIntoView({ block: 'start' }));
  }
}

export function cleanupHelp() {
  root = null;
}

const body = (id) => root?.querySelector(`#help-${id}-body`);

// ── System check ─────────────────────────────────────────────

const CHECK_IDS = ['memory', 'avx', 'mapcount', 'filelimit', 'vulkan', 'joystick', 'diskspace'];
const FIX_COMMANDS = { mapcount: 'fix_mapcount', filelimit: 'fix_filelimit', joystick: 'fix_joystick_rules' };

function renderSystem(result = null, running = false) {
  const el = body('system');
  if (!el) return;
  const byId = Object.fromEntries((result?.checks || []).map((c) => [c.id, c]));
  const rows = CHECK_IDS.map((id) => {
    const c = byId[id];
    let state = pin('idle', t('help:system.notRun'));
    if (running) state = pin('busy', t('play:ready.checking'));
    else if (c) {
      const kind = c.status === 'pass' ? 'ok' : c.status === 'warn' ? 'attention' : 'fault';
      const word = t(`help:system.status.${c.status === 'pass' ? 'pass' : c.status === 'warn' ? 'warn' : 'fail'}`);
      const detail = checkDetailText(c);
      state = `${pin(kind, word)}<span class="spec-detail" title="${escapeAttr(detail)}">${escapeHtml(detail)}</span>`;
    }
    const fix = c && c.fixable && c.status !== 'pass' && FIX_COMMANDS[id]
      ? `<button class="btn btn-secondary btn-sm" data-fix="${id}">${escapeHtml(t('installation:button.fix'))}</button>` : '';
    return `
      <div class="spec-row">
        <span class="spec-label" title="${escapeAttr(t(`installation:check.${id}.tooltip`))}">${escapeHtml(t(`installation:check.${id}.name`))}</span>
        <span class="spec-value">${state}</span>
        <span class="spec-action">${fix}</span>
      </div>`;
  }).join('');

  let summary = '';
  if (result && !running) {
    const fails = result.checks.filter((c) => c.status === 'fail').length;
    summary = result.all_passed && !result.has_warnings
      ? `<div class="note"><span class="pin pin-ok"></span>${escapeHtml(t('help:system.summaryOk'))}</div>`
      : result.all_passed
        ? `<div class="note note-attention"><span class="pin pin-attention"></span>${escapeHtml(t('help:system.summaryWarn'))}</div>`
        : `<div class="note note-fault"><span class="pin pin-fault"></span>${escapeHtml(t('help:system.summaryFail', { count: fails }))}</div>`;
  }

  el.innerHTML = `
    <div class="spec">${rows}</div>
    <div class="help-actions">
      <button class="btn btn-primary" id="help-run-check" ${running ? 'disabled' : ''}>${escapeHtml(t(result ? 'help:system.rerun' : 'help:system.run'))}</button>
    </div>
    ${summary}`;

  el.querySelector('#help-run-check')?.addEventListener('click', runSystemCheck);
  el.querySelectorAll('[data-fix]').forEach((b) => b.addEventListener('click', () => applyFix(b.dataset.fix, b, result)));
}

async function runSystemCheck() {
  renderSystem(null, true);
  try {
    const result = await invoke('run_system_check', { installPath: config?.install_path || '' });
    if (root) renderSystem(result);
  } catch (err) {
    if (root) renderSystem({ all_passed: false, has_warnings: false, checks: [] });
    showNotification(t('help:system.failed', { error: String(err) }), 'error');
  }
}

async function applyFix(id, btn) {
  const ok = await confirm(t(`installation:fix.${id}.desc`), { title: t('installation:fix.confirmTitle'), kind: 'warning' });
  if (!ok) return;
  btn.disabled = true;
  btn.textContent = t('installation:status.fixing');
  try {
    const res = await invoke(FIX_COMMANDS[id]);
    if (res?.success) {
      showNotification(t('installation:status.fixed'), 'success');
      runSystemCheck();
    } else {
      showNotification(fixMessageText(res) || t('installation:status.failed'), 'error');
      btn.disabled = false;
      btn.textContent = t('installation:button.retryFix');
    }
  } catch (err) {
    showNotification(String(err), 'error');
    btn.disabled = false;
    btn.textContent = t('installation:button.retryFix');
  }
}

// ── Shader cache ─────────────────────────────────────────────

async function loadShader() {
  const el = body('shader');
  if (!el) return;
  if (!config?.install_path) {
    el.innerHTML = `<p class="side-empty">${escapeHtml(t('help:needsInstall'))}</p>`;
    return;
  }
  el.innerHTML = `<p class="side-empty">${escapeHtml(t('common:status.loading'))}</p>`;
  let infos = [];
  try {
    infos = await invoke('get_shader_cache_info', { installPath: config.install_path }) || [];
  } catch (err) {
    if (root) el.innerHTML = `<div class="note note-fault"><span class="pin pin-fault"></span>${escapeHtml(String(err))}</div>`;
    return;
  }
  if (!root) return;
  if (!infos.length) {
    el.innerHTML = `<p class="side-empty">${escapeHtml(t('help:shader.none'))}</p>`;
    return;
  }

  let total = 0;
  const rows = infos.map((info) => {
    const sc = info.sc_cache_size_bytes || 0;
    const dxvk = info.dxvk_cache_size_bytes || 0;
    total += sc + dxvk;
    let state = pin('ok', t('help:shader.ok'));
    if (info.recommendation === 'stale') state = pin('attention', t('help:shader.stale'));
    else if (info.recommendation === 'missing') state = pin('idle', t('help:shader.missing'));
    else if (info.recommendation === 'large') state = pin('attention', t('help:shader.large'));
    const v = escapeAttr(info.sc_version);
    const actions = [];
    if (info.sc_cache_path && sc > 0) actions.push(`<button class="btn btn-ghost btn-sm" data-del="${v}" data-type="sc">${escapeHtml(t('help:shader.deleteGame'))}</button>`);
    if (info.dxvk_cache_path && dxvk > 0) actions.push(`<button class="btn btn-ghost btn-sm" data-del="${v}" data-type="dxvk">${escapeHtml(t('help:shader.deleteDxvk'))}</button>`);
    return `
      <div class="spec-row">
        <span class="spec-label">${escapeHtml(info.sc_version)}</span>
        <span class="spec-value">${state}<span class="spec-detail mono">${escapeHtml(t('help:shader.sizes', { game: fmtBytes(sc), dxvk: fmtBytes(dxvk) }))}</span></span>
        <span class="spec-action help-row-actions">${actions.join('')}</span>
      </div>`;
  }).join('');

  el.innerHTML = `
    <div class="spec">${rows}</div>
    <div class="help-actions">
      <span class="help-total">${escapeHtml(t('help:shader.total', { size: fmtBytes(total) }))}</span>
      ${total > 0 ? `<button class="btn btn-secondary btn-sm" id="help-shader-all">${escapeHtml(t('help:shader.deleteAllCaches'))}</button>` : ''}
    </div>
    <p class="field-hint">${escapeHtml(t('help:shader.hint'))}</p>`;

  el.querySelectorAll('[data-del]').forEach((b) => b.addEventListener('click', () => deleteShader(b.dataset.del, b.dataset.type, b)));
  el.querySelector('#help-shader-all')?.addEventListener('click', (e) => deleteShader('all', 'all', e.currentTarget));
}

async function deleteShader(version, cacheType, btn) {
  const message = version === 'all'
    ? t('help:shader.confirmDeleteAll')
    : t('help:shader.confirmDelete', { version, type: cacheType === 'sc' ? t('help:shader.typeGame') : 'DXVK' });
  const ok = await confirm(message, { title: t('help:shader.confirmTitle'), kind: 'warning', okLabel: t('common:action.delete') });
  if (!ok) return;
  btn.disabled = true;
  try {
    const res = await invoke('delete_shader_cache', { installPath: config.install_path, scVersion: version, cacheType });
    const freed = fmtBytes(res?.freed_bytes || 0);
    showNotification(res?.failed_paths?.length
      ? t('help:shader.partialDelete', { freed })
      : t('help:shader.deleted', { freed }), res?.failed_paths?.length ? 'warning' : 'success');
    loadShader();
  } catch (err) {
    showNotification(t('help:shader.deleteFailed', { error: String(err) }), 'error');
    btn.disabled = false;
  }
}

// ── Repair ───────────────────────────────────────────────────

/** Translates the coded errors of repair.rs; any other error is shown as it is. */
function repairErrorText(err) {
  const text = String(err);
  const checks = /^system_check: (.+)$/.exec(text);
  if (checks) {
    const names = checks[1].split(',').map((id) => t(`installation:check.${id}.name`)).join(', ');
    return t('help:repair.error.systemCheck', { checks: names });
  }
  if (text.startsWith('target_in_use')) return t('help:repair.error.targetInUse');
  if (text.startsWith('contains_game')) return t('help:repair.error.containsGame');
  return busyErrorText(err);
}

async function loadRepair() {
  const el = body('repair');
  if (!el) return;
  if (!config?.install_path) {
    el.innerHTML = `<p class="side-empty">${escapeHtml(t('help:needsInstall'))}</p>`;
    return;
  }
  let backup = null;
  try {
    backup = await invoke('check_repair_backup', { installPath: config.install_path });
  } catch { backup = null; }
  if (!root) return;

  const backupHtml = backup ? `
    <div class="note note-attention help-backup">
      <span class="pin pin-attention"></span>
      <span>${escapeHtml(t(backup.has_game_data ? 'help:repair.gameInCopyBanner' : 'help:repair.oldCopyBanner', { path: backup.path, size: fmtBytes(backup.size_bytes) }))}</span>
      ${backup.has_game_data ? `<button class="btn btn-primary btn-sm" id="help-restore-game">${escapeHtml(t('help:repair.restoreGame'))}</button>` : ''}
      <button class="btn btn-secondary btn-sm" id="help-del-backup">${escapeHtml(t(backup.has_game_data ? 'help:repair.deleteWithGame' : 'help:repair.deleteOldCopy'))}</button>
    </div>` : '';

  el.innerHTML = `
    <ul class="help-list">
      <li>${escapeHtml(t('help:repair.point1'))}</li>
      <li>${escapeHtml(t('help:repair.point2'))}</li>
      <li>${escapeHtml(t('help:repair.point3'))}</li>
    </ul>
    <div class="help-actions">
      <button class="btn btn-danger" id="help-repair">${escapeHtml(t('help:repair.action'))}</button>
      <button class="btn btn-ghost" id="help-open-folder">${escapeHtml(t('help:repair.openFolder'))}</button>
    </div>
    ${backupHtml}`;

  el.querySelector('#help-open-folder')?.addEventListener('click', () => {
    invoke('open_browser', { url: config.install_path }).catch((err) => showNotification(String(err), 'error'));
  });
  el.querySelector('#help-repair')?.addEventListener('click', async (e) => {
    const btn = e.currentTarget;
    const ok = await confirm(t('help:repair.confirmMessage'), {
      title: t('help:repair.action'), kind: 'warning', okLabel: t('help:repair.confirmOk'),
    });
    if (!ok) return;
    btn.disabled = true;
    try {
      await invoke('repair_installation');
      resetWizard();
      go('installation');
    } catch (err) {
      btn.disabled = false;
      showNotification(t('help:repair.failed', { error: repairErrorText(err) }), 'error');
    }
  });
  el.querySelector('#help-restore-game')?.addEventListener('click', async (e) => {
    const btn = e.currentTarget;
    btn.disabled = true;
    try {
      const replaced = await invoke('restore_sc_data', { backupPath: backup.path, installPath: config.install_path });
      showNotification(t('help:repair.gameRestored'), 'success');
      if (replaced) {
        const open = await confirm(t('help:repair.replacedKept', { path: replaced }), {
          title: t('help:repair.restoreGame'), kind: 'info',
          okLabel: t('help:repair.openReplaced'), cancelLabel: t('common:action.close'),
        });
        if (open) invoke('open_browser', { url: replaced }).catch((err) => showNotification(String(err), 'error'));
      }
      loadRepair();
    } catch (err) {
      btn.disabled = false;
      showNotification(repairErrorText(err), 'error');
    }
  });
  el.querySelector('#help-del-backup')?.addEventListener('click', async (e) => {
    const btn = e.currentTarget;
    let message = t(backup.has_game_data ? 'help:repair.deleteWithGameConfirm' : 'help:repair.deleteConfirm');
    if (backup.other_programs?.length) {
      message += `\n\n${t('help:repair.otherPrograms', { names: nameList(backup.other_programs) })}`;
    }
    const ok = await confirm(message, {
      title: t(backup.has_game_data ? 'help:repair.deleteWithGame' : 'help:repair.deleteOldCopy'), kind: 'danger', okLabel: t('common:action.delete'),
    });
    if (!ok) return;
    btn.disabled = true;
    try {
      const kept = await invoke('delete_repair_backup', {
        backupPath: backup.path, installPath: config.install_path, includeGame: !!backup.has_game_data,
      });
      if (kept?.length) {
        showNotification(t('help:repair.otherFilesKept', { path: backup.path, names: nameList(kept) }), 'info');
      }
      loadRepair();
    } catch (err) {
      btn.disabled = false;
      showNotification(repairErrorText(err), 'error');
    }
  });
}

// ── Display diagnostics (WebKit workaround) ──────────────────

async function loadDisplay() {
  const el = body('display');
  if (!el) return;
  let w = null;
  try {
    w = await invoke('get_webkit_workaround_status');
  } catch { w = null; }
  if (!root) return;
  if (!w) {
    el.innerHTML = `<div class="spec"><div class="spec-row"><span class="spec-label">${escapeHtml(t('about:webkit.label'))}</span><span class="spec-value">${pin('idle', t('about:webkit.unavailable'))}</span><span></span></div></div>`;
    return;
  }
  const row = (label, value) => `<div class="spec-row"><span class="spec-label">${escapeHtml(label)}</span><span class="spec-value">${value}</span><span></span></div>`;
  el.innerHTML = `<div class="spec">
    ${row(t('about:webkit.gpuVendor'), `<span class="mono">${escapeHtml(w.gpu_vendor || '—')}</span>`)}
    ${row(t('about:webkit.wayland'), escapeHtml(w.wayland ? t('about:webkit.yes') : t('about:webkit.no')))}
    ${row(t('about:webkit.label'), w.applied ? pin('ok', t('about:webkit.applied')) : pin('idle', t('about:webkit.notApplied')))}
    ${row(t('about:webkit.reasonLabel'), `<span class="spec-detail">${escapeHtml(t(`about:webkit.reason.${w.reason}`, { defaultValue: w.reason || '—' }))}</span>`)}
  </div>`;
}

// ── More help ────────────────────────────────────────────────

function renderMore() {
  const el = body('more');
  if (!el) return;
  const links = [
    { url: 'https://wiki.starcitizen-lug.org/', label: t('help:more.wiki'), detail: t('help:more.wikiDetail') },
    { url: 'https://github.com/TomRhodan/penguin-citizen/issues', label: t('help:more.issues'), detail: t('help:more.issuesDetail') },
  ];
  el.innerHTML = `<div class="spec">${links.map((l) => `
    <div class="spec-row">
      <span class="spec-label">${escapeHtml(l.label)}</span>
      <span class="spec-value"><span class="spec-detail">${escapeHtml(l.detail)}</span></span>
      <span class="spec-action"><button class="link-go" data-url="${escapeAttr(l.url)}">${escapeHtml(t('help:more.open'))}</button></span>
    </div>`).join('')}</div>
    <p class="field-hint">${escapeHtml(t('help:more.logs'))}</p>`;
  el.querySelectorAll('[data-url]').forEach((b) => b.addEventListener('click', () => {
    invoke('open_browser', { url: b.dataset.url }).catch((err) => showNotification(String(err), 'error'));
  }));
}
