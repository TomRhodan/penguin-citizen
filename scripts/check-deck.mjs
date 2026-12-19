#!/usr/bin/env node
// Checks for the Remote Deck UI. Run from penguin-citizen-app/: node scripts/check-deck.mjs
//
// 1. Every i18n key the deck needs exists in locales/de/deck.json and
//    locales/en/deck.json: the layout's label_key/title_key, and one text per
//    PressStatus, TelemetryStatus and AuthFailure variant (read from the Rust
//    enums, so a new variant without a text fails here). Both files have the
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
  for (const block of page.blocks) if (block.props?.label_key) needed.add(block.props.label_key);
}
const layoutKeys = needed.size;
for (const v of variants('src-tauri/src/deck/actions.rs', 'PressStatus')) needed.add(`deck.press.${v}`);
for (const v of variants('src-tauri/src/telemetry/status.rs', 'TelemetryStatus')) needed.add(`deck.status.${v}`);
for (const v of variants('src-tauri/src/deck/protocol.rs', 'AuthFailure')) needed.add(`deck.pair.error.${v}`);
// Keys the JS builds from variables.
for (const k of ['deck.conn.connecting', 'deck.conn.open', 'deck.conn.closed', 'deck.press.timeout', 'deck.press.lost']) needed.add(k);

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
if (problems.length) {
  console.error(problems.join('\n'));
  process.exit(1);
}
console.log(`i18n: ${needed.size} keys present in de and en (${layoutKeys} from the layout)`);

// ---------------------------------------------------------------------------
// Smoke test of the view helpers
// ---------------------------------------------------------------------------

const { blockView, clampHold, barFraction } = await import('../src/deck/blocks.js');
const { newPressId, applyServerPage, applyManualPage, pageAfterHello } = await import('../src/deck/model.js');

const hello = {
  type: 'hello',
  protocol: 1,
  fields: [
    { id: 'gear', label: 'GEAR', long_label: 'Landing Gear', unit: null, kind: 'enum', access: { type: 'toggle', action: 'v_toggle_landing_system', invert: false } },
    { id: 'shields', label: 'SHLD', long_label: 'Shields', unit: '%', kind: 'ratio01', access: { type: 'read_only' } },
    { id: 'speed', label: 'SPD', long_label: 'Speed', unit: 'km/h', kind: 'scalar', access: { type: 'read_only' } },
    { id: 'ann_hit', label: 'HIT', long_label: 'Hit', unit: null, kind: 'enum', access: { type: 'read_only' } },
    { id: 'op', label: 'OP', long_label: 'Operator', unit: null, kind: 'enum', access: { type: 'cycle', forward: 'fwd', back: 'bck' } },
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

console.log('smoke: view helpers OK');
