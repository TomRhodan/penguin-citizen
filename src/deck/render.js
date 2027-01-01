/*
 * Penguin Citizen - Remote Deck instrument faces
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * The inner face of a block per style. `buildFace` creates every node once
 * (lamp and tank rows are fixed by the block's `fields`); `paintFace` runs on
 * every update (up to 20 Hz) and only sets text, `hidden`, `dataset.*`, custom
 * properties and SVG geometry attributes. It never adds or removes nodes and
 * never writes an inline style (the deck's CSP allows CSSOM `setProperty` only).
 *
 * Every shown value has its word or number; colour is never the only signal.
 */

const SVG_NS = 'http://www.w3.org/2000/svg';
const FACES = ['front', 'back', 'left', 'right'];
/** Centre angle (deg, 0 = up, clockwise) of each shield face in the 4-face ring. */
const FACE_CENTRE = { front: 0, right: 90, back: 180, left: 270 };
/** The ring instrument: a 270° arc open at the bottom. */
const RING_START = -135;
const RING_SPAN = 270;
const GAP = 6;

/** Parts of each built face, keyed by its root element. */
const parts = new WeakMap();

function node(tag, className, text) {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}
const span = (className, text) => node('span', `deck-inst__${className}`, text);

function svgEl(tag, attrs) {
  const el = document.createElementNS(SVG_NS, tag);
  for (const k of Object.keys(attrs || {})) el.setAttribute(k, String(attrs[k]));
  return el;
}

/** Point on a circle; `deg` 0 = up, clockwise. */
function point(c, r, deg) {
  const rad = (deg * Math.PI) / 180;
  return `${(c + r * Math.sin(rad)).toFixed(2)} ${(c - r * Math.cos(rad)).toFixed(2)}`;
}

/** SVG path of an arc from `from` over `span` degrees (0 < span < 360); '' draws nothing. */
export function arcPath(c, r, from, spanDeg) {
  if (!(spanDeg > 0.01)) return '';
  const sweep = Math.min(spanDeg, 359.9);
  const large = sweep > 180 ? 1 : 0;
  return `M ${point(c, r, from)} A ${r} ${r} 0 ${large} 1 ${point(c, r, from + sweep)}`;
}

function setText(el, text) {
  const s = text == null ? '' : String(text);
  if (el.textContent !== s) el.textContent = s;
}
function setData(el, key, value) {
  const s = value == null ? '' : String(value);
  if (el.dataset[key] !== s) el.dataset[key] = s;
}
function setHidden(el, hidden) {
  if (el.hidden !== hidden) el.hidden = hidden;
}
function setRatio(el, ratio) {
  el.style.setProperty('--ratio', ratio == null ? '0' : ratio.toFixed(3));
}
const pct = (ratio) => `${Math.round(ratio * 100)} %`;

/** Splits "120.0 km/h" into number and unit when the text ends with the unit. */
function splitUnit(text, unit) {
  if (unit && text.length > unit.length && text.endsWith(unit)) {
    return [text.slice(0, -unit.length).trim(), unit];
  }
  return [text, ''];
}

/** A bar (track + fill) with `--ratio` on the bar; the fill hides without a value. */
function bar(className) {
  const track = span(className);
  const fill = span(`${className}-fill`);
  track.append(fill);
  return { track, fill };
}
function paintBar(b, ratio) {
  setRatio(b.track, ratio);
  setHidden(b.fill, ratio == null);
}

// ---------------------------------------------------------------------------
// Builders: one per style; each returns the parts `paint` needs.
// ---------------------------------------------------------------------------

const BUILD = {
  readout(root) {
    const num = span('num');
    const unit = span('unit');
    const tape = bar('tape');
    root.append(num, unit, tape.track);
    return { num, unit, tape };
  },

  ring(root) {
    const svg = svgEl('svg', { class: 'deck-inst__ring', viewBox: '0 0 100 100', 'aria-hidden': 'true' });
    const track = svgEl('path', { class: 'deck-inst__ring-track', d: arcPath(50, 42, RING_START, RING_SPAN) });
    const arc = svgEl('path', { class: 'deck-inst__ring-arc', d: '' });
    svg.append(track, arc);
    const num = span('num');
    root.append(svg, num);
    return { arc, num };
  },

  tanks(root, block) {
    const items = (block.props?.fields || []).map((field) => {
      const tank = span('tank');
      tank.dataset.field = field;
      const num = span('tank-num');
      const col = bar('tank-col');
      const label = span('tank-label');
      tank.append(num, col.track, label);
      root.append(tank);
      return { tank, num, col, label };
    });
    return { items };
  },

  shield(root, block) {
    const svg = svgEl('svg', { class: 'deck-inst__shield', viewBox: '0 0 100 100', 'aria-hidden': 'true' });
    const legend = span('faces');
    const fields = block.props?.fields || [];
    const faces = FACES.filter((f) => fields.includes(`shield_${f}`)).map((face) => {
      const g = svgEl('g', { class: 'deck-inst__face-arc', 'data-face': face, display: 'none' });
      const track = svgEl('path', { class: 'deck-inst__face-track', d: '' });
      const arc = svgEl('path', { class: 'deck-inst__face-value', d: '' });
      g.append(track, arc);
      svg.append(g);
      const item = span('face');
      item.dataset.face = face;
      const short = span('face-short');
      const num = span('face-num');
      item.append(short, num);
      legend.append(item);
      return { face, g, track, arc, item, short, num };
    });
    const num = span('num');
    root.append(svg, num, legend);
    return { faces, num };
  },

  lamps(root, block) {
    const rows = (block.props?.fields || []).map((field) => {
      const row = span('lamp-row');
      row.dataset.field = field;
      const lamp = span('lamp');
      const label = span('lamp-label');
      const word = span('lamp-word');
      row.append(lamp, label, word);
      root.append(row);
      return { row, label, word };
    });
    return { rows };
  },

  quantum(root) {
    const state = span('qt-state');
    const dest = span('qt-dest');
    const eta = span('qt-eta');
    const etaLabel = span('qt-eta-label');
    const etaNum = span('qt-eta-num');
    eta.append(etaLabel, etaNum);
    const dist = span('qt-dist');
    const meter = (name) => {
      const wrap = span('qt-meter');
      wrap.dataset.meter = name;
      const label = span('qt-meter-label');
      const b = bar('qt-bar');
      const num = span('qt-meter-num');
      wrap.append(label, b.track, num);
      return { wrap, label, bar: b, num };
    };
    const spool = meter('spool');
    const calib = meter('calib');
    root.append(state, dest, eta, dist, spool.wrap, calib.wrap);
    return { state, dest, eta, etaLabel, etaNum, dist, spool, calib };
  },

  text(root) {
    const text = span('text');
    root.append(text);
    return { text };
  },

  contract(root) {
    const message = span('ct-message');
    const body = span('ct-body');
    const title = span('ct-title');
    const pair = (name) => {
      const wrap = span(`ct-${name}`);
      const label = span('ct-label');
      const value = span('ct-value');
      wrap.append(label, value);
      return { wrap, label, value };
    };
    const giver = pair('giver');
    const updating = span('ct-updating');
    const objective = pair('objective');
    const progress = pair('progress');
    const track = bar('tape');
    progress.wrap.append(track.track);
    const time = pair('time');
    body.append(title, giver.wrap, updating, objective.wrap, progress.wrap, time.wrap);
    root.append(message, body);
    return { message, body, title, giver, updating, objective, progress, track, time };
  },

  segmented(root) {
    const seg = span('seg');
    // At most 3 items (all options, or prev | current | next).
    const items = [0, 1, 2].map(() => {
      const item = span('seg-item');
      seg.append(item);
      return item;
    });
    const fallback = span('seg-text');
    root.append(seg, fallback);
    return { seg, items, fallback };
  },

  switch(root) {
    const lever = span('lever');
    lever.append(span('knob'));
    const word = span('word');
    const lamp = span('lamp');
    root.append(lever, word, lamp);
    return { word };
  },

  key(root) {
    const word = span('word');
    root.append(word);
    return { word };
  },

  guarded(root) {
    root.dataset.guarded = 'true';
    const cover = span('cover');
    const word = span('word');
    root.append(cover, word);
    return { word };
  },

  lamp(root) {
    const lamp = span('lamp');
    const word = span('word');
    root.append(lamp, word);
    return { word };
  },
};

/** Builds the inner face of `block` in `style`: `span.deck-inst.deck-inst--<style>[data-style]`. */
export function buildFace(style, block) {
  const kind = Object.prototype.hasOwnProperty.call(BUILD, style) ? style : 'text';
  const root = node('span', `deck-inst deck-inst--${kind}`);
  root.dataset.style = kind;
  parts.set(root, BUILD[kind](root, block));
  return root;
}

// ---------------------------------------------------------------------------
// Painters
// ---------------------------------------------------------------------------

/** Shield face geometry for `n` faces present: [centre, span] per face. */
function faceGeometry(face, n) {
  if (n <= 1) return [0, 360 - GAP];
  if (n === 2) return [face === 'back' ? 180 : 0, 180 - GAP];
  return [FACE_CENTRE[face], 90 - GAP];
}

const PAINT = {
  readout(p, iv, nodata) {
    const [num, unit] = iv.state === 'nodata' ? [nodata, ''] : splitUnit(iv.text, iv.unit);
    setText(p.num, num);
    setText(p.unit, unit);
    setHidden(p.unit, unit === '');
    setHidden(p.tape.track, iv.tape == null);
    paintBar(p.tape, iv.tape);
  },

  ring(p, iv, nodata, root) {
    setRatio(root, iv.ratio);
    p.arc.setAttribute('d', iv.ratio == null ? '' : arcPath(50, 42, RING_START, RING_SPAN * iv.ratio));
    p.arc.setAttribute('data-state', iv.state);
    setText(p.num, iv.ratio == null ? nodata : iv.text);
  },

  tanks(p, iv, nodata) {
    p.items.forEach((t, i) => {
      const item = iv.items[i] || { ratio: null, text: '', state: 'nodata', short: '' };
      setData(t.tank, 'state', item.state);
      setText(t.num, item.ratio == null ? nodata : item.text);
      setText(t.label, item.short);
      paintBar(t.col, item.ratio);
    });
  },

  shield(p, iv, nodata, root) {
    setRatio(root, iv.overall.ratio);
    setData(root, 'state', iv.nodata ? 'nodata' : iv.overall.state);
    setText(p.num, iv.nodata ? nodata : iv.overall.text);
    const shown = iv.nodata ? [] : iv.faces;
    for (const f of p.faces) {
      const v = shown.find((x) => x.face === f.face);
      setHidden(f.item, !v);
      f.g.setAttribute('display', v ? 'inline' : 'none');
      if (!v) {
        // A face that disappeared must not keep its last level.
        root.style.removeProperty(`--face-${f.face}`);
        continue;
      }
      const [centre, spanDeg] = faceGeometry(f.face, shown.length);
      const from = centre - spanDeg / 2;
      f.track.setAttribute('d', arcPath(50, 44, from, spanDeg));
      f.arc.setAttribute('d', arcPath(50, 44, from, spanDeg * v.ratio));
      f.g.setAttribute('data-state', v.state);
      setData(f.item, 'state', v.state);
      root.style.setProperty(`--face-${f.face}`, v.ratio.toFixed(3));
      setText(f.short, v.short);
      setText(f.num, v.text || pct(v.ratio));
    }
  },

  lamps(p, iv, nodata) {
    p.rows.forEach((r, i) => {
      const item = iv.items[i] || { label: '', lamp: 'unknown', flashing: false, text: '' };
      setData(r.row, 'lamp', item.lamp);
      setData(r.row, 'flashing', item.flashing ? 'true' : 'false');
      setText(r.label, item.label);
      setText(r.word, item.text || nodata);
    });
  },

  quantum(p, iv, nodata, root, t) {
    setData(root, 'mode', iv.mode);
    setData(p.state, 'state', iv.mode === 'nodata' ? 'nodata' : 'neutral');
    setText(p.state, iv.stateWord || nodata);
    const travel = iv.mode === 'traveling';
    const align = iv.mode === 'aligning';
    setText(p.dest, iv.destination || '');
    setHidden(p.dest, !(travel || align) || !iv.destination);
    setText(p.etaLabel, t('deck.qt.eta'));
    setText(p.etaNum, iv.eta || '');
    setHidden(p.eta, !travel || !iv.eta);
    setText(p.dist, iv.distance || '');
    setHidden(p.dist, !travel || !iv.distance);
    for (const [m, ratio, key] of [[p.spool, iv.spool, 'deck.qt.spool'], [p.calib, iv.calib, 'deck.qt.calib']]) {
      setHidden(m.wrap, !align);
      setText(m.label, t(key));
      paintBar(m.bar, ratio);
      setText(m.num, ratio == null ? nodata : pct(ratio));
    }
  },

  text(p, iv, nodata, root) {
    const empty = !iv || !iv.text; // the view model sends '' for every no-data shape (isNoData)
    setData(root, 'state', empty ? 'nodata' : 'neutral');
    setText(p.text, empty ? nodata : iv.text);
  },

  contract(p, iv, nodata, root, t) {
    const row = (r, key, value) => {
      setHidden(r.wrap, !value);
      setText(r.label, t(key));
      setText(r.value, value);
    };
    setText(p.message, iv.message);
    setHidden(p.message, !iv.message);
    setHidden(p.body, !!iv.message);
    setText(p.title, iv.title);
    row(p.giver, 'deck.contract.giver', iv.giver);
    setText(p.updating, t('deck.contract.updating'));
    setHidden(p.updating, !iv.updating);
    row(p.objective, 'deck.contract.objective', iv.objective);
    row(p.progress, 'deck.contract.progress', iv.progress);
    paintBar(p.track, iv.ratio);
    row(p.time, 'deck.contract.time_left', iv.time);
    setData(p.time.wrap, 'state', iv.timeState);
  },

  segmented(p, iv, nodata) {
    const known = !!(iv && iv.known);
    setHidden(p.seg, !known);
    p.items.forEach((el, i) => {
      const item = known ? iv.items[i] : null;
      setHidden(el, !item);
      setText(el, item ? item.label : '');
      setData(el, 'current', item && item.current ? 'true' : 'false');
    });
    setHidden(p.fallback, known);
    setText(p.fallback, known ? '' : (iv && iv.text) || nodata);
  },

  switch(p, iv, nodata, root, t, view) {
    setData(root, 'state', view.state || 'unknown');
    setText(p.word, view.text || nodata);
  },

  key(p, iv, nodata, root, t, view) {
    setText(p.word, view.text);
    setHidden(p.word, view.text === '');
  },

  lamp(p, iv, nodata, root, t, view) {
    setData(root, 'lamp', view.lamp || 'unknown');
    setData(root, 'flashing', view.flashing ? 'true' : 'false');
    setText(p.word, view.text || nodata);
  },
};
PAINT.guarded = PAINT.key;

/**
 * Paints `faceEl` (from `buildFace`) with the block view (`blockView` output:
 * `view.instrument` for instruments, `view.text/state/lamp` for controls).
 */
export function paintFace(faceEl, view, t) {
  const p = parts.get(faceEl);
  if (!p) return;
  const style = faceEl.dataset.style;
  const iv = view.instrument || (style === 'text' ? { text: view.text } : null);
  if (!iv && !['switch', 'key', 'guarded', 'lamp', 'segmented'].includes(style)) return;
  if (iv && iv.state && style !== 'text') setData(faceEl, 'state', iv.state);
  PAINT[style](p, iv, t('deck.ui.nodata'), faceEl, t, view);
}
