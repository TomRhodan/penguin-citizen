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
 * Translates the errors of commands that need the installation for themselves;
 * any other error is returned as text.
 * @param {*} err
 * @returns {string}
 */
export function busyErrorText(err) {
  const text = String(err?.message ?? err);
  if (text.includes('game_running')) return t('help:repair.error.gameRunning');
  if (text.includes('install_running')) return t('help:repair.error.installRunning');
  return text;
}

/**
 * Result of the path validation as text: write permission, then free space.
 *
 * @param {Object} result - Result of validate_install_path
 * @returns {string}
 */
export function pathValidationText(result) {
  const { location: path, free_space_gb: free } = result;
  if (!path) return t('installation:error.pleaseEnterPath');
  if (!result.writable) return t('installation:validation.notWritable', { path });
  if (!result.valid) return t('installation:check.detail.diskspace', { free, path, required: 100 });
  return t('installation:validation.freeSpace', { free, path });
}

/**
 * Adds a hint with a one-click subfolder (or the default folder) below the path
 * validation message when the chosen folder already holds other files or the
 * Wine environment of other programs. Using it anyway stays possible.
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
  const programs = result.other_programs ?? [];
  text.textContent = programs.length
    ? t('installation:folder.otherPrograms', { names: nameList(programs) })
    : t('installation:folder.notEmpty', { names: nameList(result.foreign_entries) });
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
