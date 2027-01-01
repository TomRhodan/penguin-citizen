/*
 * Dev-only stand-in for @tauri-apps/api/core.
 *
 * Loaded only by `npm run dev:mock` (vite --mode mock, see vite.config.js),
 * never by `vite build`. Lets every page render in a plain browser with
 * realistic, synthetic data so layout and copy can be checked without the
 * Rust backend. Unknown commands resolve to null and are logged once.
 *
 * Scenario switches via the URL query: ?mock=fresh (nothing installed),
 * ?mock=running (game running), ?mock=problems (missing shader cache,
 * outdated translation, degraded server), ?mock=screenshots (everything fine,
 * no update notice; used by scripts/screenshots.mjs).
 */
import { fixtures } from './fixtures.js';

const scenario = new URLSearchParams(location.search).get('mock') || 'default';
const warned = new Set();

// Calls without an answer yet; scripts/screenshots.mjs waits until there are none.
window.__mockPending = 0;

export async function invoke(cmd, args = {}) {
  window.__mockPending += 1;
  try {
    return await answer(cmd, args);
  } finally {
    window.__mockPending -= 1;
  }
}

async function answer(cmd, args) {
  await new Promise((r) => setTimeout(r, 60));
  const entry = fixtures[cmd];
  if (entry === undefined) {
    if (!warned.has(cmd)) {
      warned.add(cmd);
      console.info(`[tauri-mock] no fixture for "${cmd}"`, args);
    }
    return null;
  }
  const value = typeof entry === 'function' ? entry(args, scenario) : entry;
  if (value instanceof Error) throw value.message;
  return structuredClone(value);
}

export function convertFileSrc(path) {
  return path;
}

export function isTauri() {
  return false;
}
