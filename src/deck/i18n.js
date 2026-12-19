/*
 * Penguin Citizen - Remote Deck translations
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * A tiny loader for `locales/{de,en}/deck.json` (flat keys). The app's
 * `src/i18n.js` is not used here: in a plain browser its Tauri calls fail, so
 * it always picks English, and it bundles every page's namespace.
 */

import de from '../locales/de/deck.json';
import en from '../locales/en/deck.json';

const DICTS = { de, en };
let current = 'en';

/** `de` for any German locale code, else `en`. */
export function pickLanguage(code) {
  return String(code || '').toLowerCase().startsWith('de') ? 'de' : 'en';
}

export function setLanguage(code) {
  current = pickLanguage(code);
  document.documentElement.lang = current;
}

/** Translation of `key`, English as fallback, the key itself as last resort. */
export function t(key) {
  return DICTS[current][key] ?? DICTS.en[key] ?? key;
}
