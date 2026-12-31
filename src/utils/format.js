/**
 * Formats sizes, dates and numbers in the language of the app.
 *
 * @module utils/format
 */

import { t, getCurrentLanguage } from '../i18n.js';

/**
 * Formats a number with a fixed number of decimals.
 *
 * @param {number} value
 * @param {number} [digits=0] - Decimals to show
 * @returns {string} e.g. "4.2" in English, "4,2" in German and French
 */
export function formatNumber(value, digits = 0) {
  return value.toLocaleString(getCurrentLanguage(), { minimumFractionDigits: digits, maximumFractionDigits: digits });
}

/**
 * Formats a size in bytes with a suitable unit.
 *
 * @param {number} bytes
 * @param {number} [gbDigits=1] - Decimals for sizes of 1 GB and more
 * @returns {string} e.g. "4.2 GB" in English, "4,2 Go" in French
 */
export function formatBytes(bytes, gbDigits = 1) {
  if (bytes < 1024) return t('common:size.b', { n: formatNumber(bytes) });
  if (bytes < 1024 ** 2) return t('common:size.kb', { n: formatNumber(bytes / 1024, 1) });
  if (bytes < 1024 ** 3) return t('common:size.mb', { n: formatNumber(bytes / 1024 ** 2, 1) });
  return t('common:size.gb', { n: formatNumber(bytes / 1024 ** 3, gbDigits) });
}

/**
 * Formats a date without the time.
 *
 * @param {string|number|Date} date - Anything the Date constructor accepts
 * @param {Intl.DateTimeFormatOptions} [options]
 * @returns {string}
 */
export function formatDay(date, options) {
  return new Date(date).toLocaleDateString(getCurrentLanguage(), options);
}

/**
 * Formats a date with the time.
 *
 * @param {string|number|Date} date - Anything the Date constructor accepts
 * @param {Intl.DateTimeFormatOptions} [options]
 * @returns {string}
 */
export function formatDateTime(date, options) {
  return new Date(date).toLocaleString(getCurrentLanguage(), options);
}

/**
 * Formats how long ago a date was.
 *
 * @param {string|number|Date} date - Anything the Date constructor accepts
 * @returns {string} e.g. "5 days ago", or an empty string if the date is invalid
 */
export function formatTimeAgo(date) {
  const mins = Math.floor((Date.now() - new Date(date).getTime()) / 60_000);
  if (Number.isNaN(mins)) return '';
  const rtf = new Intl.RelativeTimeFormat(getCurrentLanguage(), { numeric: 'auto' });
  if (mins < 1) return rtf.format(0, 'second');
  if (mins < 60) return rtf.format(-mins, 'minute');
  const hours = Math.floor(mins / 60);
  if (hours < 24) return rtf.format(-hours, 'hour');
  const days = Math.floor(hours / 24);
  return days < 30 ? rtf.format(-days, 'day') : rtf.format(-Math.floor(days / 30), 'month');
}
