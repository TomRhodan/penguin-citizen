/*
 * Penguin Citizen - Remote Deck WebSocket transport (tablets and phones)
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * Owns the device token and pairing: authenticates with the stored token,
 * pairs from a `#pair=<secret>` link or a typed code, and reconnects with
 * backoff. Besides the server's messages it delivers `{ type: 'need_pairing' }`
 * when the device has no token.
 */

const TOKEN_KEY = 'pc-deck-token';
const BACKOFF_MS = [1000, 2000, 5000];

function storedToken() {
  try {
    return localStorage.getItem(TOKEN_KEY);
  } catch {
    return null;
  }
}

function storeToken(token) {
  try {
    if (token) localStorage.setItem(TOKEN_KEY, token);
    else localStorage.removeItem(TOKEN_KEY);
  } catch {
    // Private mode without storage: pairing lasts for this page only.
  }
}

/** Takes `#pair=<secret>` out of the address bar (single use, never bookmarked). */
function takePairSecret() {
  const match = /^#pair=([^&]+)/.exec(location.hash);
  if (!match) return null;
  history.replaceState(null, '', location.pathname + location.search);
  return decodeURIComponent(match[1]);
}

/** A readable default name for the device list in Penguin Citizen. */
export function guessDeviceName() {
  const ua = navigator.userAgent || '';
  if (/iPad/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) return 'iPad';
  if (/iPhone/.test(ua)) return 'iPhone';
  if (/Android/.test(ua)) return /Mobile/.test(ua) ? 'Android phone' : 'Android tablet';
  return 'Browser';
}

export function createTransport() {
  const messageFns = [];
  const stateFns = [];
  let ws = null;
  let token = storedToken();
  let pairSecret = takePairSecret();
  let attempt = 0;
  let timer = null;
  let closed = false;

  const emit = (msg) => messageFns.forEach((fn) => fn(msg));
  const setState = (s) => stateFns.forEach((fn) => fn(s));
  const raw = (msg) => {
    if (ws?.readyState !== WebSocket.OPEN) return false;
    ws.send(JSON.stringify(msg));
    return true;
  };

  function connect() {
    clearTimeout(timer);
    timer = null;
    if (closed) return;
    setState('connecting');
    const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
    const socket = new WebSocket(`${scheme}://${location.host}/ws`);
    ws = socket;
    socket.addEventListener('open', () => {
      setState('open');
      if (pairSecret) {
        raw({ type: 'pair', secret_or_code: pairSecret, device_name: guessDeviceName() });
        pairSecret = null;
      } else if (token) {
        raw({ type: 'auth', token });
      } else {
        emit({ type: 'need_pairing' });
      }
    });
    socket.addEventListener('message', (event) => {
      let msg;
      try {
        msg = JSON.parse(event.data);
      } catch {
        return;
      }
      if (msg.type === 'hello') attempt = 0;
      if (msg.type === 'paired') {
        token = msg.token;
        storeToken(token);
      }
      if (msg.type === 'revoked') {
        token = null;
        storeToken(null);
      }
      if (msg.type === 'auth_failed' && ['invalid_token', 'unauthenticated'].includes(msg.reason)) {
        // The socket closes next; the reconnect then asks for a code.
        token = null;
        storeToken(null);
      }
      emit(msg);
    });
    socket.addEventListener('close', () => {
      if (ws !== socket) return;
      ws = null;
      if (closed) return;
      setState('closed');
      const delay = BACKOFF_MS[Math.min(attempt, BACKOFF_MS.length - 1)];
      attempt += 1;
      timer = setTimeout(connect, delay);
    });
  }

  // Back on Wi-Fi or back in the foreground: do not wait for the backoff.
  const retryNow = () => {
    if (!closed && ws === null && timer !== null) connect();
  };
  window.addEventListener('online', retryNow);
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') retryNow();
  });

  connect();

  return {
    /** Sends `msg` if the socket is open; returns whether it was sent. */
    send: raw,
    onMessage: (fn) => messageFns.push(fn),
    onState: (fn) => stateFns.push(fn),
    close() {
      closed = true;
      clearTimeout(timer);
      ws?.close();
    },
    /** Pairs with the code shown in Penguin Citizen. */
    pair(code, deviceName) {
      return raw({
        type: 'pair',
        secret_or_code: String(code).trim().toUpperCase(),
        device_name: deviceName || guessDeviceName(),
      });
    },
    defaultDeviceName: guessDeviceName(),
  };
}
