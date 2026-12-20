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
 * "Startoptionen" tab: edits the working state of the active start profile.
 *
 * Every change is written to the working state at once (so a start uses it),
 * but it belongs to the profile only after "Im Profil speichern". The save
 * bar shows that difference; nothing else on this page has a save button.
 *
 * @module pages/play/options
 */

import { invoke } from '@tauri-apps/api/core';
import { escapeHtml, runnerOptionLabel } from '../../utils.js';
import { t } from '../../i18n.js';
import {
  S, perf, getActiveProfile, isDirty, changeCount, saveSoon, saveNow, saveToProfile, discardChanges,
} from './state.js';
import { detectMonitors, hasFractionalScaling } from './monitors.js';
import { getSections, OPTION_CONFLICTS, VRAM_LIMIT_STEPS, BUILTIN_ENV_VARS } from './options-data.js';
import { bindGoLinks } from '../../utils/nav.js';

/** @type {HTMLElement|null} */
let root = null;

/** Game running or starting: options are read-only until it exits. */
function locked() {
  return S.status === 'launching' || S.status === 'running';
}

function dis(extra = false) {
  return locked() || extra ? 'disabled' : '';
}

function switchHtml({ key, id, checked, disabled, label }) {
  const attr = key ? `data-key="${escapeHtml(key)}"` : `id="${escapeHtml(id)}"`;
  return `
    <label class="switch opt-switch">
      <input type="checkbox" ${attr} ${checked ? 'checked' : ''} ${disabled ? 'disabled' : ''}
        aria-label="${escapeHtml(label)}" />
      <span class="switch-track"></span>
    </label>`;
}

/** One option row: name, what it does, switch. */
function optRow(o, p, { disabled = false, note = '' } = {}) {
  return `
    <div class="opt-row${disabled ? ' is-disabled' : ''}">
      <div class="opt-text">
        ${o.symptom ? `<div class="opt-symptom">${escapeHtml(o.symptom)}</div>` : ''}
        <div class="opt-label">${escapeHtml(o.label)}</div>
        <div class="opt-help">${escapeHtml(o.help)}</div>
        ${note ? `<div class="opt-note">${escapeHtml(note)}</div>` : ''}
      </div>
      ${switchHtml({ key: o.key, checked: !!p[o.key], disabled: locked() || disabled, label: o.label })}
    </div>`;
}

function conflictsHtml(sectionId, p) {
  return OPTION_CONFLICTS
    .filter((c) => c.section === sectionId && c.keys.every((k) => p[k]))
    .map((c) => `<div class="note note-attention opt-conflict"><span class="pin pin-attention"></span>${escapeHtml(t(c.message))}</div>`)
    .join('');
}

// ── Special blocks ───────────────────────────────────────────

function waylandBlock(p) {
  const fractional = hasFractionalScaling();
  const on = !fractional && !!p.wayland;
  let monitorField;
  if (!S.monitorsReady) {
    monitorField = `<span class="text-muted">${escapeHtml(t('play:options.monitorsLoading'))}</span>`;
  } else if (S.monitors.length > 0) {
    let pre = p.primary_monitor;
    if (!pre || !S.monitors.some((m) => m.name === pre)) {
      pre = (S.monitors.find((m) => m.primary) || S.monitors[0]).name;
    }
    monitorField = `
      <select class="input" id="opt-monitor-select" ${dis(!p.primary_monitor)}>
        ${S.monitors.map((m) => {
    const extra = [m.resolution, m.primary ? t('play:launch.monitor.primary') : ''].filter(Boolean).join(', ');
    return `<option value="${escapeHtml(m.name)}" ${pre === m.name ? 'selected' : ''}>${escapeHtml(m.name)}${extra ? ` (${escapeHtml(extra)})` : ''}</option>`;
  }).join('')}
      </select>`;
  } else {
    monitorField = `
      <input type="text" class="input mono" id="opt-monitor-input"
        value="${escapeHtml(p.primary_monitor || '')}"
        placeholder="${escapeHtml(t('play:launch.placeholder.monitorInput'))}" ${dis(!p.primary_monitor)} />
      <span class="field-hint">${escapeHtml(t('play:launch.label.monitorDetectionFailed'))}</span>`;
  }

  return `
    <div class="opt-block">
      <div class="opt-block-head">
        <span class="label-caps">${escapeHtml(t('play:launch.section.wayland'))}</span>
        <span class="badge badge-warn">${escapeHtml(t('play:launch.badge.experimental'))}</span>
      </div>
      <p class="opt-block-intro">${escapeHtml(t('play:launch.desc.waylandWarning'))}</p>
      ${fractional ? `<div class="note note-attention"><span class="pin pin-attention"></span>${escapeHtml(t('play:launch.tooltip.waylandFractional'))}</div>` : ''}
      ${optRow({ key: 'wayland', label: t('play:launch.label.enableWayland'), help: t('play:launch.tooltip.wayland') }, { wayland: on }, { disabled: fractional })}
      ${optRow({ key: 'x11_fallback', label: t('play:launch.label.x11Fallback'), help: t('play:launch.tooltip.x11Fallback') }, p, { disabled: fractional || !on })}
      <div class="opt-row">
        <div class="opt-text">
          <div class="opt-label">${escapeHtml(t('play:launch.label.waylandMonitor'))}</div>
          <div class="opt-help">${escapeHtml(t('play:launch.tooltip.waylandMonitor'))}</div>
          <div class="opt-inline">
            ${monitorField}
            <button class="btn btn-ghost btn-sm" id="opt-monitor-refresh" ${dis()}>${escapeHtml(t('play:launch.tooltip.monitorRefresh'))}</button>
          </div>
        </div>
        ${switchHtml({ id: 'opt-monitor-enabled', checked: !!p.primary_monitor, disabled: locked(), label: t('play:launch.label.waylandMonitor') })}
      </div>
    </div>`;
}

function gamescopeBlock(p) {
  const gs = p.gamescope || {};
  const off = !gs.enabled;
  const sub = (id, field, labelKey, helpKey) => `
    <div class="opt-row opt-row-sub${off ? ' is-disabled' : ''}">
      <div class="opt-text">
        <div class="opt-label">${escapeHtml(t(`play:launch.option.${labelKey}`))}</div>
        <div class="opt-help">${escapeHtml(t(`play:launch.tooltip.${helpKey}`))}</div>
      </div>
      ${switchHtml({ id, checked: !!gs[field], disabled: locked() || off, label: t(`play:launch.option.${labelKey}`) })}
    </div>`;
  return `
    <div class="opt-block">
      <div class="opt-block-head">
        <span class="label-caps">${escapeHtml(t('play:launch.section.gamescope'))}</span>
        ${S.gamescopeInstalled
    ? `<span class="pin pin-ok">${escapeHtml(t('play:launch.badge.installed'))}</span>`
    : `<span class="pin pin-idle">${escapeHtml(t('play:launch.badge.notInstalled'))}</span>`}
      </div>
      <div class="opt-row${!S.gamescopeInstalled ? ' is-disabled' : ''}">
        <div class="opt-text">
          <div class="opt-label">${escapeHtml(t('play:launch.option.gamescopeEnable'))}</div>
          <div class="opt-help">${escapeHtml(t('play:launch.tooltip.gamescopeEnable'))}</div>
          ${!S.gamescopeInstalled ? `<div class="opt-note">${escapeHtml(t('play:launch.label.gamescopeNotInstalled'))}</div>` : ''}
        </div>
        ${switchHtml({ id: 'gs-enabled', checked: !!gs.enabled, disabled: locked() || !S.gamescopeInstalled, label: t('play:launch.option.gamescopeEnable') })}
      </div>
      <div class="opt-row opt-row-sub${off ? ' is-disabled' : ''}">
        <div class="opt-text">
          <div class="opt-label">${escapeHtml(t('play:options.gamescopeResolution'))}</div>
          <div class="opt-inline">
            <label class="opt-mini"><span>${escapeHtml(t('play:launch.label.gamescopeWidth'))}</span>
              <input type="number" class="input mono" id="gs-width" value="${gs.width || ''}" placeholder="2560" ${dis(off)} /></label>
            <span class="opt-times">×</span>
            <label class="opt-mini"><span>${escapeHtml(t('play:launch.label.gamescopeHeight'))}</span>
              <input type="number" class="input mono" id="gs-height" value="${gs.height || ''}" placeholder="1440" ${dis(off)} /></label>
          </div>
        </div>
      </div>
      ${sub('gs-hdr', 'hdr', 'gamescopeHdr', 'gamescopeHdr')}
      ${sub('gs-grab-cursor', 'force_grab_cursor', 'gamescopeGrabCursor', 'gamescopeGrabCursor')}
      ${sub('gs-keyboard', 'keyboard_grab', 'gamescopeKeyboard', 'gamescopeKeyboard')}
      ${sub('gs-wsi-bypass', 'wsi_force_bypass', 'gamescopeWsiBypass', 'gamescopeWsiBypass')}
    </div>`;
}

function vramBlock(p) {
  return `
    <div class="opt-row">
      <div class="opt-text">
        <div class="opt-label">${escapeHtml(t('play:launch.label.vramLimit'))}</div>
        <div class="opt-help">${escapeHtml(t('play:launch.label.vramLimitHint'))}</div>
        <div class="opt-inline">
          <select class="input" id="opt-vram-limit" ${dis()}>
            <option value="">${escapeHtml(t('play:launch.label.vramLimitOff'))}</option>
            ${VRAM_LIMIT_STEPS.map((s) => `<option value="${s.mb}" ${p.vram_limit_mb === s.mb ? 'selected' : ''}>${escapeHtml(t('play:launch.label.vramLimitStep', { vram: s.gb, limit: s.mb }))}</option>`).join('')}
          </select>
        </div>
      </div>
    </div>
    ${optRow({ key: 'vram_report_limit', label: t('play:launch.option.vramReportLimit'), help: t('play:launch.tooltip.vramReportLimit') }, p, { disabled: !p.vram_limit_mb })}`;
}

function devicesBlock(p) {
  return `
    <div class="opt-fields">
      <div class="field">
        <label for="opt-gpu-filter">${escapeHtml(t('play:launch.option.group.gpuSelection'))}</label>
        <select class="input" id="opt-gpu-filter" ${dis()}>
          <option value="">${escapeHtml(t('play:launch.label.gpuAutomatic'))}</option>
          ${S.vulkanDevices.map((d) => `<option value="${escapeHtml(d)}" ${p.gpu_device_filter === d ? 'selected' : ''}>${escapeHtml(d)}</option>`).join('')}
        </select>
        <span class="field-hint">${escapeHtml(t('play:launch.label.gpuFilterHint'))}</span>
      </div>
      <div class="field">
        <label for="opt-cpu-topology">${escapeHtml(t('play:launch.label.cpuTopology'))}</label>
        <input type="text" class="input mono" id="opt-cpu-topology" value="${escapeHtml(p.wine_cpu_topology || '')}"
          placeholder="${escapeHtml(t('play:launch.label.cpuTopologyPlaceholder'))}" ${dis()} />
      </div>
      <div class="field">
        <label for="opt-wine-lang">${escapeHtml(t('play:launch.label.wineLang'))}</label>
        <input type="text" class="input mono" id="opt-wine-lang" value="${escapeHtml(p.wine_lang || '')}"
          placeholder="${escapeHtml(t('play:launch.label.wineLangPlaceholder'))}" ${dis()} />
        <span class="field-hint">${escapeHtml(t('play:launch.label.wineLangHint'))}</span>
      </div>
    </div>`;
}

function envVarsBlock(p) {
  const vars = p.custom_env_vars || [];
  const rows = vars.map((v, i) => `
    <div class="env-row${v.enabled ? '' : ' is-off'}" data-env-index="${i}">
      <label class="switch">
        <input type="checkbox" class="env-toggle" data-env-index="${i}" ${v.enabled ? 'checked' : ''} ${dis()}
          aria-label="${escapeHtml(t('play:options.envEnable', { name: v.key || '…' }))}" />
        <span class="switch-track"></span>
      </label>
      <input type="text" class="input mono env-key" data-env-index="${i}" value="${escapeHtml(v.key)}"
        placeholder="${escapeHtml(t('play:launch.placeholder.envKey'))}" aria-label="${escapeHtml(t('play:options.envName'))}" ${dis()} />
      <span class="env-eq">=</span>
      <input type="text" class="input mono env-value" data-env-index="${i}" value="${escapeHtml(v.value)}"
        placeholder="${escapeHtml(t('play:launch.placeholder.envValue'))}" aria-label="${escapeHtml(t('play:options.envValue'))}" ${dis()} />
      <span class="env-flag">${v.key && BUILTIN_ENV_VARS.has(v.key) ? `<span class="badge badge-warn" title="${escapeHtml(t('play:launch.tooltip.envVarConflict'))}">${escapeHtml(t('play:launch.badge.override'))}</span>` : ''}</span>
      <button class="btn btn-ghost btn-sm env-delete" data-env-index="${i}" ${dis()}
        aria-label="${escapeHtml(t('play:launch.tooltip.removeVariable'))}" title="${escapeHtml(t('play:launch.tooltip.removeVariable'))}"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
    </div>`).join('');
  return `
    <div class="opt-block">
      <div class="opt-block-head"><span class="label-caps">${escapeHtml(t('play:launch.section.customEnvVars'))}</span></div>
      <p class="opt-block-intro">${escapeHtml(t('play:launch.desc.customEnvHint'))}</p>
      <div class="env-list">${rows}</div>
      <button class="btn btn-secondary btn-sm" id="opt-env-add" ${dis()}>${escapeHtml(t('play:options.envAdd'))}</button>
    </div>`;
}

// ── Sections ─────────────────────────────────────────────────

function sectionHtml(sec, p) {
  let body = '';
  if (sec.switches) {
    body += sec.switches.map((o) => {
      const missing = o.requiresTool === 'gamemode' && !S.gamemodeInstalled;
      return optRow(o, p, { disabled: missing, note: missing ? t('play:launch.label.gamemodeNotInstalled') : '' });
    }).join('');
  }
  if (sec.vendorBlocks) {
    const gpuLine = S.gpuName
      ? t('play:launch.label.gpuDetected', { name: S.gpuName })
      : t('play:options.gpuUnknown');
    body += `<p class="opt-block-intro mono">${escapeHtml(gpuLine)}</p>`;
    for (const vb of sec.vendorBlocks) {
      if (S.gpuVendor !== vb.vendor) continue;
      body += `<div class="opt-block"><div class="opt-block-head"><span class="label-caps">${escapeHtml(vb.title)}</span></div>
        ${vb.switches.map((o) => optRow(o, p)).join('')}</div>`;
    }
  }
  for (const sp of sec.special || []) {
    if (sp === 'wayland') body += waylandBlock(p);
    if (sp === 'gamescope') body += gamescopeBlock(p);
    if (sp === 'vram') body += vramBlock(p);
    if (sp === 'devices') body += devicesBlock(p);
    if (sp === 'envvars') body += envVarsBlock(p);
  }
  body += conflictsHtml(sec.id, p);
  return `
    <section class="opt-section" id="opt-sec-${sec.id}" aria-labelledby="opt-sec-${sec.id}-h">
      <h2 class="section-title" id="opt-sec-${sec.id}-h">${escapeHtml(sec.title)}</h2>
      ${sec.intro ? `<p class="opt-section-intro">${escapeHtml(sec.intro)}</p>` : ''}
      ${body}
    </section>`;
}

function runnerSection() {
  const ws = S.config.launch_working_state;
  const current = ws.runner_name || '';
  const installed = current && S.runners.includes(current);
  const opts = [];
  if (!current) opts.push(`<option value="" selected>${escapeHtml(t('play:options.runnerNone'))}</option>`);
  else if (!installed) opts.push(`<option value="${escapeHtml(current)}" selected>${escapeHtml(t('play:options.runnerMissingOption', { name: current }))}</option>`);
  for (const name of S.runners) {
    opts.push(`<option value="${escapeHtml(name)}" ${name === current ? 'selected' : ''}>${escapeHtml(runnerOptionLabel(name, S.runnerOrigins))}</option>`);
  }
  return `
    <section class="opt-section" id="opt-sec-runner" aria-labelledby="opt-sec-runner-h">
      <h2 class="section-title" id="opt-sec-runner-h">${escapeHtml(t('play:options.section.runner'))}</h2>
      <p class="opt-section-intro">${escapeHtml(t('play:options.intro.runner'))}</p>
      <div class="opt-inline">
        <select class="input" id="opt-runner" ${dis()} aria-label="${escapeHtml(t('play:options.section.runner'))}">${opts.join('')}</select>
        <button class="link-go" data-go="wine" type="button">${escapeHtml(t('play:options.runnerManage'))}</button>
      </div>
      ${current && !installed ? `<div class="note note-fault"><span class="pin pin-fault"></span>${escapeHtml(t('play:options.runnerMissing', { name: current }))}</div>` : ''}
    </section>`;
}

function savebarHtml() {
  const name = getActiveProfile()?.name || '';
  return `
    <span class="visually-hidden" id="opt-save-status" role="status">${isDirty() ? escapeHtml(t('play:options.changes', { count: changeCount() })) : ''}</span>
    <div class="savebar opt-savebar" id="opt-savebar" ${isDirty() ? '' : 'hidden'}>
      <span class="savebar-text"><strong id="opt-change-count">${escapeHtml(t('play:options.changes', { count: changeCount() }))}</strong> · ${t('play:options.unsaved', { name: escapeHtml(name), interpolation: { escapeValue: false } })}</span>
      <button class="btn btn-ghost btn-sm" id="opt-discard">${escapeHtml(t('common:action.discard'))}</button>
      <button class="btn btn-primary btn-sm" id="opt-save">${escapeHtml(t('play:options.saveToProfile'))}</button>
    </div>`;
}

/** Refreshes only the save bar after an in-place edit. */
function updateSavebar() {
  const dirty = isDirty();
  const bar = root?.querySelector('#opt-savebar');
  if (bar) bar.hidden = !dirty;
  const count = root?.querySelector('#opt-change-count');
  if (count) count.textContent = t('play:options.changes', { count: changeCount() });
  const status = root?.querySelector('#opt-save-status');
  if (status) {
    const next = dirty ? t('play:options.changes', { count: changeCount() }) : '';
    if (status.textContent !== next) status.textContent = next;
  }
  // Keep the tab's "unsaved" mark in step without repainting the tab strip.
  const tabBtn = document.getElementById('play-tab-options');
  const mark = tabBtn?.querySelector('.pc-tab-count');
  if (tabBtn && dirty && !mark) {
    const m = document.createElement('span');
    m.className = 'pc-tab-count';
    m.innerHTML = `<span class="pc-tab-dot" aria-hidden="true"></span><span class="visually-hidden">(${escapeHtml(t('play:start.dirty'))})</span>`;
    tabBtn.append(m);
  } else if (!dirty && mark) {
    mark.remove();
  }
}

// ── Render ───────────────────────────────────────────────────

/**
 * Renders the tab into `container`. Safe to call repeatedly; keeps scroll.
 * @param {HTMLElement} container
 */
export function renderOptions(container) {
  root = container;
  if (!S.config) {
    container.innerHTML = `<div class="opt-loading text-muted">${escapeHtml(t('common:status.loading'))}</div>`;
    return;
  }
  const p = perf();
  const sections = getSections();
  const scroller = document.getElementById('content');
  const scrollTop = scroller ? scroller.scrollTop : 0;
  const profileName = getActiveProfile()?.name || '';

  container.innerHTML = `
    ${savebarHtml()}
    <div class="opt-layout">
      <nav class="opt-index" aria-label="${escapeHtml(t('play:options.indexLabel'))}">
        <span class="label-caps">${escapeHtml(t('play:options.indexTitle'))}</span>
        <a href="#opt-sec-runner">${escapeHtml(t('play:options.section.runner'))}</a>
        ${sections.map((s) => `<a href="#opt-sec-${s.id}">${escapeHtml(s.title)}</a>`).join('')}
      </nav>
      <div class="opt-main">
        <p class="opt-lead">${t('play:options.lead', { name: escapeHtml(profileName), interpolation: { escapeValue: false } })}</p>
        ${locked() ? `<div class="note note-attention"><span class="pin pin-attention"></span>${escapeHtml(t('play:options.lockedRunning'))}</div>` : ''}
        ${runnerSection()}
        ${sections.map((s) => sectionHtml(s, p)).join('')}
      </div>
    </div>`;

  bind(container);
  updateSavebar();
  if (scroller) scroller.scrollTop = scrollTop;
}

function rerender() {
  if (root) renderOptions(root);
}

/** Write a performance field, mark dirty, save (soon for typing). */
function setPerf(field, value, { soon = false, full = false } = {}) {
  if (!S.config) return;
  S.config.launch_working_state.performance[field] = value;
  if (soon) saveSoon(); else saveNow();
  if (full) rerender(); else updateSavebar();
}

function ensureGamescope() {
  const p = S.config.launch_working_state.performance;
  if (!p.gamescope) {
    p.gamescope = { enabled: false, hdr: false, force_grab_cursor: false, keyboard_grab: false, wsi_force_bypass: false };
  }
  return p.gamescope;
}

function bind(c) {
  const $ = (sel) => c.querySelector(sel);
  bindGoLinks(c);

  c.querySelectorAll('.opt-index a').forEach((a) => {
    a.addEventListener('click', (e) => {
      e.preventDefault();
      c.querySelector(a.getAttribute('href'))?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    });
  });

  $('#opt-save')?.addEventListener('click', async () => {
    if (await saveToProfile()) rerender();
  });
  $('#opt-discard')?.addEventListener('click', async () => {
    if (await discardChanges()) rerender();
  });

  $('#opt-runner')?.addEventListener('change', (e) => {
    S.config.launch_working_state.runner_name = e.target.value || '';
    saveNow();
    rerender();
  });

  // Plain boolean switches. Structural ones re-render.
  const structural = new Set(['wayland', 'nvidia_smooth_motion', 'nvidia_dlss', 'mangohud']);
  c.querySelectorAll('input[type="checkbox"][data-key]').forEach((cb) => {
    cb.addEventListener('change', () => {
      setPerf(cb.dataset.key, cb.checked, { full: structural.has(cb.dataset.key) });
    });
  });

  // Wayland monitor
  $('#opt-monitor-enabled')?.addEventListener('change', (e) => {
    const sel = $('#opt-monitor-select');
    const inp = $('#opt-monitor-input');
    if (sel) sel.disabled = !e.target.checked;
    if (inp) inp.disabled = !e.target.checked;
    const value = e.target.checked ? (sel?.value || inp?.value.trim() || null) : null;
    setPerf('primary_monitor', value);
  });
  $('#opt-monitor-select')?.addEventListener('change', (e) => setPerf('primary_monitor', e.target.value || null));
  $('#opt-monitor-input')?.addEventListener('input', (e) => setPerf('primary_monitor', e.target.value.trim() || null, { soon: true }));
  $('#opt-monitor-refresh')?.addEventListener('click', async (e) => {
    e.target.disabled = true;
    await detectMonitors();
    rerender();
  });

  // Gamescope
  $('#gs-enabled')?.addEventListener('change', (e) => {
    ensureGamescope().enabled = e.target.checked;
    saveNow();
    rerender();
  });
  const gsBool = { 'gs-hdr': 'hdr', 'gs-grab-cursor': 'force_grab_cursor', 'gs-keyboard': 'keyboard_grab', 'gs-wsi-bypass': 'wsi_force_bypass' };
  for (const [id, field] of Object.entries(gsBool)) {
    $(`#${id}`)?.addEventListener('change', (e) => {
      ensureGamescope()[field] = e.target.checked;
      saveNow();
      updateSavebar();
    });
  }
  for (const [id, field] of [['gs-width', 'width'], ['gs-height', 'height']]) {
    $(`#${id}`)?.addEventListener('input', (e) => {
      const v = parseInt(e.target.value, 10);
      ensureGamescope()[field] = Number.isNaN(v) ? null : v;
      saveSoon();
      updateSavebar();
    });
  }

  // GPU / VRAM / devices
  $('#opt-vram-limit')?.addEventListener('change', (e) => {
    const p = S.config.launch_working_state.performance;
    const v = parseInt(e.target.value, 10);
    p.vram_limit_mb = Number.isNaN(v) ? null : v;
    if (!p.vram_limit_mb) p.vram_report_limit = false;
    saveNow();
    rerender();
  });
  $('#opt-gpu-filter')?.addEventListener('change', (e) => setPerf('gpu_device_filter', e.target.value || null));
  $('#opt-cpu-topology')?.addEventListener('input', (e) => setPerf('wine_cpu_topology', e.target.value.trim() || null, { soon: true }));
  $('#opt-wine-lang')?.addEventListener('input', (e) => setPerf('wine_lang', e.target.value.trim() || null, { soon: true }));

  bindEnvVars(c);
}

function envList() {
  const p = S.config.launch_working_state.performance;
  if (!p.custom_env_vars) p.custom_env_vars = [];
  return p.custom_env_vars;
}

function bindEnvVars(c) {
  c.querySelectorAll('.env-toggle').forEach((cb) => {
    cb.addEventListener('change', () => {
      const v = envList()[+cb.dataset.envIndex];
      if (!v) return;
      v.enabled = cb.checked;
      cb.closest('.env-row')?.classList.toggle('is-off', !cb.checked);
      saveNow();
      updateSavebar();
    });
  });
  c.querySelectorAll('.env-key').forEach((input) => {
    input.addEventListener('input', () => {
      const cleaned = input.value.replace(/[^A-Za-z0-9_]/g, '').toUpperCase();
      if (input.value !== cleaned) {
        const pos = Math.max(0, input.selectionStart - (input.value.length - cleaned.length));
        input.value = cleaned;
        input.setSelectionRange(pos, pos);
      }
      const v = envList()[+input.dataset.envIndex];
      if (!v) return;
      v.key = cleaned;
      saveSoon();
      updateSavebar();
      const flag = input.closest('.env-row')?.querySelector('.env-flag');
      if (flag) {
        flag.innerHTML = cleaned && BUILTIN_ENV_VARS.has(cleaned)
          ? `<span class="badge badge-warn" title="${escapeHtml(t('play:launch.tooltip.envVarConflict'))}">${escapeHtml(t('play:launch.badge.override'))}</span>`
          : '';
      }
    });
  });
  c.querySelectorAll('.env-value').forEach((input) => {
    input.addEventListener('input', () => {
      const v = envList()[+input.dataset.envIndex];
      if (!v) return;
      v.value = input.value;
      saveSoon();
      updateSavebar();
    });
  });
  c.querySelectorAll('.env-delete').forEach((btn) => {
    btn.addEventListener('click', () => {
      envList().splice(+btn.dataset.envIndex, 1);
      saveNow();
      rerender();
    });
  });
  c.querySelector('#opt-env-add')?.addEventListener('click', () => {
    envList().push({ key: '', value: '', enabled: true });
    saveNow();
    rerender();
    const keys = c.querySelectorAll('.env-key');
    keys[keys.length - 1]?.focus();
  });
}

/** Re-reads the config (after a profile switch elsewhere) — exported for index.js. */
export async function refreshOptions() {
  try {
    const fresh = await invoke('load_config');
    if (fresh) S.config = fresh;
  } catch (_e) { /* keep stale */ }
  rerender();
}
