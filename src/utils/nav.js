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
 * Cross-links between areas of the app. Pages import this instead of the
 * router to avoid an import cycle (router → page → router).
 *
 * @module utils/nav
 */

/**
 * Opens a page, optionally at a tab and section.
 * @param {string} page - route id: play, versions, wine, help, settings, about, installation
 * @param {{tab?: string, section?: string, version?: string}} [params]
 */
export function go(page, params = {}) {
  return import('../router.js').then(({ router }) => router.navigate(page, params));
}

/**
 * Wires every `[data-go]` element inside `root` to `go()`.
 * Markup: <button data-go="help" data-go-tab="shader">…</button>
 */
export function bindGoLinks(root) {
  root.querySelectorAll('[data-go]').forEach((el) => {
    el.addEventListener('click', (e) => {
      e.preventDefault();
      const params = {};
      if (el.dataset.goTab) params.tab = el.dataset.goTab;
      if (el.dataset.goSection) params.section = el.dataset.goSection;
      if (el.dataset.goVersion) params.version = el.dataset.goVersion;
      go(el.dataset.go, params);
    });
  });
}
