/**
 * Shared bits for choosing and clearing the installation folder.
 *
 * @module utils/install-path
 */

import { t } from '../i18n.js';

/** Names listed before "and N more". */
const MAX_NAMES = 5;

/**
 * "a, b, c and 4 more" for a list of file names.
 * @param {string[]} names
 * @returns {string}
 */
export function nameList(names) {
  const shown = names.slice(0, MAX_NAMES).join(', ');
  const more = names.length - MAX_NAMES;
  return more > 0 ? t('installation:folder.namesMore', { names: shown, count: more }) : shown;
}

/**
 * Adds a hint with a one-click subfolder below the path validation message when
 * the chosen folder already holds other files. Using it anyway stays possible.
 *
 * @param {HTMLElement} msgEl - The validation message element
 * @param {Object} result - Result of validate_install_path
 * @param {function(string): void} onUse - Called with the suggested path
 */
export function appendSubfolderHint(msgEl, result, onUse) {
  if (!result.suggested_path) return;
  const hint = document.createElement('div');
  hint.className = 'path-subfolder-hint validation-warn';
  const text = document.createElement('span');
  text.textContent = t('installation:folder.notEmpty', { names: nameList(result.foreign_entries) });
  const btn = document.createElement('button');
  btn.type = 'button';
  btn.className = 'btn btn-secondary btn-sm';
  btn.textContent = t('installation:folder.useSubfolder', { path: result.suggested_path });
  // Keeps the focus in the path field: its blur handler validates again, which
  // would remove this button before the click arrives.
  btn.addEventListener('mousedown', (e) => e.preventDefault());
  btn.addEventListener('click', () => onUse(result.suggested_path));
  hint.append(text, btn);
  msgEl.append(hint);
}
