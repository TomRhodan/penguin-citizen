/*
 * Penguin Citizen - Remote Deck blocks
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * Turns one layout block plus the live state into a view model (`blockView`,
 * pure: no DOM, no imports with side effects) and renders/updates its element.
 * Every block has a text label; icons are decoration only.
 */

import { blockIcon, iconSvg } from './icons.js';

/** Annunciator states as the catalog sends them -> lamp colour. */
const LAMPS = {
  NOMINAL: 'nominal',
  OFF: 'off',
  MINOR_ON: 'minor',
  MINOR_FLASHING: 'minor',
  MAJOR_ON: 'major',
  MAJOR_FLASHING: 'major',
};

/** Longest hold the server accepts. */
export const HOLD_MAX_MS = 10000;

/** Clamps a measured hold to the protocol's integer range 1..=10000 ms. */
export function clampHold(ms) {
  const n = Math.round(Number(ms));
  if (!Number.isFinite(n)) return 1;
  return Math.min(HOLD_MAX_MS, Math.max(1, n));
}

/** Fill of a bar in 0..1, or `null` when the field is not a fraction. */
export function barFraction(meta, value) {
  if (!meta || typeof value !== 'number' || !Number.isFinite(value)) return null;
  // Ratio fields arrive multiplied by 100 with unit "%" (catalog transform).
  if (meta.unit === '%') return Math.min(1, Math.max(0, value / 100));
  if (meta.kind === 'ratio01' && value >= 0 && value <= 1) return value;
  return null;
}

/** A toggle's state word: `on`, `off`, `transient` (moving) or `null` (unknown). */
function toggleState(fv) {
  if (!fv) return null;
  if (/ING$/.test(fv.text || '')) return 'transient';
  return fv.state === 'on' || fv.state === 'off' ? fv.state : null;
}

/** The actions a press of `block` can send: `{ main, back }` (names or null). */
export function blockActions(block, meta) {
  const access = meta?.access;
  switch (block.kind) {
    case 'toggle':
      return { main: access?.type === 'toggle' ? access.action : null, back: null };
    case 'cycle':
      return access?.type === 'cycle'
        ? { main: access.forward, back: access.back }
        : { main: null, back: null };
    case 'trigger':
      return { main: block.props?.action || null, back: null };
    default:
      return { main: null, back: null };
  }
}

/**
 * Why `action` cannot be pressed now, as an i18n key, or `null` when it can.
 * `env.online`: the transport is open and the deck got its `hello`.
 */
export function disabledReason(action, env) {
  if (!env.online) return 'deck.disabled.offline';
  if (!env.actionsEnabled) return 'deck.disabled.actions_off';
  if (!env.actions.has(action)) {
    return env.actions.size === 0 ? 'deck.disabled.no_game' : 'deck.disabled.not_offered';
  }
  return null;
}

/**
 * View model of one block.
 * `env`: `{ meta: Map<id, FieldMeta>, values: Object<id, FieldValue>,
 *           actions: Map<name, AllowedAction>, actionsEnabled, online, t }`.
 */
export function blockView(block, env) {
  const props = block.props || {};
  const fieldId = props.field || null;
  const meta = fieldId ? env.meta.get(fieldId) : null;
  const fv = fieldId ? env.values[fieldId] : null;
  const { main, back } = blockActions(block, meta);
  const label = props.label_key ? env.t(props.label_key) : meta?.long_label || meta?.label || block.id;

  const view = {
    id: block.id,
    kind: block.kind,
    label,
    icon: blockIcon(props.label_key),
    text: fv ? fv.text : '',
    bar: null,
    state: null,
    lamp: null,
    flashing: false,
    action: main,
    back,
    hold: block.kind === 'trigger' && props.hold === true,
    pressable: main !== null,
    reason: null,
    backReason: null,
  };

  if (block.kind === 'value') {
    view.bar = barFraction(meta, fv?.value);
  } else if (block.kind === 'toggle') {
    // `state` already respects the catalog's `invert`; the raw `text` does
    // not (an inverted field's text describes the opposite), so on/off show
    // as words and the text only for unknown or moving states.
    view.state = toggleState(fv);
    if (view.state === 'on' || view.state === 'off') view.text = env.t(`deck.ui.${view.state}`);
  } else if (block.kind === 'annunciator') {
    const s = fv?.state || null;
    view.lamp = LAMPS[s] || 'unknown';
    view.flashing = typeof s === 'string' && s.endsWith('_FLASHING');
  }

  if (main) view.reason = disabledReason(main, env);
  if (back) view.backReason = disabledReason(back, env);
  return view;
}

// ---------------------------------------------------------------------------
// DOM
// ---------------------------------------------------------------------------

function span(className, text) {
  const el = document.createElement('span');
  el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}

/**
 * Creates the element of one block. `handlers.press(blockId, which, gesture)`:
 * `which` is `main` or `back`; `gesture` is `{ downAt, keyboard, holdMs? }`
 * (`downAt`: `performance.now()` of this element's pointerdown, or `null`).
 */
export function createBlockEl(block, handlers) {
  const el = document.createElement('div');
  el.className = `deck-block deck-block--${block.kind}`;
  el.dataset.id = block.id;
  // Placement through custom properties (CSP allows CSSOM, not style attributes).
  el.style.setProperty('--col', String(block.x + 1));
  el.style.setProperty('--row', String(block.y + 1));
  el.style.setProperty('--w', String(block.w));
  el.style.setProperty('--h', String(block.h));
  if (block.w >= 2) el.classList.add('is-wide');
  if (block.kind === 'trigger' && block.props?.hold) el.classList.add('is-holdable');

  const pressable = ['toggle', 'cycle', 'trigger'].includes(block.kind);
  const face = document.createElement(pressable ? 'button' : 'div');
  face.className = 'deck-block__face';
  if (pressable) face.type = 'button';

  const icon = blockIcon(block.props?.label_key);
  const iconBox = span('deck-block__icon');
  if (icon) iconBox.append(iconSvg(icon));
  face.append(
    iconBox,
    span('deck-block__label'),
    span('deck-block__value'),
  );
  if (block.kind === 'value') {
    const bar = span('deck-block__bar');
    bar.append(span('deck-block__fill'));
    face.append(bar);
  }
  if (block.kind === 'annunciator') face.append(span('deck-block__lamp'));
  if (block.kind === 'trigger' && block.props?.hold) face.append(span('deck-block__ring'));
  face.append(span('deck-block__spinner'), span('deck-block__flash'));
  el.append(face);

  if (pressable) wirePress(el, face, block, handlers);
  if (block.kind === 'cycle') {
    const backBtn = document.createElement('button');
    backBtn.type = 'button';
    backBtn.className = 'deck-block__back';
    backBtn.textContent = '◀';
    const backDown = trackPointerDown(backBtn);
    backBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      handlers.press(block.id, 'back', backDown.take(e));
    });
    el.append(backBtn);
  }
  return el;
}

/**
 * Remembers when `node` itself last got a pointerdown, so a click can be
 * traced to a gesture that started on this very element. `take(click)` returns
 * the click's gesture and forgets the pointerdown.
 */
function trackPointerDown(node) {
  let downAt = null;
  node.addEventListener(
    'pointerdown',
    (e) => {
      if (e.button === 0) downAt = performance.now();
    },
    { passive: true },
  );
  return {
    take(click) {
      const gesture = { downAt, keyboard: click.detail === 0 };
      downAt = null;
      return gesture;
    },
  };
}

/** Tap = one press on release; a holdable trigger measures the hold. */
function wirePress(el, face, block, handlers) {
  if (!(block.kind === 'trigger' && block.props?.hold)) {
    const down = trackPointerDown(face);
    face.addEventListener('click', (e) => handlers.press(block.id, 'main', down.take(e)));
    return;
  }
  let downAt = null;
  let frame = 0;
  const tick = () => {
    if (downAt === null) return;
    const held = performance.now() - downAt;
    el.style.setProperty('--hold', String(Math.min(1, held / HOLD_MAX_MS)));
    frame = requestAnimationFrame(tick);
  };
  const reset = () => {
    downAt = null;
    cancelAnimationFrame(frame);
    el.classList.remove('is-holding');
    el.style.setProperty('--hold', '0');
  };
  face.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    if (face.getAttribute('aria-disabled') === 'true') {
      // shows the reason, sends nothing
      handlers.press(block.id, 'main', { downAt: performance.now(), keyboard: false });
      return;
    }
    face.setPointerCapture?.(e.pointerId);
    downAt = performance.now();
    el.classList.add('is-holding');
    frame = requestAnimationFrame(tick);
  });
  face.addEventListener('pointerup', () => {
    if (downAt === null) return;
    const started = downAt;
    const held = performance.now() - started;
    reset();
    handlers.press(block.id, 'main', { downAt: started, keyboard: false, holdMs: clampHold(held) });
  });
  // A cancelled gesture (scroll, system UI) is not a deliberate press.
  face.addEventListener('pointercancel', reset);
  // Keyboard activation (Enter/Space) has no pointer: one press with the shortest hold.
  face.addEventListener('click', (e) => {
    if (e.detail === 0) handlers.press(block.id, 'main', { downAt: null, keyboard: true, holdMs: 1 });
  });
  face.addEventListener('contextmenu', (e) => e.preventDefault());
}

/** Updates an element from its view model and press state. */
export function updateBlockEl(el, view, press, t) {
  const face = el.firstElementChild;
  face.querySelector('.deck-block__label').textContent = view.label;
  const value = face.querySelector('.deck-block__value');
  value.textContent = view.text;
  value.hidden = view.text === '';

  if (view.kind === 'toggle') el.dataset.state = view.state || 'unknown';
  if (view.kind === 'annunciator') {
    el.dataset.lamp = view.lamp;
    el.classList.toggle('is-flashing', view.flashing);
  }
  if (view.kind === 'value') {
    const bar = face.querySelector('.deck-block__bar');
    bar.hidden = view.bar === null;
    if (view.bar !== null) el.style.setProperty('--fill', view.bar.toFixed(3));
  }

  if (view.pressable) {
    const disabled = view.reason !== null;
    face.setAttribute('aria-disabled', String(disabled));
    face.title = disabled ? t(view.reason) : view.label;
    el.classList.toggle('is-disabled', disabled);
  }
  const back = el.querySelector('.deck-block__back');
  if (back) {
    back.setAttribute('aria-disabled', String(view.backReason !== null));
    back.title = view.backReason ? t(view.backReason) : t('deck.ui.cycleBack');
  }

  el.classList.toggle('is-pending', !!press?.pending);
  const flash = face.querySelector('.deck-block__flash');
  if (press?.flash) {
    el.dataset.result = press.flash.status;
    flash.textContent = press.flash.text;
  } else {
    delete el.dataset.result;
    flash.textContent = '';
  }
}
