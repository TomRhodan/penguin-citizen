/* Dev-only stand-in for @tauri-apps/plugin-opener (see core.js). */
export async function openUrl(url) { window.open(url, '_blank'); }
export async function openPath() {}
