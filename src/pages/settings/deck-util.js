/*
 * Penguin Citizen - Star Citizen Linux Manager
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

/**
 * Small helpers shared by the Cockpit settings pieces (deck card, pairing panel).
 *
 * @module pages/settings/deck-util
 */

import { showNotification } from '../../utils/dialogs.js';
import { t } from '../../i18n.js';

/** Key in the `settings` namespace for the deck card's texts. */
export const k = (key) => `settings:deck.${key}`;

/**
 * Text for a backend error code. Looks in `settings:deck.error.*` (deck commands),
 * then `cockpit:error.*` (cockpit commands); anything else (an unexpected string)
 * gets a generic text that names it.
 *
 * @param {unknown} err - The rejected value of `invoke` (a code string)
 * @returns {string}
 */
export function deckErrorText(err) {
  const code = String(err ?? '');
  if (/^[a-z_]+$/.test(code)) {
    const text = t(k(`error.${code}`), { defaultValue: '' }) || t(`cockpit:error.${code}`, { defaultValue: '' });
    if (text) return text;
  }
  return t(k('error.unknown'), { code });
}

/** Copies text, with a fallback for webviews without the async clipboard API. */
async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // fall through to the legacy path
  }
  const area = document.createElement('textarea');
  area.value = text;
  area.setAttribute('readonly', '');
  area.style.position = 'fixed';
  area.style.opacity = '0';
  document.body.appendChild(area);
  area.select();
  let ok = false;
  try {
    ok = document.execCommand('copy');
  } catch {
    ok = false;
  }
  area.remove();
  return ok;
}

export async function copyWithFeedback(text) {
  if (!text) return;
  const ok = await copyText(text);
  if (ok) showNotification(t(k('copied')), 'success');
  else showNotification(t(k('copyFailed')), 'error');
}
