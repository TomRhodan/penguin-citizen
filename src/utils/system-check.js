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
 * Translates system check results and fix messages from the backend.
 *
 * The backend sends each finding as `{ key, args, text }`: a translation key,
 * raw interpolation values and the English text. Numbers are formatted here
 * for the current language; `text` is the fallback for unknown keys.
 *
 * @module utils/system-check
 */

import { t, getCurrentLanguage } from '../i18n.js';

function localArgs(args = {}) {
  const lang = getCurrentLanguage();
  const out = {};
  for (const [k, v] of Object.entries(args)) out[k] = typeof v === 'number' ? v.toLocaleString(lang) : v;
  return out;
}

/** Detail text of one check result, one line per finding. */
export function checkDetailText(check) {
  if (!check?.details?.length) return check?.detail || '';
  return check.details
    .map((l) => t(`installation:check.detail.${l.key}`, { ...localArgs(l.args), defaultValue: l.text }))
    .join('\n');
}

/** Message of a fix result (`fix_mapcount` etc.). */
export function fixMessageText(result) {
  if (!result) return '';
  if (!result.message_key) return result.message || '';
  return t(`installation:fix.result.${result.message_key}`, { ...localArgs(result.message_args), defaultValue: result.message });
}
