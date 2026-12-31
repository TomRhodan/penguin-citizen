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
 * Penguin Citizen - Runner Management Page
 *
 * This module manages Wine/Proton runners:
 * - Display of installed runners with selection and deletion
 * - Fetching and installing new runners from GitHub sources
 * - Source management (import LUG sources, add custom ones)
 * - DXVK version management (detection, installation, updates)
 * - Wine prefix tools (Winecfg, Wine Shell, PowerShell installation)
 *
 * The page uses an incremental rendering pattern:
 * First a skeleton with loading indicators is rendered, then
 * individual sections (slots) are asynchronously populated with data.
 *
 * @module pages/runners
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { escapeHtml } from '../utils.js';
import { t, getCurrentLanguage } from '../i18n.js';
import { prompt as customPrompt, showNotification, confirm } from '../utils/dialogs.js';
import { logError } from '../utils/error-handler.js';
import { go } from '../utils/nav.js';

/**
 * Sorts runner sources: LUG sources first (sorted by name length),
 * then all others alphabetically. This ensures the official LUG sources
 * always appear at the top of the tab bar.
 *
 * @param {string[]} sources - Array of source names
 * @returns {string[]} Sorted source names
 */
function sortSources(sources) {
  const lugSources = sources.filter(s => s.includes('LUG')).sort((a, b) => a.length - b.length);
  const otherSources = sources.filter(s => !s.includes('LUG')).sort();
  return [...lugSources, ...otherSources];
}

/**
 * Winetricks repair actions offered as one-click buttons.
 *
 * Every entry comes from the Star Citizen LUG sources, not from a generic
 * Windows-gaming verb list. `id` must stay in sync with `WINETRICKS_ACTIONS`
 * in `src-tauri/src/prefix_tools.rs`, which rejects anything outside that set.
 * `verbs` is only used to recognise an action as already installed from the
 * prefix's winetricks log.
 *
 * DXVK is deliberately not offered here - it has its own card with a version
 * picker, and a winetricks run would silently replace it.
 *
 * @type {{id: string, verbs: string[]}[]}
 */
const WINETRICKS_ACTIONS = [
  { id: 'vcrun2022', verbs: ['vcrun2022'] },
  { id: 'fonts', verbs: ['arial', 'tahoma'] },
  { id: 'win11', verbs: ['win11'] },
];

/**
 * Checks whether the cached runner list is still usable.
 *
 * Besides the 1-hour TTL, a cache written before the backend started sorting
 * by release date is rejected: it carries no `published_at`, so keeping it
 * would leave the download list in the old, unsorted order until it expired.
 *
 * @param {{runners: Array, cached_at: number}} cache - The runner cache
 * @returns {boolean} True if the cache can be displayed as-is
 */
function isRunnerCacheUsable(cache) {
  if (!cache || !cache.runners || cache.runners.length === 0) return false;
  const cacheAge = Date.now() / 1000 - (cache.cached_at || 0);
  if (cacheAge >= 3600) return false;
  // Pre-sorting cache format: no entry carries a release date
  return cache.runners.some(r => r.published_at);
}

// --- State variables ---

/** @type {Object|null} Current app configuration */
let config = null;
/** @type {Array} List of locally installed runners */
let installedRunners = [];
/** @type {Array} List of online available runners */
let availableRunners = [];
/** @type {Array} Error messages from fetching the runner list */
let fetchErrors = [];
/** @type {string[]} Available sources (tabs), dynamically populated from config */
let availableSources = ['LUG'];
/** @type {string} Currently selected source tab */
let selectedSource = 'LUG';

/**
 * glibc verdict per runner source, from `check_runner_glibc`.
 * @type {{system_glibc: string|null, sources: Array<{source: string, min_glibc: string, supported: boolean}>}|null}
 */
let glibcStatus = null;
/** @type {boolean} Locks further installations during a runner installation */
let isInstallingRunner = false;
/** @type {Function|null} Unlisten function for runner download progress events */
let unlistenRunnerProgress = null;
/** @type {boolean} Indicates whether a runner is currently being activated */
let isActivatingRunner = false;
/** @type {string} Name of the runner currently being activated */
let activatingRunnerName = '';

/** @type {Array} List of available DXVK releases from GitHub */
let dxvkReleases = [];
/** @type {Object|null} Currently installed DXVK status (version, found DLLs) */
let dxvkStatus = null;
/** @type {boolean} Locks during a DXVK installation */
let isInstallingDxvk = false;
/** @type {Function|null} Unlisten function for DXVK progress events */
let unlistenDxvkProgress = null;

/** @type {number} Current DPI setting in the Wine prefix (default: 96) */
let currentDpi = 96;
/** @type {Array} Log output for prefix tools (e.g. PowerShell installation) */
let prefixToolLog = [];
/** @type {boolean} Indicates whether a prefix tool is currently running */
let isRunningPrefixTool = false;
/** @type {Function|null} Unlisten function for prefix tool log events */
let unlistenPrefixLog = null;
/** @type {boolean} Whether PowerShell is installed in the Wine prefix */
let powershellInstalled = false;
/**
 * Runner the prefix tools operate on. Defaults to the active runner but can be
 * switched independently - changing it never touches the launch profiles.
 * @type {string}
 */
let toolsRunnerName = '';
/** @type {Object<string, Object>} Extra info per installed runner, keyed by name */
let runnerDetails = {};
/** @type {string[]} Winetricks verbs already installed in the prefix */
let installedVerbs = [];

/** @type {Array<{id: string, path: string, exists: boolean, size_bytes: number, modified: number|null}>} */
let scLogs = [];
/**
 * The prefix tool operation currently running, or the last one that finished.
 * Drives the console panel: what is running, since when, and how it ended.
 * @type {{label: string, status: 'running'|'success'|'error', startedAt: number, endedAt: number|null}|null}
 */
let prefixToolActivity = null;
/** @type {number|null} Interval id of the elapsed-time ticker */
let prefixToolTicker = null;

/** @type {{installed: boolean, available: boolean, dxvk: boolean, dxvkReleases: boolean, dpi: boolean}} Tracks which sections are still loading */
let loadingFlags = { installed: true, available: true, dxvk: true, dxvkReleases: true, dpi: true };

/** @type {{runners: Array, cached_at: number}} Cached runner data (max. 1 hour) */
let runnerCache = { runners: [], cached_at: 0 };
/** @type {{releases: Array, cached_at: number}} Cached DXVK release data (max. 1 hour) */
let dxvkCache = { releases: [], cached_at: 0 };

/** @type {HTMLElement|null} Reference to the current container for incremental DOM updates */
let activeContainer = null;

// --- Main rendering ---

/**
 * Entry point: Renders the runner page.
 * Resets all state variables, immediately shows a loading state,
 * and starts asynchronous data loading in the next macrotask,
 * so the loading indicator is visible right away.
 *
 * @param {HTMLElement} container - The container element to render into
 */
/** Cleans up all active event listeners (prevents memory leaks on page navigation) */
export function cleanupRunners() {
  if (unlistenRunnerProgress) { unlistenRunnerProgress(); unlistenRunnerProgress = null; }
  if (unlistenDxvkProgress) { unlistenDxvkProgress(); unlistenDxvkProgress = null; }
  if (unlistenPrefixLog) { unlistenPrefixLog(); unlistenPrefixLog = null; }
  stopPrefixToolTicker();
}

export function renderRunners(container) {
  // Fully reset state on every page visit
  config = null;
  installedRunners = [];
  availableRunners = [];
  fetchErrors = [];
  dxvkReleases = [];
  dxvkStatus = null;
  currentDpi = 96;
  toolsRunnerName = '';
  runnerDetails = {};
  installedVerbs = [];
  prefixToolActivity = null;
  prefixToolLog = [];
  stopPrefixToolTicker();
  loadingFlags = { installed: true, available: true, dxvk: true, dxvkReleases: true, dpi: true };
  activeContainer = container;

  // Immediately render a loading skeleton so the user gets feedback
  container.innerHTML = `
    <div class="page-header">
      <h1>${t('runners:title')}</h1>
      <p class="page-subtitle">${t('runners:subtitle')}</p>
    </div>
    <div class="card runners-block">
      <div class="runners-loading-state">
        <div class="runners-loading-spinner"></div>
        <span>${t('runners:status.loadingConfig')}</span>
      </div>
    </div>
  `;

  // Start data loading in the next macrotask so the spinner is painted first
  setTimeout(() => loadData(container), 0);
}

/**
 * Loads configuration and cache data in parallel.
 * Uses cached data immediately if they are less than 1 hour old.
 * Then renders the page skeleton and starts loading fresh data.
 *
 * @param {HTMLElement} container - The container element
 */
function loadData(container) {
  // The glibc verdict is independent of the rest and only decorates the
  // download list, so it patches itself in whenever it arrives.
  invoke('check_runner_glibc')
    .then(status => {
      if (activeContainer !== container) return;
      glibcStatus = status;
      patchSection('download-runners-slot', renderDownloadRunnersContent());
      bindDownloadRunnerEvents(container);
    })
    .catch(err => logError(err, 'runners:check_runner_glibc'));

  // Load config and both caches in parallel
  Promise.all([
    invoke('load_config').catch(err => { logError(err, 'runners:load_config'); return null; }),
    invoke('load_runner_cache').catch(err => { logError(err, 'runners:load_runner_cache'); return { runners: [], cached_at: 0 }; }),
    invoke('load_dxvk_cache').catch(err => { logError(err, 'runners:load_dxvk_cache'); return { releases: [], cached_at: 0 }; }),
  ]).then(([cfg, runnerCacheData, dxvkCacheData]) => {
    config = cfg;
    runnerCache = runnerCacheData;
    dxvkCache = dxvkCacheData;

    // Guard against stale callbacks: Check if we're still on the same page
    if (activeContainer !== container) return;

    if (!config) {
      renderNoConfig(container);
      return;
    }

    // Use cache data if it is fresh and in the current format
    // The "installed" flags will be synchronized later after scan_runners
    const runnerCacheUsable = isRunnerCacheUsable(runnerCache);
    const dxvkCacheAge = Date.now() / 1000 - (dxvkCache.cached_at || 0);

    // Populate runner sources from config or cache
    if (cfg && cfg.runner_sources && cfg.runner_sources.length > 0) {
      availableSources = sortSources(cfg.runner_sources.map(s => s.name));
      if (runnerCacheUsable) {
        availableRunners = runnerCache.runners.map(r => ({ ...r, installed: false }));
        loadingFlags.available = false;
      }
    } else if (runnerCacheUsable) {
      // Fallback: Extract sources from cached runners
      availableRunners = runnerCache.runners.map(r => ({ ...r, installed: false }));
      const sources = [...new Set(availableRunners.map(r => r.source))].sort();
      if (sources.length > 0) {
        availableSources = sortSources(sources);
      }
      loadingFlags.available = false;
    }
    // Use DXVK cache if available and not expired
    if (dxvkCache.releases && dxvkCache.releases.length > 0 && dxvkCacheAge < 3600) {
      dxvkReleases = dxvkCache.releases;
      loadingFlags.dxvkReleases = false;
    }

    // Render skeleton - give the browser a frame to paint
    renderPageSkeleton(container);

    // Double requestAnimationFrame: Only load data after the actual paint,
    // so the skeleton becomes visible before network requests start
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        if (activeContainer !== container) return;
        fireDataFetches(container);
      });
    });
  });
}

/**
 * Synchronizes the list of available runners with the backend.
 * Distinguishes between cache usage (if fresh enough) and re-fetching.
 * After fetching, the "installed" flags are reconciled with the locally found runners.
 *
 * @param {HTMLElement} container - The container element
 * @param {boolean} forceRefresh - Forces a re-fetch even if the cache is current
 */
function syncAvailableRunners(container, forceRefresh) {
  // Only fetch from GitHub if the cache is unusable or a refresh is forced
  if (forceRefresh || !isRunnerCacheUsable(runnerCache)) {
    invoke('fetch_available_runners', { basePath: config.install_path }).then(result => {
      if (activeContainer !== container) return;
      availableRunners = result.runners || [];
      fetchErrors = result.errors || [];

      // Update source tabs from the available runners
      const sources = [...new Set(availableRunners.map(r => r.source))].sort();
      if (sources.length > 0) {
        availableSources = sortSources(sources);
        if (!selectedSource || !availableSources.includes(selectedSource)) {
          selectedSource = availableSources[0];
        }
      }

      // Reconcile "installed" flags with locally present runners
      const installedNames = new Set(installedRunners.map(r => r.name));
      availableRunners = availableRunners.map(r => ({ ...r, installed: installedNames.has(r.name) }));
      loadingFlags.available = false;

      // Save new cache
      const nowCached = Math.floor(Date.now() / 1000);
      runnerCache = { runners: availableRunners, cached_at: nowCached };
      invoke('save_runner_cache', { runners: availableRunners }).catch(err => logError(err, 'runners:save_runner_cache'));

      // Update cache time display in the header
      const cacheTimeEl = container.querySelector('.card-header-info');
      if (cacheTimeEl) {
        cacheTimeEl.textContent = t('runners:label.cached', { time: formatCacheTime(nowCached) });
      }

      // Update download section with new data
      patchSection('download-runners-slot', renderDownloadRunnersContent());
      bindDownloadRunnerEvents(container);

      // Re-enable refresh button
      const refreshAvailableBtn = document.getElementById('btn-refresh-available');
      if (refreshAvailableBtn) {
        refreshAvailableBtn.disabled = false;
        refreshAvailableBtn.textContent = t('runners:button.refresh');
      }
    }).catch(err => {
      fetchErrors = [String(err)];
      loadingFlags.available = false;

      // Re-enable refresh button even on error
      const refreshAvailableBtn = document.getElementById('btn-refresh-available');
      if (refreshAvailableBtn) {
        refreshAvailableBtn.disabled = false;
        refreshAvailableBtn.textContent = t('runners:button.refresh');
      }

      // Fall back to cache data on error, if available
      if (runnerCache.runners && runnerCache.runners.length > 0) {
        availableRunners = runnerCache.runners;
        const installedNames = new Set(installedRunners.map(r => r.name));
        availableRunners = availableRunners.map(r => ({ ...r, installed: installedNames.has(r.name) }));
      }
      patchSection('download-runners-slot', renderDownloadRunnersContent());
    });
  } else {
    // Cache is current - use cached data directly
    if (config && config.runner_sources && config.runner_sources.length > 0) {
      availableSources = sortSources(config.runner_sources.map(s => s.name));
      availableRunners = runnerCache.runners.map(r => ({ ...r, installed: false }));
    } else {
      const sources = [...new Set(runnerCache.runners.map(r => r.source))].sort();
      if (sources.length > 0) {
        availableSources = sortSources(sources);
      }
      availableRunners = runnerCache.runners.map(r => ({ ...r, installed: false }));
    }
    if (!selectedSource || !availableSources.includes(selectedSource)) {
      selectedSource = availableSources[0] || 'LUG';
    }
    loadingFlags.available = false;

    // Synchronize "installed" flags if local runners have already been scanned
    if (installedRunners.length > 0) {
      const installedNames = new Set(installedRunners.map(r => r.name));
      availableRunners = availableRunners.map(r => ({ ...r, installed: installedNames.has(r.name) }));
    }

    patchSection('download-runners-slot', renderDownloadRunnersContent());
    bindDownloadRunnerEvents(container);
  }
}

/**
 * Starts all parallel data fetches:
 * - Scan local runners (scan_runners)
 * - Detect DXVK version (detect_dxvk_version)
 * - Fetch DXVK releases (fetch_dxvk_releases)
 * - Load DPI setting (get_dpi)
 * - Detect PowerShell status (detect_powershell)
 *
 * After each completed fetch, the corresponding section in the DOM is updated.
 *
 * @param {HTMLElement} container - The container element
 * @param {boolean} forceRefresh - Forces re-fetching of online data
 */
function fireDataFetches(container, forceRefresh = false) {
  // Scan installed runners - must complete first,
  // so the "installed" flags for online runners can be set correctly
  invoke('scan_runners', { basePath: config.install_path }).then(result => {
    if (activeContainer !== container) return;
    installedRunners = result.runners || [];
    loadingFlags.installed = false;
    syncToolsRunner(container);

    // Re-enable refresh button
    const refreshInstalledBtn = document.getElementById('btn-refresh-installed');
    if (refreshInstalledBtn) {
      refreshInstalledBtn.disabled = false;
      refreshInstalledBtn.textContent = t('runners:button.refresh');
    }

    // Display installed runners
    patchSection('installed-runners-slot', renderInstalledRunnersContent());
    bindInstalledRunnerEvents(container);

    // Update "installed" flags for cached available runners
    if (availableRunners.length > 0) {
      const installedNames = new Set(installedRunners.map(r => r.name));
      availableRunners = availableRunners.map(r => ({ ...r, installed: installedNames.has(r.name) }));
      patchSection('download-runners-slot', renderDownloadRunnersContent());
      bindDownloadRunnerEvents(container);
    }

    // After the scan, synchronize available runners
    syncAvailableRunners(container, forceRefresh);
  }).catch(err => {
    logError(err, 'runners:scan_runners');
    loadingFlags.installed = false;
    // Still resolve the tools section, otherwise it keeps spinning forever
    syncToolsRunner(container);

    const refreshInstalledBtn = document.getElementById('btn-refresh-installed');
    if (refreshInstalledBtn) {
      refreshInstalledBtn.disabled = false;
      refreshInstalledBtn.textContent = t('runners:button.refresh');
    }

    patchSection('installed-runners-slot', renderInstalledRunnersContent());
    // Try to load available runners even on scan error
    syncAvailableRunners(container, forceRefresh);
  });

  // Start DXVK detection in parallel - checks which DXVK version is installed
  invoke('detect_dxvk_version', { basePath: config.install_path }).then(result => {
    if (activeContainer !== container) return;
    dxvkStatus = result;
    loadingFlags.dxvk = false;
    patchSection('dxvk-status-slot', renderDxvkStatusContent());
    // Update release list after detection to correctly display "Current" badge
    patchSection('dxvk-releases-slot', renderDxvkReleasesContent());
    bindDxvkEvents(container);
  }).catch(err => {
    logError(err, 'runners:detect_dxvk_version');
    loadingFlags.dxvk = false;
    patchSection('dxvk-status-slot', renderDxvkStatusContent());
    patchSection('dxvk-releases-slot', renderDxvkReleasesContent());
    bindDxvkEvents(container);
  });

  // Only fetch DXVK releases if cache is empty/expired or refresh is forced
  const dxvkCacheAge = Date.now() / 1000 - (dxvkCache.cached_at || 0);
  if (forceRefresh || !dxvkReleases.length || dxvkCacheAge >= 3600) {
    invoke('fetch_dxvk_releases').then(result => {
      if (activeContainer !== container) return;
      dxvkReleases = result || [];
      loadingFlags.dxvkReleases = false;

      // Save new cache
      invoke('save_dxvk_cache', { releases: dxvkReleases }).catch(err => logError(err, 'runners:save_dxvk_cache'));

      patchSection('dxvk-releases-slot', renderDxvkReleasesContent());
      bindDxvkEvents(container);
    }).catch(err => {
      logError(err, 'runners:fetch_dxvk_releases');
      loadingFlags.dxvkReleases = false;
      // Fall back to cache data on error
      if (dxvkCache.releases && dxvkCache.releases.length > 0) {
        dxvkReleases = dxvkCache.releases;
      }
      patchSection('dxvk-releases-slot', renderDxvkReleasesContent());
    });
  } else {
    // Cache is current - display directly
    loadingFlags.dxvkReleases = false;
    patchSection('dxvk-releases-slot', renderDxvkReleasesContent());
    bindDxvkEvents(container);
  }

  // Collect size / install date / wine version / origin for the installed
  // runners. Deliberately separate from scan_runners: this walks every runner
  // directory and runs `wine --version`, so it must not slow down the other
  // pages that only need the names. Results are patched in when they arrive.
  refreshRunnerDetails(container);

  // PowerShell lives in the prefix, not in a runner, so this runs regardless
  // of which runner is active. Optional - errors are ignored.
  invoke('detect_powershell', { basePath: config.install_path }).then(result => {
    if (activeContainer !== container) return;
    powershellInstalled = result;
    refreshPrefixTools(container);
  }).catch(err => logError(err, 'runners:detect_powershell'));

  // Which winetricks verbs are already present, so their buttons show it
  refreshInstalledVerbs().then(() => {
    if (activeContainer !== container) return;
    refreshPrefixTools(container);
  });

  // Troubleshooting logs. Optional - a prefix without them is normal.
  invoke('list_sc_logs', { basePath: config.install_path }).then(result => {
    if (activeContainer !== container) return;
    scLogs = result || [];
    refreshPrefixTools(container);
  }).catch(err => logError(err, 'runners:list_sc_logs'));

  // DPI is read per runner, so it needs an active runner
  if (config.launch_working_state.runner_name) {
    invoke('get_dpi', { basePath: config.install_path, runnerName: config.launch_working_state.runner_name }).then(result => {
      if (activeContainer !== container) return;
      currentDpi = result || 96;
      loadingFlags.dpi = false;
      refreshPrefixTools(container);
    }).catch(err => {
      logError(err, 'runners:get_dpi');
      loadingFlags.dpi = false;
      refreshPrefixTools(container);
    });
  } else {
    loadingFlags.dpi = false;
  }
}

/**
 * Keeps the prefix tool runner selection in sync with what is actually installed.
 *
 * Called after every runner scan: picks the active runner on first load and
 * falls back to the first installed runner if the current selection vanished
 * (e.g. it was just deleted).
 *
 * @param {HTMLElement} container - The container element
 */
function syncToolsRunner(container) {
  const names = installedRunners.map(r => r.name);
  if (toolsRunnerName && names.includes(toolsRunnerName)) return;

  const active = config?.launch_working_state?.runner_name;
  toolsRunnerName = names.includes(active) ? active : (names[0] || '');
  refreshPrefixTools(container);
}

// --- DOM Patching ---

/**
 * Updates the content of a slot element in the DOM.
 * Used to incrementally update individual page sections
 * without re-rendering the entire page.
 *
 * @param {string} slotId - The ID of the element to update
 * @param {string} html - The new HTML for the slot
 */
function patchSection(slotId, html) {
  const slot = document.getElementById(slotId);
  if (slot) slot.innerHTML = html;
}

// --- Page skeleton ---

/**
 * Shows a notice that the configuration is missing and the user
 * needs to run the installation wizard first.
 *
 * @param {HTMLElement} container - The container element
 */
function renderNoConfig(container) {
  container.innerHTML = `
    <div class="page-header">
      <h1>${t('runners:title')}</h1>
      <p class="page-subtitle">${t('runners:subtitle')}</p>
    </div>
    <div class="card runners-block">
      <div class="runners-guard-notice">
        <div class="runners-guard-icon">\u2699</div>
        <h3>${t('runners:notification.configRequired')}</h3>
        <p>${t('runners:notification.configRequiredDesc')}</p>
        <button class="btn btn-primary" id="btn-goto-install">${t('runners:button.goToInstallation')}</button>
      </div>
    </div>
  `;
  const gotoBtn = document.getElementById('btn-goto-install');
  if (gotoBtn) {
    gotoBtn.addEventListener('click', () => {
      go('installation');
    });
  }
}

/**
 * Renders the page skeleton with all sections and loading indicators.
 * The actual content is loaded asynchronously via patchSection().
 * Structure: Installed Runners | Download Runners | DXVK + Prefix Tools (Grid)
 *
 * @param {HTMLElement} container - The container element
 */
function renderPageSkeleton(container) {
  const hasPrefix = !!config.install_path;
  const spinner = `<div class="runners-loading-state"><div class="runners-loading-spinner"></div><span>${t('runners:status.loading')}</span></div>`;

  container.innerHTML = `
    <div class="page-header">
      <h1>${t('runners:title')}</h1>
      <p class="page-subtitle">${t('runners:subtitle')}</p>
    </div>

    <!-- Section: Installed runners with selection and deletion actions -->
    <div class="card runners-block">
      <div class="card-header-row">
        <h3 data-tooltip="${t('runners:tooltip.installedRunners')}" data-tooltip-pos="right">${t('runners:section.installedRunners')}</h3>
        <div class="card-header-actions">
          <label class="runner-system-toggle" data-tooltip="${t('runners:tooltip.showSystemRunners')}" data-tooltip-pos="left">
            <input type="checkbox" id="chk-show-system-runners" ${config.show_system_runners === false ? '' : 'checked'}>
            <span>${t('runners:label.showSystemRunners')}</span>
          </label>
          <button class="btn btn-ghost btn-sm" id="btn-refresh-installed" data-tooltip="${t('runners:tooltip.refreshInstalled')}" data-tooltip-pos="left">${t('runners:button.refresh')}</button>
        </div>
      </div>
      <div id="installed-runners-slot">${spinner}</div>
    </div>

    <!-- Section: Download runners with source tabs and installation overlay -->
    <div class="card runners-block">
      <div class="card-header-row">
        <h3 data-tooltip="${t('runners:tooltip.downloadRunners')}" data-tooltip-pos="right">${t('runners:section.downloadRunners')}</h3>
        <div class="card-header-actions">
          <span class="card-header-info">${t('runners:label.cached', { time: formatCacheTime(runnerCache.cached_at) })}</span>
          <button class="btn btn-ghost btn-sm" id="btn-get-lug-sources" data-tooltip="${t('runners:tooltip.getLugSources')}" data-tooltip-pos="left">${t('runners:button.getLugSources')}</button>
          <button class="btn btn-ghost btn-sm" id="btn-refresh-available" data-tooltip="${t('runners:tooltip.refreshAvailable')}" data-tooltip-pos="left">${t('runners:button.refresh')}</button>
        </div>
      </div>
      <!-- Source tabs: Each source has its own tab -->
      <div class="runner-source-tabs-row">
        <div class="runner-source-tabs" id="source-tabs">
          ${availableSources.map(s => `
            <button class="source-tab ${selectedSource === s ? 'active' : ''}" data-source="${s}">${s}</button>
          `).join('')}
        </div>
        <button class="btn btn-ghost btn-sm" id="btn-add-source" title="${t('runners:tooltip.addSource')}">${t('runners:button.addSource')}</button>
      </div>
      <div id="download-runners-slot">${spinner}</div>
      <!-- Progress overlay: Shown during a runner installation -->
      <div class="runner-install-overlay" id="runner-install-overlay" style="display:none">
        <div class="runner-install-name" id="install-runner-name"></div>
        <div class="progress-bar-track">
          <div class="progress-bar-fill" id="install-progress-fill"></div>
        </div>
        <div class="runner-install-status" id="install-status">${t('runners:status.preparing')}</div>
        <button class="btn btn-ghost btn-sm" id="btn-cancel-runner-install">${t('runners:button.cancel')}</button>
      </div>
    </div>

    <!-- Grid: DXVK management and prefix tools side by side -->
    <div class="runners-tools-grid">
      <!-- DXVK section: Version detection and release list -->
      <div class="card runners-block">
        <div class="card-header-row">
          <h3 data-tooltip="${t('runners:tooltip.dxvk')}" data-tooltip-pos="right">${t('runners:section.dxvk')}</h3>
          <div class="card-header-actions">
            <button class="btn btn-ghost btn-sm" id="btn-refresh-dxvk" data-tooltip="${t('runners:tooltip.refreshDxvk')}" data-tooltip-pos="left">${t('runners:button.refresh')}</button>
          </div>
        </div>
        ${hasPrefix
          ? `<div id="dxvk-status-slot">${spinner}</div>
             <div id="dxvk-releases-slot">${spinner}</div>
             <div class="runner-install-overlay" id="dxvk-install-overlay" style="display:none">
               <div class="runner-install-name" id="dxvk-install-name"></div>
               <div class="progress-bar-track">
                 <div class="progress-bar-fill" id="dxvk-progress-fill"></div>
               </div>
               <div class="runner-install-status" id="dxvk-install-status">${t('runners:status.preparing')}</div>
             </div>`
          : `<div class="runners-guard-notice-inline">${t('runners:notification.runInstallationDxvk')}</div>`
        }
      </div>

      <!-- Prefix tools: Winecfg, Wine Shell, Winetricks, PowerShell -->
      <div class="card runners-block">
        <div class="card-header-row">
          <h3 data-tooltip="${t('runners:tooltip.prefixTools')}" data-tooltip-pos="right">${t('runners:section.prefixTools')}</h3>
        </div>
        <div id="prefix-tools-slot">
          ${hasPrefix
            ? spinner
            : `<div class="runners-guard-notice-inline">${t('runners:notification.runInstallationPrefix')}</div>`
          }
        </div>
      </div>
    </div>
  `;

  // Bind skeleton events (refresh buttons, tabs, etc.)
  bindSkeletonEvents(container);
}

// --- Section content renderers (only the inner content, not the card wrapper) ---

/**
 * Renders the content of the "Installed Runners" section.
 * Displays the active runner prominently, as well as a list of all
 * other installed runners with select and delete buttons.
 *
 * @returns {string} HTML string for the section
 */
/**
 * Returns the inline-HTML badges that describe how a runner is referenced
 * by the launch-profiles system: how many profiles use it, and whether
 * it's the global fallback. Empty string if no references — in that case
 * the runner can be deleted without consequence.
 */
function renderRunnerUsageBadges(runnerName) {
  const profiles = (config?.launch_profiles || []).filter(
    (p) => p?.body?.runner_name === runnerName
  );
  const isFallback = config?.fallback_runner === runnerName;
  const badges = [];
  if (profiles.length > 0) {
    const tip = profiles.map((p) => p.name).join(', ');
    const label =
      profiles.length === 1
        ? t('runners:badge.usedByProfileOne', {
            defaultValue: 'Used by 1 profile',
          })
        : t('runners:badge.usedByProfileMany', {
            count: profiles.length,
            defaultValue: 'Used by {{count}} profiles',
          });
    badges.push(
      `<span class="badge badge-accent installed-runner-badge" title="${escapeHtml(tip)}">${escapeHtml(label)}</span>`
    );
  }
  if (isFallback) {
    badges.push(
      `<span class="badge badge-warn installed-runner-badge">${escapeHtml(
        t('runners:badge.fallback', { defaultValue: 'Fallback' })
      )}</span>`
    );
  }
  return badges.join(' ');
}

/**
 * Returns the badge marking a runner that the system provides (CachyOS
 * packages, Steam compatibility tools) instead of one we installed. Such
 * runners are usable but read-only — the package manager owns them.
 *
 * @param {{system?: boolean, origin?: string}} runner - Entry from scan_runners
 * @returns {string} HTML string, empty for runners installed by this app
 */
function renderSystemRunnerBadge(runner) {
  if (!runner?.system) return '';
  const label = runner.origin || t('runners:badge.systemRunner');
  return `<span class="badge badge-neutral installed-runner-badge" data-tooltip="${escapeHtml(
    t('runners:tooltip.systemRunner')
  )}">${escapeHtml(label)}</span>`;
}

/**
 * Renders the detail line below a runner name: size on disk, install date,
 * wine version and origin. Returns an empty string until `get_runner_details`
 * has delivered the data, and silently omits values that are unavailable
 * (e.g. the origin of a runner installed before provenance was recorded).
 *
 * @param {string} runnerName - Name of the installed runner
 * @returns {string} HTML string, or empty string if nothing is known yet
 */
function renderRunnerDetailLine(runnerName) {
  const d = runnerDetails[runnerName];
  if (!d) return '';

  const parts = [];

  if (d.size_bytes > 0) {
    parts.push(`<span class="installed-runner-detail">${formatSize(d.size_bytes)}</span>`);
  }
  if (d.wine_version) {
    parts.push(`<span class="installed-runner-detail">${escapeHtml(d.wine_version)}</span>`);
  }
  if (d.installed_at) {
    parts.push(`<span class="installed-runner-detail">${t('runners:label.installedAt', {
      date: formatDate(d.installed_at),
    })}</span>`);
  }
  if (d.source) {
    parts.push(`<span class="runner-source-badge">${escapeHtml(d.source)}</span>`);
  }
  if (d.layout && d.layout !== 'wine') {
    parts.push(`<span class="runner-source-badge">${escapeHtml(d.layout)}</span>`);
  }

  if (parts.length === 0) return '';
  return `<div class="installed-runner-meta">${parts.join('')}</div>`;
}

/**
 * Returns the install path of a runner as a `data-tooltip` attribute,
 * or an empty string while the details are still loading.
 *
 * @param {string} runnerName - Name of the installed runner
 * @returns {string} Attribute string ready for inlining into a tag
 */
function runnerPathTooltip(runnerName) {
  const path = runnerDetails[runnerName]?.install_path;
  return path ? ` data-tooltip="${escapeHtml(path)}"` : '';
}

function renderInstalledRunnersContent() {
  if (installedRunners.length === 0) {
    return `<div class="runner-empty-notice">${t('runners:notification.noRunnersInstalled')}</div>`;
  }

  // Filter out the active runner and display it separately
  const activeRunner = installedRunners.find(r => config.launch_working_state.runner_name === r.name);
  const otherRunners = installedRunners.filter(r => config.launch_working_state.runner_name !== r.name);

  // Display of the active runner (or notice that none is selected)
  let activeHtml;
  if (activeRunner) {
    activeHtml = `
      <div class="active-runner-display">
        <div class="active-runner-label">${t('runners:label.activeRunner')}</div>
        <div class="active-runner-name"${runnerPathTooltip(activeRunner.name)}>
          <span class="installed-runner-indicator active"></span>
          ${escapeHtml(activeRunner.name)}
          ${renderSystemRunnerBadge(activeRunner)}
          ${renderRunnerUsageBadges(activeRunner.name)}
        </div>
        ${renderRunnerDetailLine(activeRunner.name)}
      </div>
    `;
  } else {
    activeHtml = `
      <div class="active-runner-display empty">
        <div class="active-runner-label">${t('runners:label.activeRunner')}</div>
        <div class="active-runner-name-empty">${t('runners:label.noRunnerSelected')}</div>
      </div>
    `;
  }

  // Overlay during runner activation (shows spinner + name)
  let activatingHtml = '';
  if (isActivatingRunner) {
    activatingHtml = `
      <div class="runner-activating-overlay">
        <div class="runners-loading-spinner"></div>
        <span>${t('runners:status.activating', { name: escapeHtml(activatingRunnerName) })}</span>
      </div>
    `;
  }

  // List of other installed runners with select/delete actions
  let listHtml = '';
  if (otherRunners.length > 0) {
    listHtml = `
      <div class="installed-runners-list">
        ${otherRunners.map(r => `
          <div class="installed-runner-item">
            <div class="installed-runner-info">
              <div class="installed-runner-title">
                <span class="installed-runner-indicator"></span>
                <span class="installed-runner-name"${runnerPathTooltip(r.name)}>${escapeHtml(r.name)}</span>
                ${renderSystemRunnerBadge(r)}
                ${renderRunnerUsageBadges(r.name)}
              </div>
              ${renderRunnerDetailLine(r.name)}
            </div>
            <div class="installed-runner-actions">
              <button class="btn btn-secondary btn-sm btn-select-runner" data-name="${escapeHtml(r.name)}" ${isActivatingRunner ? 'disabled' : ''}>${activeStartProfileName() ? escapeHtml(t('runners:button.useInProfile', { profile: activeStartProfileName() })) : t('runners:button.select')}</button>
              ${r.system ? '' : `<button class="btn btn-ghost btn-sm btn-delete-runner" data-name="${escapeHtml(r.name)}" ${isActivatingRunner ? 'disabled' : ''}>${t('runners:button.delete')}</button>`}
            </div>
          </div>
        `).join('')}
      </div>
    `;
  }

  return activeHtml + activatingHtml + listHtml;
}

/**
 * Looks up the glibc verdict for a runner source.
 *
 * @param {string} source - Source name as shown in the tabs
 * @returns {{source: string, min_glibc: string, supported: boolean}|null}
 */
function glibcVerdictFor(source) {
  if (!glibcStatus || !glibcStatus.sources) return null;
  return glibcStatus.sources.find(s => s.source.toLowerCase() === String(source).toLowerCase()) || null;
}

/**
 * Renders the content of the "Download Runners" section.
 * Filters the available runners by the currently selected source
 * and displays them as a list with install buttons.
 *
 * @returns {string} HTML string for the section
 */
function renderDownloadRunnersContent() {
  // Only show runners from the currently selected source
  const filtered = availableRunners.filter(r => r.source === selectedSource);

  // Runners are dynamically linked against glibc. One banner for the whole
  // source rather than a badge per runner - the requirement is the same for
  // every build the source publishes.
  const glibc = glibcVerdictFor(selectedSource);
  const glibcHtml = glibc && !glibc.supported
    ? `<div class="runner-glibc-warning">${escapeHtml(
        t('runners:warning.glibcTooOld', {
          source: selectedSource,
          required: glibc.min_glibc,
          system: glibcStatus?.system_glibc || '?',
        })
      )}</div>`
    : '';

  // Display error messages from the last fetch
  const errorsHtml = fetchErrors.length > 0
    ? fetchErrors.map(e => `<div class="runner-fetch-error">${escapeHtml(e)}</div>`).join('')
    : '';

  let listHtml;
  if (filtered.length === 0 && fetchErrors.length === 0) {
    listHtml = `<div class="runner-empty-notice">${t('runners:notification.noRunnersAvailable')}</div>`;
  } else if (filtered.length === 0) {
    listHtml = '';
  } else {
    listHtml = `
      <div class="runner-available-list" id="runner-available-list">
        ${filtered.map(r => `
          <div class="runner-available-item ${r.installed ? 'installed' : ''}">
            <div class="runner-item-info">
              <span class="runner-item-name" style="white-space: normal !important; word-break: break-word !important; overflow: visible !important;">${escapeHtml(r.name)}</span>
              <span class="runner-item-meta">
                <span class="runner-source-badge">${escapeHtml(r.source)}</span>
                <span class="runner-item-size">${formatSize(r.size_bytes)}</span>
                ${r.published_at ? `<span class="runner-item-date">${formatDate(r.published_at)}</span>` : ''}
              </span>
            </div>
            ${r.installed
              ? `<span class="runner-installed-badge">${t('runners:badge.installed')}</span>`
              : `<button class="btn btn-secondary btn-sm btn-install" data-url="${escapeHtml(r.download_url)}" data-file="${escapeHtml(r.file_name)}" data-name="${escapeHtml(r.name)}" data-source="${escapeHtml(r.source)}" data-version="${escapeHtml(r.version || '')}">${t('runners:button.install')}</button>`
            }
          </div>
        `).join('')}
      </div>
    `;
  }

  return glibcHtml + errorsHtml + listHtml;
}

/**
 * Renders the DXVK status (currently installed version and found DLLs).
 *
 * @returns {string} HTML-String für den Status-Bereich
 */
function renderDxvkStatusContent() {
  if (dxvkStatus && dxvkStatus.installed) {
    return `
      <div class="dxvk-current">
        <span class="dxvk-current-label">${t('runners:label.dxvkCurrent')}</span>
        <span class="dxvk-current-version">${escapeHtml(dxvkStatus.version || t('runners:label.dxvkUnknownVersion'))}</span>
      </div>
      <div class="dxvk-dll-badges">
        ${dxvkStatus.dlls_found.map(dll => `<span class="dxvk-dll-badge">${escapeHtml(dll)}</span>`).join('')}
      </div>
    `;
  }
  return `<div class="dxvk-current"><span class="dxvk-current-label">${t('runners:label.dxvkNotInstalled')}</span></div>`;
}

/**
 * Renders the list of available DXVK releases.
 * The currently installed version is marked with a "Current" badge.
 *
 * @returns {string} HTML-String für die Release-Liste
 */
function renderDxvkReleasesContent() {
  if (dxvkReleases.length === 0) {
    return `<div class="runner-empty-notice">${t('runners:notification.noReleasesFound')}</div>`;
  }

  return `
    <div class="dxvk-releases-list">
      ${dxvkReleases.map(r => {
        const isCurrent = dxvkStatus && dxvkStatus.version === r.version;
        return `
          <div class="runner-available-item ${isCurrent ? 'installed' : ''}">
            <div class="runner-item-info">
              <span class="runner-item-name">${escapeHtml(r.version)}</span>
              <span class="runner-item-meta">
                <span class="runner-item-size">${formatSize(r.size_bytes)}</span>
              </span>
            </div>
            ${isCurrent
              ? `<span class="runner-installed-badge">${t('runners:badge.current')}</span>`
              : `<button class="btn btn-secondary btn-sm btn-install btn-install-dxvk" data-url="${escapeHtml(r.download_url)}" data-version="${escapeHtml(r.version)}">${t('runners:button.install')}</button>`
            }
          </div>
        `;
      }).join('')}
    </div>
  `;
}

/**
 * Renders the content of the "Prefix Tools" section.
 *
 * Starts with a target header that makes explicit which prefix and which
 * runner the tools operate on: the app has exactly one Wine prefix (it *is*
 * the installation path), so only the runner is actually selectable.
 * Below that: Winecfg, Wine Shell, Winetricks (GUI + quick verbs) and the
 * PowerShell installation.
 *
 * @returns {string} HTML string for the section
 */
function renderPrefixToolsContent() {
  // Guard clauses: no prefix at all, or no runner installed to run tools with
  if (!config.install_path) {
    return `<div class="runners-guard-notice-inline">${t('runners:notification.runInstallationPrefix')}</div>`;
  }
  if (installedRunners.length === 0) {
    return `<div class="runners-guard-notice-inline">${t('runners:notification.noRunnersInstalled')}</div>`;
  }

  const busy = isRunningPrefixTool ? 'disabled' : '';

  return `
    <!-- Target header: which prefix and which runner the tools act on -->
    <div class="prefix-tool-target">
      <div class="prefix-tool-target-row">
        <span class="prefix-tool-target-label">${t('runners:label.prefixPath')}</span>
        <span class="prefix-tool-target-path" data-tooltip="${escapeHtml(config.install_path)}">${escapeHtml(config.install_path)}</span>
      </div>
      <div class="prefix-tool-target-row">
        <label class="prefix-tool-target-label" for="tools-runner-select">${t('runners:label.toolsRunner')}</label>
        <select id="tools-runner-select" class="input input-sm" ${busy}>
          ${installedRunners.map(r => `
            <option value="${escapeHtml(r.name)}"${r.name === toolsRunnerName ? ' selected' : ''}>${escapeHtml(r.name)}</option>
          `).join('')}
        </select>
      </div>
      <p class="prefix-tool-target-hint">${t('runners:desc.toolsRunnerHint')}</p>
    </div>

    <div class="prefix-tool-divider"></div>

    <!-- Winecfg: Opens the Wine configuration window -->
    <div class="prefix-tool-row">
      <div class="prefix-tool-info">
        <span class="prefix-tool-name">${t('runners:label.winecfg')}</span>
        <span class="prefix-tool-hint">${t('runners:desc.winecfg')}</span>
      </div>
      <button class="btn btn-secondary btn-sm btn-install" id="btn-winecfg" ${busy}>${t('runners:button.launch')}</button>
    </div>

    <div class="prefix-tool-divider"></div>

    <!-- Wine Shell: Opens a terminal with preconfigured Wine environment -->
    <div class="prefix-tool-row">
      <div class="prefix-tool-info">
        <span class="prefix-tool-name">${t('runners:label.wineShell')}</span>
        <span class="prefix-tool-hint">${t('runners:desc.wineShell')}</span>
      </div>
      <button class="btn btn-secondary btn-sm btn-install" id="btn-wine-shell" ${busy}>
        ${isRunningPrefixTool ? t('runners:status.starting') : t('runners:button.launch')}
      </button>
    </div>

    <div class="prefix-tool-divider"></div>

    <!-- Winetricks: GUI plus one-click buttons for the most common verbs -->
    <div class="prefix-tool-row">
      <div class="prefix-tool-info">
        <span class="prefix-tool-name">${t('runners:label.winetricks')}</span>
        <span class="prefix-tool-hint">${t('runners:desc.winetricks')}</span>
      </div>
      <button class="btn btn-secondary btn-sm btn-install" id="btn-winetricks" ${busy}>${t('runners:button.openGui')}</button>
    </div>
    <div class="prefix-tool-verbs">
      <div class="prefix-tool-verbs-head">
        <span class="prefix-tool-verbs-label">${t('runners:label.quickVerbs')}</span>
        <span class="prefix-tool-verbs-hint">${t('runners:desc.quickVerbs')}</span>
      </div>
      <div class="prefix-tool-verbs-row">
        ${WINETRICKS_ACTIONS.map(renderVerbButton).join('')}
      </div>
    </div>

    <div class="prefix-tool-divider"></div>

    <!-- PowerShell: Install/refresh via Winetricks (takes several minutes).
         Stays actionable once installed: refreshing it is the documented LUG
         remedy for the "dotnet48 required" prompt during launcher installs. -->
    <div class="prefix-tool-row">
      <div class="prefix-tool-info">
        <span class="prefix-tool-name">${t('runners:label.powershell')}</span>
        <span class="prefix-tool-hint">${powershellInstalled ? t('runners:desc.powershellInstalled') : t('runners:desc.powershellNotInstalled')}</span>
      </div>
      <div class="prefix-tool-actions">
        ${powershellInstalled ? `<span class="runner-installed-badge">${t('runners:badge.installed')}</span>` : ''}
        <button class="btn btn-secondary btn-sm btn-install" id="btn-install-powershell" ${busy}>
          ${isRunningPrefixTool
            ? t('runners:status.installing')
            : (powershellInstalled ? t('runners:button.refreshPowershell') : t('runners:button.install'))}
        </button>
      </div>
    </div>

    <div class="prefix-tool-divider"></div>

    <!-- Logs: the files worth looking at when a launch fails. Paths are
         resolved by the backend; the EAC one is only known after the game
         has run once. -->
    <div class="prefix-tool-row">
      <div class="prefix-tool-info">
        <span class="prefix-tool-name">${t('runners:label.logs')}</span>
        <span class="prefix-tool-hint">${t('runners:desc.logs')}</span>
      </div>
    </div>
    ${renderLogList()}

    ${renderPrefixToolConsole()}
  `;
}

/**
 * Renders the list of troubleshooting log files.
 *
 * Files that do not exist yet stay in the list but are dimmed and have no
 * button - knowing that a log was never written is itself a diagnosis.
 *
 * @returns {string} HTML string
 */
function renderLogList() {
  if (scLogs.length === 0) {
    return `<div class="prefix-tool-logs"><span class="prefix-tool-hint">${t('runners:desc.logsNone')}</span></div>`;
  }

  return `
    <div class="prefix-tool-logs">
      ${scLogs.map(log => {
        const [kind, channel] = log.id.split(':');
        const label = channel
          ? t(`runners:log.${kind}`, { channel })
          : t(`runners:log.${kind}`);
        return `
          <div class="prefix-tool-log-row${log.exists ? '' : ' missing'}">
            <div class="prefix-tool-log-info">
              <span class="prefix-tool-log-name">${escapeHtml(label)}</span>
              <span class="prefix-tool-log-path" data-tooltip="${escapeHtml(log.path)}">${escapeHtml(log.path)}</span>
            </div>
            ${log.exists
              ? `<span class="prefix-tool-log-meta">${formatSize(log.size_bytes)}${log.modified ? ' · ' + formatDate(log.modified * 1000) : ''}</span>
                 <button class="btn btn-secondary btn-sm btn-install btn-open-log" data-path="${escapeHtml(log.path)}">${t('runners:button.openLog')}</button>`
              : `<span class="prefix-tool-log-meta">${t('runners:label.logMissing')}</span>`
            }
          </div>
        `;
      }).join('')}
    </div>
  `;
}

/**
 * Renders one Winetricks repair action.
 *
 * The button carries its own state so a click is never silent: the running
 * action keeps its label but gains a spinner, actions whose verbs are already
 * present in the prefix keep a check mark, and the rest step back.
 *
 * @param {{id: string, verbs: string[]}} action - The repair action
 * @returns {string} HTML string for the button
 */
function renderVerbButton(action) {
  const { id, verbs } = action;
  const isRunning = isRunningPrefixTool && prefixToolActivity?.label === verbActionLabel(id);
  // An action counts as done only when every verb it installs is present
  const isInstalled = verbs.every(v => installedVerbs.includes(v));

  const classes = ['btn-sm', 'btn-winetricks-verb'];
  if (isRunning) classes.push('running');
  if (isInstalled) classes.push('installed');

  const mark = isRunning
    ? '<span class="verb-spinner" aria-hidden="true"></span>'
    : (isInstalled ? '<span class="verb-check" aria-hidden="true">✓</span>' : '');

  return `
    <button class="${classes.join(' ')}" data-verb="${id}"
            data-tooltip="${escapeHtml(t(`runners:verb.${id}.tooltip`))}"
            ${isRunningPrefixTool ? 'disabled' : ''}>
      ${mark}<span class="verb-name">${escapeHtml(verbActionLabel(id))}</span>
    </button>
  `;
}

/**
 * Display label of a repair action, e.g. "vcrun2022" or "Schriftarten".
 *
 * @param {string} id - The action id
 * @returns {string} Localized label
 */
function verbActionLabel(id) {
  return t(`runners:verb.${id}.label`);
}

/**
 * Renders the console panel for prefix tool operations.
 *
 * This is the primary feedback surface for winetricks, which can sit silent
 * for minutes while downloading. The status bar names what is running and
 * counts elapsed time, so a quiet log never reads as a frozen app.
 *
 * @returns {string} HTML string, or empty string if nothing has run yet
 */
function renderPrefixToolConsole() {
  if (!prefixToolActivity) return '';

  const { label, status } = prefixToolActivity;
  const statusText = {
    running: t('runners:status.consoleRunning'),
    success: t('runners:status.consoleSuccess'),
    error: t('runners:status.consoleError'),
  }[status];

  const indicator = status === 'running'
    ? '<span class="runners-loading-spinner console-spinner" aria-hidden="true"></span>'
    : `<span class="console-dot ${status}" aria-hidden="true"></span>`;

  return `
    <div class="prefix-tool-console ${status}">
      <div class="prefix-tool-console-bar">
        ${indicator}
        <span class="console-task">${escapeHtml(label)}</span>
        <span class="console-status">${statusText}</span>
        <span class="console-elapsed" id="prefix-tool-elapsed">${formatElapsed(prefixToolElapsedMs())}</span>
      </div>
      <div class="prefix-tool-log" id="prefix-tool-log" role="log"><code>${escapeHtml(prefixToolLog.join('\n'))}</code></div>
    </div>
  `;
}

// --- Event binding ---

/**
 * Binds event listeners at the skeleton level (persist across section updates):
 * - Refresh buttons for installed/available runners and DXVK
 * - Source tab switching
 * - Add new source / import LUG sources
 * - Cancel runner installation
 *
 * @param {HTMLElement} container - The container element
 */
function bindSkeletonEvents(container) {
  // Re-scan installed runners
  const refreshInstalledBtn = document.getElementById('btn-refresh-installed');
  if (refreshInstalledBtn) {
    refreshInstalledBtn.addEventListener('click', () => {
      loadingFlags.installed = true;
      const installedSlot = document.getElementById('installed-runners-slot');
      if (installedSlot) {
        installedSlot.innerHTML = `<div class="runners-loading-state"><div class="runners-loading-spinner"></div><span>${t('runners:status.scanningRunners')}</span></div>`;
      }
      refreshInstalledBtn.disabled = true;
      refreshInstalledBtn.textContent = '...';
      fireDataFetches(container, false);
    });
  }

  // Show/hide runners the system provides
  const systemRunnersToggle = document.getElementById('chk-show-system-runners');
  if (systemRunnersToggle) {
    systemRunnersToggle.addEventListener('change', async () => {
      config.show_system_runners = systemRunnersToggle.checked;
      systemRunnersToggle.disabled = true;
      try {
        await invoke('save_config', { config });
      } catch (err) {
        logError(err, 'runners:save_config');
      }
      systemRunnersToggle.disabled = false;
      loadingFlags.installed = true;
      const installedSlot = document.getElementById('installed-runners-slot');
      if (installedSlot) {
        installedSlot.innerHTML = `<div class="runners-loading-state"><div class="runners-loading-spinner"></div><span>${t('runners:status.scanningRunners')}</span></div>`;
      }
      fireDataFetches(container, false);
    });
  }

  // Re-fetch available runners from GitHub (forces cache refresh)
  const refreshAvailableBtn = document.getElementById('btn-refresh-available');
  if (refreshAvailableBtn) {
    refreshAvailableBtn.addEventListener('click', () => {
      loadingFlags.available = true;
      const downloadSlot = document.getElementById('download-runners-slot');
      if (downloadSlot) {
        downloadSlot.innerHTML = `<div class="runners-loading-state"><div class="runners-loading-spinner"></div><span>${t('runners:status.refreshingRunners')}</span></div>`;
      }
      refreshAvailableBtn.disabled = true;
      refreshAvailableBtn.textContent = '...';
      fireDataFetches(container, true);
    });
  }

  // Add new runner source via dialog
  const addSourceBtn = document.getElementById('btn-add-source');
  if (addSourceBtn) {
    addSourceBtn.addEventListener('click', () => showAddSourceDialog(container));
  }

  // Import LUG Helper sources from the GitHub repository
  const getLugSourcesBtn = document.getElementById('btn-get-lug-sources');
  if (getLugSourcesBtn) {
    getLugSourcesBtn.addEventListener('click', () => importLugHelperSources(container));
  }

  // Re-fetch DXVK releases
  const refreshDxvkBtn = document.getElementById('btn-refresh-dxvk');
  if (refreshDxvkBtn) {
    refreshDxvkBtn.addEventListener('click', () => {
      loadingFlags.dxvkReleases = true;
      patchSection('dxvk-releases-slot', `<div class="runners-loading-state"><div class="runners-loading-spinner"></div><span>${t('runners:status.refreshing')}</span></div>`);
      fireDataFetches(container, true);
    });
  }

  // Tab switch: Shows runners from the selected source
  container.querySelectorAll('#source-tabs .source-tab').forEach(tab => {
    tab.addEventListener('click', () => {
      selectedSource = tab.dataset.source;
      container.querySelectorAll('#source-tabs .source-tab').forEach(t => t.classList.remove('active'));
      tab.classList.add('active');
      patchSection('download-runners-slot', renderDownloadRunnersContent());
      bindDownloadRunnerEvents(container);
    });
  });

  // Cancel running runner installation
  const cancelBtn = document.getElementById('btn-cancel-runner-install');
  if (cancelBtn) {
    cancelBtn.addEventListener('click', async () => {
      try { await invoke('cancel_runner_install'); } catch { /* ignore */ }
    });
  }
}

/**
 * Binds event listeners for the installed runners list
 * (select and delete buttons).
 *
 * @param {HTMLElement} container - The container element
 */
function bindInstalledRunnerEvents(container) {
  const slot = document.getElementById('installed-runners-slot');
  if (!slot) return;

  slot.querySelectorAll('.btn-select-runner').forEach(btn => {
    btn.addEventListener('click', () => selectRunner(btn.dataset.name, container));
  });

  slot.querySelectorAll('.btn-delete-runner').forEach(btn => {
    btn.addEventListener('click', () => deleteRunner(btn.dataset.name, container));
  });
}

/**
 * Binds event listeners for the download runners list (install buttons).
 *
 * @param {HTMLElement} container - The container element
 */
function bindDownloadRunnerEvents(container) {
  const slot = document.getElementById('download-runners-slot');
  if (!slot) return;

  slot.querySelectorAll('.btn-install').forEach(btn => {
    btn.addEventListener('click', () => {
      installRunner(btn.dataset, container);
    });
  });
}

/**
 * Binds event listeners for the DXVK release list (install buttons).
 *
 * @param {HTMLElement} container - The container element
 */
function bindDxvkEvents(container) {
  const slot = document.getElementById('dxvk-releases-slot');
  if (!slot) return;

  slot.querySelectorAll('.btn-install-dxvk').forEach(btn => {
    btn.addEventListener('click', () => {
      installDxvk(btn.dataset.url, btn.dataset.version, container);
    });
  });
}

/**
 * Binds event listeners for prefix tools (runner selector, Winecfg, Wine Shell,
 * Winetricks, PowerShell). Also scrolls the log window to the bottom.
 *
 * @param {HTMLElement} container - The container element
 */
function bindPrefixToolEvents(container) {
  const slot = document.getElementById('prefix-tools-slot');

  // Log rows: hand the file to the desktop's default handler
  slot?.querySelectorAll('.btn-open-log').forEach(btn => {
    btn.addEventListener('click', () => {
      invoke('open_browser', { url: btn.dataset.path })
        .catch(err => {
          logError(err, 'runners:open_log');
          showNotification(t('runners:notification.openLogFailed'), 'error');
        });
    });
  });

  // Runner selector: pure UI state, deliberately not persisted to the config
  const runnerSelect = document.getElementById('tools-runner-select');
  if (runnerSelect) {
    runnerSelect.addEventListener('change', () => {
      toolsRunnerName = runnerSelect.value;
    });
  }

  const winecfgBtn = document.getElementById('btn-winecfg');
  if (winecfgBtn) {
    winecfgBtn.addEventListener('click', launchWinecfg);
  }

  const wineShellBtn = document.getElementById('btn-wine-shell');
  if (wineShellBtn) {
    wineShellBtn.addEventListener('click', () => launchWineShell(container));
  }

  const winetricksBtn = document.getElementById('btn-winetricks');
  if (winetricksBtn) {
    winetricksBtn.addEventListener('click', () => launchWinetricks(container));
  }

  if (slot) {
    slot.querySelectorAll('.btn-winetricks-verb').forEach(btn => {
      btn.addEventListener('click', () => runWinetricksVerb(btn.dataset.verb, container));
    });
  }

  const psBtn = document.getElementById('btn-install-powershell');
  if (psBtn) {
    psBtn.addEventListener('click', () => installPowershell(container));
  }

  // Scroll log window to the end (for running operations)
  scrollPrefixLog();
}

// --- Actions ---

/**
 * Activates a runner: Saves the selection to the configuration and
 * reads the DPI setting of the new runner. Shows an overlay with
 * spinner during activation.
 *
 * @param {string} name - Name of the runner to activate
 * @param {HTMLElement} container - The container element
 */
/** Name of the start profile the working state belongs to, if any. */
function activeStartProfileName() {
  const id = config?.active_launch_profile_id;
  const p = (config?.launch_profiles || []).find((x) => x.id === id);
  return p?.name || '';
}

/** Whether the working state already differs from the saved start profile. */
function startOptionsUnsaved() {
  const id = config?.active_launch_profile_id;
  const p = (config?.launch_profiles || []).find((x) => x.id === id);
  const ws = config?.launch_working_state;
  if (!p || !ws) return false;
  return (p.body?.runner_name || '') !== (ws.runner_name || '')
    || JSON.stringify(p.body?.performance || {}) !== JSON.stringify(ws.performance || {});
}

async function selectRunner(name, container) {
  if (isActivatingRunner) return;
  const profileName = activeStartProfileName();
  // The runner goes straight into the active start profile. That commits the
  // whole working state, so ask first if other start options are unsaved.
  if (profileName && startOptionsUnsaved()) {
    const ok = await confirm(t('runners:confirm.saveOthers', { profile: profileName }), {
      title: t('runners:confirm.saveOthersTitle'),
      okLabel: t('runners:confirm.saveOthersOk'),
    });
    if (!ok) return;
  }
  isActivatingRunner = true;
  activatingRunnerName = name;

  // Immediately show the activation state (spinner)
  patchSection('installed-runners-slot', renderInstalledRunnersContent());
  bindInstalledRunnerEvents(container);

  config.launch_working_state.runner_name = name;
  try {
    await invoke('save_config', { config });
    // Load DPI value for the new runner
    try {
      currentDpi = await invoke('get_dpi', { basePath: config.install_path, runnerName: name });
    } catch {
      currentDpi = 96;
    }
    if (profileName) {
      await invoke('update_launch_profile', { id: config.active_launch_profile_id });
      config = await invoke('load_config');
    }
    showNotification(
      profileName
        ? t('runners:notification.runnerSetForProfile', { runner: name, profile: profileName })
        : t('runners:notification.runnerSet', { runner: name }),
      'success',
    );
  } catch (err) {
    console.error('Failed to save config:', err);
    showNotification(t('runners:notification.runnerSetFailed', { error: String(err) }), 'error');
  }

  isActivatingRunner = false;
  activatingRunnerName = '';

  // Update installed runners and prefix tools
  patchSection('installed-runners-slot', renderInstalledRunnersContent());
  bindInstalledRunnerEvents(container);
  patchSection('prefix-tools-slot', renderPrefixToolsContent());
  bindPrefixToolEvents(container);
}

/**
 * Shows a dialog for adding a new runner source.
 * The user enters a name and GitHub API URL.
 * After adding, the tabs and runner list are updated.
 *
 * @param {HTMLElement} container - The container element
 */
async function showAddSourceDialog(container) {
  const name = await customPrompt(t('runners:dialog.addSourceName'), {
    title: t('runners:dialog.addSourceTitle'),
    placeholder: t('runners:dialog.addSourceNamePlaceholder')
  });
  if (!name || !name.trim()) return;

  const apiUrl = await customPrompt(t('runners:dialog.addSourceUrl'), {
    title: t('runners:dialog.addSourceUrlTitle'),
    placeholder: t('runners:dialog.addSourceUrlPlaceholder')
  });
  if (!apiUrl || !apiUrl.trim()) return;

  try {
    const result = await invoke('add_runner_source_from_github', {
      name: name.trim(),
      apiUrl: apiUrl.trim()
    });

    if (result.success) {
      showNotification(result.message, 'success');

      // Reload config to get updated runner_sources
      const cfg = await invoke('load_config');
      if (cfg && cfg.runner_sources && cfg.runner_sources.length > 0) {
        config = cfg;
        availableSources = sortSources(cfg.runner_sources.map(s => s.name));
        if (!selectedSource || !availableSources.includes(selectedSource)) {
          selectedSource = availableSources[0] || 'LUG';
        }
        // Re-render source tabs and bind event listeners
        const tabsContainer = container.querySelector('#source-tabs');
        if (tabsContainer) {
          tabsContainer.innerHTML = availableSources.map(s => `
            <button class="source-tab ${selectedSource === s ? 'active' : ''}" data-source="${s}">${s}</button>
          `).join('');

          tabsContainer.querySelectorAll('.source-tab').forEach(tab => {
            tab.addEventListener('click', () => {
              selectedSource = tab.dataset.source;
              tabsContainer.querySelectorAll('.source-tab').forEach(t => t.classList.remove('active'));
              tab.classList.add('active');
              patchSection('download-runners-slot', renderDownloadRunnersContent());
              bindDownloadRunnerEvents(container);
            });
          });
        }
      }

      // Reload runner list with forced refresh
      loadingFlags.available = true;
      patchSection('download-runners-slot', `<div class="runners-loading-state"><div class="runners-loading-spinner"></div><span>${t('runners:status.refreshing')}</span></div>`);
      fireDataFetches(container, true);
    } else {
      showNotification(result.message, 'error');
    }
  } catch (err) {
    showNotification(t('runners:error.failedAddSource', { error: err }), 'error');
  }
}

/**
 * Imports runner sources from the LUG Helper GitHub repository.
 * Updates the source tabs and reloads the runner list.
 *
 * @param {HTMLElement} container - The container element
 */
async function importLugHelperSources(container) {
  try {
    const result = await invoke('import_lug_helper_sources');

    showNotification(result.message, 'success');

    // Reload config for updated runner_sources
    const cfg = await invoke('load_config');
    if (cfg && cfg.runner_sources && cfg.runner_sources.length > 0) {
      config = cfg;
      availableSources = sortSources(cfg.runner_sources.map(s => s.name));
      if (!selectedSource || !availableSources.includes(selectedSource)) {
        selectedSource = availableSources[0] || 'LUG';
      }
      // Update source tabs
      const tabsContainer = container.querySelector('#source-tabs');
      if (tabsContainer) {
        tabsContainer.innerHTML = availableSources.map(s => `
          <button class="source-tab ${selectedSource === s ? 'active' : ''}" data-source="${s}">${s}</button>
        `).join('');

        tabsContainer.querySelectorAll('.source-tab').forEach(tab => {
          tab.addEventListener('click', () => {
            selectedSource = tab.dataset.source;
            tabsContainer.querySelectorAll('.source-tab').forEach(t => t.classList.remove('active'));
            tab.classList.add('active');
            patchSection('download-runners-slot', renderDownloadRunnersContent());
            bindDownloadRunnerEvents(container);
          });
        });
      }
    }

    // Force reload runner list
    loadingFlags.available = true;
    patchSection('download-runners-slot', `<div class="runners-loading-state"><div class="runners-loading-spinner"></div><span>${t('runners:status.refreshing')}</span></div>`);
    fireDataFetches(container, true);
  } catch (err) {
    showNotification(t('runners:error.failedImportLug', { error: err }), 'error');
  }
}

/**
 * Deletes an installed runner from the file system.
 * The currently active runner cannot be deleted.
 * After deletion, both lists (installed/available) are updated.
 *
 * @param {string} name - Name of the runner to delete
 * @param {HTMLElement} container - The container element
 */
async function deleteRunner(name, container) {
  // Cannot delete the active runner
  if (config.launch_working_state.runner_name === name) return;

  // Deleting removes the files for good, and other launch profiles or the
  // fallback may still point at this runner: say so before doing it.
  const users = (config?.launch_profiles || [])
    .filter((p) => p?.body?.runner_name === name)
    .map((p) => p.name);
  let message = t('runners:confirm.delete', { name });
  if (users.length > 0) message += '\n\n' + t('runners:confirm.deleteUsedBy', { profiles: users.join(', ') });
  if (config?.fallback_runner === name) message += '\n\n' + t('runners:confirm.deleteFallback');
  const ok = await confirm(message, {
    title: t('runners:confirm.deleteTitle'),
    okLabel: t('runners:button.delete'),
    kind: 'warning',
  });
  if (!ok) return;

  try {
    await invoke('delete_runner', { runnerName: name, basePath: config.install_path });
    // Remove from the local list
    installedRunners = installedRunners.filter(r => r.name !== name);
    // Reset "installed" flag in the available list
    availableRunners = availableRunners.map(r =>
      r.name === name ? { ...r, installed: false } : r
    );
    delete runnerDetails[name];
  } catch (err) {
    console.error('Failed to delete runner:', err);
    showNotification(t('runners:notification.deleteFailed', { error: String(err) }), 'error');
  }
  // Fall back to another runner if the deleted one was selected for the tools
  syncToolsRunner(container);

  // Update both sections
  patchSection('installed-runners-slot', renderInstalledRunnersContent());
  bindInstalledRunnerEvents(container);
  patchSection('download-runners-slot', renderDownloadRunnersContent());
  bindDownloadRunnerEvents(container);
}

/**
 * Installs a runner: Downloads the archive and extracts it.
 * Shows a progress overlay with download percentage and extraction status.
 * Receives progress events via the Tauri event listener 'runner-download-progress'.
 *
 * @param {{url: string, file: string, name: string, source: string, version: string}} runner
 *   Dataset of the clicked install button
 * @param {HTMLElement} container - The container element
 */
async function installRunner(runner, container) {
  if (isInstallingRunner) return;

  // A runner built against a newer glibc fails at launch with an opaque
  // "could not load ntdll.so" error, so say it plainly before downloading.
  // Not a hard block: the verdict is per source, and the user may know better.
  const glibc = glibcVerdictFor(runner.source);
  if (glibc && !glibc.supported) {
    const proceed = await confirm(
      t('runners:warning.glibcTooOld', {
        source: runner.source,
        required: glibc.min_glibc,
        system: glibcStatus?.system_glibc || '?',
      }),
      { title: t('runners:warning.glibcTitle'), kind: 'warning' }
    );
    if (!proceed) return;
  }

  isInstallingRunner = true;

  const { url: downloadUrl, file: fileName, name: displayName } = runner;

  // Show and initialize progress overlay
  const overlay = document.getElementById('runner-install-overlay');
  const nameEl = document.getElementById('install-runner-name');
  const fillEl = document.getElementById('install-progress-fill');
  const statusEl = document.getElementById('install-status');

  if (overlay) overlay.style.display = '';
  if (nameEl) nameEl.textContent = displayName;
  if (fillEl) { fillEl.style.width = '0%'; fillEl.classList.remove('extracting'); }
  if (statusEl) statusEl.textContent = t('runners:status.startingDownload');

  // Clean up previous listener
  if (unlistenRunnerProgress) { unlistenRunnerProgress(); unlistenRunnerProgress = null; }

  try {
    // Receive progress events from the Rust backend and update the UI
    unlistenRunnerProgress = await listen('runner-download-progress', (event) => {
      const p = event.payload;
      const fill = document.getElementById('install-progress-fill');
      const status = document.getElementById('install-status');
      if (!fill || !status) return;

      if (p.phase === 'downloading') {
        // Download phase: Update progress bar and size display
        fill.classList.remove('extracting');
        fill.style.width = `${p.percent.toFixed(1)}%`;
        status.textContent = t('runners:status.downloading', { downloaded: formatSize(p.bytes_downloaded), total: formatSize(p.total_bytes) });
      } else if (p.phase === 'extracting') {
        // Extraction phase: Pulsing progress bar
        fill.style.width = '100%';
        fill.classList.add('extracting');
        status.textContent = t('runners:status.extracting');
      } else if (p.phase === 'complete') {
        fill.style.width = '100%';
        fill.classList.remove('extracting');
        status.textContent = t('runners:status.installComplete');
      } else if (p.phase === 'error') {
        fill.classList.remove('extracting');
        status.textContent = p.message;
      }
    });
  } catch { /* listen failed */ }

  try {
    // source/version are recorded in the runner directory so the installed
    // list can show where the build came from later on
    await invoke('install_runner', {
      downloadUrl,
      fileName,
      basePath: config.install_path,
      source: runner.source || null,
      version: runner.version || null,
    });
  } catch (err) {
    if (statusEl) statusEl.textContent = t('runners:error.prefix', { message: err });
  }

  // Clean up: Remove listener and release installation lock
  if (unlistenRunnerProgress) { unlistenRunnerProgress(); unlistenRunnerProgress = null; }
  isInstallingRunner = false;

  // Hide overlay after a short delay (so "Complete" remains visible)
  await delay(1200);
  if (overlay) overlay.style.display = 'none';

  // Re-scan installed runners and update "installed" flags
  try {
    const scanResult = await invoke('scan_runners', { basePath: config.install_path });
    installedRunners = scanResult.runners || [];
    const installedNames = new Set(installedRunners.map(r => r.name));
    availableRunners = availableRunners.map(r => ({ ...r, installed: installedNames.has(r.name) }));
  } catch { /* ignore */ }

  syncToolsRunner(container);
  refreshRunnerDetails(container);

  // Update both lists
  patchSection('installed-runners-slot', renderInstalledRunnersContent());
  bindInstalledRunnerEvents(container);
  patchSection('download-runners-slot', renderDownloadRunnersContent());
  bindDownloadRunnerEvents(container);
}

/**
 * Reloads the per-runner details (size, install date, wine version, origin)
 * and patches the installed runners list once they arrive.
 *
 * @param {HTMLElement} container - The container element
 */
function refreshRunnerDetails(container) {
  invoke('get_runner_details', { basePath: config.install_path }).then(details => {
    if (activeContainer !== container) return;
    runnerDetails = Object.fromEntries((details || []).map(d => [d.name, d]));
    patchSection('installed-runners-slot', renderInstalledRunnersContent());
    bindInstalledRunnerEvents(container);
  }).catch(err => logError(err, 'runners:get_runner_details'));
}

/**
 * Installs a DXVK version: Downloads the archive, extracts it,
 * and copies the DLLs into the Wine prefix. Shows a progress overlay.
 *
 * @param {string} downloadUrl - Download URL of the DXVK archive
 * @param {string} version - Version number (e.g. "2.3")
 * @param {HTMLElement} container - The container element
 */
async function installDxvk(downloadUrl, version, container) {
  if (isInstallingDxvk) return;
  isInstallingDxvk = true;

  // Show DXVK installation overlay
  const overlay = document.getElementById('dxvk-install-overlay');
  const nameEl = document.getElementById('dxvk-install-name');
  const fillEl = document.getElementById('dxvk-progress-fill');
  const statusEl = document.getElementById('dxvk-install-status');

  if (overlay) overlay.style.display = '';
  if (nameEl) nameEl.textContent = `DXVK ${version}`;
  if (fillEl) fillEl.style.width = '0%';
  if (statusEl) statusEl.textContent = t('runners:status.startingDownload');

  if (unlistenDxvkProgress) { unlistenDxvkProgress(); unlistenDxvkProgress = null; }

  try {
    // Receive progress events for DXVK installation
    unlistenDxvkProgress = await listen('dxvk-progress', (event) => {
      const p = event.payload;
      const fill = document.getElementById('dxvk-progress-fill');
      const status = document.getElementById('dxvk-install-status');
      if (!fill || !status) return;

      fill.style.width = `${p.percent.toFixed(1)}%`;
      status.textContent = p.message;

      // Extraction phase: Pulsing bar
      if (p.phase === 'extracting') {
        fill.classList.add('extracting');
      } else {
        fill.classList.remove('extracting');
      }
    });
  } catch { /* listen failed */ }

  try {
    await invoke('install_dxvk', { downloadUrl, version, basePath: config.install_path });
  } catch (err) {
    if (statusEl) statusEl.textContent = t('runners:error.prefix', { message: err });
    // The page is drawn again below, which removes the status text
    showNotification(t('runners:error.prefix', { message: err }), 'error');
  }

  if (unlistenDxvkProgress) { unlistenDxvkProgress(); unlistenDxvkProgress = null; }
  isInstallingDxvk = false;

  await delay(1200);

  // Re-detect DXVK version after installation
  try {
    dxvkStatus = await invoke('detect_dxvk_version', { basePath: config.install_path });
  } catch { /* ignore */ }

  // Update status and release list
  patchSection('dxvk-status-slot', renderDxvkStatusContent());
  patchSection('dxvk-releases-slot', renderDxvkReleasesContent());
  bindDxvkEvents(container);
  if (overlay) overlay.style.display = 'none';
}

/**
 * Base arguments every prefix tool command needs: the single Wine prefix
 * (which is the installation path) and the runner picked in the tools header.
 *
 * @returns {{basePath: string, runnerName: string}|null} Arguments, or null if unusable
 */
function prefixToolArgs() {
  if (!config || !config.install_path || !toolsRunnerName) return null;
  return { basePath: config.install_path, runnerName: toolsRunnerName };
}

/**
 * Re-renders the prefix tools section and rebinds its event listeners.
 *
 * @param {HTMLElement} container - The container element
 */
function refreshPrefixTools(container) {
  patchSection('prefix-tools-slot', renderPrefixToolsContent());
  bindPrefixToolEvents(container);
}

/**
 * Launches the Winecfg window for the runner selected in the tools header.
 * Winecfg is the standard configuration tool for Wine.
 */
async function launchWinecfg() {
  const args = prefixToolArgs();
  if (!args) return;
  try {
    await invoke('run_winecfg', args);
  } catch (err) {
    console.error('Failed to launch winecfg:', err);
  }
}

/**
 * Opens a terminal with a preconfigured Wine shell.
 * The shell has all necessary environment variables (WINEPREFIX, PATH) set.
 *
 * @param {HTMLElement} container - The container element
 */
async function launchWineShell(container) {
  const args = prefixToolArgs();
  if (!args) return;
  isRunningPrefixTool = true;
  refreshPrefixTools(container);

  try {
    await invoke('launch_wine_shell', args);
  } catch (err) {
    console.error('Failed to launch wine shell:', err);
    showNotification(t('runners:error.failedLaunchWineShell', { error: err }), 'error');
  } finally {
    isRunningPrefixTool = false;
    refreshPrefixTools(container);
  }
}

/**
 * Opens the graphical Winetricks menu for the selected runner and prefix.
 * Winetricks runs detached, so the command returns as soon as its window is up.
 *
 * @param {HTMLElement} container - The container element
 */
async function launchWinetricks(container) {
  const args = prefixToolArgs();
  if (!args || isRunningPrefixTool) return;
  isRunningPrefixTool = true;
  refreshPrefixTools(container);

  try {
    await invoke('run_winetricks', args);
  } catch (err) {
    console.error('Failed to launch winetricks:', err);
    showNotification(t('runners:error.winetricksFailed', { error: err }), 'error');
  } finally {
    isRunningPrefixTool = false;
    refreshPrefixTools(container);
  }
}

/**
 * Sets the DPI setting in the Wine prefix (affects scaling of Wine windows).
 *
 * @param {number} dpi - The desired DPI value (e.g. 96, 120, 144)
 * @param {HTMLElement} container - The container element
 */
async function setDpi(dpi, container) {
  const args = prefixToolArgs();
  if (!args) return;
  try {
    await invoke('set_dpi', { ...args, dpi });
    currentDpi = dpi;
  } catch (err) {
    console.error('Failed to set DPI:', err);
  }
  refreshPrefixTools(container);
}

/**
 * Runs a long prefix tool command while streaming its output into the log window.
 *
 * Shared by the PowerShell installation and the Winetricks quick verbs: both
 * take minutes and report progress via `prefix-tool-log` events.
 *
 * @param {string} command - Tauri command name to invoke
 * @param {Object} extraArgs - Additional arguments merged into the base args
 * @param {HTMLElement} container - The container element
 * @param {function(Error): string} errorMessage - Builds the log line for a failure
 * @returns {Promise<boolean>} True if the command completed successfully
 */
async function runStreamingPrefixTool(command, extraArgs, container, errorMessage, taskLabel) {
  const args = prefixToolArgs();
  if (!args || isRunningPrefixTool) return false;

  isRunningPrefixTool = true;
  // Seed the log so the console has content the moment it appears - an empty
  // box would read as "nothing happened" during winetricks' silent phases.
  prefixToolLog = [t('runners:status.consoleStarted', { task: taskLabel })];
  startPrefixToolActivity(taskLabel);
  refreshPrefixTools(container);

  if (unlistenPrefixLog) { unlistenPrefixLog(); unlistenPrefixLog = null; }

  try {
    // Receive log lines from the backend and append to the display
    unlistenPrefixLog = await listen('prefix-tool-log', (event) => {
      const line = event.payload;
      prefixToolLog.push(line);
      appendPrefixLogLine(line);
    });
  } catch { /* listen failed */ }

  let success = false;
  try {
    await invoke(command, { ...args, ...extraArgs });
    prefixToolLog.push(t('runners:status.done'));
    success = true;
  } catch (err) {
    prefixToolLog.push(errorMessage(err));
  }

  if (unlistenPrefixLog) { unlistenPrefixLog(); unlistenPrefixLog = null; }
  isRunningPrefixTool = false;
  endPrefixToolActivity(success);
  return success;
}

// --- Prefix tool activity tracking ---

/**
 * Marks the start of a prefix tool operation and starts the elapsed-time ticker.
 *
 * @param {string} label - What is running, shown in the console status bar
 */
function startPrefixToolActivity(label) {
  prefixToolActivity = { label, status: 'running', startedAt: Date.now(), endedAt: null };
  stopPrefixToolTicker();
  // Update only the elapsed field, so streaming log lines and scroll position
  // survive - a full re-render every second would fight the user.
  prefixToolTicker = setInterval(() => {
    const el = document.getElementById('prefix-tool-elapsed');
    if (el) el.textContent = formatElapsed(prefixToolElapsedMs());
  }, 1000);
}

/**
 * Marks the current operation as finished and freezes the elapsed time.
 *
 * @param {boolean} success - Whether the operation completed successfully
 */
function endPrefixToolActivity(success) {
  stopPrefixToolTicker();
  if (!prefixToolActivity) return;
  prefixToolActivity.status = success ? 'success' : 'error';
  prefixToolActivity.endedAt = Date.now();
}

/** Stops the elapsed-time ticker if one is running. */
function stopPrefixToolTicker() {
  if (prefixToolTicker !== null) {
    clearInterval(prefixToolTicker);
    prefixToolTicker = null;
  }
}

/**
 * Milliseconds the current operation has been running, or took in total.
 *
 * @returns {number} Elapsed milliseconds (0 if no operation is tracked)
 */
function prefixToolElapsedMs() {
  if (!prefixToolActivity) return 0;
  return (prefixToolActivity.endedAt ?? Date.now()) - prefixToolActivity.startedAt;
}

/**
 * Formats a duration as mm:ss.
 *
 * @param {number} ms - Duration in milliseconds
 * @returns {string} Formatted duration (e.g. "01:23")
 */
function formatElapsed(ms) {
  const total = Math.max(0, Math.floor(ms / 1000));
  const minutes = String(Math.floor(total / 60)).padStart(2, '0');
  const seconds = String(total % 60).padStart(2, '0');
  return `${minutes}:${seconds}`;
}

/**
 * Installs PowerShell via Winetricks in the Wine prefix.
 * This process takes several minutes. Progress is displayed via
 * Tauri events ('prefix-tool-log') in a log window.
 *
 * @param {HTMLElement} container - The container element
 */
async function installPowershell(container) {
  const success = await runStreamingPrefixTool(
    'install_powershell',
    {},
    container,
    (err) => t('runners:error.powershellError', { error: err }),
    t('runners:label.powershell')
  );

  // Update PowerShell status after a successful installation
  if (success) {
    try {
      powershellInstalled = await invoke('detect_powershell', { basePath: config.install_path });
    } catch { /* ignore */ }
  }

  refreshPrefixTools(container);
}

/**
 * Installs a single Winetricks verb (e.g. "corefonts") in the Wine prefix.
 * The backend only accepts verbs from the quick-verb allowlist.
 *
 * @param {string} verb - The Winetricks verb to install
 * @param {HTMLElement} container - The container element
 */
async function runWinetricksVerb(actionId, container) {
  if (!WINETRICKS_ACTIONS.some(a => a.id === actionId)) return;

  const success = await runStreamingPrefixTool(
    'run_winetricks_verb',
    { verb: actionId },
    container,
    (err) => t('runners:error.winetricksFailed', { error: err }),
    verbActionLabel(actionId)
  );

  // Re-read the winetricks log so the verb keeps a check mark from now on
  if (success) {
    await refreshInstalledVerbs();
  }

  refreshPrefixTools(container);
}

/**
 * Reloads the list of Winetricks verbs already installed in the prefix.
 * Optional - a failure just means no check marks are shown.
 *
 * @returns {Promise<void>}
 */
async function refreshInstalledVerbs() {
  try {
    installedVerbs = await invoke('detect_winetricks_verbs', { basePath: config.install_path });
  } catch (err) {
    logError(err, 'runners:detect_winetricks_verbs');
  }
}

/**
 * Appends a new log line to the prefix tool log window.
 *
 * @param {string} text - The log line to append
 */
function appendPrefixLogLine(text) {
  const logEl = document.getElementById('prefix-tool-log');
  if (!logEl) return;
  const code = logEl.querySelector('code');
  if (code) {
    code.textContent += (code.textContent ? '\n' : '') + text;
  }
  scrollPrefixLog();
}

/**
 * Scrolls the prefix tool log window to the end,
 * so the latest output is visible.
 */
function scrollPrefixLog() {
  const logEl = document.getElementById('prefix-tool-log');
  if (logEl) logEl.scrollTop = logEl.scrollHeight;
}

// --- Helper functions ---

/**
 * Formats a file size in bytes into a human-readable representation (KB, MB, GB).
 *
 * @param {number} bytes - The size in bytes
 * @returns {string} Formatted size (e.g. "42.5 MB")
 */
function formatSize(bytes) {
  if (bytes === 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB'];
  const i = Math.floor(Math.log(bytes) / Math.log(1024));
  const val = bytes / Math.pow(1024, i);
  return `${val.toFixed(i > 0 ? 1 : 0)} ${units[i]}`;
}

/**
 * Formats a Unix timestamp into a human-readable date/time format.
 *
 * @param {number} timestamp - Unix timestamp in seconds
 * @returns {string} Formatted date (e.g. "12.03.26, 14:30") or "Never"
 */
function formatCacheTime(timestamp) {
  if (!timestamp) return t('runners:label.cachedNever');
  const date = new Date(timestamp * 1000);
  return date.toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' });
}

/**
 * Formats a timestamp as a short date in the current UI language.
 *
 * @param {string|number} timestamp - RFC 3339 string (e.g. "2026-03-20T10:00:00Z")
 *   or milliseconds since the epoch
 * @returns {string} Localized short date, or an empty string if unparseable
 */
function formatDate(timestamp) {
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleDateString(getCurrentLanguage(), { dateStyle: 'medium' });
}



/**
 * Creates a Promise that resolves after the specified time.
 * Used for short UI delays (e.g. so "Complete" remains visible).
 *
 * @param {number} ms - Delay in milliseconds
 * @returns {Promise<void>}
 */
function delay(ms) {
  return new Promise(resolve => setTimeout(resolve, ms));
}
