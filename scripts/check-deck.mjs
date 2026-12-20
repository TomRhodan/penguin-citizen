#!/usr/bin/env node
// Checks for the Remote Deck UI. Run from penguin-citizen-app/: node scripts/check-deck.mjs
//
// 1. Every i18n key the deck needs exists in locales/de/deck.json and
//    locales/en/deck.json: the layout's label_key/title_key, and one text per
//    PressStatus, TelemetryStatus and AuthFailure variant (read from the Rust
//    enums, so a new variant without a text fails here), the group titles, the
//    row labels of lamps/tanks and the deck.short.* labels. Both files have the
//    same keys.
// 2. A smoke test of the pure view helpers (blocks.js, model.js) with sample
//    protocol data. No DOM needed.

import { readFileSync } from 'node:fs';
import { strict as assert } from 'node:assert';

const read = (p) => readFileSync(new URL(`../${p}`, import.meta.url), 'utf8');
const de = JSON.parse(read('src/locales/de/deck.json'));
const en = JSON.parse(read('src/locales/en/deck.json'));
const layout = JSON.parse(read('src-tauri/src/deck/default_layout.json'));

/** snake_case names of a Rust enum's unit variants. */
function variants(file, name) {
  const src = read(file);
  const body = new RegExp(`pub enum ${name} \\{([\\s\\S]*?)\\n\\}`).exec(src)?.[1];
  assert.ok(body, `enum ${name} not found in ${file}`);
  return body
    .split('\n')
    .map((l) => l.trim())
    .filter((l) => /^[A-Z]\w*,?$/.test(l))
    .map((l) => l.replace(',', '').replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase());
}

const needed = new Set();
for (const page of layout.pages) {
  needed.add(page.title_key);
  for (const group of page.groups ?? []) needed.add(group.title_key);
  for (const block of page.blocks) {
    if (block.props?.label_key) needed.add(block.props.label_key);
    // Lamps and tanks label each row with the field's block text.
    if (['lamps', 'tanks'].includes(block.props?.style)) {
      for (const f of block.props.fields ?? []) needed.add(`deck.block.${f}`);
    }
  }
}
const layoutKeys = needed.size;
// Block labels the layout no longer uses are dead text.
for (const dict of [de, en]) {
  for (const key of Object.keys(dict)) {
    if (key.startsWith('deck.block.') && !needed.has(key)) {
      console.error(`deck.block key not used by the layout: ${key}`);
      process.exitCode = 1;
    }
  }
}
for (const v of variants('src-tauri/src/deck/actions.rs', 'PressStatus')) needed.add(`deck.press.${v}`);
for (const v of variants('src-tauri/src/telemetry/status.rs', 'TelemetryStatus')) needed.add(`deck.status.${v}`);
for (const v of variants('src-tauri/src/deck/protocol.rs', 'AuthFailure')) needed.add(`deck.pair.error.${v}`);
// Keys the JS builds from variables.
for (const k of ['deck.conn.connecting', 'deck.conn.open', 'deck.conn.closed', 'deck.press.timeout', 'deck.press.lost']) needed.add(k);
// Wake hints (wake.js reports the kind; app.js shows `deck.wake.hint_${kind}`).
for (const k of ['deck.wake.hint_ios', 'deck.wake.hint_failed', 'deck.wake.dismiss']) needed.add(k);
// Short labels of tank columns and shield faces (instruments build `deck.short.${field}`).
for (const f of ['hull', 'h2_fuel', 'qt_fuel', 'shield_front', 'shield_back', 'shield_left', 'shield_right']) needed.add(`deck.short.${f}`);
// Lamp words (instruments.js lampWord builds `deck.lamp.${level}`).
for (const l of ['nominal', 'minor', 'major', 'off', 'unknown']) needed.add(`deck.lamp.${l}`);

const problems = [];
for (const key of needed) {
  if (!(key in de)) problems.push(`missing in de: ${key}`);
  if (!(key in en)) problems.push(`missing in en: ${key}`);
}
for (const key of Object.keys(de)) if (!(key in en)) problems.push(`only in de: ${key}`);
for (const key of Object.keys(en)) if (!(key in de)) problems.push(`only in en: ${key}`);
for (const [lang, dict] of [['de', de], ['en', en]]) {
  for (const [key, text] of Object.entries(dict)) if (!String(text).trim()) problems.push(`empty in ${lang}: ${key}`);
}

// 3. The settings card "Tablet & Handy" (src/pages/settings/deck-card.js): every
//    error code the deck commands can return, every ProxyCheck variant and every
//    literal `settings:deck.*` key in the card has a text in settings.json (de, en).
const sde = JSON.parse(read('src/locales/de/settings.json'));
const sen = JSON.parse(read('src/locales/en/settings.json'));
const cmdSrc = read('src-tauri/src/deck/commands.rs');
const netSrc = read('src-tauri/src/deck/net.rs');
const codes = new Set();
for (const m of cmdSrc.matchAll(/code\("([a-z_]+)"/g)) codes.add(m[1]);
// server_error_code() and HostError::code() return bare literals
const serverFn = /fn server_error_code[\s\S]*?\n\}/.exec(cmdSrc)?.[0] ?? '';
for (const m of serverFn.matchAll(/"([a-z_]+)"/g)) codes.add(m[1]);
for (const m of netSrc.matchAll(/HostError::\w+ => "([a-z_]+)"/g)) codes.add(m[1]);
for (const c of ['port_in_use', 'port_forbidden', 'server_error', 'invalid_host', 'host_is_ip']) {
  assert.ok(codes.has(c), `error code ${c} no longer found in the Rust source; update this check`);
}
const settingsNeeded = new Set([...codes].map((c) => `deck.error.${c}`));
settingsNeeded.add('deck.error.unknown');
for (const v of variants('src-tauri/src/deck/net.rs', 'ProxyCheck')) settingsNeeded.add(`deck.proxy.result.${v}`);
for (const m of ['deck-card', 'deck-pairing', 'deck-util'].map((f) => read(`src/pages/settings/${f}.js`)).join('\n').matchAll(/k\('([\w.]+)'\)|settings:(deck\.[\w.]+)'/g)) {
  const key = m[1] ? `deck.${m[1]}` : m[2];
  if (!key.endsWith('.')) settingsNeeded.add(key);
}
for (const key of settingsNeeded) {
  if (!(key in sde)) problems.push(`missing in settings de: ${key}`);
  if (!(key in sen)) problems.push(`missing in settings en: ${key}`);
}
const deckKeys = (dict) => Object.keys(dict).filter((key) => key.startsWith('deck.'));
for (const key of deckKeys(sde)) if (!(key in sen)) problems.push(`settings only in de: ${key}`);
for (const key of deckKeys(sen)) if (!(key in sde)) problems.push(`settings only in en: ${key}`);
for (const key of deckKeys(sde)) if (!settingsNeeded.has(key)) problems.push(`settings key not used by the card: ${key}`);
for (const [lang, dict] of [['de', sde], ['en', sen]]) {
  for (const key of deckKeys(dict)) {
    if (!String(dict[key]).trim()) problems.push(`empty in settings ${lang}: ${key}`);
    if (/stardeck/i.test(dict[key])) problems.push(`"StarDeck" in settings ${lang}: ${key}`);
  }
}

// 4. The Cockpit namespace (src/locales/*/cockpit.json): same keys in de and en.
const cde = JSON.parse(read('src/locales/de/cockpit.json'));
const cen = JSON.parse(read('src/locales/en/cockpit.json'));
for (const key of Object.keys(cde)) if (!(key in cen)) problems.push(`cockpit only in de: ${key}`);
for (const key of Object.keys(cen)) if (!(key in cde)) problems.push(`cockpit only in en: ${key}`);
for (const [lang, dict] of [['de', cde], ['en', cen]]) {
  for (const [key, text] of Object.entries(dict)) if (!String(text).trim()) problems.push(`empty in cockpit ${lang}: ${key}`);
}
// Every backend error code of the cockpit commands has a text (the codes the UI maps).
for (const c of ['setup_required', 'game_running', 'no_install', 'no_channels', 'demo_mode', 'settings_save_failed', 'apply_failed', 'no_profile']) {
  if (!(`error.${c}` in cde)) problems.push(`missing in cockpit de: error.${c}`);
  if (!(`error.${c}` in cen)) problems.push(`missing in cockpit en: error.${c}`);
}
for (const v of variants('src-tauri/src/telemetry/status.rs', 'TelemetryStatus')) {
  if (!(`telemetry.status.${v}` in cde)) problems.push(`missing in cockpit de: telemetry.status.${v}`);
  if (!(`telemetry.status.${v}` in cen)) problems.push(`missing in cockpit en: telemetry.status.${v}`);
}

if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log(`i18n: ${needed.size} keys present in de and en (${layoutKeys} from the layout)`);
console.log(`settings card: ${settingsNeeded.size} keys present in de and en (${codes.size} error codes)`);

// ---------------------------------------------------------------------------
// Smoke test of the view helpers
// ---------------------------------------------------------------------------

const { blockView, clampHold, barFraction } = await import('../src/deck/blocks.js');
const { STYLES, effectiveStyle, levelState, instrumentView, segmentedView, MODE_OPTIONS, QT_MODES } = await import(
  '../src/deck/instruments.js'
);
const { newPressId, applyServerPage, applyManualPage, pageAfterHello, pressAccepted, REBUILD_LOCK_MS } = await import(
  '../src/deck/model.js'
);

const hello = {
  type: 'hello',
  protocol: 1,
  fields: [
    { id: 'gear', label: 'GEAR', long_label: 'Landing Gear', unit: null, kind: 'enum', access: { type: 'toggle', action: 'v_toggle_landing_system', invert: false } },
    { id: 'shields', label: 'SHLD', long_label: 'Shields', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'speed', label: 'SPD', long_label: 'Speed', unit: 'km/h', kind: 'scalar', access: { type: 'read_only' } },
    { id: 'ann_hit', label: 'HIT', long_label: 'Hit', unit: null, kind: 'enum', access: { type: 'read_only' } },
    { id: 'op', label: 'OP', long_label: 'Operator', unit: null, kind: 'enum', access: { type: 'cycle', forward: 'fwd', back: 'bck' } },
    { id: 'shield_front', label: 'SF', long_label: 'Shield Front', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'shield_back', label: 'SB', long_label: 'Shield Back', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'shield_left', label: 'SL', long_label: 'Shield Left', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'shield_right', label: 'SR', long_label: 'Shield Right', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'hull', label: 'HULL', long_label: 'Hull', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'h2_fuel', label: 'H2', long_label: 'H2 Fuel', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'qt_fuel', label: 'QTF', long_label: 'QT Fuel', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'health', label: 'HP', long_label: 'Health', unit: null, kind: 'gauge', access: { type: 'read_only' } },
    { id: 'hunger', label: 'HUN', long_label: 'Hunger', unit: null, kind: 'gauge', access: { type: 'read_only' } },
    { id: 'qt_state', label: 'QT', long_label: 'QT State', unit: null, kind: 'enum', access: { type: 'read_only' } },
    { id: 'qt_eta', label: 'ETA', long_label: 'QT ETA', unit: 's', kind: 'scalar', access: { type: 'read_only' } },
    { id: 'qt_dist', label: 'DIST', long_label: 'QT Distance', unit: 'm', kind: 'scalar', access: { type: 'read_only' } },
    { id: 'qt_dest', label: 'DEST', long_label: 'QT Destination', unit: null, kind: 'enum', access: { type: 'read_only' } },
    { id: 'qt_spool', label: 'SPL', long_label: 'QT Spool', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'qt_calib', label: 'CAL', long_label: 'QT Calibration', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'master_mode', label: 'MM', long_label: 'Master Mode', unit: null, kind: 'enum', access: { type: 'read_only' } },
    { id: 'operator_mode', label: 'OM', long_label: 'Operator Mode', unit: null, kind: 'enum', access: { type: 'read_only' } },
  ],
  actions: [
    { name: 'v_toggle_landing_system', category: 'c', holdable: false },
    { name: 'v_invoke_ping', category: 'c', holdable: true },
    { name: 'fwd', category: 'c', holdable: false },
  ],
};
const values = {
  gear: { text: 'DEPLOYED', value: null, state: 'on' },
  shields: { text: '75 %', value: 75, state: null },
  speed: { text: '120.0 km/h', value: 120, state: null },
  ann_hit: { text: 'MAJOR FLASHING', value: null, state: 'MAJOR_FLASHING' },
  op: { text: 'MINING', value: null, state: 'MINING' },
};
const env = (over = {}) => ({
  meta: new Map(hello.fields.map((f) => [f.id, f])),
  values,
  actions: new Map(hello.actions.map((a) => [a.name, a])),
  actionsEnabled: true,
  online: true,
  t: (k) => `T(${k})`,
  ...over,
});
const block = (kind, props, id = kind) => ({ id, kind, x: 0, y: 0, w: 1, h: 1, props });

let v = blockView(block('toggle', { field: 'gear', label_key: 'deck.block.gear' }), env());
assert.deepEqual([v.state, v.action, v.reason, v.label, v.icon], ['on', 'v_toggle_landing_system', null, 'T(deck.block.gear)', 'arrow-bar-to-down']);
assert.equal(v.text, 'T(deck.ui.on)');
// Inverted toggle (e.g. ifcs_coupled): the raw text says the opposite of `state`; `state` wins.
v = blockView(block('toggle', { field: 'gear' }), env({ values: { gear: { text: 'ON', value: null, state: 'off' } } }));
assert.deepEqual([v.state, v.text], ['off', 'T(deck.ui.off)']);
v = blockView(block('toggle', { field: 'gear' }), env({ values: { gear: { text: 'N/I', value: null, state: null } } }));
assert.deepEqual([v.state, v.text], [null, 'N/I']);
v = blockView(block('toggle', { field: 'gear' }), env({ values: { gear: { text: 'DEPLOYING', value: null, state: 'on' } } }));
assert.equal(v.state, 'transient');
assert.equal(v.label, 'Landing Gear', 'catalog long label without label_key');

v = blockView(block('trigger', { action: 'v_invoke_ping', hold: true }), env());
assert.deepEqual([v.hold, v.reason], [true, null]);
assert.equal(blockView(block('trigger', { action: 'v_hail' }), env()).reason, 'deck.disabled.not_offered');
assert.equal(blockView(block('trigger', { action: 'v_hail' }), env({ actions: new Map() })).reason, 'deck.disabled.no_game');
assert.equal(blockView(block('trigger', { action: 'v_invoke_ping' }), env({ actionsEnabled: false })).reason, 'deck.disabled.actions_off');
assert.equal(blockView(block('trigger', { action: 'v_invoke_ping' }), env({ online: false })).reason, 'deck.disabled.offline');
v = blockView(block('trigger', { field: 'op', action: 'v_invoke_ping' }), env());
assert.equal(v.text, 'MINING', 'a trigger shows its field');

assert.equal(blockView(block('value', { field: 'shields' }), env()).bar, 0.75);
assert.equal(blockView(block('value', { field: 'speed' }), env()).bar, null);
assert.equal(barFraction({ unit: null, kind: 'ratio01' }, 0.4), 0.4);
assert.equal(barFraction({ unit: '%', kind: 'gauge' }, 140), 1);

v = blockView(block('annunciator', { field: 'ann_hit' }), env());
assert.deepEqual([v.lamp, v.flashing, v.pressable], ['major', true, false]);
assert.equal(blockView(block('annunciator', { field: 'ann_hit' }), env({ values: {} })).lamp, 'unknown');
// Lamp words come from deck.lamp.* (the blink says "flashing"); no data -> '' (no-data word).
assert.equal(v.text, 'T(deck.lamp.major)', 'annunciator word is the translated level');
assert.equal(blockView(block('annunciator', { field: 'ann_hit' }), env({ values: {} })).text, '');
assert.equal(blockView(block('annunciator', { field: 'ann_hit' }), env({ values: { ann_hit: { text: 'MINOR ON', value: null, state: 'MINOR_ON' } } })).text, 'T(deck.lamp.minor)');
assert.equal(blockView(block('annunciator', { field: 'ann_hit' }), env({ values: { ann_hit: { text: 'BLINKY', value: null, state: 'BLINKY' } } })).text, 'BLINKY', 'unknown lamp state keeps its raw text');

// Unitless gauges (health) are 0..100 levels with thresholds.
assert.ok(Math.abs(barFraction({ unit: null, kind: 'gauge' }, 96.7) - 0.967) < 1e-9);
assert.equal(barFraction({ unit: '°', kind: 'gauge' }, 36.7), null, 'a gauge with a unit is not a level');
{
  const ring = (value) => instrumentView(block('value', { field: 'health', style: 'ring' }), env({ values: { health: { text: String(value), value, state: null } } }));
  assert.deepEqual([Math.round(ring(96.7).ratio * 1000), ring(96.7).state], [967, 'normal']);
  assert.equal(ring(8).state, 'fault');
  assert.equal(ring(20).state, 'attention');
}

// The quantum key shows its state in the UI language; unknown states keep the raw text.
{
  const qk = (state) => blockView(block('trigger', { field: 'qt_state', action: 'v_set_quantum_mode' }), env({ values: { qt_state: { text: state, value: null, state } } })).text;
  assert.equal(qk('TRAVELING'), 'T(deck.qt.traveling)');
  assert.equal(qk('OFF'), 'T(deck.qt.off)');
  assert.equal(qk('WARPING'), 'WARPING');
  assert.equal(blockView(block('trigger', { field: 'qt_state', action: 'x' }), env({ values: {} })).text, '');
}

v = blockView(block('cycle', { field: 'op' }), env());
assert.deepEqual([v.action, v.back, v.reason, v.backReason], ['fwd', 'bck', null, 'deck.disabled.not_offered']);

assert.deepEqual([clampHold(12000.7), clampHold(0), clampHold(250.4), clampHold(NaN)], [10000, 1, 250, 1]);

const fakeCrypto = { getRandomValues: (a) => a.fill(0xff) };
assert.match(newPressId(fakeCrypto), /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
assert.equal(newPressId({ randomUUID: () => 'native' }), 'native');

const names = ['PILOT', 'SHIP', 'SELF'];
let pv = pageAfterHello({ page: null, manual: false, serverPage: null }, names);
assert.equal(pv.page, 'PILOT');
pv = applyServerPage(pv, 'SHIP', names);
assert.deepEqual(pv, { page: 'SHIP', manual: false, serverPage: 'SHIP' });
pv = applyManualPage(pv, 'SELF');
assert.equal(applyServerPage(pv, 'SHIP', names).page, 'SELF', 'manual page sticks while the context page is unchanged');
assert.equal(applyServerPage(pv, null, names).page, 'SELF', 'null keeps the page');
assert.deepEqual(applyServerPage(pv, 'PILOT', names), { page: 'PILOT', manual: false, serverPage: 'PILOT' });
assert.equal(pageAfterHello({ page: 'GONE', manual: true, serverPage: 'SHIP' }, names).page, 'SHIP');

// Presses around a grid rebuild (page switch) at t=1000.
const settled = 1000 + REBUILD_LOCK_MS;
assert.equal(pressAccepted({ downAt: 1000 + 50, keyboard: false }, 1000, 1000 + 100), false, 'inside the settle time');
assert.equal(pressAccepted({ downAt: settled + 10, keyboard: false }, 1000, settled + 50), true, 'fresh tap after settling');
assert.equal(pressAccepted({ downAt: 900, keyboard: false }, 1000, settled + 50), false, 'pointerdown before the rebuild');
assert.equal(pressAccepted({ downAt: settled - 1, keyboard: false }, 1000, settled + 900), false, 'hold started while settling');
assert.equal(pressAccepted({ downAt: settled, keyboard: false }, 1000, settled + 1), true, 'pointerdown right as it settled');
assert.equal(pressAccepted({ downAt: null, keyboard: false }, 1000, settled + 50), false, 'click without own pointerdown');
assert.equal(pressAccepted({ downAt: null, keyboard: true }, 1000, settled + 50), true, 'keyboard after settling');
assert.equal(pressAccepted({ downAt: null, keyboard: true }, 1000, 1000 + 10), false, 'keyboard while settling');
assert.equal(pressAccepted({ downAt: 5, keyboard: false }, -Infinity, 10), true, 'no rebuild yet');

console.log('smoke: view helpers OK');

// ---------------------------------------------------------------------------
// Instrument view models
// ---------------------------------------------------------------------------

assert.deepEqual([...STYLES].sort(), variants('src-tauri/src/deck/layout.rs', 'BlockStyle').sort(), 'STYLES = Rust BlockStyle');
assert.deepEqual(
  ['value', 'toggle', 'cycle', 'trigger', 'annunciator'].map((k) => effectiveStyle(block(k, {}))),
  ['readout', 'switch', 'segmented', 'key', 'lamp'],
);
assert.equal(effectiveStyle(block('value', { style: 'ring' })), 'ring');

assert.equal(levelState('shields', 0.29), 'normal');
assert.equal(levelState('shields', 0.2), 'attention');
assert.equal(levelState('hull', 0.05), 'fault');
assert.equal(levelState('hunger', 0.05), 'neutral');
assert.equal(levelState('hull', null), 'nodata');

// shield: 2 faces sent -> only front/back drawn (ratio fields arrive as percent)
const shieldBlock = (fields) => block('value', { field: 'shields', fields, style: 'shield' });
const allFaces = ['shield_front', 'shield_back', 'shield_left', 'shield_right'];
let iv = instrumentView(
  shieldBlock(allFaces),
  env({ values: { shields: { value: 50, text: '50 %' }, shield_front: { value: 20, text: '20 %' }, shield_back: { value: 80, text: '80 %' } } }),
);
assert.deepEqual(iv.faces.map((f) => [f.face, f.state]), [['front', 'attention'], ['back', 'normal']]);
assert.equal(iv.nodata, false);
assert.equal(iv.overall.ratio, 0.5);
assert.equal(iv.faces[0].short, 'T(deck.short.shield_front)');
iv = instrumentView(shieldBlock(['shield_front']), env({ values: {} }));
assert.equal(iv.nodata, true);
assert.equal(iv.overall.state, 'nodata');
assert.deepEqual(iv.faces, []);
iv = instrumentView(shieldBlock(allFaces), env({ values: { shields: { value: null, text: '—' } } }));
assert.equal(iv.nodata, true, 'null value = no data');

// readout / ring / tanks / lamps / text
iv = instrumentView(block('value', { field: 'speed' }), env());
assert.deepEqual([iv.text, iv.tape, iv.state], ['120.0 km/h', null, 'neutral']);
iv = instrumentView(block('value', { field: 'speed' }), env({ values: {} }));
assert.equal(iv.state, 'nodata');
iv = instrumentView(block('value', { field: 'hull', style: 'ring' }), env({ values: { hull: { value: 5, text: '5 %' } } }));
assert.deepEqual([iv.ratio, iv.state], [0.05, 'fault']);
iv = instrumentView(block('value', { field: 'hull', style: 'ring' }), env({ values: {} }));
assert.deepEqual([iv.ratio, iv.state], [null, 'nodata']);
iv = instrumentView(
  block('value', { fields: ['hull', 'h2_fuel'], style: 'tanks', label_key: 'deck.block.tanks' }),
  env({ values: { hull: { value: 90, text: '90 %' } } }),
);
assert.deepEqual(iv.items.map((i) => [i.field, i.short, i.ratio, i.state]), [
  ['hull', 'T(deck.short.hull)', 0.9, 'normal'],
  ['h2_fuel', 'T(deck.short.h2_fuel)', null, 'nodata'],
]);
const tv = blockView(block('value', { fields: ['hull'], style: 'tanks', label_key: 'deck.block.tanks' }), env());
assert.equal(tv.label, 'T(deck.block.tanks)', 'fieldless value block labels from label_key');
assert.equal(tv.style, 'tanks');
assert.equal(tv.instrument.items.length, 1);
iv = instrumentView(block('value', { fields: ['ann_hit', 'gear'], style: 'lamps' }), env());
assert.deepEqual(iv.items.map((i) => [i.field, i.label, i.lamp, i.flashing]), [
  ['ann_hit', 'T(deck.block.ann_hit)', 'major', true],
  ['gear', 'T(deck.block.gear)', 'unknown', false],
]);
assert.deepEqual(iv.items.map((i) => i.text), ['T(deck.lamp.major)', 'DEPLOYED'], 'lamp list words: translated level, raw text for unknown states');
for (const dict of [de, en]) for (const l of ['nominal', 'minor', 'major', 'off', 'unknown']) assert.ok(dict[`deck.lamp.${l}`], `deck.lamp.${l}`);
assert.deepEqual(instrumentView(block('value', { field: 'speed', style: 'text' }), env()), { text: '120.0 km/h' });
for (const k of ['toggle', 'trigger', 'annunciator']) assert.equal(instrumentView(block(k, { field: 'gear' }), env()), null);

// quantum
const q = (values) =>
  instrumentView(block('value', { field: 'qt_state', fields: ['qt_spool', 'qt_calib', 'qt_dest', 'qt_eta', 'qt_dist'], style: 'quantum' }), env({ values }));
const trav = { qt_state: { state: 'TRAVELING', text: 'TRAVELING' } };
let qv = q({ ...trav, qt_eta: { value: 83, text: '83 s' }, qt_dest: { state: null, text: 'Daymar' }, qt_dist: { value: 8.39e9, text: '8.39 Gm' } });
assert.deepEqual([qv.mode, qv.eta, qv.destination, qv.distance, qv.stateWord], ['traveling', '1:23', 'Daymar', '8.39 Gm', 'T(deck.qt.traveling)']);
assert.equal(q({ ...trav, qt_eta: { value: 3725, text: '' } }).eta, '1:02:05');
assert.equal(q({ ...trav, qt_eta: { value: 5, text: '' } }).eta, '0:05');
assert.equal(q({ qt_state: { state: 'WARPING', text: 'WARPING' } }).mode, 'rest');
assert.equal(q({ qt_state: { state: 'WARPING', text: 'WARPING' } }).stateWord, 'WARPING');
assert.equal(q({}).mode, 'nodata');
assert.equal(q({}).stateWord, 'T(deck.ui.nodata)');
qv = q(trav);
assert.deepEqual([qv.mode, qv.eta, qv.distance, qv.destination], ['traveling', null, null, null]);
qv = q({ qt_state: { state: 'ALIGNING', text: 'ALIGNING' }, qt_spool: { value: 40, text: '40 %' } });
assert.deepEqual([qv.mode, qv.spool, qv.calib], ['aligning', 0.4, null]);
assert.equal(q({ qt_state: { state: 'IDLE', text: 'IDLE' } }).mode, 'rest');

// segmented
assert.deepEqual(segmentedView('master_mode', 'SCM', (k) => k).items.map((i) => i.current), [true, false]);
assert.deepEqual(segmentedView('operator_mode', 'FLIGHT', (k) => k).items.map((i) => i.label), ['deck.mode.SALVAGE', 'deck.mode.FLIGHT', 'deck.mode.COMBAT']);
assert.deepEqual(segmentedView('operator_mode', 'SALVAGE', (k) => k).items.map((i) => i.label), ['deck.mode.REFUEL', 'deck.mode.SALVAGE', 'deck.mode.FLIGHT']);
assert.equal(segmentedView('operator_mode', 'INACTIVE', (k) => k).known, false);
assert.deepEqual(segmentedView('operator_mode', null, (k) => k).items, []);
assert.equal(segmentedView('gear', 'on', (k) => k).known, false);
iv = instrumentView(block('trigger', { field: 'operator_mode', action: 'x', style: 'segmented' }), env({ values: { operator_mode: { state: 'INACTIVE', text: 'INACTIVE' } } }));
assert.deepEqual([iv.known, iv.text], [false, 'INACTIVE']);

// every MODE_OPTIONS / QT word has a text in de and en
for (const dict of [de, en]) {
  for (const o of [...MODE_OPTIONS.master_mode, ...MODE_OPTIONS.operator_mode]) assert.ok(dict[`deck.mode.${o}`], `deck.mode.${o}`);
  for (const m of Object.keys(QT_MODES)) assert.ok(dict[`deck.qt.${m.toLowerCase()}`], `deck.qt.${m.toLowerCase()}`);
  for (const k of ['eta', 'spool', 'calib']) assert.ok(dict[`deck.qt.${k}`], `deck.qt.${k}`);
  assert.ok(dict['deck.ui.nodata'], 'deck.ui.nodata');
}

console.log('smoke: instrument view models OK');

// ---------------------------------------------------------------------------
// Rendering (render.js) with a tiny fake DOM: every style builds its nodes
// once; painting (20 Hz) never adds or removes nodes (Review Focus 5) and
// never writes an inline style (CSP: only style.setProperty).
// ---------------------------------------------------------------------------

class FakeNode {
  constructor(tag, ns = null) {
    this.tagName = tag;
    this.namespaceURI = ns;
    this.children = [];
    this.dataset = {};
    this.attributes = {};
    this.hidden = false;
    this.className = '';
    this._text = '';
    const props = {};
    // Frozen: `el.style.x = …` throws in strict-mode modules.
    this.style = Object.freeze({ props, setProperty: (k, v) => { props[k] = String(v); }, removeProperty: (k) => { delete props[k]; } });
  }
  append(...nodes) {
    for (const n of nodes) this.children.push(typeof n === 'string' ? Object.assign(new FakeNode('#text'), { _text: n }) : n);
  }
  get textContent() {
    return this._text + this.children.map((c) => c.textContent).join('');
  }
  set textContent(v) {
    this.children = [];
    this._text = String(v);
  }
  setAttribute(k, v) { this.attributes[k] = String(v); }
  getAttribute(k) { return k in this.attributes ? this.attributes[k] : null; }
  removeAttribute(k) { delete this.attributes[k]; }
}
const countNodes = (n) => 1 + n.children.reduce((s, c) => s + countNodes(c), 0);
/** Text a user can see: skips hidden HTML nodes and SVG groups with display="none". */
const visibleText = (n) =>
  n.hidden || n.attributes.display === 'none' ? '' : n._text + n.children.map(visibleText).join(' ');
const allStates = (n, out = []) => {
  if (n.dataset.state) out.push(n.dataset.state);
  n.children.forEach((c) => allStates(c, out));
  return out;
};

globalThis.document = {
  createElement: (tag) => new FakeNode(tag),
  createElementNS: (ns, tag) => new FakeNode(tag, ns),
};
const { buildFace, paintFace } = await import('../src/deck/render.js');

const full = {
  speed: { text: '120.0 km/h', value: 120, state: null },
  hull: { text: '90 %', value: 90, state: null },
  h2_fuel: { text: '8 %', value: 8, state: null },
  qt_fuel: { text: '20 %', value: 20, state: null },
  shields: { text: '50 %', value: 50, state: null },
  shield_front: { text: '20 %', value: 20, state: null },
  shield_back: { text: '80 %', value: 80, state: null },
  shield_left: { text: '60 %', value: 60, state: null },
  shield_right: { text: '70 %', value: 70, state: null },
  ann_hit: { text: 'MAJOR FLASHING', value: null, state: 'MAJOR_FLASHING' },
  qt_state: { text: 'TRAVELING', value: null, state: 'TRAVELING' },
  qt_eta: { text: '83 s', value: 83, state: null },
  qt_dist: { text: '8.39 Gm', value: 8.39e9, state: null },
  qt_dest: { text: 'Daymar', value: null, state: null },
  master_mode: { text: 'SCM', value: null, state: 'SCM' },
  gear: { text: 'DEPLOYED', value: null, state: 'on' },
  op: { text: 'MINING', value: null, state: 'MINING' },
};
const aligning = {
  qt_state: { text: 'ALIGNING', value: null, state: 'ALIGNING' },
  qt_spool: { text: '40 %', value: 40, state: null },
};
const odd = { master_mode: { text: 'NAV?', value: null, state: 'NAV?' }, gear: { text: 'DEPLOYING', value: null, state: 'on' } };
const cases = [
  block('value', { field: 'speed' }, 'speed'),
  block('value', { field: 'hull', style: 'ring' }, 'hull'),
  block('value', { fields: ['hull', 'h2_fuel', 'qt_fuel'], style: 'tanks', label_key: 'deck.block.tanks' }, 'tanks'),
  block('value', { field: 'shields', fields: allFaces, style: 'shield' }, 'shield'),
  block('value', { fields: ['ann_hit', 'gear'], style: 'lamps' }, 'lamps'),
  block('value', { field: 'qt_state', fields: ['qt_spool', 'qt_calib', 'qt_dest', 'qt_eta', 'qt_dist'], style: 'quantum' }, 'qt'),
  block('value', { field: 'qt_dest', style: 'text' }, 'dest'),
  block('trigger', { field: 'master_mode', action: 'fwd', style: 'segmented' }, 'mm'),
  block('cycle', { field: 'op' }, 'op'),
  block('toggle', { field: 'gear' }, 'gear'),
  block('trigger', { action: 'v_invoke_ping' }, 'ping'),
  block('trigger', { action: 'v_emergency_exit', style: 'guarded' }, 'exit'),
  block('annunciator', { field: 'ann_hit' }, 'hit'),
];
const covered = new Set();
for (const b of cases) {
  const style = effectiveStyle(b);
  covered.add(style);
  const face = buildFace(style, b);
  assert.equal(face.dataset.style, style, `${style}: data-style on the face`);
  const before = countNodes(face);
  for (const vals of [full, {}, aligning, odd, full]) {
    const view = blockView(b, env({ values: vals }));
    paintFace(face, view, env().t);
    assert.equal(countNodes(face), before, `${style}: paint must not add or remove nodes`);
    const text = visibleText(face);
    assert.ok(!/NaN|undefined|null/.test(text), `${style}: no NaN/undefined in "${text}"`);
    for (const s of allStates(face)) {
      assert.ok(['fault', 'attention', 'normal', 'neutral', 'nodata', 'on', 'off', 'transient', 'unknown'].includes(s), `${style}: state ${s}`);
    }
  }
  // No data at all: the no-data word shows (instruments) and no fake number.
  paintFace(face, blockView(b, env({ values: {} })), env().t);
  if (['readout', 'ring', 'tanks', 'shield', 'quantum', 'text', 'switch', 'lamp'].includes(style)) {
    assert.ok(visibleText(face).includes('T(deck.ui.nodata)'), `${style}: no-data word, got "${visibleText(face)}"`);
  }
  assert.ok(!/\d\s*%/.test(visibleText(face)), `${style}: no percent without data`);
}
assert.deepEqual([...covered].sort(), [...STYLES].sort(), 'every style is rendered');

// Spot checks of what shows.
const paintOf = (b, vals) => {
  const face = buildFace(effectiveStyle(b), b);
  paintFace(face, blockView(b, env({ values: vals })), env().t);
  return face;
};
let face = paintOf(cases[3], { shields: full.shields, shield_front: full.shield_front, shield_back: full.shield_back });
assert.ok(/T\(deck\.short\.shield_front\)\s*20 %/.test(visibleText(face)), 'shield face shows its short label and value');
assert.ok(!visibleText(face).includes('T(deck.short.shield_left)'), 'faces the ship does not send are not drawn');
assert.ok(allStates(face).includes('attention'), 'weak face in attention');
// A face that disappears loses its custom property (no stale level).
face = buildFace('shield', cases[3]);
paintFace(face, blockView(cases[3], env({ values: full })), env().t);
assert.ok('--face-left' in face.style.props && '--face-right' in face.style.props, 'all 4 faces set their level');
paintFace(face, blockView(cases[3], env({ values: { shields: full.shields, shield_front: full.shield_front, shield_back: full.shield_back } })), env().t);
assert.ok(!('--face-left' in face.style.props) && !('--face-right' in face.style.props), 'vanished faces clear their level');
assert.ok('--face-front' in face.style.props, 'present faces keep their level');
face = paintOf(cases[3], { shield_front: full.shield_front });
assert.ok(!visibleText(face).includes('T(deck.short.shield_front)'), 'no overall shields: the whole instrument is no-data');
face = paintOf(cases[5], full);
assert.ok(['Daymar', '1:23', '8.39 Gm', 'T(deck.qt.traveling)'].every((s) => visibleText(face).includes(s)), visibleText(face));
face = paintOf(cases[5], { qt_state: full.qt_state });
assert.ok(!/\d/.test(visibleText(face)), `traveling without ETA/distance shows no number: "${visibleText(face)}"`);
face = paintOf(cases[5], { qt_state: { text: 'WARPING', value: null, state: 'WARPING' } });
assert.ok(visibleText(face).includes('WARPING'), 'unknown qt_state shows its raw text');
face = paintOf(cases[7], odd);
assert.ok(visibleText(face).includes('NAV?'), 'unknown mode shows the field text');
face = paintOf(cases[7], full);
assert.ok(visibleText(face).includes('T(deck.mode.SCM)'), 'known mode shows its options');
face = paintOf(cases[9], full);
assert.equal(face.dataset.state, 'on');
assert.ok(visibleText(face).includes('T(deck.ui.on)'), 'switch shows its word');
assert.equal(paintOf(cases[11], {}).dataset.guarded, 'true');
face = paintOf(cases[2], full);
assert.ok(['90 %', '8 %', '20 %', 'T(deck.short.hull)'].every((s) => visibleText(face).includes(s)), visibleText(face));
assert.deepEqual(allStates(face).sort(), ['attention', 'fault', 'normal']);
delete globalThis.document;

console.log('smoke: render faces OK');

// ---------------------------------------------------------------------------
// deck.css static rules (the layout itself is checked in a browser harness).
// ---------------------------------------------------------------------------
{
  const css = read('src/styles/deck.css');
  const rule = (sel) => {
    const at = css.indexOf(`${sel} {`);
    assert.ok(at >= 0, `deck.css: rule ${sel}`);
    return css.slice(at, css.indexOf('}', at));
  };
  // A label word never splits: no break-word/hyphenation, keep-all.
  const label = rule('.deck-block__label');
  assert.ok(/word-break:\s*keep-all/.test(label), 'label: word-break keep-all');
  assert.ok(!/break-word|hyphens:\s*auto|word-break:\s*break-all/.test(label), 'label: never breaks inside a word');
  // Value tiles give the label the full width (no decorative icon beside it).
  assert.ok(/\.deck-block--value \.deck-block__icon \{ display: none; \}/.test(css), 'value tiles hide the decorative icon');
  // No cyan, no hard-coded overlay colour.
  assert.ok(!/6, 182, 212|34, 211, 238|--glow|--line\b|rgb\(13 16 20/.test(css), 'deck.css: tokens only');
  console.log('static: deck.css rules OK');
}
