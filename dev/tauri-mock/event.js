/* Dev-only stand-in for @tauri-apps/api/event (see core.js). */
const handlers = new Map();

export async function listen(event, handler) {
  if (!handlers.has(event)) handlers.set(event, new Set());
  handlers.get(event).add(handler);
  return () => handlers.get(event)?.delete(handler);
}

export async function once(event, handler) {
  const un = await listen(event, (e) => { un(); handler(e); });
  return un;
}

export async function emit(event, payload) {
  for (const h of handlers.get(event) || []) h({ event, payload });
}

// Lets the browser console fake backend events: __mockEmit('launch-log', 'line')
window.__mockEmit = emit;
