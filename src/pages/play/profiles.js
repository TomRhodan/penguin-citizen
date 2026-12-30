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
 * "Startprofile" tab: the list of named start profiles.
 *
 * A start profile is a saved set of start options plus a runner. One is in
 * use; the Start tab starts with it. Every action here takes effect at once.
 *
 * @module pages/play/profiles
 */

import { invoke } from '@tauri-apps/api/core';
import { confirm as dialogConfirm, prompt as dialogPrompt, showNotification } from '../../utils/dialogs.js';
import { escapeHtml, runnerOptionLabel } from '../../utils.js';
import { t } from '../../i18n.js';
import { showProfileWizard } from '../profile-wizard.js';
import { formatDay } from '../../utils/format.js';
import { go } from '../../utils/nav.js';
import { S, isDirty, switchProfile, reloadConfig, loadRunners } from './state.js';

/** @type {HTMLElement|null} */
let root = null;

function fmtDate(iso) {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 10);
  return formatDay(d);
}

function rowHtml(p, activeId, only) {
  const active = p.id === activeId;
  const runner = p.body?.runner_name || '';
  const runnerOk = runner && S.runners.includes(runner);
  const busy = S.status === 'launching' || S.status === 'running';
  const delTitle = active ? t('play:profiles.cannotDeleteActive') : only ? t('play:profiles.cannotDeleteLast') : '';
  return `
    <li class="prof-row${active ? ' is-active' : ''}" data-id="${escapeHtml(p.id)}">
      <div class="prof-main">
        <div class="prof-name">
          <span>${escapeHtml(p.name)}</span>
          ${active ? `<span class="badge badge-accent">${escapeHtml(t('play:profiles.inUse'))}</span>` : ''}
          ${active && isDirty() ? `<span class="pin pin-attention">${escapeHtml(t('play:start.dirty'))}</span>` : ''}
        </div>
        ${p.description ? `<p class="prof-desc">${escapeHtml(p.description)}</p>` : ''}
        <dl class="prof-meta">
          <div><dt>${escapeHtml(t('play:profiles.runner'))}</dt>
            <dd class="mono">${runner ? escapeHtml(runner) : '—'}${runner && !runnerOk ? ` <span class="pin pin-fault">${escapeHtml(t('play:ready.runnerMissing'))}</span>` : ''}</dd></div>
          <div><dt>${escapeHtml(t('play:profiles.updated'))}</dt><dd>${escapeHtml(fmtDate(p.updated_at))}</dd></div>
        </dl>
      </div>
      <div class="prof-actions">
        ${active
    ? `<button class="btn btn-secondary btn-sm" data-action="edit">${escapeHtml(t('play:profiles.editOptions'))}</button>`
    : `<button class="btn btn-secondary btn-sm" data-action="use" ${busy ? 'disabled' : ''}>${escapeHtml(t('play:profiles.use'))}</button>`}
        <button class="btn btn-ghost btn-sm" data-action="rename">${escapeHtml(t('play:profiles.rename'))}</button>
        <button class="btn btn-ghost btn-sm" data-action="describe">${escapeHtml(t('play:profiles.describe'))}</button>
        <button class="btn btn-ghost btn-sm" data-action="duplicate">${escapeHtml(t('play:profiles.duplicate'))}</button>
        <button class="btn btn-ghost btn-sm prof-delete" data-action="delete" ${active || only ? 'disabled' : ''}
          ${delTitle ? `title="${escapeHtml(delTitle)}"` : ''}>${escapeHtml(t('play:profiles.delete'))}</button>
      </div>
    </li>`;
}

export async function renderProfiles(container) {
  root = container;
  if (!S.config) {
    container.innerHTML = `<p class="text-muted">${escapeHtml(t('common:status.loading'))}</p>`;
    return;
  }
  paint();
}

function paint() {
  if (!root || !S.config) return;
  const profiles = S.config.launch_profiles || [];
  const activeId = S.config.active_launch_profile_id || '';
  const fallback = S.config.fallback_runner || '';

  root.innerHTML = `
    <div class="prof-layout">
      <div class="prof-head">
        <p class="prof-lead">${escapeHtml(t('play:profiles.lead'))}</p>
        <div class="prof-head-actions">
          <button class="btn btn-secondary" id="prof-wizard">${escapeHtml(t('play:profiles.wizard'))}</button>
          <button class="btn btn-secondary" id="prof-create">${escapeHtml(t('play:profiles.createFromCurrent'))}</button>
        </div>
      </div>
      <ul class="prof-list">${profiles.map((p) => rowHtml(p, activeId, profiles.length === 1)).join('')}</ul>

      <section class="prof-fallback" aria-labelledby="prof-fallback-h">
        <h2 class="section-title" id="prof-fallback-h">${escapeHtml(t('play:profiles.fallbackTitle'))}</h2>
        <p class="opt-section-intro">${escapeHtml(t('play:profiles.fallbackHint'))}</p>
        <div class="opt-inline">
          <select class="input" id="prof-fallback" aria-label="${escapeHtml(t('play:profiles.fallbackTitle'))}">
            <option value="">${escapeHtml(t('play:profiles.fallbackNone'))}</option>
            ${S.runners.map((n) => `<option value="${escapeHtml(n)}" ${n === fallback ? 'selected' : ''}>${escapeHtml(runnerOptionLabel(n, S.runnerOrigins))}</option>`).join('')}
          </select>
          <span class="saved-flash" id="prof-fallback-saved" role="status">${escapeHtml(t('common:status.saved'))}</span>
        </div>
        ${fallback && !S.runners.includes(fallback) ? `<div class="note note-attention"><span class="pin pin-attention"></span>${escapeHtml(t('play:profiles.fallbackMissing', { name: fallback }))}</div>` : ''}
      </section>
    </div>`;

  root.querySelector('#prof-create')?.addEventListener('click', onCreate);
  root.querySelector('#prof-wizard')?.addEventListener('click', () => {
    showProfileWizard({
      onComplete: (_p, action) => {
        if (action === 'customize') go('play', { tab: 'options' });
        else refresh();
      },
    });
  });
  root.querySelectorAll('.prof-row').forEach((rowEl) => {
    rowEl.querySelectorAll('[data-action]').forEach((btn) => {
      btn.addEventListener('click', () => onAction(rowEl.dataset.id, btn.dataset.action));
    });
  });
  root.querySelector('#prof-fallback')?.addEventListener('change', async (e) => {
    try {
      await invoke('set_fallback_runner', { runnerName: e.target.value || null });
      await reloadConfig();
      const flash = root?.querySelector('#prof-fallback-saved');
      if (flash) {
        flash.classList.add('show');
        setTimeout(() => flash.classList.remove('show'), 1600);
      }
    } catch (err) {
      showNotification(t('play:profiles.errorFallback', { error: String(err) }), 'error');
    }
  });
}

async function refresh() {
  await reloadConfig();
  await loadRunners();
  paint();
}

async function run(cmd, args, errKey) {
  try {
    await invoke(cmd, args);
    return true;
  } catch (e) {
    showNotification(t(errKey, { error: String(e) }), 'error');
    return false;
  }
}

async function onCreate() {
  const name = await dialogPrompt(t('play:profiles.createMessage'), {
    title: t('play:profiles.createTitle'),
    okLabel: t('play:profiles.createOk'),
    placeholder: t('play:profiles.createPlaceholder'),
  });
  if (name === null || !name.trim()) return;
  if (await run('create_launch_profile', { name: name.trim() }, 'play:profiles.errorCreate')) await refresh();
}

async function onAction(id, action) {
  const p = (S.config?.launch_profiles || []).find((x) => x.id === id);
  if (!p) return;
  if (action === 'use') {
    if (await switchProfile(p.id)) paint();
    return;
  }
  if (action === 'edit') {
    go('play', { tab: 'options' });
    return;
  }
  if (action === 'rename') {
    const next = await dialogPrompt(t('play:profiles.renameMessage'), {
      title: t('play:profiles.renameTitle'), defaultValue: p.name, okLabel: t('play:profiles.rename'),
    });
    if (next === null || !next.trim() || next.trim() === p.name) return;
    if (await run('rename_launch_profile', { id: p.id, newName: next.trim() }, 'play:profiles.errorRename')) await refresh();
    return;
  }
  if (action === 'describe') {
    const next = await dialogPrompt(t('play:profiles.describeMessage'), {
      title: t('play:profiles.describeTitle'), defaultValue: p.description || '', okLabel: t('common:action.save'),
    });
    if (next === null) return;
    if (await run('update_profile_description', { id: p.id, description: next.trim() || null }, 'play:profiles.errorDescribe')) await refresh();
    return;
  }
  if (action === 'duplicate') {
    const next = await dialogPrompt(t('play:profiles.duplicateMessage'), {
      title: t('play:profiles.duplicateTitle'),
      defaultValue: t('play:profiles.copyName', { name: p.name }),
      okLabel: t('play:profiles.duplicate'),
    });
    if (next === null || !next.trim()) return;
    if (await run('duplicate_launch_profile', { id: p.id, newName: next.trim() }, 'play:profiles.errorDuplicate')) await refresh();
    return;
  }
  if (action === 'delete') {
    const ok = await dialogConfirm(t('play:profiles.deleteMessage', { name: p.name }), {
      kind: 'danger', title: t('play:profiles.deleteTitle'), okLabel: t('play:profiles.delete'),
    });
    if (!ok) return;
    if (await run('delete_launch_profile', { id: p.id }, 'play:profiles.errorDelete')) await refresh();
  }
}

export function cleanupProfiles() {
  root = null;
}
