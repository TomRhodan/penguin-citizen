/*
 * Takes every screenshot of the website, handbook and README:
 *
 *   npm run screenshots              all of them
 *   npm run screenshots -- deck      only files whose name contains "deck"
 *
 * Nothing has to be started or clicked. The app's pages run in a headless
 * Chromium with the invented data of dev/tauri-mock, the deck with messages
 * from the Rust demo. So no game is needed and no private path gets into a
 * picture. Set CHROMIUM=/path/to/browser if none is found.
 *
 * Plain Node (22+) and the vite that is installed anyway: the browser is
 * driven through its DevTools protocol.
 */
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer } from 'vite';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const OUT = join(ROOT, 'docs/penguin-citizen.de/assets/screenshots');
/** The mock's data is from around this day; a fixed clock keeps "2 days ago" stable. */
const NOW = Date.parse('2026-12-20T12:00:00Z');

const APP = { width: 1693, height: 1130 };
const TABLET = { width: 1280, height: 800 };
const PHONE = { width: 390, height: 844, mobile: true };

/** One entry per picture. `page`/`tab` are the router's names (src/router.js). */
const SHOTS = [
  { file: 'play.png', page: 'play', tab: 'start' },
  { file: 'launch-profiles.png', page: 'play', tab: 'profiles' },
  { file: 'launch-options.png', page: 'play', tab: 'options' },
  { file: 'game-versions.png', page: 'versions', tab: 'keybinding' },
  { file: 'graphics-settings.png', page: 'versions', tab: 'usercfg' },
  { file: 'localization.png', page: 'versions', tab: 'localization' },
  { file: 'wine-runners.png', page: 'wine' },
  { file: 'help.png', page: 'help' },
  { file: 'installation.png', page: 'installation' },
  { file: 'system-check.png', page: 'installation', click: '#btn-run-check' },
  { file: 'settings.png', page: 'settings', tab: 'app' },
  { file: 'settings-cockpit.png', page: 'settings', tab: 'cockpit' },
  { file: 'about.png', page: 'about' },
  { file: 'handbook/keybindings.png', page: 'versions', tab: 'keybinding' },
  { file: 'handbook/backups.png', page: 'versions', tab: 'backups' },
  { file: 'handbook/storage.png', page: 'versions', tab: 'storage' },
  { file: 'handbook/compare.png', page: 'versions', tab: 'compare' },
  { file: 'deck-pilot.png', deck: 'de', size: TABLET },
  { file: 'deck-pilot-en.png', deck: 'en', size: TABLET },
  { file: 'deck-phone.png', deck: 'de', size: PHONE },
  { file: 'deck-phone-en.png', deck: 'en', size: PHONE },
];

/** Pages open at the same time. */
const PARALLEL = 4;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function findBrowser() {
  const names = ['chromium', 'chromium-browser', 'google-chrome-stable', 'google-chrome', 'brave'];
  const paths = (process.env.PATH || '').split(delimiter).flatMap((dir) => names.map((n) => join(dir, n)));
  const found = process.env.CHROMIUM || paths.find((p) => existsSync(p));
  if (!found) throw new Error('No Chromium or Chrome found. Install one or set CHROMIUM=/path/to/browser.');
  return found;
}

/** The messages a real deck session sends in the demo's combat phase. */
function deckMessages(tmp) {
  const file = join(tmp, 'deck.json');
  const run = spawnSync('cargo', [
    'test', '--locked', '--manifest-path', 'src-tauri/Cargo.toml', '--features', 'deck-demo', '--lib',
    'dump_messages_for_screenshots', '--', '--ignored',
  ], { cwd: ROOT, env: { ...process.env, PENGUIN_DECK_DUMP: file }, encoding: 'utf8' });
  if (run.status !== 0 || !existsSync(file)) throw new Error(`The deck's demo data could not be created:\n${run.stdout}\n${run.stderr}`);
  return readFileSync(file, 'utf8');
}

async function startBrowser(tmp) {
  const child = spawn(findBrowser(), [
    '--headless=new', '--remote-debugging-port=0', `--user-data-dir=${join(tmp, 'profile')}`,
    '--no-first-run', '--no-default-browser-check', '--hide-scrollbars', '--force-device-scale-factor=1',
    '--force-color-profile=srgb', '--disable-background-timer-throttling', '--disable-renderer-backgrounding',
    '--disable-backgrounding-occluded-windows', 'about:blank',
  ], { stdio: ['ignore', 'ignore', 'pipe'] });
  const url = await new Promise((done, fail) => {
    let log = '';
    const timer = setTimeout(() => fail(new Error(`The browser did not start:\n${log}`)), 20_000);
    child.on('error', fail);
    child.on('exit', () => fail(new Error(`The browser ended:\n${log}`)));
    child.stderr.on('data', (data) => {
      log += data;
      const match = log.match(/DevTools listening on (ws:\S+)/);
      if (match) { clearTimeout(timer); done(match[1]); }
    });
  });
  return { child, url };
}

/** Minimal DevTools client: `send(method, params, sessionId)` and events. */
async function connect(url) {
  const ws = new WebSocket(url);
  await new Promise((done, fail) => { ws.onopen = done; ws.onerror = () => fail(new Error('No connection to the browser')); });
  const waiting = new Map();
  const listeners = new Set();
  let nextId = 0;
  ws.onmessage = ({ data }) => {
    const msg = JSON.parse(data);
    if (!msg.id) { listeners.forEach((fn) => fn(msg)); return; }
    const { done, fail } = waiting.get(msg.id);
    waiting.delete(msg.id);
    if (msg.error) fail(new Error(msg.error.message)); else done(msg.result);
  };
  const send = (method, params = {}, sessionId) => new Promise((done, fail) => {
    const id = ++nextId;
    waiting.set(id, { done, fail });
    ws.send(JSON.stringify({ id, method, params, sessionId }));
  });
  return { send, on: (fn) => listeners.add(fn) };
}

/** Opens a page in a window of its own: in a covered tab nothing is drawn, and some pages wait for that. `problems` collects what went wrong in it. */
async function openTab(browser, url, size, script) {
  const { targetId } = await browser.send('Target.createTarget', { url: 'about:blank', newWindow: true });
  const { sessionId } = await browser.send('Target.attachToTarget', { targetId, flatten: true });
  const send = (method, params) => browser.send(method, params, sessionId);
  const problems = [];
  browser.on((msg) => {
    if (msg.sessionId !== sessionId) return;
    if (msg.method === 'Runtime.exceptionThrown') {
      problems.push(msg.params.exceptionDetails.exception?.description || msg.params.exceptionDetails.text);
    }
    if (msg.method === 'Runtime.consoleAPICalled') {
      const text = msg.params.args.map((a) => a.value ?? a.description ?? '').join(' ');
      if (msg.params.type === 'error' || text.startsWith('[tauri-mock] no fixture')) problems.push(text);
    }
  });
  const evaluate = async (expression) => {
    const { result, exceptionDetails } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description || exceptionDetails.text);
    return result.value;
  };
  await send('Runtime.enable');
  await send('Page.enable');
  await send('Emulation.setDeviceMetricsOverride', { width: size.width, height: size.height, deviceScaleFactor: 1, mobile: !!size.mobile });
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  await send('Page.addScriptToEvaluateOnNewDocument', { source: script });
  await send('Page.navigate', { url });
  return { send, evaluate, problems, close: () => browser.send('Target.closeTarget', { targetId }) };
}

/** Waits until every backend call is answered, fonts are there and the page has not changed for a while. */
const SETTLED = `(async () => {
  await document.fonts.ready;
  await new Promise((done, fail) => {
    const end = setTimeout(() => fail(new Error('The page does not come to rest')), 15000);
    let quiet;
    const wait = () => {
      clearTimeout(quiet);
      quiet = setTimeout(() => {
        if (window.__mockPending) { wait(); return; }
        clearTimeout(end);
        watcher.disconnect();
        done();
      }, 600);
    };
    const watcher = new MutationObserver(wait);
    watcher.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    wait();
  });
  await document.fonts.ready;
})()`;

const fixedClock = `{
  const shift = ${NOW} - Date.now();
  const Real = Date;
  window.Date = class extends Real {
    constructor(...args) { super(...(args.length ? args : [Real.now() + shift])); }
    static now() { return Real.now() + shift; }
  };
}`;

/** Stands in for the deck server: a socket that sends the recorded messages. */
const deckScript = (lang, messages) => `
  Object.defineProperty(navigator, 'language', { value: ${JSON.stringify(lang)} });
  window.WebSocket = class extends EventTarget {
    static OPEN = 1;
    readyState = 1;
    constructor() {
      super();
      setTimeout(() => {
        this.emit(new Event('open'));
        for (const msg of ${messages}) this.emit(new MessageEvent('message', { data: JSON.stringify(msg) }));
      }, 50);
    }
    emit(event) { this['on' + event.type]?.(event); this.dispatchEvent(event); }
    send() {}
    close() {}
  };`;

/** What a page shows while it waits; a picture of that would be useless. */
const LOADING = '.runners-loading-state, .runners-loading-spinner, .loading-spinner-inline, .verb-spinner, '
  + '.dash-skeleton, .news-skeleton, .profiles-loading-skeleton, .opt-loading, .runner-loading';

async function capture(tab, file) {
  const loading = await tab.evaluate(`[...document.querySelectorAll(${JSON.stringify(LOADING)})].filter((el) => el.checkVisibility()).map((el) => el.className).join(', ')`);
  if (loading) throw new Error(`The page is still loading (${loading})`);
  const { data } = await tab.send('Page.captureScreenshot', { format: 'png' });
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, Buffer.from(data, 'base64'));
}

async function takeAppShot(browser, base, shot, file) {
  const tab = await openTab(browser, `${base}/index.html?mock=screenshots`, shot.size || APP, fixedClock);
  for (let i = 0; !(await tab.evaluate("!!document.querySelector('#content > *')")); i += 1) {
    if (i > 100) throw new Error(`The app did not start: ${tab.problems.join('\n')}`);
    await sleep(100);
  }
  await tab.evaluate(SETTLED);
  await tab.evaluate(`import('/router.js').then(({ router }) => router.navigate(${JSON.stringify(shot.page)}, ${JSON.stringify(shot.tab ? { tab: shot.tab } : {})}))`);
  await tab.evaluate(SETTLED);
  if (shot.click) {
    await tab.evaluate(`document.querySelector(${JSON.stringify(shot.click)}).click()`); // fails if it is not there
    await tab.evaluate(SETTLED);
  }
  await capture(tab, file);
  return tab;
}

async function takeDeckShot(browser, base, shot, file, messages) {
  const tab = await openTab(browser, `${base}/deck.html`, shot.size, deckScript(shot.deck, messages));
  for (let i = 0; !(await tab.evaluate("!!document.querySelector('.deck-block')")); i += 1) {
    if (i > 100) throw new Error(`The deck did not start: ${tab.problems.join('\n')}`);
    await sleep(100);
  }
  await tab.evaluate(SETTLED);
  await capture(tab, file);
  return tab;
}

const filter = process.argv[2];
const shots = SHOTS.filter((s) => !filter || s.file.includes(filter));
if (!shots.length) {
  console.error(`No screenshot is called "${filter}". There are:\n${SHOTS.map((s) => `  ${s.file}`).join('\n')}`);
  process.exit(1);
}

const tmp = mkdtempSync(join(tmpdir(), 'pc-screenshots-'));
let server;
let chrome;
try {
  const messages = shots.some((s) => s.deck) ? deckMessages(tmp) : '[]';
  server = await createServer({
    configFile: join(ROOT, 'vite.config.js'), mode: 'mock', logLevel: 'error',
    server: { host: '127.0.0.1', port: 5190, strictPort: false, hmr: false },
  });
  await server.listen();
  const base = `http://127.0.0.1:${server.httpServer.address().port}`;
  chrome = await startBrowser(tmp);
  const browser = await connect(chrome.url);

  const failed = [];
  const takeOne = async (shot) => {
    const file = join(tmp, 'out', shot.file);
    try {
      const tab = shot.deck ? await takeDeckShot(browser, base, shot, file, messages) : await takeAppShot(browser, base, shot, file);
      await tab.close();
      if (tab.problems.length) throw new Error([...new Set(tab.problems)].join('\n'));
      console.log(`ok   ${shot.file}`);
    } catch (e) {
      failed.push(shot.file);
      console.error(`FAIL ${shot.file}: ${e.message}`);
    }
  };
  const queue = [...shots];
  await Promise.all(Array.from({ length: PARALLEL }, async () => {
    while (queue.length) await takeOne(queue.shift());
  }));
  // All or nothing, so a broken run never leaves a mix of old and new pictures.
  if (failed.length) throw new Error(`${failed.length} of ${shots.length} failed; no file was changed.`);
  for (const { file } of shots) {
    mkdirSync(dirname(join(OUT, file)), { recursive: true });
    copyFileSync(join(tmp, 'out', file), join(OUT, file));
  }
  console.log(`${shots.length} screenshots written to docs/penguin-citizen.de/assets/screenshots/`);
} catch (e) {
  console.error(e.message);
  process.exitCode = 1;
} finally {
  if (chrome) {
    const ended = new Promise((r) => chrome.child.once('close', r));
    chrome.child.kill();
    await ended;
  }
  await server?.close();
  rmSync(tmp, { recursive: true, force: true, maxRetries: 5 });
}
