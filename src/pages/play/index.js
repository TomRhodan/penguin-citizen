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
 * "Spielen": the home page. Tabs Start | Startprofile | Startoptionen.
 *
 * Replaces the former Dashboard, Launch and Launch Profiles pages.
 * Router params: { tab: 'start'|'profiles'|'options', section?: string }.
 *
 * @module pages/play
 */

import { escapeHtml } from '../../utils.js';
import { t } from '../../i18n.js';
import { S, setRenderHook, isDirty, flushPendingSave } from './state.js';
import { loadAndCheck, unlistenLaunchEvents } from './launch-control.js';
import { renderStart, updateStart, cleanupStart } from './start.js';
import { renderOptions } from './options.js';
import { renderProfiles, cleanupProfiles } from './profiles.js';

const TABS = ['start', 'profiles', 'options'];

/** @type {HTMLElement|null} */
let page = null;
let tab = 'start';

function tabLabel(id) {
  return t(`play:tab.${id}`);
}

function tabsHtml() {
  return TABS.map((id) => {
    const dirtyMark = id === 'options' && isDirty()
      ? `<span class="pc-tab-count"><span class="pc-tab-dot" aria-hidden="true"></span><span class="visually-hidden">(${escapeHtml(t('play:start.dirty'))})</span></span>` : '';
    return `<button class="pc-tab" role="tab" id="play-tab-${id}" aria-controls="play-panel"
      aria-selected="${id === tab}" tabindex="${id === tab ? 0 : -1}" data-tab="${id}">${escapeHtml(tabLabel(id))}${dirtyMark}</button>`;
  }).join('');
}

function paintTabs() {
  const strip = page?.querySelector('.pc-tabs');
  if (!strip) return;
  strip.innerHTML = tabsHtml();
  strip.querySelectorAll('.pc-tab').forEach((b) => {
    b.addEventListener('click', () => showTab(b.dataset.tab));
    b.addEventListener('keydown', (e) => {
      if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
      const i = TABS.indexOf(tab) + (e.key === 'ArrowRight' ? 1 : -1);
      const next = TABS[(i + TABS.length) % TABS.length];
      showTab(next);
      page?.querySelector(`#play-tab-${next}`)?.focus();
    });
  });
}

function leaveTab() {
  flushPendingSave();
  if (tab === 'start') cleanupStart();
  if (tab === 'profiles') cleanupProfiles();
}

function showTab(id, section) {
  if (!TABS.includes(id)) id = 'start';
  if (page && id === tab && page.querySelector('#play-panel')?.childElementCount) {
    scrollToSection(section);
    return;
  }
  leaveTab();
  tab = id;
  paintTabs();
  const panel = page?.querySelector('#play-panel');
  if (!panel) return;
  panel.setAttribute('aria-labelledby', `play-tab-${id}`);
  if (id === 'start') renderStart(panel);
  else if (id === 'profiles') renderProfiles(panel);
  else renderOptions(panel);
  scrollToSection(section);
}

function scrollToSection(section) {
  if (!section || !page) return;
  requestAnimationFrame(() => {
    page?.querySelector(`#opt-sec-${section}`)?.scrollIntoView({ block: 'start' });
  });
}

/** Re-render after state changes from launch-control or state actions. */
function onStateChange() {
  if (!page) return;
  paintTabs();
  const panel = page.querySelector('#play-panel');
  if (!panel) return;
  if (tab === 'start') { updateStart(); return; }
  // Don't repaint a form under the user's cursor; their edit already
  // updated the state, and the next change repaints anyway.
  const focused = document.activeElement;
  if (focused && panel.contains(focused) && /^(INPUT|SELECT|TEXTAREA)$/.test(focused.tagName) && focused.type !== 'checkbox') return;
  if (tab === 'profiles') renderProfiles(panel);
  else renderOptions(panel);
}

/**
 * @param {HTMLElement} container
 * @param {{tab?: string, section?: string}} [params]
 */
export function renderPlay(container, params = {}) {
  page = container;
  tab = null;
  // Carry over output of an install run that ended in "launch".
  if (Array.isArray(window._starControlLaunchLogs) && window._starControlLaunchLogs.length) {
    S.log = [...window._starControlLaunchLogs];
    window._starControlLaunchLogs = [];
  }
  container.innerHTML = `
    <header class="page-header">
      <h1>${escapeHtml(t('play:title'))}</h1>
    </header>
    <div class="pc-tabs" role="tablist" aria-label="${escapeHtml(t('play:title'))}"></div>
    <div id="play-panel" role="tabpanel"></div>`;

  setRenderHook(onStateChange);
  showTab(params.tab || 'start', params.section);
  loadAndCheck();
}

export function cleanupPlay() {
  leaveTab();
  setRenderHook(null);
  unlistenLaunchEvents();
  page = null;
}

export { flushPendingSave };
