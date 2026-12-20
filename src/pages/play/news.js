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
 * Right column of the Start tab: news (RSI | LUG), server status and the
 * community figures. Read-only, fetched in the background, cached in
 * localStorage (stale-while-revalidate; server status is never cached).
 *
 * @module pages/play/news
 */

import { invoke } from '@tauri-apps/api/core';
import { escapeHtml, escapeAttr } from '../../utils.js';
import { t } from '../../i18n.js';
import { S } from './state.js';

const cache = {
  get(key) {
    try { return JSON.parse(localStorage.getItem(`penguin:dashboard:${key}`)); } catch { return null; }
  },
  set(key, value) {
    try { localStorage.setItem(`penguin:dashboard:${key}`, JSON.stringify(value)); } catch { /* quota */ }
  },
};

let newsSource = 'rsi';
let statsPeriod = 7;
let statsCurrent = null;
let statsHistory = null;
/** @type {HTMLElement|null} */
let root = null;
let alive = false;

const SERVER_STATES = ['operational', 'degraded', 'major_outage', 'maintenance', 'unknown'];

export function serverStateLabel(status) {
  const map = {
    operational: 'dashboard:server.operational',
    degraded: 'dashboard:server.degraded',
    major_outage: 'dashboard:server.majorOutage',
    maintenance: 'dashboard:server.maintenance',
    unknown: 'dashboard:server.unknown',
  };
  return t(map[SERVER_STATES.includes(status) ? status : 'unknown']);
}

export function serverPin(status) {
  if (status === 'operational') return 'pin-ok';
  if (status === 'major_outage') return 'pin-fault';
  if (status === 'degraded' || status === 'maintenance') return 'pin-attention';
  return 'pin-idle';
}

function skeleton(lines = 3) {
  return `<div class="news-skeleton" aria-hidden="true">${'<span></span>'.repeat(lines)}</div>`;
}

function errorHtml(msg, retryId) {
  return `<div class="news-error"><span>${escapeHtml(msg)}</span>
    <button class="btn btn-ghost btn-sm" data-retry="${retryId}">${escapeHtml(t('common:action.retry'))}</button></div>`;
}

/**
 * Renders the column skeleton into `container` and starts loading.
 * @returns {Function} cleanup
 */
export function renderNewsColumn(container) {
  root = container;
  alive = true;
  container.innerHTML = `
    <section class="side-block" aria-labelledby="news-h">
      <div class="side-head">
        <h2 class="label-caps" id="news-h">${escapeHtml(t('play:news.title'))}</h2>
        <div class="seg" role="tablist" aria-label="${escapeHtml(t('play:news.sourceLabel'))}">
          <button role="tab" class="seg-btn" data-news="rsi" aria-selected="${newsSource === 'rsi'}">RSI</button>
          <button role="tab" class="seg-btn" data-news="lug" aria-selected="${newsSource === 'lug'}">LUG</button>
        </div>
      </div>
      <p class="side-hint" id="news-hint">${escapeHtml(t(newsSource === 'rsi' ? 'play:news.hintRsi' : 'play:news.hintLug'))}</p>
      <div id="news-list">${skeleton(4)}</div>
    </section>
    <section class="side-block" aria-labelledby="servers-h">
      <div class="side-head"><h2 class="label-caps" id="servers-h">${escapeHtml(t('play:servers.title'))}</h2></div>
      <div id="servers-list">${skeleton(3)}</div>
    </section>
    <section class="side-block" aria-labelledby="stats-h">
      <div class="side-head">
        <h2 class="label-caps" id="stats-h">${escapeHtml(t('play:stats.title'))}</h2>
        <div class="seg" role="tablist" aria-label="${escapeHtml(t('play:stats.periodLabel'))}">
          <button role="tab" class="seg-btn" data-days="7" aria-selected="${statsPeriod === 7}">${escapeHtml(t('dashboard:button.period7d'))}</button>
          <button role="tab" class="seg-btn" data-days="30" aria-selected="${statsPeriod === 30}">${escapeHtml(t('dashboard:button.period30d'))}</button>
        </div>
      </div>
      <div id="stats-list">${skeleton(3)}</div>
    </section>`;

  container.querySelectorAll('[data-news]').forEach((b) => b.addEventListener('click', () => {
    newsSource = b.dataset.news;
    container.querySelectorAll('[data-news]').forEach((x) => x.setAttribute('aria-selected', String(x === b)));
    container.querySelector('#news-hint').textContent = t(newsSource === 'rsi' ? 'play:news.hintRsi' : 'play:news.hintLug');
    loadNews();
  }));
  container.querySelectorAll('[data-days]').forEach((b) => b.addEventListener('click', () => {
    statsPeriod = parseInt(b.dataset.days, 10);
    container.querySelectorAll('[data-days]').forEach((x) => x.setAttribute('aria-selected', String(x === b)));
    renderStats();
  }));
  container.addEventListener('click', (e) => {
    const retry = e.target.closest('[data-retry]');
    if (!retry) return;
    if (retry.dataset.retry === 'news') loadNews();
    if (retry.dataset.retry === 'servers') loadServers();
    if (retry.dataset.retry === 'stats') loadStats();
  });

  loadNews();
  renderServers();
  loadStats();
  return () => { alive = false; root = null; };
}

// ── News ─────────────────────────────────────────────────────

async function loadNews() {
  const source = newsSource;
  const key = source === 'rsi' ? 'news' : 'lug_news';
  const el = () => root?.querySelector('#news-list');
  const cached = cache.get(key);
  if (cached?.items && el()) renderNews(el(), cached.items);
  else if (el()) el().innerHTML = skeleton(4);
  try {
    const result = await invoke(source === 'rsi' ? 'fetch_rsi_news' : 'fetch_lug_news');
    if (!alive || source !== newsSource || !el()) return;
    if (result?.error && !result.items?.length) {
      if (!cached) el().innerHTML = errorHtml(t(source === 'rsi' ? 'dashboard:error.couldNotLoadNews' : 'dashboard:error.couldNotLoadLugNews'), 'news');
      return;
    }
    cache.set(key, { items: result.items || [] });
    renderNews(el(), result.items || []);
  } catch {
    if (alive && !cached && el()) el().innerHTML = errorHtml(t('dashboard:error.couldNotLoadNews'), 'news');
  }
}

function renderNews(el, items) {
  if (!items.length) {
    el.innerHTML = `<p class="side-empty">${escapeHtml(t('dashboard:news.noNewsAvailable'))}</p>`;
    return;
  }
  el.innerHTML = `<ul class="news-list">${items.map((item) => `
    <li>
      <a class="news-item" href="#" data-url="${escapeAttr(item.link)}">
        <span class="news-title">${escapeHtml(item.title)}</span>
        <span class="news-meta">${item.category ? `${escapeHtml(item.category)} · ` : ''}${escapeHtml(item.relative_time || '')}</span>
      </a>
    </li>`).join('')}</ul>`;
  el.querySelectorAll('.news-item').forEach((a) => a.addEventListener('click', (e) => {
    e.preventDefault();
    if (a.dataset.url) invoke('open_browser', { url: a.dataset.url }).catch((err) => console.error(err));
  }));
}

// ── Servers (data comes from the readiness load in launch-control) ──

/** Repaints the server list from S.servers. Called on every page render. */
export function renderServers() {
  const el = root?.querySelector('#servers-list');
  if (!el) return;
  if (S.servers === null) { el.innerHTML = skeleton(3); return; }
  if (S.serversError) { el.innerHTML = errorHtml(t('dashboard:error.couldNotLoadServerStatus'), 'servers'); return; }
  if (!S.servers.length) { el.innerHTML = `<p class="side-empty">${escapeHtml(t('dashboard:server.noStatusData'))}</p>`; return; }
  el.innerHTML = `<div class="spec spec-compact">${S.servers.map((c) => `
    <div class="spec-row">
      <span class="spec-value">${escapeHtml(c.name)}</span>
      <span class="pin ${serverPin(c.status)}">${escapeHtml(serverStateLabel(c.status))}</span>
    </div>`).join('')}</div>`;
}

async function loadServers() {
  S.servers = null;
  renderServers();
  try {
    const r = await invoke('fetch_server_status');
    S.servers = r?.components || [];
    S.serversError = !!r?.error && !S.servers.length;
  } catch {
    S.servers = [];
    S.serversError = true;
  }
  if (alive) renderServers();
}

// ── Community figures ────────────────────────────────────────

async function loadStats() {
  statsCurrent = cache.get('stats');
  const hist = cache.get('stats_history');
  statsHistory = hist?.data_points?.length >= 2 ? hist.data_points : null;
  if (statsCurrent) renderStats();
  try {
    const result = await invoke('fetch_community_stats');
    if (!alive) return;
    if (result?.error || !result?.stats) {
      const el = root?.querySelector('#stats-list');
      if (!statsCurrent && el) el.innerHTML = errorHtml(t('dashboard:error.couldNotLoadCommunityStats'), 'stats');
      return;
    }
    statsCurrent = result.stats;
    cache.set('stats', result.stats);
    renderStats();
    const h = await invoke('fetch_community_stats_history', { days: 30 });
    if (!alive) return;
    if (!h?.error && h?.data_points?.length >= 2) {
      statsHistory = h.data_points;
      cache.set('stats_history', { data_points: h.data_points });
      renderStats();
    }
  } catch {
    if (alive && !statsCurrent) {
      const el = root?.querySelector('#stats-list');
      if (el) el.innerHTML = errorHtml(t('dashboard:error.couldNotLoadCommunityStats'), 'stats');
    }
  }
}

function formatDelta(delta, key) {
  const sign = delta >= 0 ? '+' : '−';
  const abs = Math.abs(delta);
  if (key === 'funds') {
    if (abs >= 1_000_000) return `${sign}$${(abs / 1_000_000).toFixed(1)}M`;
    if (abs >= 1_000) return `${sign}$${(abs / 1_000).toFixed(1)}K`;
    return `${sign}$${abs.toFixed(0)}`;
  }
  return `${sign}${Math.round(abs).toLocaleString()}`;
}

function sparkline(values) {
  const w = 120;
  const h = 28;
  let min = Math.min(...values);
  let max = Math.max(...values);
  if (min === max) { min -= 1; max += 1; }
  const step = w / (values.length - 1);
  const pts = values.map((v, i) => `${(i * step).toFixed(1)},${(h - 2 - ((v - min) / (max - min)) * (h - 4)).toFixed(1)}`).join(' ');
  return `<svg class="spark" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" aria-hidden="true"><polyline points="${pts}" fill="none" stroke="currentColor" stroke-width="1.25" vector-effect="non-scaling-stroke"/></svg>`;
}

function renderStats() {
  const el = root?.querySelector('#stats-list');
  if (!el || !statsCurrent) return;
  const period = statsHistory ? statsHistory.slice(-statsPeriod) : null;
  const metric = (key, labelKey) => {
    let trend = '';
    if (period && period.length >= 2 && key !== 'vehicles') {
      const values = period.map((d) => d[key]);
      const delta = values[values.length - 1] - values[0];
      trend = `${sparkline(values)}<span class="stat-delta${delta < 0 ? ' is-down' : ''}">${escapeHtml(formatDelta(delta, key))}</span>`;
    }
    return `
      <div class="spec-row stat-row">
        <span class="spec-label">${escapeHtml(t(labelKey))}</span>
        <span class="spec-value stat-value">${escapeHtml(String(statsCurrent[key] ?? '—'))}</span>
        <span class="spec-action stat-trend">${trend}</span>
      </div>`;
  };
  el.innerHTML = `<div class="spec spec-compact">
    ${metric('funds', 'dashboard:label.totalFunding')}
    ${metric('fans', 'dashboard:label.starCitizens')}
    ${metric('vehicles', 'dashboard:label.vehiclesInGame')}
  </div>`;
}
