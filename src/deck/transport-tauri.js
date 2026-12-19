/*
 * Penguin Citizen - Remote Deck transport for the Cockpit window
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * Same message shapes as the WebSocket, over Tauri: `deck_local_connect`
 * starts a pre-authenticated session, `deck_local_send` passes one client
 * message, and the `deck-local` event carries every server message.
 */

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

/** Reconnect backoff, like the WebSocket transport. */
const BACKOFF_MS = [1000, 2000, 5000];

function log(level, message) {
  invoke('app_log', { level, category: 'deck', message }).catch(() => {});
}

/** The app's configured language, else the system locale, else `null`. */
export async function preferredLanguage() {
  const config = await invoke('load_config').catch(() => null);
  if (config?.language) return config.language;
  return invoke('get_system_locale').catch(() => null);
}

export async function createTransport() {
  const messageFns = [];
  const stateFns = [];
  let closed = false;
  let attempt = 0;
  let open = false;
  let timer = null;
  const setState = (s) => stateFns.forEach((fn) => fn(s));

  // Listen before connecting, or the first `hello` could be missed.
  const unlisten = await listen('deck-local', (event) => {
    messageFns.forEach((fn) => fn(event.payload));
  });

  function retry() {
    open = false;
    setState('closed');
    if (closed || timer !== null) return;
    const delay = BACKOFF_MS[Math.min(attempt, BACKOFF_MS.length - 1)];
    attempt += 1;
    timer = setTimeout(() => {
      timer = null;
      connect();
    }, delay);
  }

  async function connect() {
    if (closed) return;
    setState('connecting');
    try {
      // Replaces any earlier session of this window (e.g. after a reload).
      await invoke('deck_local_connect');
      attempt = 0;
      open = true;
      setState('open');
    } catch (e) {
      log('error', `deck_local_connect failed: ${e}`);
      retry();
    }
  }
  // Deferred so the app can register its handlers first.
  setTimeout(connect, 0);

  return {
    /** Sends `msg` if the session is up; a failed send closes and reconnects. */
    send(msg) {
      if (!open) return false;
      invoke('deck_local_send', { msg }).catch((e) => {
        log('warn', `deck_local_send failed: ${e}`);
        if (open) retry();
      });
      return true;
    },
    onMessage: (fn) => messageFns.push(fn),
    onState: (fn) => stateFns.push(fn),
    close() {
      closed = true;
      clearTimeout(timer);
      unlisten();
    },
  };
}
