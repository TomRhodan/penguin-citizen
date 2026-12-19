/*
 * Penguin Citizen - Remote Deck: pure state rules (no DOM)
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 */

/**
 * A v4 UUID for `press_id`. `crypto.randomUUID()` exists only in secure
 * contexts, and a LAN address over plain HTTP is not one; `getRandomValues`
 * is available everywhere.
 */
export function newPressId(c = globalThis.crypto) {
  if (typeof c.randomUUID === 'function') return c.randomUUID();
  const b = c.getRandomValues(new Uint8Array(16));
  b[6] = (b[6] & 0x0f) | 0x40;
  b[8] = (b[8] & 0x3f) | 0x80;
  const h = Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

/**
 * Page choice: `{ page, manual, serverPage }`.
 *
 * The server's page is followed whenever it changes to a different value. A
 * page the user tapped sticks until then. `null` from the server means "stay".
 */
export function applyServerPage(view, serverPage, pageNames) {
  if (serverPage == null || serverPage === view.serverPage) return view;
  const page = pageNames.includes(serverPage) ? serverPage : view.page;
  return { page, manual: false, serverPage };
}

export function applyManualPage(view, name) {
  return { ...view, page: name, manual: true };
}

/** After a (re)`hello`: keep the shown page if the layout still has it. */
export function pageAfterHello(view, pageNames) {
  if (view.page && pageNames.includes(view.page)) return view;
  const page = pageNames.includes(view.serverPage) ? view.serverPage : pageNames[0] ?? null;
  return { ...view, page, manual: false };
}

/** After the grid was rebuilt (page change, resync), presses are ignored this long. */
export const REBUILD_LOCK_MS = 600;

/**
 * Whether a press gesture may fire, given when the grid was last rebuilt.
 *
 * A page change can move a different block under the finger (e.g. after
 * cycling the operator mode), so a pointer press counts only if its
 * pointerdown happened on that very element after the new grid settled
 * (`downAt >= rebuiltAt + lockMs`); a hold that started during the settle time
 * is refused too. `downAt === null` (e.g. a click iOS synthesises on the new
 * block under the lifted finger) never counts. Keyboard activation has no
 * pointerdown; it only respects the settle time.
 *
 * `gesture`: `{ downAt: number|null, keyboard: boolean }`; times in ms of
 * `performance.now()`.
 */
export function pressAccepted(gesture, rebuiltAt, now, lockMs = REBUILD_LOCK_MS) {
  if (now - rebuiltAt < lockMs) return false;
  if (gesture.keyboard) return true;
  return typeof gesture.downAt === 'number' && gesture.downAt >= rebuiltAt + lockMs;
}

/** The telemetry state greys the deck unless the game is live. */
export function isLive(status) {
  return status === 'connected';
}
