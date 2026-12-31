/*
 * Penguin Citizen - Remote Deck instruments
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * Pure view models of the console instruments (no DOM, no side effects): one
 * layout block plus the live field values -> what the renderer draws.
 */

/** Block styles; must equal the Rust `BlockStyle` enum (check-deck.mjs syncs them). */
export const STYLES = Object.freeze([
  'readout', 'ring', 'tanks', 'shield', 'lamps', 'quantum', 'text',
  'switch', 'segmented', 'key', 'guarded', 'lamp', 'contract',
]);

/** The style of a block: its own, else the default of its kind (as Rust `effective_style`). */
export function effectiveStyle(block) {
  const own = block.props?.style;
  if (own) return own;
  switch (block.kind) {
    case 'value': return 'readout';
    case 'toggle': return 'switch';
    case 'cycle': return 'segmented';
    case 'trigger': return 'key';
    case 'annunciator': return 'lamp';
    default: return 'text';
  }
}

/** Annunciator states as the catalog sends them -> lamp colour. */
export const LAMPS = {
  NOMINAL: 'nominal',
  OFF: 'off',
  MINOR_ON: 'minor',
  MINOR_FLASHING: 'minor',
  MAJOR_ON: 'major',
  MAJOR_FLASHING: 'major',
};

/**
 * Field texts that mean "nothing to show" when the value carries neither a
 * number nor a state: '' (never sent, kept defensive), the catalog's NO_DATA
 * '—' (field absent from the frame) and the zero sentinel '---' (empty
 * string, zero-ordinal enum, zero number of a sentinel field).
 */
const NO_DATA_TEXTS = new Set(['', '—', '---']);

/**
 * Whether a field value (as the wire sends it, or `undefined` before the
 * first frame) has nothing to show. ReadOnly Bool fields send value and state
 * null with a real word ("BREATHABLE"): that is data.
 */
export function isNoData(fv) {
  if (!fv) return true;
  if (fv.value != null || fv.state != null) return false;
  return fv.text == null || NO_DATA_TEXTS.has(String(fv.text).trim());
}

/** Fill of a bar in 0..1, or `null` when the field is not a fraction. */
export function barFraction(meta, value) {
  if (!meta || typeof value !== 'number' || !Number.isFinite(value)) return null;
  // Ratio fields arrive multiplied by 100 with unit "%" (catalog transform).
  if (meta.unit === '%') return Math.min(1, Math.max(0, value / 100));
  // Unitless gauges (health, hunger, thirst) run 0..100; the protocol sends
  // `current` only, no max. Gauges with a unit (body_temp °) are not levels.
  if (meta.kind === 'gauge' && !meta.unit) return Math.min(1, Math.max(0, value / 100));
  if (meta.kind === 'ratio01' && value >= 0 && value <= 1) return value;
  return null;
}

/**
 * The word of a lamp from its annunciator state: `deck.lamp.<level>` for a
 * known state (the blink shows "flashing", so the word drops it), the raw
 * text for a state the table does not know, '' without data (-> no-data).
 */
export function lampWord(fv, t) {
  const s = fv?.state || null;
  if (s == null) return '';
  const lamp = LAMPS[s];
  return lamp ? t(`deck.lamp.${lamp}`) : fv.text || t('deck.lamp.unknown');
}

/**
 * Per-field word hook: the shown text of a field value in the UI language.
 * Fields listed in FIELD_WORDS map their state to an i18n key; anything the
 * table does not know (and every other field) keeps the catalog text.
 */
const FIELD_WORDS = {
  qt_state: (state) => (Object.prototype.hasOwnProperty.call(QT_MODES, state) ? `deck.qt.${state.toLowerCase()}` : null),
};
export function fieldWord(fieldId, fv, t) {
  if (isNoData(fv)) return '';
  const word = FIELD_WORDS[fieldId];
  const key = word && fv.state != null ? word(fv.state) : null;
  return key ? t(key) : fv.text;
}

export const THRESHOLD_FIELDS = new Set([
  'shields', 'shield_front', 'shield_back', 'shield_left', 'shield_right',
  'hull', 'h2_fuel', 'qt_fuel', 'health', 'oxygen',
]);

/** State of a level (ratio 0..1): `nodata` without a ratio, `neutral` for non-threshold fields. */
export function levelState(fieldId, ratio) {
  if (ratio == null) return 'nodata';
  if (!THRESHOLD_FIELDS.has(fieldId)) return 'neutral';
  if (ratio < 0.1) return 'fault';
  if (ratio < 0.25) return 'attention';
  return 'normal';
}

export const MODE_OPTIONS = Object.freeze({
  master_mode: ['SCM', 'NAVIGATION'],
  operator_mode: ['FLIGHT', 'COMBAT', 'TURRET', 'MISSILE', 'SCANNING', 'MINING', 'QUANTUM_NAVIGATION', 'REFUEL', 'SALVAGE'],
});

/** Mode selector items: all options (<= 3) or [prev, current, next]; unknown state -> not known. */
export function segmentedView(fieldId, state, t) {
  const options = MODE_OPTIONS[fieldId];
  const at = options && state != null ? options.indexOf(state) : -1;
  if (at < 0) return { known: false, items: [] };
  const item = (o) => ({ label: t(`deck.mode.${o}`), current: o === state });
  if (options.length <= 3) return { known: true, items: options.map(item) };
  const n = options.length;
  return { known: true, items: [options[(at + n - 1) % n], state, options[(at + 1) % n]].map(item) };
}

export const QT_MODES = Object.freeze({
  OFF: 'rest', IDLE: 'rest', COOLDOWN: 'rest', ALIGNING: 'aligning', TRAVELING: 'traveling',
});

/** Seconds -> `m:ss`, or `h:mm:ss` from one hour on; `null` for a non-number. */
function formatEta(seconds) {
  if (typeof seconds !== 'number' || !Number.isFinite(seconds) || seconds < 0) return null;
  const total = Math.round(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = String(total % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
}

function ratioOf(id, env) {
  return barFraction(env.meta.get(id), env.values[id]?.value);
}

/** Shown text of a field value, '' without data (the renderer shows the no-data word). */
function textOf(fv) {
  return isNoData(fv) ? '' : fv.text;
}

function level(id, env) {
  const ratio = ratioOf(id, env);
  return { ratio, text: textOf(env.values[id]), state: levelState(id, ratio) };
}

const FACES = ['front', 'back', 'left', 'right'];

/** From this many seconds on the time left of a contract counts as low. */
export const CONTRACT_LOW_SECONDS = 120;

/**
 * View model of the tracked contract. `contract` is what the server sent:
 * `undefined` before its first message, `null` when the player tracks none
 * (which only a live game can tell). `now` is the server's clock in ms: the
 * time left is counted down here, the server sends only the end time.
 */
export function contractView({ contract, live, now, t }) {
  const empty = {
    title: '', giver: '', objective: '', updating: false, progress: null, ratio: null, time: '', timeState: 'neutral',
  };
  if (!contract) {
    const none = contract === null && live;
    return { ...empty, state: none ? 'neutral' : 'nodata', message: t(none ? 'deck.contract.none' : 'deck.ui.nodata') };
  }
  const d = contract.details;
  if (!d) return { ...empty, state: 'neutral', message: t('deck.contract.loading') };

  const total = d.objectives_total || 0;
  const done = Math.min(d.objectives_completed || 0, total);
  const left = d.ends_at_unix_ms == null ? null : Math.max(0, Math.ceil((d.ends_at_unix_ms - now) / 1000));
  return {
    state: 'neutral',
    message: '',
    title: d.title || t('deck.contract.untitled'),
    giver: d.giver || '',
    objective: d.objective || '',
    updating: contract.updating === true,
    progress: total > 0 ? `${done} / ${total}` : null,
    ratio: total > 0 ? done / total : null,
    time: left == null ? t('deck.contract.no_limit') : formatEta(left),
    timeState: left != null && left <= CONTRACT_LOW_SECONDS ? 'fault' : 'neutral',
  };
}

/** Instrument view model of a block, or `null` for styles the plain `blockView` fields cover. */
export function instrumentView(block, env) {
  const props = block.props || {};
  const style = effectiveStyle(block);
  const field = props.field || null;
  const fv = field ? env.values[field] : null;
  switch (style) {
    case 'readout': {
      const tape = field ? ratioOf(field, env) : null;
      const noData = isNoData(fv);
      return {
        text: textOf(fv),
        unit: env.meta.get(field)?.unit || '',
        tape,
        state: noData ? 'nodata' : tape == null ? 'neutral' : levelState(field, tape),
      };
    }
    case 'ring':
      return field ? level(field, env) : { ratio: null, text: '', state: 'nodata' };
    case 'tanks':
      return {
        items: (props.fields || []).map((f) => ({
          field: f, short: env.t(`deck.short.${f}`), ...level(f, env),
        })),
      };
    case 'shield': {
      const overall = field ? level(field, env) : { ratio: null, text: '', state: 'nodata' };
      const faces = [];
      for (const face of FACES) {
        const id = `shield_${face}`;
        if (!(props.fields || []).includes(id)) continue;
        const l = level(id, env);
        if (l.ratio == null) continue;
        faces.push({ face, ratio: l.ratio, text: l.text, state: l.state, short: env.t(`deck.short.${id}`) });
      }
      return { overall, faces, nodata: overall.ratio == null };
    }
    case 'lamps':
      return {
        items: (props.fields || []).map((f) => {
          const s = env.values[f]?.state || null;
          return {
            field: f,
            label: env.t(`deck.block.${f}`),
            lamp: LAMPS[s] || 'unknown',
            flashing: typeof s === 'string' && s.endsWith('_FLASHING'),
            text: lampWord(env.values[f], env.t),
          };
        }),
      };
    case 'quantum': {
      const state = isNoData(fv) ? null : fv.state;
      const none = { destination: null, eta: null, distance: null, spool: null, calib: null };
      if (state == null) return { mode: 'nodata', stateWord: env.t('deck.ui.nodata'), ...none };
      const known = Object.prototype.hasOwnProperty.call(QT_MODES, state);
      const dest = env.values.qt_dest;
      return {
        mode: known ? QT_MODES[state] : 'rest',
        stateWord: known ? env.t(`deck.qt.${state.toLowerCase()}`) : fv.text,
        destination: isNoData(dest) ? null : dest.text,
        eta: formatEta(env.values.qt_eta?.value),
        distance: env.values.qt_dist?.value != null ? env.values.qt_dist.text : null,
        spool: ratioOf('qt_spool', env),
        calib: ratioOf('qt_calib', env),
      };
    }
    case 'text':
      return { text: textOf(fv) };
    case 'contract':
      return contractView(env);
    case 'segmented':
      return { ...segmentedView(field, fv?.state ?? null, env.t), text: textOf(fv) };
    default:
      return null;
  }
}
