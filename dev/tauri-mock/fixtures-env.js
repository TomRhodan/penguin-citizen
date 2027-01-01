/*
 * Synthetic data for the Spielversionen page (src/pages/environments/).
 * Filled in separately so fixtures.js stays readable. Invented values only.
 *
 * Shapes follow the Rust structs in src-tauri/src (sc_config/mod.rs,
 * action_definitions.rs, binding_capture.rs, localization.rs, blueprints.rs).
 *
 * Note: fixtures.js defines load_active_profiles as { LIVE: 'Default', ... }
 * and wins on duplicate keys, so the active LIVE backup must have id 'Default'.
 */


// ── Devices ──────────────────────────────────────────────────────────────

const STICK = 'VKB Gladiator NXT EVO R';
const THROTTLE = 'Thrustmaster TWCS Throttle';

const deviceMap = [
  { product_name: STICK, device_type: 'joystick', sc_guid: '{0200231D-0000-0000-0000-504944564944}', sc_instance: 1, alias: 'Stick rechts' },
  { product_name: THROTTLE, device_type: 'joystick', sc_guid: '{B687044F-0000-0000-0000-504944564944}', sc_instance: 2, alias: null },
];

const axes = (names) => names.map((n) => ({ name: n, label: n.toUpperCase() }));

const deviceTuning = [
  {
    product: STICK, device_type: 'joystick', instance: 1,
    axis_options: [
      { input: 'x', deadzone: 0.03, saturation: 1.0 },
      { input: 'y', deadzone: 0.03, saturation: 1.0 },
      { input: 'rotz', deadzone: 0.08, saturation: 0.95 },
    ],
    tuning: [
      { name: 'flight_move_pitch', invert: 1, exponent: 1.5, sensitivity: 1.0 },
      { name: 'flight_move_yaw', invert: 0, exponent: 1.2, sensitivity: 0.9 },
      { name: 'flight_move_roll', invert: 0, exponent: 1.0, sensitivity: 1.0 },
    ],
  },
  {
    product: THROTTLE, device_type: 'joystick', instance: 2,
    axis_options: [
      { input: 'z', deadzone: 0.0, saturation: 1.0 },
      { input: 'rotx', deadzone: 0.05, saturation: 1.0 },
    ],
    tuning: [
      { name: 'flight_move_strafe_lateral', invert: 0, exponent: 1.0, sensitivity: 1.0 },
      { name: 'flight_move_strafe_vertical', invert: 0, exponent: 1.0, sensitivity: 1.0 },
    ],
  },
];

// ── Bindings ─────────────────────────────────────────────────────────────

const CATS = {
  spaceship_movement: 'Raumschiff – Flugsteuerung',
  spaceship_general: 'Raumschiff – Allgemein',
  spaceship_quantum: 'Raumschiff – Quantum',
  spaceship_targeting: 'Raumschiff – Zielerfassung & Waffen',
  player: 'Zu Fuß',
};

// [category, action, display name, inputs[], custom?]
const BINDING_ROWS = [
  ['spaceship_movement', 'v_pitch', 'Nicken', ['js1_y', 'mo1_maxis_y'], true],
  ['spaceship_movement', 'v_yaw', 'Gieren', ['js1_x', 'mo1_maxis_x'], true],
  ['spaceship_movement', 'v_roll', 'Rollen', ['js1_rotz'], true],
  ['spaceship_movement', 'v_strafe_vertical', 'Strafe hoch/runter', ['js2_rotx'], true],
  ['spaceship_movement', 'v_strafe_lateral', 'Strafe links/rechts', ['js2_x'], true],
  ['spaceship_movement', 'v_strafe_longitudinal', 'Schub vor/zurück', ['js2_z', 'kb1_w'], false],
  ['spaceship_movement', 'v_boost', 'Nachbrenner', ['kb1_lshift', 'js2_button3'], false],
  ['spaceship_movement', 'v_space_brake', 'Raumbremse', ['kb1_x', 'js2_button4'], false],
  ['spaceship_movement', 'v_ifcs_mode_shift', 'Modus wechseln (NAV/SCM)', ['kb1_b'], false],
  ['spaceship_movement', 'v_ifcs_toggle_vector_decoupling', 'Entkoppelter Modus', ['kb1_v', 'js1_button12'], true],
  ['spaceship_movement', 'v_ifcs_speed_limiter_rel', 'Geschwindigkeitsbegrenzer', ['mo1_mwheel_up'], false],
  ['spaceship_movement', 'v_strafe_up', 'Strafe hoch', ['kb1_space'], false],
  ['spaceship_movement', 'v_strafe_down', 'Strafe runter', ['kb1_lctrl'], false],
  ['spaceship_general', 'v_flightready', 'Flugbereit', ['kb1_r', 'js2_button1'], true],
  ['spaceship_general', 'v_gear_toggle', 'Fahrwerk ein/aus', ['kb1_n'], false],
  ['spaceship_general', 'v_toggle_all_doors', 'Alle Türen', ['kb1_lalt+k'], false],
  ['spaceship_general', 'v_toggle_all_doorlocks', 'Alle Türschlösser', ['kb1_lalt+l'], false],
  ['spaceship_general', 'v_lights', 'Scheinwerfer', ['kb1_l'], false],
  ['spaceship_general', 'v_eject', 'Schleudersitz', ['kb1_ralt+y'], false],
  ['spaceship_general', 'v_exit', 'Sitz verlassen', ['kb1_y'], false],
  ['spaceship_general', 'v_emergency_exit', 'Notausstieg', [], false],
  ['spaceship_quantum', 'v_quantum_toggle', 'Quantenantrieb bereit', ['kb1_b', 'js1_button6'], true],
  ['spaceship_quantum', 'v_quantum_engage', 'Quantensprung starten', ['js1_button1'], true],
  ['spaceship_quantum', 'v_starmap', 'Sternenkarte', ['kb1_f2'], false],
  ['spaceship_targeting', 'v_target_cycle_all_fwd', 'Ziel: nächstes', ['kb1_t', 'js1_button7'], false],
  ['spaceship_targeting', 'v_target_cycle_all_back', 'Ziel: vorheriges', ['kb1_lalt+t', 'js1_button8'], false],
  ['spaceship_targeting', 'v_weapon_group1', 'Waffengruppe 1 feuern', ['mo1_mouse1', 'js1_button2'], false],
  ['spaceship_targeting', 'v_weapon_group2', 'Waffengruppe 2 feuern', ['mo1_mouse2', 'js1_button3'], true],
  ['spaceship_targeting', 'v_scan_toggle', 'Scanmodus', ['kb1_tab', 'js2_button5'], false],
  ['spaceship_targeting', 'v_scan_activate', 'Scan auslösen', ['mo1_mouse1'], false],
  ['spaceship_targeting', 'v_weapon_launch_missile', 'Rakete abfeuern', ['mo1_mouse3'], false],
  ['spaceship_targeting', 'v_target_lock_selected', 'Ziel aufschalten', ['kb1_1'], false],
  ['spaceship_targeting', 'v_countermeasure_decoy', 'Täuschkörper', ['kb1_h'], false],
  ['player', 'pl_jump', 'Springen', ['kb1_space'], false],
  ['player', 'pl_crouch', 'Ducken', ['kb1_c'], false],
  ['player', 'pl_sprint', 'Sprinten', ['kb1_lshift'], false],
  ['player', 'pl_interact', 'Interagieren', ['kb1_f'], false],
  ['player', 'pl_mobiglas', 'mobiGlas', ['kb1_f1'], false],
];

const completeBindings = [];
for (const [category, action, label, inputs, custom] of BINDING_ROWS) {
  const base = { category, category_label: CATS[category], action_name: action, display_name: label, description: null };
  if (inputs.length === 0) {
    completeBindings.push({ ...base, current_input: '', device_type: 'keyboard', is_custom: false });
  }
  inputs.forEach((input, i) => {
    const device_type = input.startsWith('js') ? 'joystick' : input.startsWith('mo') ? 'mouse' : 'keyboard';
    completeBindings.push({ ...base, current_input: input, device_type, is_custom: custom && (i === 0 || device_type === 'joystick') });
  });
}

const actionDefinitions = { categories: {} };
for (const [category, action, label, inputs] of BINDING_ROWS) {
  (actionDefinitions.categories[category] ||= []).push({
    name: action, display_name: label, description: null,
    default_device: inputs[0]?.startsWith('js') ? 'joystick' : 'keyboard',
  });
}

const localizationLabels = {};
for (const [, action, label] of BINDING_ROWS) localizationLabels[`ui_C${action}`] = label;
for (const [k, v] of Object.entries(CATS)) localizationLabels[`ui_CG_${k}`] = v;

// ── Settings files ───────────────────────────────────────────────────────

const USER_CFG = [
  '; USER.cfg – verwaltet von Penguin Citizen',
  'r_VSync_disablePIAdjustment = 1',
  'sys_MaxFPS = 144',
  'sys_MaxIdleFPS = 30',
  'r_DisplayInfo = 0',
  'r_displayFrameGraph = 0',
  'q_ShaderFX = 3',
  'q_ShaderGeneral = 3',
  'q_ShaderPostProcess = 2',
  'q_ShaderShadow = 3',
  'r_TexturesStreamPoolSize = 8192',
  'r_ssdo = 2',
  'r_DepthOfField = 0',
  'r_OpticsBloom = 0',
  'r_vignetteBlur = 0',
  'r.graphicsRenderer = 1',
  '',
].join('\n');

const ATTRIBUTES = {
  Width: '2560', Height: '1440', WindowMode: '1', VSync: '0',
  Upscaling: '2', UpscalingTechnique: '1', QRCode: '0', IgnoreWindowFocus: '1', AutoDetect: '0',
  SysSpec: '3', SysSpec_ObjectDetail: '3', SysSpec_ObjectViewDistance: '4', SysSpec_TextureQuality: '4',
  SysSpec_TextureDetail: '3', SysSpec_TextureGround: '3', SysSpec_TextureFiltering: '4',
  SysSpec_ShadowMaps: '3', SysSpec_ShadowScreenSpace: '3', SysSpec_PlanetVolumetricClouds: '3',
  SysSpec_GasCloud: '3', SysSpec_Fog: '4', SysSpec_WaterSim: '2', SysSpec_WaterCaustics: '3',
  SysSpec_Particles: '3', SysSpec_Shading: '3', SysSpec_PostProcessing: '3', SysSpec_VideoComms: '2',
  HDRMaxBrightness: '1000', HDRRefWhite: '200',
  MotionBlur: '0', Sharpening: '0.6', ChromaticAberration: '0', FilmGrain: '0',
  Gamma: '1', Brightness: '0.5', Contrast: '0.52', FOV: '85', AspectModifier: '0',
  AudioMasterVolume: '0.8', AudioMusicVolume: '0.25', AudioSfxVolume: '0.9', AudioSpeechVolume: '1',
  AudioShipComputerSpeechVolume: '0.7',
  HeadtrackingToggle: '0',
};
const ATTR_HASH = '9f2c4e1a7b3d5f60';

// ── Profiles (backups) ───────────────────────────────────────────────────

const ts = (iso) => Math.floor(Date.parse(iso) / 1000);
const backupFiles = ['actionmaps.xml', 'attributes.xml', 'USER.cfg', 'controls_mappings/layout_hotas_exported.xml'];

const backupsByVersion = {
  LIVE: [
    {
      id: 'Default', created_at: '2026-12-18 20:01', timestamp: ts('2026-12-18T20:01:00Z'), version: 'LIVE',
      backup_type: 'manual', files: backupFiles, label: 'HOSAS Alltag',
      file_hashes: { 'actionmaps.xml': 'a1', 'attributes.xml': 'b2', 'USER.cfg': 'c3' },
      device_map: deviceMap, dirty: false,
    },
    {
      id: '20261201_191500', created_at: '2026-12-01 19:15', timestamp: ts('2026-12-01T19:15:00Z'), version: 'LIVE',
      backup_type: 'manual', files: backupFiles.slice(0, 3), label: 'Maus & Tastatur',
      file_hashes: {}, device_map: [], dirty: false,
    },
    {
      id: '20261115_103000', created_at: '2026-11-15 10:30', timestamp: ts('2026-11-15T10:30:00Z'), version: 'LIVE',
      backup_type: 'pre-import', files: backupFiles.slice(0, 3), label: 'Vor Import aus PTU',
      file_hashes: {}, device_map: [deviceMap[0]], dirty: false,
    },
  ],
  PTU: [
    {
      id: 'Default', created_at: '2026-12-10 21:40', timestamp: ts('2026-12-10T21:40:00Z'), version: 'PTU',
      backup_type: 'auto-post-import', files: backupFiles.slice(0, 3), label: 'Import aus LIVE',
      file_hashes: {}, device_map: deviceMap, dirty: false,
    },
  ],
};

const backupsFor = (v) => backupsByVersion[v] || [];
const findBackup = (v, bid) => backupsFor(v).find((b) => b.id === bid);

const newBackup = (v, label, type) => {
  const now = new Date();
  const id = now.toISOString().replace(/[-:T]/g, '').slice(0, 15).replace(/^(\d{8})/, '$1_');
  const b = {
    id, created_at: now.toISOString().slice(0, 16).replace('T', ' '), timestamp: Math.floor(now / 1000),
    version: v, backup_type: type, files: backupFiles.slice(0, 3), label: label || 'Neues Profil',
    file_hashes: {}, device_map: deviceMap, dirty: false,
  };
  (backupsByVersion[v] ||= []).unshift(b);
  return b;
};

// ── actionmaps.xml (parse_actionmaps → ParsedActionMaps) ─────────────────

const actionMapsByCategory = {};
for (const b of completeBindings) {
  const m = (actionMapsByCategory[b.category] ||= { name: b.category, bindings: [], actions: [] });
  if (!m.actions.some((a) => a.name === b.action_name)) m.actions.push({ name: b.action_name, label: b.display_name });
  if (b.current_input && b.is_custom) {
    const existing = m.bindings.find((x) => x.action_name === b.action_name);
    if (existing) existing.inputs.push(b.current_input);
    else m.bindings.push({ action_name: b.action_name, inputs: [b.current_input] });
  }
}

const parsedActionMaps = {
  version: '1',
  profiles: [{
    profile_name: 'default', version: '1', options_version: '2', rebind_version: '2',
    devices: [
      { device_type: 'keyboard', instance: 1, product: 'Keyboard', guid: null, tuning: [] },
      { device_type: 'mouse', instance: 1, product: 'Mouse', guid: null, tuning: [] },
      ...deviceTuning.map((d, i) => ({ device_type: 'joystick', instance: d.instance, product: d.product, guid: deviceMap[i].sc_guid, tuning: d.tuning })),
    ],
    device_options: deviceTuning.map((d) => ({ name: d.product, options: d.axis_options })),
    modifiers: null,
    action_maps: Object.values(actionMapsByCategory),
  }],
};

// ── Fixtures ─────────────────────────────────────────────────────────────

export const envFixtures = {
  // Profiles / backups
  list_backups: ({ v }) => backupsFor(v),
  check_profile_status: ({ v, bid }) => (findBackup(v, bid)
    ? {
      matched: false,
      files: [
        { file: 'actionmaps.xml', status: 'unchanged' },
        { file: 'attributes.xml', status: 'modified' },
        { file: 'USER.cfg', status: 'unchanged' },
      ],
    }
    : { matched: true, files: [] }),
  get_file_diff: ({ file }) => (file === 'attributes.xml'
    ? [
      { line_type: 'context', old_line_no: 1, new_line_no: 1, content: '<Attributes Version="1">' },
      { line_type: 'context', old_line_no: 2, new_line_no: 2, content: ' <Attr name="FOV" value="85"/>' },
      { line_type: 'remove', old_line_no: 3, new_line_no: null, content: ' <Attr name="Gamma" value="1"/>' },
      { line_type: 'add', old_line_no: null, new_line_no: 3, content: ' <Attr name="Gamma" value="1.1"/>' },
      { line_type: 'remove', old_line_no: 4, new_line_no: null, content: ' <Attr name="AudioMusicVolume" value="0.25"/>' },
      { line_type: 'add', old_line_no: null, new_line_no: 4, content: ' <Attr name="AudioMusicVolume" value="0.1"/>' },
      { line_type: 'context', old_line_no: 5, new_line_no: 5, content: '</Attributes>' },
    ]
    : [{ line_type: 'context', old_line_no: 1, new_line_no: 1, content: '; keine Unterschiede' }]),
  backup_profile: ({ v, l }) => newBackup(v, l, 'manual'),
  import_version_as_profile: ({ sourceVersion, targetVersion }) => newBackup(targetVersion, `Import aus ${sourceVersion}`, 'auto-post-import'),
  restore_profile: [],
  save_active_profile: null,
  delete_backup: ({ v, bid }) => {
    backupsByVersion[v] = backupsFor(v).filter((b) => b.id !== bid);
    return null;
  },
  update_backup_label: ({ v, bid, l }) => {
    const b = findBackup(v, bid);
    if (b) b.label = l;
    return null;
  },
  update_backup_from_sc: null,
  apply_profile_to_sc: 0,
  migrate_binding_database: false,
  reorder_profile_devices: null,
  set_profile_device_alias: ({ v, profileId, productName, alias }) => {
    const dm = findBackup(v, profileId)?.device_map.find((d) => d.product_name === productName);
    if (dm) dm.alias = alias || null;
    return null;
  },
  update_profile_device_wine_maps: null,

  // Bindings
  get_action_definitions: actionDefinitions,
  get_profile_bindings: () => ({
    bindings: completeBindings,
    stats: { total: completeBindings.length, custom: completeBindings.filter((b) => b.is_custom).length },
  }),
  parse_actionmaps: ({ v }) => (v === 'LIVE' ? parsedActionMaps : Error('actionmaps.xml not found')),
  list_exported_layouts: ({ version }) => (version === 'LIVE'
    ? [
      { filename: 'layout_hotas_exported.xml', label: 'hotas', modified: ts('2026-12-02T18:00:00Z') },
      { filename: 'layout_kbm_backup_exported.xml', label: 'kbm backup', modified: ts('2026-10-20T12:00:00Z') },
    ]
    : []),
  assign_profile_binding: null,
  remove_profile_binding: null,
  reset_profile_binding: null,

  // Input devices
  list_connected_devices: [
    { linux_uuid: '0300a3e8231d00000102000011010000', product_name: STICK, device_type: 'joystick', instance: 1 },
    { linux_uuid: '03004f0b4f04000087b6000011010000', product_name: THROTTLE, device_type: 'joystick', instance: 2 },
  ],
  list_device_axes: [
    { product_name: STICK, instance: 1, axes: axes(['x', 'y', 'rotz', 'slider1']) },
    { product_name: THROTTLE, instance: 2, axes: axes(['x', 'z', 'rotx', 'roty']) },
  ],
  start_input_capture: null,
  stop_input_capture: null,
  get_wine_axis_mappings: {},
  get_device_tuning: ({ v, profileId }) => (findBackup(v, profileId)?.device_map.length ? deviceTuning : []),
  update_device_tuning: null,

  // USER.cfg / attributes.xml
  read_user_cfg: USER_CFG,
  write_user_cfg: null,
  read_attributes_map: ATTRIBUTES,
  get_attributes_hash: ATTR_HASH,
  write_attributes_partial: null,
  read_live_sc_settings: ({ v }) => ({
    user_cfg_raw: USER_CFG.replace('sys_MaxFPS = 144', 'sys_MaxFPS = 120'),
    attributes: { ...ATTRIBUTES, Gamma: '1.1', AudioMusicVolume: '0.1' },
    devices: v === 'LIVE' ? deviceTuning : [],
    user_cfg_exists: true,
    attributes_exists: true,
    actionmaps_exists: v === 'LIVE',
  }),

  // Localization
  get_localization_labels: localizationLabels,
  fetch_remote_language_info: [
    ['rjcncpt/StarCitizen-Deutsch-INI', 'german_(germany)', 'a1b2c3d', '2026-11-30', 'hybrid'],
    ['rjcncpt/StarCitizen-Deutsch-INI', 'german_(germany)', 'a1b2c3d', '2026-11-30', 'full'],
    ['Dymerz/StarCitizen-Localization', 'french_(france)', 'b2c3d4e', '2026-11-20', null],
    ['Dymerz/StarCitizen-Localization', 'spanish_(spain)', 'c3d4e5f', '2026-10-04', null],
    ['Dymerz/StarCitizen-Localization', 'italian_(italy)', 'd4e5f6a', '2026-09-16', null],
    ['Dymerz/StarCitizen-Localization', 'portuguese_(brazil)', 'e5f6a7b', '2026-12-10', null],
  ].map(([source_repo, language_code, commit_sha, commit_date, variant]) => ({
    source_repo, language_code, commit_sha, commit_date, variant, fetched_at: '2026-12-20T11:30:00Z',
  })),
  install_localization: { success: true, message: 'Übersetzung installiert', bytes: 2_400_000 },
  remove_localization: null,
  check_blueprints_source: ({ version }) => ({
    installed_build: '4.5.0-live.10224512', channel: version || 'LIVE', matches: true,
    available_build: '4.5.0-live.10224512', mission_count: 412, generated: '2026-12-17T08:00:00Z',
  }),

  // Storage / Data.p4k
  get_data_p4k_size: 148_237_516_800,
  copy_data_p4k: null,
  abort_copy_data_p4k: null,
  move_data_p4k: null,
  link_data_p4k: null,
  create_p4k_placeholders: { created_part: true, created_p4k: false },
  create_sc_version: null,
  delete_sc_version: null,
  list_importable_versions: ({ targetVersion }) => [
    { version: 'LIVE', has_profiles: true, has_controls_mappings: true, has_custom_characters: false, profile_file_count: 3, controls_file_count: 2, character_file_count: 0, score: 5 },
    { version: 'PTU', has_profiles: true, has_controls_mappings: false, has_custom_characters: false, profile_file_count: 2, controls_file_count: 0, character_file_count: 0, score: 2 },
  ].filter((x) => x.version !== targetVersion),
};

