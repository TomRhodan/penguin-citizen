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
 * Launch-option catalogue for the "Startoptionen" tab.
 *
 * Each switch maps to a boolean in `launch_working_state.performance`.
 * Labels and help texts stay in the `launch` namespace (unchanged keys);
 * only the grouping is new. Functions, so t() resolves at render time.
 *
 * @module pages/play/options-data
 */

import { t } from '../../i18n.js';

/** Switch definition: key → performance field, label/help keys. */
function sw(key, labelKey, helpKey, extra = {}) {
  return { key, label: t(`play:launch.option.${labelKey}`), help: t(`play:launch.tooltip.${helpKey}`), ...extra };
}

/**
 * Sections in reading order. `special` sections render their own body.
 * `vendor` limits a block to the detected GPU vendor.
 */
export function getSections() {
  return [
    {
      id: 'performance',
      title: t('play:options.section.performance'),
      intro: t('play:options.intro.performance'),
      switches: [
        sw('esync', 'esync', 'esync'),
        sw('fsync', 'fsync', 'fsync'),
        sw('dxvk_async', 'dxvkAsync', 'dxvkAsync'),
        sw('gamemode', 'gamemode', 'gamemode', { requiresTool: 'gamemode' }),
      ],
    },
    {
      id: 'display',
      title: t('play:options.section.display'),
      intro: t('play:options.intro.display'),
      switches: [
        sw('hdr', 'hdr', 'hdr'),
        sw('fsr', 'fsr', 'fsr'),
      ],
      special: ['wayland', 'gamescope'],
    },
    {
      id: 'gpu',
      title: t('play:options.section.gpu'),
      intro: t('play:options.intro.gpu'),
      vendorBlocks: [
        {
          vendor: 'nvidia',
          title: t('play:launch.option.group.nvidia'),
          switches: [
            sw('nvidia_dlss', 'nvidiaDlss', 'nvidiaDlss'),
            sw('nvidia_smooth_motion', 'nvidiaSmoothMotion', 'nvidiaSmoothMotion'),
            sw('nvidia_gsync', 'nvidiaGsync', 'nvidiaGsync'),
          ],
        },
        {
          vendor: 'amd',
          title: t('play:launch.option.group.amd'),
          switches: [
            sw('amd_radv_zero_vram', 'amdRadv', 'amdRadv'),
            sw('amd_nogttspill', 'amdNogttspill', 'amdNogttspill'),
          ],
        },
      ],
      special: ['vram'],
    },
    {
      id: 'overlays',
      title: t('play:options.section.overlays'),
      intro: t('play:options.intro.overlays'),
      switches: [
        sw('mangohud', 'mangohud', 'mangohud'),
        sw('dxvk_hud', 'dxvkHud', 'dxvkHud'),
      ],
    },
    {
      id: 'troubleshooting',
      title: t('play:options.section.troubleshooting'),
      intro: t('play:options.intro.troubleshooting'),
      switches: [
        sw('in_process_gpu', 'inProcessGpu', 'inProcessGpu', { symptom: t('play:options.symptom.inProcessGpu') }),
        sw('vulkan_mailbox', 'vulkanMailbox', 'vulkanMailbox', { symptom: t('play:options.symptom.vulkanMailbox') }),
        sw('enable_hdr_wsi', 'enableHdrWsi', 'enableHdrWsi', { symptom: t('play:options.symptom.enableHdrWsi') }),
        sw('force_locale', 'forceLocale', 'forceLocale', { symptom: t('play:options.symptom.forceLocale') }),
        sw('input_method_xim', 'inputMethodXim', 'inputMethodXim', { symptom: t('play:options.symptom.inputMethodXim') }),
        sw('gl_threaded_off', 'glThreadedOff', 'glThreadedOff', { symptom: t('play:options.symptom.glThreadedOff') }),
      ],
    },
    {
      id: 'advanced',
      title: t('play:options.section.advanced'),
      intro: t('play:options.intro.advanced'),
      special: ['devices', 'envvars'],
    },
  ];
}

/**
 * Option combinations the LUG wiki documents as harmful. Shown next to the
 * section that owns the conflict.
 */
export const OPTION_CONFLICTS = [
  { section: 'gpu', keys: ['nvidia_smooth_motion', 'nvidia_dlss'], message: 'play:launch.conflict.dlssSmoothMotion' },
  { section: 'gpu', keys: ['nvidia_smooth_motion', 'mangohud'], message: 'play:launch.conflict.mangohudSmoothMotion' },
  { section: 'gpu', keys: ['nvidia_smooth_motion', 'wayland'], message: 'play:launch.conflict.waylandSmoothMotion' },
];

/** VRAM cap presets from the LUG wiki's Nvidia troubleshooting table. */
export const VRAM_LIMIT_STEPS = [
  { gb: 12, mb: 9216 },
  { gb: 10, mb: 8192 },
  { gb: 8, mb: 6144 },
  { gb: 6, mb: 4096 },
  { gb: 4, mb: 2048 },
];

/**
 * Variables the backend sets itself (configure_wine_env()). A custom variable
 * with the same name overrides it, which gets a warning.
 */
export const BUILTIN_ENV_VARS = new Set([
  'WINEESYNC', 'WINEFSYNC', 'DXVK_ASYNC',
  'PROTON_ENABLE_HDR', 'DXVK_HDR', 'PROTON_FSR4_UPGRADE',
  'MANGOHUD', 'DXVK_HUD',
  'PROTON_ENABLE_WAYLAND', 'WAYLANDDRV_PRIMARY_MONITOR', 'PROTON_WAYLAND_MONITOR',
  'WINEPREFIX', 'WINEDLLOVERRIDES', 'WINEDEBUG', 'DISPLAY',
  '__GL_SHADER_DISK_CACHE', '__GL_SHADER_DISK_CACHE_SIZE',
  '__GL_SHADER_DISK_CACHE_PATH', '__GL_SHADER_DISK_CACHE_SKIP_CLEANUP',
  'MESA_SHADER_CACHE_DIR', 'MESA_SHADER_CACHE_MAX_SIZE',
  'PROTON_ENABLE_NGX_UPDATER',
  'DXVK_NVAPI_DRS_NGX_DLSS_SR_OVERRIDE', 'DXVK_NVAPI_DRS_NGX_DLSS_RR_OVERRIDE',
  'DXVK_NVAPI_DRS_NGX_DLSS_FG_OVERRIDE',
  'DXVK_NVAPI_DRS_NGX_DLSS_SR_OVERRIDE_RENDER_PRESET_SELECTION',
  'DXVK_NVAPI_DRS_NGX_DLSS_RR_OVERRIDE_RENDER_PRESET_SELECTION',
  'NVPRESENT_ENABLE_SMOOTH_MOTION', 'NVPRESENT_QUEUE_FAMILY',
  '__GL_GSYNC_ALLOWED', '__GL_MaxFramesAllowed',
  'radv_zero_vram', 'RADV_PERFTEST',
  'DXVK_FILTER_DEVICE_NAME', 'MESA_VK_WSI_PRESENT_MODE',
  'ENABLE_HDR_WSI', 'WINE_CPU_TOPOLOGY',
  'LC_ALL', 'LANG', 'XMODIFIERS', 'GTK_IM_MODULE', 'QT_IM_MODULE',
  '__GL_THREADED_OPTIMIZATIONS', 'GAMESCOPE_WSI_FORCE_BYPASS',
  'DXVK_CONFIG', 'VK_LOADER_LAYERS_ENABLE',
  'VK_VRAM_REPORT_LIMIT_HEAP_SIZE', 'VK_VRAM_REPORT_LIMIT_DEVICE_ID',
]);
