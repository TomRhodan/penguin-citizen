/*
 * Penguin Citizen - Remote Deck UI
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * The same page runs on tablets/phones (WebSocket transport, `deck.html`) and
 * in the desktop Cockpit window (Tauri transport, `cockpit.html`). This file
 * holds the state and the flow; blocks.js renders blocks, model.js has the
 * pure rules.
 *
 * Press rules: one deliberate press sends exactly one `press`, and only a
 * user gesture ever sends one. Nothing is retried or re-sent: when the
 * connection drops (or a send fails), every unanswered press is dropped and
 * its block flashes "connection lost – not confirmed". A reconnect or resync
 * never causes a press.
 */

import { blockView, clampHold, createBlockEl, updateBlockEl } from './blocks.js';
import { iconSvg } from './icons.js';
import { t, setLanguage } from './i18n.js';
import {
  REBUILD_LOCK_MS,
  applyManualPage,
  applyServerPage,
  isLive,
  newPressId,
  pageAfterHello,
  pressAccepted,
} from './model.js';

/** A press without an answer after this long shows "no response". */
const PENDING_TIMEOUT_MS = 8000;
/** How long a press result stays on the block. */
const FLASH_MS = 1600;

const isTauri = typeof window.__TAURI_INTERNALS__ !== 'undefined';

const state = {
  conn: 'connecting',
  /** A `hello` arrived since the transport last opened (presses are allowed). */
  ready: false,
  hello: null,
  helloSeq: 0,
  meta: new Map(),
  actions: new Map(),
  actionsEnabled: false,
  status: 'off',
  values: {},
  context: null,
  pageView: { page: null, manual: false, serverPage: null },
  /** press_id -> { blockId } */
  pending: new Map(),
  /** blockId -> { pending?: press_id, flash?: { status, text } } */
  presses: new Map(),
  pairMode: null, // null | 'pair' | 'revoked'
  pairError: null,
  pairBusy: false,
};

let transport = null;
const ui = {};
let built = { seq: -1, page: null };
/** `performance.now()` of the last grid rebuild; see `pressAccepted`. */
let rebuiltAt = -Infinity;
let settleTimer = 0;
const blockEls = new Map();
let renderQueued = false;

// ---------------------------------------------------------------------------
// Shell
// ---------------------------------------------------------------------------

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function buildShell(root) {
  const deck = el('div', 'deck');
  const header = el('header', 'deck-header');

  const status = el('div', 'deck-status');
  ui.lamp = el('span', 'deck-status__lamp');
  ui.statusText = el('span', 'deck-status__text');
  status.append(ui.lamp, ui.statusText);

  const location = el('div', 'deck-location');
  location.append(iconSvg('map-pin', 'deck-icon deck-location__icon'));
  ui.location = el('span', 'deck-location__text');
  location.append(ui.location);

  ui.dead = el('span', 'deck-dead', t('deck.ui.dead'));
  ui.dead.hidden = true;

  ui.tabs = el('nav', 'deck-tabs');
  ui.tabs.setAttribute('aria-label', t('deck.ui.pages'));

  ui.fullscreen = el('button', 'deck-fullscreen');
  ui.fullscreen.type = 'button';
  ui.fullscreen.title = t('deck.ui.fullscreen');
  ui.fullscreen.setAttribute('aria-label', t('deck.ui.fullscreen'));
  ui.fullscreen.append(iconSvg('maximize'));
  ui.fullscreen.hidden = true;

  header.append(status, location, ui.dead, ui.tabs, ui.fullscreen);

  ui.banner = el('div', 'deck-banner');
  ui.banner.setAttribute('role', 'status');
  ui.banner.hidden = true;

  ui.hint = el('div', 'deck-hint');
  ui.hint.setAttribute('role', 'note');
  ui.hint.hidden = true;
  ui.hintText = el('span', 'deck-hint__text');
  ui.hintClose = el('button', 'deck-hint__close', '×');
  ui.hintClose.type = 'button';
  ui.hintClose.title = t('deck.wake.dismiss');
  ui.hintClose.setAttribute('aria-label', t('deck.wake.dismiss'));
  ui.hint.append(ui.hintText, ui.hintClose);

  ui.grid = el('main', 'deck-grid');
  ui.grid.append(el('p', 'deck-grid__empty', t('deck.ui.loading')));

  ui.pair = buildPairScreen();

  deck.append(header, ui.banner, ui.hint, ui.grid, ui.pair);
  root.replaceChildren(deck);
  ui.deck = deck;
}

function buildPairScreen() {
  const screen = el('section', 'deck-pair');
  screen.hidden = true;
  const card = el('form', 'deck-pair__card');
  card.noValidate = true;
  ui.pairTitle = el('h1', 'deck-pair__title');
  ui.pairText = el('p', 'deck-pair__text');

  const codeLabel = el('label', 'deck-pair__field');
  codeLabel.append(el('span', '', t('deck.pair.code')));
  ui.pairCode = el('input', 'deck-pair__code');
  Object.assign(ui.pairCode, { maxLength: 6, autocomplete: 'off', spellcheck: false, required: true });
  ui.pairCode.setAttribute('autocapitalize', 'characters');
  ui.pairCode.addEventListener('input', () => {
    ui.pairCode.value = ui.pairCode.value.toUpperCase().replace(/[^A-Z0-9]/g, '');
  });
  codeLabel.append(ui.pairCode);

  const nameLabel = el('label', 'deck-pair__field');
  nameLabel.append(el('span', '', t('deck.pair.name')));
  ui.pairName = el('input', 'deck-pair__name');
  Object.assign(ui.pairName, { maxLength: 64, autocomplete: 'off' });
  nameLabel.append(ui.pairName);

  ui.pairError = el('p', 'deck-pair__error');
  ui.pairError.setAttribute('role', 'alert');
  ui.pairSubmit = el('button', 'deck-pair__submit', t('deck.pair.submit'));
  ui.pairSubmit.type = 'submit';

  card.append(ui.pairTitle, ui.pairText, codeLabel, nameLabel, ui.pairError, ui.pairSubmit);
  card.addEventListener('submit', (e) => {
    e.preventDefault();
    const code = ui.pairCode.value.trim();
    if (code.length !== 6) {
      state.pairError = t('deck.pair.error.invalid_code');
    } else if (transport.pair(code, ui.pairName.value.trim())) {
      state.pairBusy = true;
      state.pairError = null;
    } else {
      state.pairError = t('deck.conn.closed');
    }
    render();
  });
  screen.append(card);
  return screen;
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

function scheduleRender() {
  if (renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(() => {
    renderQueued = false;
    render();
  });
}

function currentPage() {
  return state.hello?.layout.pages.find((p) => p.name === state.pageView.page) || null;
}

function online() {
  return state.conn === 'open' && state.ready && state.hello !== null;
}

function env() {
  return {
    meta: state.meta,
    values: state.values,
    actions: state.actions,
    actionsEnabled: state.actionsEnabled,
    online: online(),
    t,
  };
}

function render() {
  renderHeader();
  renderTabs();
  renderGrid();
  renderPair();
}

function renderHeader() {
  let text;
  let lamp;
  if (state.conn !== 'open') {
    text = t(`deck.conn.${state.conn}`);
    lamp = state.conn === 'closed' ? 'bad' : 'wait';
  } else if (!state.hello || !state.ready) {
    text = t('deck.ui.loading');
    lamp = 'wait';
  } else {
    text = t(`deck.status.${state.status}`);
    lamp = isLive(state.status) ? 'ok' : state.status === 'wrong_passphrase' ? 'bad' : 'wait';
  }
  ui.statusText.textContent = text;
  ui.lamp.dataset.lamp = lamp;

  const loc = state.values.location?.text;
  ui.location.textContent = loc && loc !== '---' ? loc : t('deck.ui.noLocation');

  const dead = !!state.context?.dead;
  ui.dead.hidden = !dead;
  ui.deck.classList.toggle('is-dead', dead);
  ui.deck.classList.toggle('is-inactive', !online() || !isLive(state.status));

  let banner = null;
  if (state.conn === 'closed' && state.hello) banner = t('deck.conn.closed');
  else if (state.hello && !state.actionsEnabled) banner = t('deck.ui.actionsOff');
  ui.banner.hidden = banner === null;
  ui.banner.textContent = banner || '';
  ui.banner.dataset.kind = state.conn === 'closed' ? 'bad' : 'info';
}

function renderTabs() {
  const pages = state.hello?.layout.pages || [];
  if (ui.tabs.childElementCount !== pages.length || ui.tabs.dataset.seq !== String(state.helloSeq)) {
    ui.tabs.replaceChildren(
      ...pages.map((page) => {
        const tab = el('button', 'deck-tab', t(page.title_key));
        tab.type = 'button';
        tab.dataset.page = page.name;
        tab.addEventListener('click', () => choosePage(page.name));
        return tab;
      }),
    );
    ui.tabs.dataset.seq = String(state.helloSeq);
  }
  for (const tab of ui.tabs.children) {
    const active = tab.dataset.page === state.pageView.page;
    tab.classList.toggle('is-active', active);
    tab.setAttribute('aria-pressed', String(active));
    const auto = tab.dataset.page === state.pageView.serverPage;
    tab.classList.toggle('is-auto', auto);
    tab.title = auto ? t('deck.ui.autoPage') : '';
  }
}

/** Whether `block` lies fully inside `group` (the layout validates: inside one or outside all). */
function inGroup(block, group) {
  return (
    block.x >= group.x && block.y >= group.y &&
    block.x + block.w <= group.x + group.w && block.y + block.h <= group.y + group.h
  );
}

/**
 * The grid children of `page`: one `div.deck-group` frame per group (placed by
 * `--col/--row/--w/--h`, with its title) holding its blocks, which are placed
 * relative to the group and get `.in-group`; then the ungrouped blocks. Order
 * is reading order (row, then column) so the phone reflow keeps it.
 */
function buildPage(page) {
  const byPos = (a, b) => a.y - b.y || a.x - b.x;
  const groups = [...(page.groups || [])].sort(byPos);
  const blockNode = (block, group) => {
    const node = createBlockEl(block, { press: onPress });
    blockEls.set(block.id, { node, block });
    if (group) {
      node.classList.add('in-group');
      node.style.setProperty('--col', String(block.x - group.x + 1));
      node.style.setProperty('--row', String(block.y - group.y + 1));
    }
    return node;
  };
  const blocks = [...page.blocks].sort(byPos);
  const items = groups.map((group) => {
    const frame = el('div', 'deck-group');
    frame.style.setProperty('--col', String(group.x + 1));
    frame.style.setProperty('--row', String(group.y + 1));
    frame.style.setProperty('--w', String(group.w));
    frame.style.setProperty('--h', String(group.h));
    frame.dataset.title = group.title_key;
    frame.append(el('span', 'deck-group__title', t(group.title_key)));
    for (const block of blocks) if (inGroup(block, group)) frame.append(blockNode(block, group));
    return { node: frame, at: group };
  });
  for (const block of blocks) {
    if (!groups.some((g) => inGroup(block, g))) items.push({ node: blockNode(block, null), at: block });
  }
  return items.sort((a, b) => byPos(a.at, b.at)).map((i) => i.node);
}

function renderGrid() {
  const page = currentPage();
  if (!page) return;
  if (built.seq !== state.helloSeq || built.page !== page.name) {
    const { cols, rows } = state.hello.layout.grid;
    ui.grid.style.setProperty('--cols', String(cols));
    ui.grid.style.setProperty('--rows', String(rows));
    blockEls.clear();
    ui.grid.replaceChildren(...buildPage(page));
    built = { seq: state.helloSeq, page: page.name };
    // Other blocks may now sit under the finger: presses wait until the grid
    // settled (and it fades in meanwhile, as a cue).
    rebuiltAt = performance.now();
    ui.grid.classList.add('is-settling');
    clearTimeout(settleTimer);
    settleTimer = setTimeout(() => ui.grid.classList.remove('is-settling'), REBUILD_LOCK_MS);
  }
  const e = env();
  for (const { node, block } of blockEls.values()) {
    updateBlockEl(node, blockView(block, e), state.presses.get(block.id), t);
  }
}

function renderPair() {
  ui.pair.hidden = state.pairMode === null;
  if (state.pairMode === null) return;
  const revoked = state.pairMode === 'revoked';
  ui.pairTitle.textContent = t(revoked ? 'deck.pair.revokedTitle' : 'deck.pair.title');
  ui.pairText.textContent = revoked ? `${t('deck.pair.revokedText')} ${t('deck.pair.hint')}` : t('deck.pair.hint');
  ui.pairError.textContent = state.pairError || '';
  ui.pairSubmit.disabled = state.pairBusy;
  ui.pairSubmit.textContent = t(state.pairBusy ? 'deck.pair.busy' : 'deck.pair.submit');
  if (!ui.pairName.placeholder) ui.pairName.placeholder = transport.defaultDeviceName || '';
}

// ---------------------------------------------------------------------------
// Presses
// ---------------------------------------------------------------------------

function flash(blockId, status, text) {
  const entry = { flash: { status, text } };
  state.presses.set(blockId, entry);
  setTimeout(() => {
    if (state.presses.get(blockId) === entry) {
      state.presses.delete(blockId);
      scheduleRender();
    }
  }, FLASH_MS);
  scheduleRender();
}

function onPress(blockId, which, gesture) {
  // A press that began before the page changed, or lands while the new page
  // is settling, may have been meant for another block: drop it silently.
  if (!pressAccepted(gesture, rebuiltAt, performance.now())) return;
  const entry = blockEls.get(blockId);
  if (!entry) return;
  const view = blockView(entry.block, env());
  const action = which === 'back' ? view.back : view.action;
  const reason = which === 'back' ? view.backReason : view.reason;
  if (!action) return;
  if (reason) {
    flash(blockId, 'disabled', t(reason));
    return;
  }
  if (state.presses.get(blockId)?.pending) return; // still waiting for the last one

  const pressId = newPressId();
  const msg = { type: 'press', press_id: pressId, action };
  if (view.hold) msg.hold_ms = clampHold(gesture.holdMs ?? 1);
  if (!transport.send(msg)) {
    flash(blockId, 'lost', t('deck.press.lost'));
    return;
  }
  state.pending.set(pressId, { blockId });
  state.presses.set(blockId, { pending: pressId });
  setTimeout(() => expirePress(pressId), PENDING_TIMEOUT_MS);
  scheduleRender();
}

function expirePress(pressId) {
  const p = state.pending.get(pressId);
  if (!p) return;
  state.pending.delete(pressId);
  flash(p.blockId, 'timeout', t('deck.press.timeout'));
}

function onActionResult(msg) {
  const p = state.pending.get(msg.press_id);
  if (!p) return;
  state.pending.delete(msg.press_id);
  flash(p.blockId, msg.status, t(`deck.press.${msg.status}`));
}

/** The connection dropped: unanswered presses are lost, never re-sent. */
function dropPending() {
  const lost = [...state.pending.values()];
  state.pending.clear();
  for (const p of lost) flash(p.blockId, 'lost', t('deck.press.lost'));
}

function choosePage(name) {
  state.pageView = applyManualPage(state.pageView, name);
  transport.send({ type: 'page', name });
  render();
}

// ---------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------

function pageNames() {
  return state.hello?.layout.pages.map((p) => p.name) || [];
}

function onMessage(msg) {
  switch (msg.type) {
    case 'hello':
      // Full resync: everything else follows from the server again.
      state.hello = msg;
      state.ready = true;
      state.helloSeq += 1;
      state.meta = new Map(msg.fields.map((f) => [f.id, f]));
      state.actions = new Map(msg.actions.map((a) => [a.name, a]));
      state.actionsEnabled = msg.actions_enabled;
      state.status = msg.status;
      state.values = {};
      // The server sends `context` right after `hello`; a stale one (e.g. a
      // dead tint) must not survive the resync.
      state.context = null;
      state.pageView = pageAfterHello(state.pageView, pageNames());
      state.pairMode = null;
      state.pairBusy = false;
      state.pairError = null;
      break;
    case 'status':
      state.status = msg.status;
      break;
    case 'fields':
      Object.assign(state.values, msg.values);
      break;
    case 'context':
      state.context = msg.context;
      state.pageView = applyServerPage(state.pageView, msg.page, pageNames());
      break;
    case 'action_result':
      onActionResult(msg);
      break;
    case 'need_pairing':
      if (state.pairMode === null) state.pairMode = 'pair';
      state.pairBusy = false;
      break;
    case 'paired':
      state.pairBusy = false;
      break;
    case 'auth_failed':
      state.pairBusy = false;
      if (state.pairMode === null) state.pairMode = 'pair';
      state.pairError = t(`deck.pair.error.${msg.reason}`);
      break;
    case 'revoked':
      state.hello = null;
      state.ready = false;
      state.pairMode = 'revoked';
      state.pairError = null;
      break;
    default:
      return;
  }
  scheduleRender();
}

function onState(conn) {
  if (conn !== 'open') dropPending();
  // A new socket must authenticate again before it may carry presses.
  if (conn !== 'open') state.ready = false;
  state.conn = conn;
  scheduleRender();
}

// ---------------------------------------------------------------------------
// Wake hint
// ---------------------------------------------------------------------------

const HINT_STORE = 'penguin-deck.wake-hint-dismissed.';

function hintDismissed(kind) {
  try {
    return localStorage.getItem(HINT_STORE + kind) === '1';
  } catch {
    return false; // storage blocked (private mode): show it, cannot remember
  }
}

/** Shows one small, dismissible hint on keeping the screen on (remembered per kind). */
function showWakeHint(kind) {
  if (hintDismissed(kind)) return;
  ui.hintText.textContent = t(`deck.wake.hint_${kind}`);
  ui.hint.hidden = false;
  ui.hintClose.onclick = () => {
    ui.hint.hidden = true;
    try {
      localStorage.setItem(HINT_STORE + kind, '1');
    } catch {
      // not remembered; hidden for this visit
    }
  };
}

// ---------------------------------------------------------------------------
// Start
// ---------------------------------------------------------------------------

async function start() {
  const mod = isTauri ? await import('./transport-tauri.js') : await import('./transport-ws.js');
  const lang = isTauri ? await mod.preferredLanguage() : null;
  setLanguage(lang || navigator.language);
  document.title = t(isTauri ? 'deck.ui.cockpitTitle' : 'deck.ui.title');

  buildShell(document.getElementById('deck-root'));
  transport = await mod.createTransport();
  transport.onMessage(onMessage);
  transport.onState(onState);

  if (!isTauri) {
    const { keepAwake, setupFullscreen } = await import('./wake.js');
    keepAwake(showWakeHint);
    setupFullscreen(ui.fullscreen);
  }
  render();
}

start().catch((e) => console.error('deck: start failed', e));
