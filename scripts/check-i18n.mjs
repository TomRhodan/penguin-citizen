#!/usr/bin/env node
/*
 * check-i18n.mjs
 *
 * Verifies that every static translation key used in the frontend exists in
 * both locales (de and en), that both locales define the same keys, and that
 * no German text hides in `defaultValue` fallbacks or uses ae/oe/ue spellings.
 *
 * Static keys: t('ns:key'), t("ns:key"), data-i18n="ns:key",
 * data-i18n-attr="attr:ns:key". Template keys with ${...} are dynamic and
 * are checked by prefix only (the static part before ${ must match at least
 * one existing key).
 *
 * Exit code 1 on any error. Usage: npm run check:i18n
 */
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

const ROOT = new URL('..', import.meta.url).pathname;
const SRC = join(ROOT, 'src');
const LOCALES = join(SRC, 'locales');
const LANGS = ['de', 'en', 'fr'];
const DEFAULT_NS = 'common';

// Directories whose files do not use the app's i18next instance.
const SKIP_DIRS = new Set(['locales', 'deck', 'data', 'assets']);

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) {
      if (!SKIP_DIRS.has(name)) walk(p, out);
    } else if (/\.(js|html)$/.test(name)) {
      out.push(p);
    }
  }
  return out;
}

function flatten(obj, prefix = '', out = {}) {
  for (const [k, v] of Object.entries(obj)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === 'object') flatten(v, key, out);
    else out[key] = v;
  }
  return out;
}

const locales = {};
for (const lang of LANGS) {
  locales[lang] = {};
  for (const file of readdirSync(join(LOCALES, lang))) {
    if (!file.endsWith('.json')) continue;
    const ns = file.replace(/\.json$/, '');
    locales[lang][ns] = flatten(JSON.parse(readFileSync(join(LOCALES, lang, file), 'utf8')));
  }
}

// i18next plural/context suffixes resolve to the base key.
const PLURAL = /_(zero|one|two|few|many|other)$/;
function has(lang, ns, key) {
  const table = locales[lang][ns];
  if (!table) return false;
  if (key in table) return true;
  return Object.keys(table).some((k) => k.replace(PLURAL, '') === key);
}
function hasPrefix(lang, ns, prefix) {
  const table = locales[lang][ns];
  return !!table && Object.keys(table).some((k) => k.startsWith(prefix));
}

function split(full) {
  const i = full.indexOf(':');
  return i === -1 ? [DEFAULT_NS, full] : [full.slice(0, i), full.slice(i + 1)];
}

const errors = [];
const warnings = [];

// Words that almost always mean a missing umlaut in German UI text.
const TRANSLIT = /\b(\w*(fuer|ueber|Ueber|zurueck|Zurueck|moeglich|Moeglich|koenn|Koenn|muess|Muess|waehl|Waehl|aender|Aender|Aend|oeffn|Oeffn|geraet|Geraet|pruef|Pruef|laeuft|Laeuft|loesch|Loesch|hinzufueg|Hinzufueg|schliess|Schliess|groess|Groess|naechst|Naechst|verfueg|Verfueg|ausfuehr|Ausfuehr|wuerde|benoetig|Benoetig|unterstuetz|Unterstuetz|ungueltig|Ungueltig|gueltig|Gueltig|spaet|Spaet|haeufig|zuverlaess|Zuverlaess|uebernehm|Uebernehm|beschaedig|Beschaedig|ueberschr|Ueberschr|frueh|Frueh|natuerlich|Natuerlich|Grafikqualitaet|qualitaet|Qualitaet|Aktivitaet|Kompatibilitaet|kompatibilitaet|Geraete|Laenge|Schluessel|schluessel|Groesse|Hoehe|hoeh|Tastatur)\w*)\b/;
const TRANSLIT_FALSE = /^(Tastatur\w*)$/;

for (const lang of ['de']) {
  for (const [ns, table] of Object.entries(locales[lang])) {
    for (const [key, val] of Object.entries(table)) {
      if (typeof val !== 'string') continue;
      const m = val.match(TRANSLIT);
      if (m && !TRANSLIT_FALSE.test(m[1])) errors.push(`de/${ns}.json "${key}": transliterated umlaut "${m[1]}"`);
    }
  }
}

// Same key set in every language.
for (const ns of new Set(LANGS.flatMap((l) => Object.keys(locales[l])))) {
  const en = new Set(Object.keys(locales.en[ns] || {}));
  for (const lang of LANGS.filter((l) => l !== 'en')) {
    const other = new Set(Object.keys(locales[lang][ns] || {}));
    for (const k of other) if (!en.has(k)) errors.push(`${ns}:${k} exists in ${lang} but not in en`);
    for (const k of en) if (!other.has(k)) errors.push(`${ns}:${k} exists in en but not in ${lang}`);
  }
}

const T_CALL = /\bt\(\s*(['"`])((?:(?!\1).)+)\1\s*(,\s*\{[^)]*?defaultValue:\s*(['"`])((?:(?!\4).)*)\4)?/g;
const T_POSITIONAL = /\bt\(\s*(['"`])([\w.:]+)\1\s*,\s*(['"])((?:(?!\3).)*)\3/g;
const DATA_I18N = /data-i18n="([^"]+)"/g;
const DATA_I18N_ATTR = /data-i18n-attr="[a-z-]+:([^"]+)"/g;
const GERMAN = /[äöüÄÖÜß]|\b(der|die|das|nicht|und|Keine|kein|wird|gefunden|Gerät)\b/;

for (const file of walk(SRC)) {
  const rel = relative(ROOT, file);
  const text = readFileSync(file, 'utf8');
  const keys = [];
  for (const m of text.matchAll(T_CALL)) {
    keys.push(m[2]);
    if (m[5] && GERMAN.test(m[5])) errors.push(`${rel}: German defaultValue for ${m[2]}: "${m[5]}"`);
  }
  // Positional fallback: t('ns:key', 'text'). Same rule as defaultValue.
  for (const m of text.matchAll(T_POSITIONAL)) {
    if (GERMAN.test(m[4]) || TRANSLIT.test(m[4])) errors.push(`${rel}: German fallback for ${m[2]}: "${m[4]}"`);
  }
  for (const m of text.matchAll(DATA_I18N)) keys.push(m[1]);
  for (const m of text.matchAll(DATA_I18N_ATTR)) keys.push(m[1]);

  for (const full of keys) {
    if (!/^[\w.:${}\-]+$/.test(full)) continue; // not a key (e.g. prose in a template)
    const dyn = full.indexOf('${');
    const [ns, key] = split(dyn === -1 ? full : full.slice(0, dyn));
    for (const lang of LANGS) {
      const ok = dyn === -1 ? has(lang, ns, key) : hasPrefix(lang, ns, key);
      if (!ok) errors.push(`${rel}: ${ns}:${key}${dyn === -1 ? '' : '…'} missing in ${lang}`);
    }
  }
}

const uniq = [...new Set(errors)];
for (const w of warnings) console.warn(`warn  ${w}`);
for (const e of uniq) console.error(`error ${e}`);
console.log(`check-i18n: ${uniq.length} error(s), ${warnings.length} warning(s)`);
process.exit(uniq.length ? 1 : 0);
