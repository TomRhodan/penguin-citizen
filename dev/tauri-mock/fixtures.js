/*
 * Synthetic data for the dev-only Tauri mock (see core.js). Every name,
 * path and number here is invented; none of it comes from a real machine.
 * Shapes follow the Rust structs the commands serialize (src-tauri/src).
 */

import { envFixtures } from './fixtures-env.js';

const perf = {
  esync: true, fsync: true, dxvk_async: true, mangohud: false, dxvk_hud: false,
  wayland: true, hdr: false, fsr: true, primary_monitor: 'DP-1', custom_env_vars: [
    { key: 'DXVK_FRAME_RATE', value: '144', enabled: true },
  ],
  gpu_device_filter: null, nvidia_dlss: false, nvidia_smooth_motion: false, nvidia_gsync: false,
  amd_radv_zero_vram: true, amd_nogttspill: false, in_process_gpu: false, vulkan_mailbox: false,
  enable_hdr_wsi: false, wine_cpu_topology: null, force_locale: false, input_method_xim: false,
  wine_lang: null, gl_threaded_off: false, vram_limit_mb: null, vram_report_limit: false,
  gamemode: true,
  gamescope: { enabled: false, width: null, height: null, hdr: false, force_grab_cursor: false, keyboard_grab: false, wsi_force_bypass: false },
};

const RUNNER = 'lug-wine-tkg-staging-wayland-11.16-1';

const profiles = [
  { id: 'p-default', name: 'Default Wayland', description: 'Alltag, Wayland nativ', created_at: '2026-05-02T10:13:13Z', updated_at: '2026-12-18T20:01:00Z', body: { runner_name: RUNNER, performance: perf } },
  { id: 'p-hdr', name: 'HDR Gamescope', description: 'Abends am OLED', created_at: '2026-09-11T18:40:00Z', updated_at: '2026-12-01T19:22:00Z', body: { runner_name: 'GE-Proton10-34', performance: { ...perf, hdr: true, gamescope: { ...perf.gamescope, enabled: true, hdr: true, width: 3840, height: 2160 } } } },
  { id: 'p-safe', name: 'Abgesicherter Start', description: null, created_at: '2026-10-03T09:00:00Z', updated_at: '2026-10-03T09:00:00Z', body: { runner_name: RUNNER, performance: { ...perf, wayland: false, fsr: false, dxvk_async: false } } },
];

const config = (scenario) => ({
  schema_version: 2,
  install_path: scenario === 'fresh' ? '' : '/home/pilot/Games/star-citizen',
  launch_profiles: profiles,
  active_launch_profile_id: 'p-default',
  launch_working_state: { runner_name: RUNNER, performance: perf },
  fallback_runner: 'GE-Proton10-34',
  has_seen_profile_intro: true,
  github_token: null,
  log_level: 'info',
  auto_backup_on_launch: true,
  runner_sources: [
    { name: 'LUG', api_url: 'https://api.github.com/repos/starcitizen-lug/lug-wine/releases', filter: null, enabled: true },
    { name: 'GloriousEggroll', api_url: 'https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases', filter: null, enabled: true },
  ],
  show_system_runners: true,
  check_for_updates: true,
  install_mode: 'standard',
  ui_scale: 1.0,
  language: 'de',
  telemetry_enabled: true,
  telemetry_passphrase: null,
});

const clone = (v) => JSON.parse(JSON.stringify(v));

/** Session-long config so profile actions are visible across reloads of the page state. */
let stored = null;
function store(scenario) {
  if (!stored) stored = clone(config(scenario));
  return stored;
}
function dirty(c) {
  const p = c.launch_profiles.find((x) => x.id === c.active_launch_profile_id);
  return !!p && JSON.stringify(p.body) !== JSON.stringify(c.launch_working_state);
}

const versions = [
  { version: 'LIVE', path: '/home/pilot/Games/star-citizen/drive_c/Program Files/Roberts Space Industries/StarCitizen/LIVE', has_usercfg: true, has_attributes: true, has_actionmaps: true, has_exported_layouts: true, has_custom_characters: false, has_data_p4k: true, data_p4k_size: 148_237_516_800, data_p4k_mtime: 1_797_445_200 },
  { version: 'PTU', path: '/home/pilot/Games/star-citizen/drive_c/Program Files/Roberts Space Industries/StarCitizen/PTU', has_usercfg: true, has_attributes: true, has_actionmaps: false, has_exported_layouts: false, has_custom_characters: false, has_data_p4k: true, data_p4k_size: 146_102_394_880, data_p4k_mtime: 1_797_624_300 },
];

const deck = {
  actions_enabled: true,
  running: { ok: true, error: null },
  url: 'http://127.0.0.1:47800/',
  lan_url: 'http://192.168.1.40:47800/',
  addresses: [{ ip: '192.168.1.40', iface: 'enp5s0', default_route: true }],
  bind_addr: null,
  advertised_ip: '192.168.1.40',
  port: 47800,
  public_host: null,
  devices: [
    { id: 'd1', name: 'Tablet Wohnzimmer', paired_at: '2026-12-19T19:00:00Z', last_seen: '2026-12-20T11:58:00Z', online: true },
    { id: 'd2', name: 'Handy', paired_at: '2026-12-19T19:10:00Z', last_seen: '2026-12-19T23:40:00Z', online: false },
  ],
  pairing: null,
};

const news = [
  { title: 'This Week in Star Citizen', summary: 'Ein Blick auf die Woche im Verse.', link: 'https://robertsspaceindustries.com/', category: 'Post', published: '2026-12-15', relative_time: '5d ago' },
  { title: 'Roadmap Roundup', summary: 'Die Roadmap wurde aktualisiert.', link: 'https://robertsspaceindustries.com/', category: 'Post', published: '2026-12-10', relative_time: '10d ago' },
  { title: 'Star Citizen Live: Gamedev', summary: 'Die Entwickler spielen und erklären.', link: 'https://robertsspaceindustries.com/', category: 'Video', published: '2026-12-08', relative_time: '12d ago' },
];
const lugNews = [
  { title: 'Neuer LUG-Runner 11.16', summary: 'Behebt Audio-Aussetzer unter PipeWire.', link: 'https://wiki.starcitizen-lug.org/', category: 'Game-News', published: '2026-12-12', relative_time: '8d ago' },
  { title: 'Shader-Cache nach 4.5 löschen', summary: 'Nach dem Patch hilft ein frischer Cache gegen Ruckler.', link: 'https://wiki.starcitizen-lug.org/', category: 'Game-News', published: '2026-11-30', relative_time: '20d ago' },
];

const installedRunners = [
  { name: RUNNER, bin_path: '/home/pilot/.local/share/penguin-citizen/runners/' + RUNNER + '/bin', wine_executable: 'wine', system: false, origin: 'LUG' },
  { name: 'lug-wine-tkg-staging-wayland-11.13-1', bin_path: '/runners/11.13/bin', wine_executable: 'wine', system: false, origin: 'LUG' },
  { name: 'GE-Proton10-34', bin_path: '/steam/compatibilitytools.d/GE-Proton10-34/files/bin', wine_executable: 'wine', system: true, origin: 'Steam' },
  { name: 'Proton-CachyOS Latest', bin_path: '/usr/share/steam/compatibilitytools.d/proton-cachyos/files/bin', wine_executable: 'wine', system: true, origin: 'CachyOS' },
];

export const fixtures = {
  ...envFixtures,
  app_log: null,
  get_display_info: { tauri_scale_factor: 1, gdk_backend: 'wayland', is_xwayland: false, expected_scale: 1, xft_dpi: 96, monitors: [] },
  import_lug_helper_sources: { imported: 0, message: 'Runner-Quellen sind aktuell.' },
  check_app_update: (_a, s) => (store(s).check_for_updates && s !== 'screenshots'
    ? { version: '9.9.9', url: 'https://github.com/TomRhodan/penguin-citizen/releases' }
    : null),
  get_system_locale: 'de',
  load_config: (_a, s) => clone(store(s)),
  save_config: ({ config: c }) => { stored = clone(c); return null; },
  switch_launch_profile: ({ id, force }, s) => {
    const c = store(s);
    if (!force && dirty(c)) throw 'DIRTY: working state differs from active profile';
    const p = c.launch_profiles.find((x) => x.id === id);
    if (!p) throw 'Profile not found';
    c.active_launch_profile_id = id;
    c.launch_working_state = clone(p.body);
    return null;
  },
  update_launch_profile: ({ id }, s) => {
    const c = store(s);
    const p = c.launch_profiles.find((x) => x.id === id);
    p.body = clone(c.launch_working_state);
    p.updated_at = new Date().toISOString();
    return null;
  },
  revert_launch_working_state: (_a, s) => {
    const c = store(s);
    c.launch_working_state = clone(c.launch_profiles.find((x) => x.id === c.active_launch_profile_id).body);
    return null;
  },
  create_launch_profile: ({ name }, s) => {
    const c = store(s);
    const now = new Date().toISOString();
    c.launch_profiles.push({ id: `p-${Date.now()}`, name, description: null, created_at: now, updated_at: now, body: clone(c.launch_working_state) });
    return null;
  },
  rename_launch_profile: ({ id, newName }, s) => { store(s).launch_profiles.find((x) => x.id === id).name = newName; return null; },
  update_profile_description: ({ id, description }, s) => { store(s).launch_profiles.find((x) => x.id === id).description = description; return null; },
  duplicate_launch_profile: ({ id, newName }, s) => {
    const c = store(s);
    const src = c.launch_profiles.find((x) => x.id === id);
    c.launch_profiles.push({ ...clone(src), id: `p-${Date.now()}`, name: newName });
    return null;
  },
  delete_launch_profile: ({ id }, s) => {
    const c = store(s);
    if (id === c.active_launch_profile_id) throw 'Cannot delete the active profile';
    c.launch_profiles = c.launch_profiles.filter((x) => x.id !== id);
    return null;
  },
  set_fallback_runner: ({ runnerName }, s) => { store(s).fallback_runner = runnerName; return null; },
  check_needs_setup: (_a, s) => ({ needs_setup: s === 'fresh', default_path: '/home/pilot/Games/star-citizen' }),
  check_installation: (_a, s) => s === 'fresh'
    ? { installed: false, has_runner: false, runner_name: null, install_path: '', launcher_exe_exists: false, message: 'Not installed' }
    : { installed: true, has_runner: true, runner_name: RUNNER, install_path: '/home/pilot/Games/star-citizen', launcher_exe_exists: true, message: 'OK' },
  is_game_running: (_a, s) => s === 'running',
  detect_sc_versions: (_a, s) => (s === 'fresh' ? [] : versions),
  scan_runners: { runners: installedRunners, runners_dir: '/home/pilot/.local/share/penguin-citizen/runners' },
  detect_gpu_vendor: { vendor: 'amd', name: 'AMD Radeon RX 9070 XT (RADV GFX1201)' },
  detect_vulkan_devices: ['AMD Radeon RX 9070 XT (RADV GFX1201)', 'llvmpipe (LLVM 19.1.7, 256 bits)'],
  detect_monitors: [
    { name: 'DP-1', resolution: '2560x1440', primary: true, scale: 1.0 },
    { name: 'HDMI-A-1', resolution: '1920x1080', primary: false, scale: 1.0 },
  ],
  check_gamescope_installed: true,
  check_gamemode_installed: true,
  check_shader_cache_exists: (_a, s) => s !== 'problems',
  get_localization_status: (_a, s) => ({
    installed: true, language_code: 'german_(germany)', language_name: 'Deutsch', source_label: 'rjcncpt — Hybrid',
    installed_at: '2026-12-01 18:00:00', file_size: 12_100_000, cfg_language: 'german_(germany)', cfg_language_audio: 'english',
    commit_sha: 'a1b2c3d', commit_date: '2026-11-30', source_repo: 'rjcncpt/StarCitizen-Deutsch-INI', repo_url: 'https://github.com/rjcncpt/StarCitizen-Deutsch-INI',
    variant: 'hybrid', blueprints: false, _scenario: s,
  }),
  check_localization_update: (_a, s) => ({ update_available: s === 'problems', local_commit_sha: 'a1b2c3d', remote_commit_sha: s === 'problems' ? 'f9e8d7c' : 'a1b2c3d', remote_commit_date: '2026-12-18' }),
  // Same list as all_language_sources() in src-tauri/src/localization.rs.
  get_available_languages: [
    ['german_(germany)', 'Deutsch', 'DE', 'rjcncpt/StarCitizen-Deutsch-INI', 'rjcncpt — Hybrid', 'hybrid'],
    ['german_(germany)', 'Deutsch+', 'DE', 'rjcncpt/StarCitizen-Deutsch-INI', 'rjcncpt — Volle Übersetzung', 'full'],
    ['french_(france)', 'Français', 'FR', 'Dymerz/StarCitizen-Localization', 'Community Localization', null],
    ['spanish_(spain)', 'Español', 'ES', 'Dymerz/StarCitizen-Localization', 'Community Localization', null],
    ['italian_(italy)', 'Italiano', 'IT', 'Dymerz/StarCitizen-Localization', 'Community Localization', null],
    ['portuguese_(brazil)', 'Português', 'BR', 'Dymerz/StarCitizen-Localization', 'Community Localization', null],
  ].map(([language_code, language_name, flag, source_repo, source_label, variant]) => ({
    language_code, language_name, flag, source_repo, source_label, variant, repo_url: `https://github.com/${source_repo}`,
  })),
  get_shader_cache_info: [
    { sc_version: 'LIVE', sc_cache_path: '/home/pilot/.../shaders/LIVE', sc_cache_size_bytes: 1_840_000_000, sc_cache_version: '4.5.0', dxvk_cache_path: '/home/pilot/.../StarCitizen.dxvk-cache', dxvk_cache_size_bytes: 92_000_000, dxvk_cache_modified: '2026-12-19T21:00:00Z', game_build_date: '2026-12-16', is_stale: false, recommendation: 'ok', recommendation_message: 'Cache passt zur Spielversion.' },
    { sc_version: 'PTU', sc_cache_path: '/home/pilot/.../shaders/PTU', sc_cache_size_bytes: 620_000_000, sc_cache_version: '4.4.2', dxvk_cache_path: null, dxvk_cache_size_bytes: 0, dxvk_cache_modified: null, game_build_date: '2026-12-18', is_stale: true, recommendation: 'stale', recommendation_message: 'Cache ist älter als die Spielversion.' },
  ],
  fetch_rsi_news: { items: news, error: null },
  fetch_lug_news: { items: lugNews, error: null },
  fetch_server_status: (_a, s) => ({ components: [
    { name: 'Platform', status: 'operational' },
    { name: 'Persistent Universe', status: s === 'problems' ? 'degraded' : 'operational' },
    { name: 'Arena Commander', status: 'operational' },
  ], error: null }),
  fetch_community_stats: { stats: { funds: '$1,041,812,330', funds_raw: 1041812330, fans: '6,702,118', fans_raw: 6702118, vehicles: '297', vehicles_raw: 297 }, error: null },
  fetch_community_stats_history: {
    data_points: Array.from({ length: 30 }, (_, i) => ({
      funds: 1041812330 - (29 - i) * 290_000 - (i % 4) * 60_000, fans: 6702118 - (29 - i) * 640 - (i % 3) * 150,
      timestamp: new Date(Date.now() - (29 - i) * 86_400_000).toISOString(),
    })),
    error: null,
  },
  cockpit_get_state: (_a, s) => ({
    setup_done: true, demo: false, profile_id: 'p-default', profile_name: 'Default Wayland',
    enabled: true, actions_enabled: true, game_running: s === 'running', pending_restart: false,
    telemetry: s === 'running' ? 'connected' : 'waiting', deck,
  }),
  cockpit_set_profile_enabled: null,
  cockpit_reset: (_a, s) => (s === 'running' ? new Error('game_running') : {
    setup_done: false, demo: false, profile_id: 'p-default', profile_name: 'Default Wayland',
    enabled: false, actions_enabled: false, game_running: false, pending_restart: false,
    telemetry: 'off', deck: { ...deck, devices: [] },
  }),
  deck_get_state: deck,
  deck_firewall_status: { active: false, tool: 'ufw', port_open: true },
  load_active_profiles: { LIVE: 'Default', PTU: 'Default' },
  get_webkit_workaround_status: { applied: false, reason: 'notNeeded', gpu_vendor: 'amd', wayland: true },
  // Same shape as system_check.rs: `detail` is the English text, `details`
  // carries one translation key + raw values per line.
  run_system_check: (_a, s) => {
    const line = (key, text, args = {}) => ({ key, args, text });
    const check = (id, status, fixable, ...details) => ({ id, status, fixable, details, detail: details.map((d) => d.text).join('\n') });
    const map = s === 'problems' ? 65530 : 1048576;
    const clean = s === 'screenshots';
    return {
      all_passed: s !== 'problems', has_warnings: !clean,
      checks: [
        clean ? check('memory', 'pass', false, line('memorySummary', '32 GiB RAM, 32 GiB zram, 16 GiB swap', { ram: 32, zram: 32, swap: 16 })) : check('memory', 'warn', false,
          line('memorySummary', '32 GiB RAM, 16 GiB zram, 8 GiB swap', { ram: 32, zram: 16, swap: 8 }),
          line('memorySwapRecommended', 'At least 16 GiB swap is recommended to avoid out-of-memory crashes.', { size: 16 })),
        check('avx', 'pass', false, line('avxOk', 'CPU supports AVX instructions')),
        check('mapcount', s === 'problems' ? 'fail' : 'pass', s === 'problems',
          line('mapcount', `Current: ${map} (required: 1048576)`, { current: map, required: 1048576 })),
        check('filelimit', 'pass', false, line('filelimit', 'Hard limit: 524288 (required: 524288)', { current: 524288, required: 524288 })),
        check('vulkan', 'pass', false, line('vulkanInfo', 'vulkaninfo found')),
        clean ? check('joystick', 'pass', false, line('joystickOk', 'udev rules found', { path: '/etc/udev/rules.d/40-starcitizen-joystick-uaccess.rules' })) : check('joystick', 'warn', true, line('joystickMissing', 'No hidraw udev rules found.')),
        check('diskspace', 'pass', false,
          line('diskspace', '412 GB free at /home/pilot/Games (required: 100 GB)', { free: 412, path: '/home/pilot/Games', required: 100 })),
      ],
    };
  },
  fix_mapcount: { success: true, message: 'ok', message_key: 'mapcountOk', message_args: { value: 1048576 } },
  fix_filelimit: { success: true, message: 'ok', message_key: 'filelimitOk', message_args: { value: 524288 } },
  fix_joystick_rules: (_a, s) => (s === 'problems'
    ? { success: false, message: 'Authentication cancelled', message_key: 'cancelled' }
    : { success: true, message: 'Joystick udev rules installed.', message_key: 'joystickOk' }),
  check_repair_backup: (_a, s) => (s === 'problems' ? { path: '/home/pilot/Games/star-citizen_repair_backup_20261219', size_bytes: 151_600_000_000, has_game_data: true } : null),
  delete_repair_backup: [],
  restore_sc_data: null,

  validate_install_path: { valid: true, writable: true, free_space_gb: 412, space_sufficient: true, location: '/home/pilot/Games', foreign_entries: [], other_programs: [], suggested_path: null },
  // ── Wine & DXVK page ──
  load_runner_cache: { runners: [], cached_at: 0 },
  save_runner_cache: null,
  load_dxvk_cache: { releases: [], cached_at: 0 },
  save_dxvk_cache: null,
  check_runner_glibc: { system_glibc: '2.42', sources: [{ source: 'LUG', min_glibc: '2.35', supported: true }, { source: 'Kron4ek', min_glibc: '2.39', supported: true }] },
  fetch_available_runners: {
    errors: [],
    runners: [
      ['LUG', 'lug-wine-tkg-staging-wayland-11.15-1', '11.15', '2026-12-17T10:00:00Z'],
      ['LUG', 'lug-wine-tkg-staging-wayland-11.14-2', '11.14', '2026-12-08T10:00:00Z'],
      ['LUG', 'lug-wine-tkg-staging-wayland-11.13-1', '11.13', '2026-11-26T10:00:00Z'],
      ['Kron4ek', 'wine-11.15-staging-tkg-amd64-wow64', '11.15', '2026-12-16T10:00:00Z'],
      ['Kron4ek', 'wine-11.14-staging-tkg-amd64-wow64', '11.14', '2026-12-04T10:00:00Z'],
    ].map(([source, name, version, published_at]) => ({
      name, source, version, published_at,
      download_url: `https://example.invalid/${name}.tar.xz`, file_name: `${name}.tar.xz`,
      size_bytes: 312_000_000, installed: false,
    })),
  },
  get_runner_details: () => installedRunners.filter((r) => !r.system).map((r, i) => ({
    name: r.name, install_path: '/home/pilot/.local/share/penguin-citizen/runners/' + r.name,
    size_bytes: 1_050_000_000 - i * 40_000_000, installed_at: '2026-12-0' + (8 - i * 3) + 'T19:00:00Z',
    wine_version: 'wine-11.' + (15 - i * 2) + ' (Staging)', layout: 'standard', source: r.origin,
  })),
  fetch_dxvk_releases: ['2.7.1', '2.7', '2.6.2'].map((v) => ({ version: v, download_url: `https://example.invalid/dxvk-${v}.tar.gz`, file_name: `dxvk-${v}.tar.gz`, size_bytes: 9_400_000 })),
  detect_dxvk_version: { installed: true, version: '2.7', dlls_found: ['d3d9.dll', 'd3d10core.dll', 'd3d11.dll', 'dxgi.dll'] },
  get_dpi: 96,
  set_dpi: null,
  detect_powershell: false,
  detect_winetricks_verbs: ['vcrun2022', 'corefonts'],
  list_sc_logs: [
    { id: 'launcher', path: '/home/pilot/Games/star-citizen/drive_c/users/pilot/AppData/Roaming/rsilauncher/logs/log.log', exists: true, size_bytes: 412_000, modified: 1797700000 },
    { id: 'game:LIVE', path: '/home/pilot/Games/star-citizen/drive_c/Program Files/Roberts Space Industries/StarCitizen/LIVE/Game.log', exists: true, size_bytes: 2_300_000, modified: 1797760000 },
  ],
  install_runner: null, cancel_runner_install: null, delete_runner: null, install_dxvk: null,
  run_winecfg: null, launch_wine_shell: null, run_winetricks: null,
};
