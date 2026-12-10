// SKANPro's own pages (assets/pages) in a real browser engine (Chromium,
// through Playwright): served at the address the app serves them at, and
// booted with data shaped the way app.rs boots them (`page_data`). Checks
// what a person does on them and takes pictures to look at.
//
//   tools/dev/pages-e2e.sh            checks, pictures in target/pages-e2e/
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const out = path.join(root, 'target/pages-e2e');
fs.mkdirSync(out, { recursive: true });
const ICONS = JSON.parse(fs.readFileSync(path.join(root, 'tools/dev/pages-e2e/icons.json'), 'utf8'));
const STRINGS = {
  vi: JSON.parse(fs.readFileSync(path.join(root, 'assets/locales/vi.json'), 'utf8')),
  en: JSON.parse(fs.readFileSync(path.join(root, 'assets/locales/en.json'), 'utf8')),
};

let failures = 0;
function check(name, ok, detail) {
  if (!ok) failures++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${ok || detail === undefined ? '' : '  ' + JSON.stringify(detail)}`);
}

// The picture of a logo and what is around it (brows, hats, marks).
async function clipOf(page, selector = '#mascot', pad = 0.45) {
  const b = await page.locator(selector).boundingBox();
  return { x: Math.max(0, b.x - b.width * pad), y: Math.max(0, b.y - b.height * pad * 1.6), width: b.width * (1 + 2 * pad), height: b.height * (1 + 3.2 * pad) };
}

// The shell's two themes (crates/skanpro-ui/src/theme.rs), as page_data sends them.
const THEMES = {
  light: { dark: false, bg: '#F4F4F6', surface: '#FFFFFF', ink: '#1B1B1F', ink2: '#62626B', ink3: '#9898A1', hairline: 'rgba(27,27,31,0.09)', hover: 'rgba(27,27,31,0.06)', accent: '#0067C0', danger: '#D93025', on_accent: '#FFFFFF' },
  dark: { dark: true, bg: '#232326', surface: '#3B3B40', ink: '#EDEDF0', ink2: '#A2A2AB', ink3: '#70707A', hairline: 'rgba(237,237,240,0.10)', hover: 'rgba(237,237,240,0.08)', accent: '#4CC2FF', danger: '#F2675C', on_accent: '#101014' },
  // A store theme's new tab page (D-082): its ntp colour as the ground, its
  // ntp_text as the ink (theme.rs, Theme::store_new_tab); a dark one and a light one.
  night: { dark: true, bg: '#281E3C', surface: '#3D3450', ink: '#FFFFFF', ink2: '#BFBCC5', ink3: '#8E8898', hairline: 'rgba(255,255,255,0.10)', hover: 'rgba(255,255,255,0.08)', accent: '#4CC2FF', danger: '#F2675C', on_accent: '#101014' },
  blossom: { dark: false, bg: '#FBE3EA', surface: '#FFFFFF', ink: '#4A1D2C', ink2: '#7F5762', ink3: '#AE8C95', hairline: 'rgba(74,29,44,0.09)', hover: 'rgba(74,29,44,0.06)', accent: '#C2185B', danger: '#D93025', on_accent: '#FFFFFF' },
};
const TINTS = ['#C2573A', '#3A7CA5', '#4E8D5B', '#8C5BA8', '#B8862B', '#3F8F8A', '#A84F6C', '#5F6CAF'];

function site(host, i, title = '') {
  return { name: host, url: `https://${host}/`, title, letter: host[0].toUpperCase(), tint: TINTS[i % TINTS.length], icon: ICONS[host] ?? null };
}
const SITES = ['vnexpress.net', 'github.com', 'wikipedia.org', 'chatgpt.com', 'tuoitre.vn', 'shopee.vn', 'zingmp3.vn', 'docs.rs'].map((h, i) => site(h, i));

// Settings as serde writes them (crates/skanpro-core/src/settings.rs).
function settings({ lang = 'vi', reduce = false, accent = '', wallpaper = 'off', store_theme = null, lively = true, shortcuts = true } = {}) {
  return {
    language: lang, theme: 'system', accent, wallpaper, store_theme, dock_size: 'medium', dock_compact: false, dock_tuck: true, reduce_motion: reduce,
    eyes_lively: lively, eyes_feelings: true, sharp_site_icons: true, newtab_shortcuts: shortcuts,
    search_engine: 'google', reopen_tabs: false, pins_shown: true, sleep_tabs: true, discard_after_minutes: 30,
    mini_on_tab_switch: false, mini_button: true, youtube_dislikes: true, fix_big_cookies: true,
    shield: { enabled: true, youtube_guard: true, accept_cookies: true, lists: {}, allowlist: [], diagnostics: false },
    downloads: { folder: '', ask: false },
    passwords: { offer: true, fill: true, follow: false, follow_from: '' },
    zoom: { default: 100, per_site: true },
  };
}
// The sites' sizes (D-090), as app/zoom.rs tells the settings page.
const ZOOM = { sites: [{ site: 'docs.rs', percent: 125 }, { site: 'vnexpress.net', percent: 90 }], defaults: [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300] };
// The pinned shortcuts (D-093), as app/pins.rs tells the settings page:
// a site's icon is PNG in base64, or nothing.
const PIN_ICON = 'iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAAAVElEQVR42mNgoBAw4pJ45Wz6H5kvtvc0I1EGoGtEB+gGMZGiGZsaJlI0Y1PLRGkgMpFqO7orqOOCgTcAVyIhJj1QzwukuAJZLRMx6R2fGoozE8UAACM7JBoFkQYiAAAAAElFTkSuQmCC';
const PINS = {
  list: [
    { url: 'https://vnexpress.net/', title: 'VnExpress - Báo tiếng Việt nhiều người xem nhất', site: 'vnexpress.net', icon: '' },
    { url: 'https://mail.google.com/mail/u/0/', title: 'Gmail', site: 'mail.google.com', icon: PIN_ICON },
  ],
  kept: true,
};
const NOW = Math.floor(Date.now() / 1000);
const SHIELD = {
  groups: ['ads', 'privacy', 'malware', 'vietnamese', 'youtube-cookies', 'cookies', 'annoyances'].map(id => ({ id, on: !['cookies', 'annoyances'].includes(id), lists: 2 })),
  checked: NOW - 3600, ready: true, paused: ['vnexpress.net'], since: NOW - 86400 * 9,
  log: [{ at: NOW - 600, kind: 'fetch-failed', host: 'easylist.to', detail: 'timed out' }],
};

function boot({ lang = 'vi', theme = 'light', sites = SITES, blocked = 1284, reduce = false, lively = true, shortcuts = true, incognito = false, accent = '', page = '', pick = true, history = null, downloads = null, extensions = null, mode = 'off', wallpaper = null, own = false, store = null, themes = true, passwords = null, feedback = null } = {}) {
  return {
    lang,
    strings: STRINGS[lang],
    version: '0.1.0',
    theme: THEMES[theme],
    settings: settings({ lang, reduce, lively, shortcuts, accent, wallpaper: mode, store_theme: store }),
    languages: [{ id: 'vi', name: 'Tiếng Việt' }, { id: 'en', name: 'English' }],
    engines: [{ id: 'google', name: 'Google' }, { id: 'bing', name: 'Bing' }],
    features: { shield: true, sleep: true, mini: true, pick_folder: pick, wallpaper: !incognito, store_themes: themes && !incognito, extensions: themes && !incognito, dock_floats: true, video_button: true },
    platform: 'windows',
    downloads_folder: 'C:\\Users\\An\\Downloads',
    sites,
    blocked,
    incognito,
    shield: page === 'settings' ? SHIELD : null,
    history: page === 'history' ? history : null,
    downloads: page === 'downloads' ? downloads : null,
    extensions: page === 'extensions' ? extensions : null,
    passwords: page === 'passwords' ? passwords : null,
    feedback: page === 'feedback' ? feedback : null,
    update: { on: true, state: 'idle', version: '', pct: 0, current: '0.1.0' },
    wallpaper,
    wallpaper_own: own,
    zoom: page === 'settings' ? ZOOM : null,
    pins: page === 'settings' ? PINS : null,
  };
}

// The new tab page's picture (D-081), as wallpaper.rs serves it and
// app/wallpapers.rs tells of it: a landscape drawn here, at Bing's size.
const PICTURE = path.join(out, 'picture.jpg');
const THEME_PICTURE = path.join(out, 'theme-picture.png');
const BUSY_PICTURE = path.join(out, 'busy-picture.jpg');
{
  const context = await chromium.launch();
  const page = await context.newPage();
  const data = await page.evaluate(() => {
    const c = document.createElement('canvas');
    c.width = 1920; c.height = 1080;
    const g = c.getContext('2d');
    const sky = g.createLinearGradient(0, 0, 0, 1080);
    sky.addColorStop(0, '#1d3b6a'); sky.addColorStop(0.55, '#e48a5a'); sky.addColorStop(1, '#f3c58b');
    g.fillStyle = sky; g.fillRect(0, 0, 1920, 1080);
    g.fillStyle = '#ffe7b0'; g.beginPath(); g.arc(1380, 640, 90, 0, Math.PI * 2); g.fill();
    const ridge = (y, h, colour, seed) => {
      g.fillStyle = colour; g.beginPath(); g.moveTo(0, 1080);
      for (let x = 0; x <= 1920; x += 40) g.lineTo(x, y - h * Math.abs(Math.sin(x / 300 + seed)) - 30 * Math.sin(x / 70 + seed * 3));
      g.lineTo(1920, 1080); g.closePath(); g.fill();
    };
    ridge(820, 160, '#5b4a6b', 1); ridge(900, 120, '#3a3149', 2.4); ridge(990, 80, '#211c2b', 4);
    return c.toDataURL('image/jpeg', 0.9);
  });
  fs.writeFileSync(PICTURE, Buffer.from(data.split(',')[1], 'base64'));
  // A store theme's picture (D-082): smaller than the page, a PNG, the way
  // tools/dev/make-test-extensions.py draws the test theme's.
  const band = await page.evaluate(() => {
    const c = document.createElement('canvas');
    c.width = 1200; c.height = 360;
    const g = c.getContext('2d');
    const sky = g.createLinearGradient(0, 0, 0, 360);
    sky.addColorStop(0, '#281e3c'); sky.addColorStop(0.6, '#d9695f'); sky.addColorStop(1, '#f6c177');
    g.fillStyle = sky; g.fillRect(0, 0, 1200, 360);
    g.fillStyle = '#ffd9a0'; g.beginPath(); g.arc(600, 300, 70, 0, Math.PI * 2); g.fill();
    g.fillStyle = '#1e1630'; g.beginPath(); g.moveTo(0, 360);
    for (let x = 0; x <= 1200; x += 30) g.lineTo(x, 300 - 40 * Math.abs(Math.sin(x / 160)));
    g.lineTo(1200, 360); g.closePath(); g.fill();
    return c.toDataURL('image/png');
  });
  fs.writeFileSync(THEME_PICTURE, Buffer.from(band.split(',')[1], 'base64'));
  // A picture busy at the top on the left and in the middle, calm on the
  // right: the logo's perch goes right (D-132).
  const busy = await page.evaluate(() => {
    const c = document.createElement('canvas');
    c.width = 1920; c.height = 1080;
    const g = c.getContext('2d');
    g.fillStyle = '#6d8fb3'; g.fillRect(0, 0, 1920, 1080);
    for (let y = 0; y < 320; y += 18) for (let x = 0; x < 1300; x += 18) {
      g.fillStyle = ((x + y) / 18) % 2 ? '#f4efe6' : '#2c3a24'; g.fillRect(x, y, 18, 18);
    }
    return c.toDataURL('image/jpeg', 0.92);
  });
  fs.writeFileSync(BUSY_PICTURE, Buffer.from(busy.split(',')[1], 'base64'));
  await context.close();
}
const DAILY = { kind: 'daily', url: '/wallpaper/0123456789abcdef0123456789abcdef.jpg', credit: { text: 'Snow-covered forest under the Northern Lights, Levi, Lapland, Finland (© Roberto Moiola/Getty Images)', link: 'https://www.bing.com/search?q=Finnish+Lapland&form=hpcapt' } };
const OWN = { kind: 'own', url: '/wallpaper/fedcba9876543210fedcba9876543210.jpg', credit: null };
const BUSY = { kind: 'own', url: '/wallpaper/b05y0000000000000000000000000000.jpg', credit: null };
// A store theme (D-082) as settings.rs keeps it, and its picture as
// app/wallpapers.rs tells of it: served without an extension, with where to put it.
const BOTTOM = { x: 'center', y: 'bottom', repeat: 'no-repeat', scale: 1 };
const STORE = { id: 'mfdkbhohjmcldmhllalelbloaljmbkpp', name: 'SKANPro Test Theme', version: '1.0', frame: '#1A73E8', frame_text: '#FFFFFF', toolbar: '#E8F0FE', toolbar_text: '#202124', omnibox: '', omnibox_text: '', ntp: '#281E3C', ntp_text: '#FFFFFF', picture: BOTTOM };
const THEME = { kind: 'theme', url: '/wallpaper/00112233445566778899aabbccddeeff', credit: null, place: BOTTOM };

// The installer's window, as setup.rs boots it.
const GB = 1073741824;
function setupBoot({ mode = 'install', theme = 'light', installed = null, lang = 'vi' } = {}) {
  return {
    lang, strings: STRINGS[lang], version: '0.4.0', theme: THEMES[theme], settings: { reduce_motion: false }, features: {},
    setup: {
      mode,
      drives: [
        { letter: 'C', label: '', free: 61.4 * GB, total: 237 * GB, system: true, removable: false },
        { letter: 'D', label: 'Data', free: 412 * GB, total: 931 * GB, system: false, removable: false },
        { letter: 'E', label: '', free: 0.1 * GB, total: 32 * GB, system: false, removable: true },
      ],
      suggest: { C: 'C:\\Users\\An\\AppData\\Local\\Programs\\SKANPro', D: 'D:\\SKANPro', E: 'E:\\SKANPro' },
      folder: installed || 'C:\\Users\\An\\AppData\\Local\\Programs\\SKANPro',
      installed, pick: true, done: null,
    },
  };
}

const FILES = { '/newtab': 'newtab.html', '/settings': 'settings.html', '/tasks': 'tasks.html', '/history': 'history.html', '/downloads': 'downloads.html', '/extensions': 'extensions.html', '/passwords': 'passwords.html', '/feedback': 'feedback.html', '/setup': 'setup.html' };
const browser = await chromium.launch();

// Our pages read the clock where they run: the history and downloads pages
// put files under their day, and the new tab page's eyes are a little
// sleepy from 23:00 to 5:00 (pages.js). So that a run at night or just after
// midnight says what a run at noon says, every page runs in a time zone
// where it is about noon now; `zone` picks another (a whole-hour Etc zone,
// or `zoneAt(hour)`).
const zoneAt = hour => {
  const east = ((hour - new Date().getUTCHours() + 36) % 24) - 12;
  return east === 0 ? 'Etc/UTC' : `Etc/GMT${east > 0 ? '-' : '+'}${Math.abs(east)}`;
};
const NOON = zoneAt(12);

/** A page of ours, booted with `data`. */
async function open(name, data, { width = 1280, height = 760, scale = 1, motion = 'no-preference', clock = false, zone = clock ? 'Etc/UTC' : NOON } = {}) {
  const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: scale, reducedMotion: motion, timezoneId: zone });
  await context.addInitScript("Object.defineProperty(window, '__said', { value: [] }); Object.defineProperty(window, 'ipc', { value: Object.freeze({ postMessage: function (s) { window.__said.push(JSON.parse(s)); } }) });");
  await context.route('http://skanpro.localhost/**', route => {
    const address = new URL(route.request().url()).pathname;
    if (address === THEME.url) return route.fulfill({ contentType: 'image/png', body: fs.readFileSync(THEME_PICTURE) });
    if (address === BUSY.url) return route.fulfill({ contentType: 'image/jpeg', body: fs.readFileSync(BUSY_PICTURE) });
    if (address.startsWith('/wallpaper/')) return route.fulfill({ contentType: 'image/jpeg', body: fs.readFileSync(PICTURE) });
    const file = FILES[address] ?? address.slice(1);
    const full = path.join(root, 'assets/pages', file);
    if (!full.startsWith(path.join(root, 'assets/pages')) || !fs.existsSync(full)) return route.fulfill({ status: 404, body: 'Not found' });
    const type = { html: 'text/html; charset=utf-8', css: 'text/css', js: 'text/javascript', webp: 'image/webp' }[file.split('.').pop()];
    return route.fulfill({ contentType: type, body: fs.readFileSync(full) });
  });
  const page = await context.newPage();
  // A clock of the test's own (the eyes' moods take minutes): the page is
  // booted without waiting on its frames, which this clock holds.
  if (clock) {
    // (At noon where the page runs, UTC unless asked: at night the lids
    // hang a little lower.)
    await page.clock.install({ time: new Date(Date.UTC(2026, 11, 9, 12, 0, 0)) });
    await page.goto(`http://skanpro.localhost/${name}`);
    await page.evaluate(d => window.__skanproBoot(d), data);
    return { page, said: () => page.evaluate(() => window.__said), errors: [], close: () => context.close() };
  }
  const errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  page.on('console', m => { if (m.type() === 'error') errors.push(m.text()); });
  await page.goto(`http://skanpro.localhost/${name}`);
  await page.waitForFunction(() => window.__said.some(m => m.t === 'page.hello'));
  await page.evaluate(d => window.__skanproBoot(d), data);
  await page.waitForFunction(() => [...document.images].every(i => i.complete) && document.fonts.status === 'loaded');
  const said = () => page.evaluate(() => window.__said);
  return { page, said, errors, close: () => context.close() };
}

// ---------- the new tab page ----------
{
  const { page, said, errors, close } = await open('newtab', boot());
  check('eight tiles, the ones history gave', (await page.locator('.site').count()) === 8);
  check('a site with an icon shows it', (await page.locator('.site').nth(0).locator('img').count()) === 1);
  check('a site without one shows its letter', (await page.locator('.site').nth(5).locator('.letter').textContent()) === 'S');
  check('the search box says what it does', (await page.locator('#q').getAttribute('placeholder')) === 'Tìm với Google hoặc nhập địa chỉ');
  check('the logo is drawn', await page.evaluate(() => [...document.querySelectorAll('#mascot image')].length === 3));
  check('the caret waits in the search box', await page.evaluate(() => document.activeElement.id === 'q'));
  await page.mouse.move(640, 400);
  await page.waitForTimeout(150);
  await page.screenshot({ path: path.join(out, 'newtab-light.png') });

  // The search box works where it is (D-130).
  await page.click('#q');
  check('a press on the search box keeps the caret there', await page.evaluate(() => document.activeElement.id === 'q') && !(await said()).some(m => m.t === 'page.focus_address'));
  await page.keyboard.type('vne');
  check('what is typed stays in the box', (await page.inputValue('#q')) === 'vne');
  check('... and the app is asked for rows, as the address bar asks', (await said()).filter(m => m.t === 'newtab.query').map(m => m.q).join(',') === 'v,vn,vne');
  const ROWS = [
    { kind: 'page', main: 'VnExpress - Báo tiếng Việt nhiều người xem nhất', detail: 'vnexpress.net', icon: ICONS['vnexpress.net'] ?? null },
    { kind: 'page', main: 'vnexpress.net/the-thao', detail: '', icon: null },
    { kind: 'search', main: 'vnexpress tin mới', detail: 'Tìm với Google' },
  ];
  await page.evaluate(rows => window.__skanproSuggest({ q: 'vne', rows }), ROWS);
  await page.waitForTimeout(400);
  check('the rows open under the box', (await page.locator('#rows .hit').count()) === 3 && await page.locator('#rows').isVisible());
  const under = await page.evaluate(() => { const b = document.getElementById('search').getBoundingClientRect(), r = document.getElementById('rows').getBoundingClientRect(); return r.top >= b.bottom && r.left === b.left && r.width === b.width; });
  check('... right under it, as wide', under);
  check('... over the tiles', await page.evaluate(() => { const r = document.getElementById('rows').getBoundingClientRect(); const el = document.elementFromPoint(r.left + 30, r.bottom - 10); return !!el.closest('#rows'); }));
  await page.screenshot({ path: path.join(out, 'newtab-suggest.png') });
  await page.keyboard.press('ArrowDown');
  check('ArrowDown marks the first row and shows its address in the box', (await page.inputValue('#q')) === 'vnexpress.net' && (await page.locator('#row-0').getAttribute('aria-selected')) === 'true');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  check('... and walks on to the search', (await page.inputValue('#q')) === 'vnexpress tin mới');
  await page.keyboard.press('ArrowDown');
  check('... and back to what was typed', (await page.inputValue('#q')) === 'vne' && (await page.locator('#rows .hit[aria-selected="true"]').count()) === 0);
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('Enter');
  check('Enter on a row picks it, by its place among the rows for what was typed', (await said()).some(m => m.t === 'newtab.pick' && m.q === 'vne' && m.i === 2));
  check('... and the rows close', !(await page.locator('#rows').isVisible()));
  // An answer that comes late, for text the box no longer holds, is dropped.
  await page.fill('#q', 'tin');
  await page.evaluate(rows => window.__skanproSuggest({ q: 'vne', rows }), ROWS);
  check('rows for older text are not shown', !(await page.locator('#rows').isVisible()));
  await page.evaluate(rows => window.__skanproSuggest({ q: 'tin', rows }), ROWS.slice(2));
  await page.keyboard.press('Escape');
  check('Esc closes the rows and keeps the text', !(await page.locator('#rows').isVisible()) && (await page.inputValue('#q')) === 'tin');
  await page.keyboard.press('Enter');
  check('Enter with no row picked goes to what is typed', (await said()).some(m => m.t === 'newtab.go' && m.q === 'tin'));
  await page.fill('#q', 'thời tiết');
  await page.evaluate(rows => window.__skanproSuggest({ q: 'thời tiết', rows }), [{ kind: 'search', main: 'thời tiết hà nội', detail: 'Tìm với Google' }]);
  await page.waitForTimeout(350);
  await page.locator('#row-0').click();
  check('a click on a row picks it', (await said()).some(m => m.t === 'newtab.pick' && m.q === 'thời tiết' && m.i === 0));
  await page.fill('#q', 'abc');
  check('a filled box offers to clear it', await page.locator('#q-clear').isVisible());
  await page.locator('#q-clear').click();
  check('... which empties it and keeps the caret', (await page.inputValue('#q')) === '' && await page.evaluate(() => document.activeElement.id === 'q') && !(await page.locator('#q-clear').isVisible()));
  // A key pressed anywhere on the page lands in the box.
  await page.mouse.click(30, 700);
  check('a press on the page takes the caret out of the box', await page.evaluate(() => document.activeElement.id !== 'q'));
  await page.keyboard.type('xy');
  check('a letter typed anywhere on the page lands in the box', (await page.inputValue('#q')) === 'xy' && await page.evaluate(() => document.activeElement.id === 'q'));
  // The window hands over the keyboard, and what was typed in the address
  // bar meanwhile: before any key that reached the page first.
  await page.fill('#q', '');
  await page.keyboard.type('b');
  await page.evaluate(() => { document.activeElement.blur(); window.__skanproTake('yo'); });
  check('the window hands over what was typed in the address bar, before what reached the page after it', (await page.inputValue('#q')) === 'yob' && await page.evaluate(() => document.activeElement.id === 'q') && (await said()).some(m => m.t === 'newtab.query' && m.q === 'yob'));
  // A page that was there already: after what its box held when the tab
  // came to the front.
  await page.fill('#q', 'xy');
  await page.evaluate(() => window.__skanproWake());
  check('a page already there says it is ready for the keyboard', (await said()).some(m => m.t === 'newtab.ready'));
  await page.keyboard.type('z');
  await page.evaluate(() => window.__skanproTake('yo'));
  check('... and what was typed meanwhile goes after what its box held', (await page.inputValue('#q')) === 'xyyoz', await page.inputValue('#q'));
  await page.evaluate(() => window.__skanproTake(''));
  check('... and nothing typed changes nothing', (await page.inputValue('#q')) === 'xyyoz');
  await page.mouse.click(30, 700);
  await page.keyboard.type('!');
  check('a letter typed anywhere goes after what the box holds', (await page.inputValue('#q')) === 'xyyoz!', await page.inputValue('#q'));
  await page.fill('#q', '');

  // The eyes look where the pointer is.
  const box = await page.locator('#mascot').boundingBox();
  await page.mouse.move(box.x + box.width / 2 + 600, box.y + box.height / 2);
  await page.waitForTimeout(700);
  const right = await page.evaluate(() => document.querySelector('.pupil.left').style.transform);
  const dx = Number((right.match(/translate\(([-\d.]+)px/) || [])[1]);
  check('the eyes look right when the pointer is right', dx > 20, right);
  await page.mouse.move(box.x + box.width / 2, box.y - 300 > 0 ? box.y - 300 : 1);
  await page.waitForTimeout(700);
  const up = await page.evaluate(() => document.querySelector('.pupil.left').style.transform);
  const dy = Number((up.match(/translate\([-\d.]+px,\s*([-\d.]+)px/) || [])[1]);
  check('and up when it is above', dy < -10, up);

  // A press blinks: the lids come down over the eyes and go up again.
  const lidAt = () => page.evaluate(() => Number((document.querySelector('.lid.upper.right').style.transform.match(/translateY\(([-\d.]+)px/) || [])[1]));
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.waitForTimeout(70);
  const shut = await lidAt();
  await page.mouse.up();
  check('a press on the logo makes it blink', shut > 0, shut);
  // (A blink of their own may come along: they open again within a moment;
  // at night they stay a little lower.)
  await page.waitForFunction(() => Number((document.querySelector('.lid.upper.right').style.transform.match(/translateY\(([-\d.]+)px/) || [])[1]) < -150, null, { timeout: 1500 }).catch(() => {});
  const open_ = await lidAt();
  check('and the eyes open again', open_ < -150, open_);

  // Pulled, the glasses stretch toward the pointer, but not far; let go, they spring back.
  const bodyAt = () => page.evaluate(() => { const m = document.getElementById('mascot').style.transform.match(/translate\(([-\d.]+)px,\s*([-\d.]+)px\)\s*scale\(([-\d.]+),\s*([-\d.]+)\)/); return m ? m.slice(1).map(Number) : null; });
  await page.waitForTimeout(1500);
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 120, box.y + box.height / 2 + 10, { steps: 6 });
  await page.mouse.move(box.x + box.width / 2 + 260, box.y + box.height / 2 + 20, { steps: 6 });
  await page.waitForTimeout(600);
  const pulled = await bodyAt();
  const wide = await page.evaluate(() => Number((document.querySelector('.pupil.right').style.transform.match(/scale\(([-\d.]+)\)/) || [])[1]));
  await page.screenshot({ path: path.join(out, 'newtab-eyes-pulled.png') });
  check('pulled, the glasses follow the pointer a little', pulled && pulled[0] > 12 && pulled[0] <= 31 && pulled[2] > 1.02, pulled);
  check('... and the eyes go wide (small pupils)', wide < 0.9, wide);
  await page.mouse.up();
  await page.waitForTimeout(1300);
  const back = await bodyAt();
  check('let go, they spring back', back && Math.abs(back[0]) < 0.5 && Math.abs(back[2] - 1) < 0.01, back);

  // A double click puts sunglasses on, another takes them off.
  const shadesOn = () => page.evaluate(() => Number(getComputedStyle(document.querySelector('#mascot .shades')).opacity));
  await page.mouse.dblclick(box.x + box.width / 2, box.y + box.height / 2);
  await page.waitForTimeout(900);
  check('a double click puts sunglasses on', (await shadesOn()) > 0.95, await shadesOn());
  await page.screenshot({ path: path.join(out, 'newtab-eyes-shades.png') });
  await page.mouse.dblclick(box.x + box.width / 2, box.y + box.height / 2);
  await page.waitForTimeout(900);
  check('... and another takes them off', (await shadesOn()) < 0.05, await shadesOn());

  // Pressed four times running, the eyes get dizzy: the pupils go round, each its own way.
  await page.waitForTimeout(1500);
  for (let i = 0; i < 4; i++) { await page.mouse.click(box.x + 20, box.y + box.height / 2); await page.waitForTimeout(120); }
  await page.waitForTimeout(250);
  const dizzy = await page.evaluate(() => ['left', 'right'].map(s => document.querySelector('.pupil.' + s).style.transform));
  const spiral = await page.evaluate(() => SkanEyes.all[0].state().shapes);
  await page.screenshot({ path: path.join(out, 'newtab-eyes-dizzy.png'), clip: await clipOf(page) });
  check('four presses running make them dizzy', dizzy[0] !== dizzy[1] && spiral[0] === 'spiral' && spiral[1] === 'spiral', [dizzy, spiral]);
  await page.waitForTimeout(1800);
  const steady = await page.evaluate(() => SkanEyes.all[0].state().shapes);
  check('... for a moment', steady[0] === 'pupil' && steady[1] === 'pupil', steady);

  // A search that goes makes them smile: the lower lids come up.
  await page.fill('#q', 'vui');
  await page.keyboard.press('Enter');
  // The lid on its way up, waited for (a fixed wait missed it once on a busy machine).
  const lowerLid = () => Number((document.querySelector('.lid.lower.left').style.transform.match(/translateY\(([-\d.]+)px/) || [])[1]);
  await page.waitForFunction(() => Number((document.querySelector('.lid.lower.left').style.transform.match(/translateY\(([-\d.]+)px/) || [])[1]) < 60, null, { timeout: 1500 }).catch(() => {});
  const smile = await page.evaluate(lowerLid);
  check('a search that goes makes the eyes smile', smile < 60, smile);
  await page.screenshot({ path: path.join(out, 'newtab-eyes-happy.png') });
  await page.fill('#q', '');
  await page.waitForTimeout(800);

  // A word with a mood typed in the box (D-150): the app reads it with the
  // rows and the eyes make its face once the typing pauses.
  const eyeState = () => page.evaluate(() => SkanEyes.all[0].state());
  await page.mouse.move(640, 700);
  await page.click('#q');
  await page.keyboard.type('phim buồn');
  await page.evaluate(() => window.__skanproSuggest({ q: 'phim buồn', rows: [], mood: 'sad' }));
  await page.waitForTimeout(150);
  check('a typed mood waits for the typing to pause', (await eyeState()).mood === null, await eyeState());
  await page.waitForTimeout(600);
  const sad = await page.evaluate(() => ({ s: SkanEyes.all[0].state(), lid: document.querySelector('.lid.upper.left').style.transform, brow: Number(document.querySelector('.brow.left').getAttribute('opacity')) }));
  await page.screenshot({ path: path.join(out, 'newtab-eyes-sad.png'), clip: await clipOf(page) });
  check('"buồn" makes them sad: lids tipped down outwards, brows up in the middle', sad.s.mood === 'sad' && /rotate\(-/.test(sad.lid) && sad.brow > 0.5, sad);
  await page.evaluate(() => window.__skanproSuggest({ q: 'phim buồn', rows: [], mood: 'sad' }));
  await page.keyboard.press('Control+A');
  await page.keyboard.press('Backspace');
  await page.waitForTimeout(300);
  check('... and the face goes with the word', (await eyeState()).mood === null, await eyeState());
  await page.keyboard.type('yêu');
  await page.evaluate(() => window.__skanproSuggest({ q: 'yêu', rows: [], mood: 'love' }));
  await page.waitForTimeout(700);
  check('"yêu" shows hearts for pupils', (await eyeState()).shapes.join() === 'heart,heart', await eyeState());
  const lidsNow = () => page.evaluate(() => [...document.querySelectorAll('#mascot .lid')].map(l => l.style.transform).join());
  const lidsSettled = async () => { for (let i = 0; i < 12; i++) { const a = await lidsNow(); await page.waitForTimeout(60); if (a === await lidsNow()) return; } };
  await lidsSettled();
  await page.screenshot({ path: path.join(out, 'newtab-eyes-love.png'), clip: await clipOf(page) });
  await page.fill('#q', '');
  await page.waitForTimeout(300);
  // Every face, one picture each, for a person to look at; not in the
  // middle of one of their random blinks.
  for (const mood of ['happy', 'laugh', 'love', 'cute', 'shy', 'wink', 'excited', 'yummy', 'proud', 'surprised', 'scared', 'nervous', 'sad', 'cry', 'annoyed', 'angry', 'curious', 'confused', 'sleepy', 'dizzy']) {
    await page.evaluate(m => SkanEyes.all[0].feel(m, 5000), mood);
    await page.waitForTimeout(mood === 'wink' ? 350 : 650);
    await lidsSettled();
    await page.screenshot({ path: path.join(out, `face-${mood}.png`), clip: await clipOf(page) });
  }
  await page.evaluate(() => SkanEyes.all[0].feel(null));
  check('a face of each kind was drawn', fs.readdirSync(out).filter(f => f.startsWith('face-')).length >= 20);
  await page.waitForTimeout(500);

  // Taking a tile off, and putting it back.
  await page.locator('.site').nth(1).hover();
  await page.waitForTimeout(400);
  await page.screenshot({ path: path.join(out, 'newtab-hover.png') });
  await page.locator('.site').nth(1).locator('.drop').click();
  await page.waitForTimeout(250);
  check('the removed site is named to the app', (await said()).some(m => m.t === 'newtab.hide' && m.site === 'github.com'));
  check('a note offers to undo it', await page.locator('#toast').isVisible() && (await page.locator('#toast-text').textContent()) === 'Đã bỏ github.com.');
  // The app boots the page again without the site.
  await page.evaluate(d => window.__skanproBoot(d), boot({ sites: SITES.filter(s => s.name !== 'github.com') }));
  check('the note stays while the page is booted again', await page.locator('#toast').isVisible());
  await page.screenshot({ path: path.join(out, 'newtab-removed.png') });
  await page.click('#toast-undo');
  check('Undo asks for it back', (await said()).some(m => m.t === 'newtab.show' && m.site === 'github.com'));
  check('and the note goes', !(await page.locator('#toast').isVisible()));
  check('no errors in the page', errors.length === 0, errors);
  await close();
}

// Nobody does anything: the eyes droop after three minutes and fall asleep
// after five ("để lâu tầm 5p thì nó sẽ ngủ"); then neither the pointer nor
// typing wakes them, only a press ("quay lại đánh nó mới thức").
{
  const { page, close } = await open('newtab', boot(), { clock: true });
  const lid = () => page.evaluate(() => Number((document.querySelector('.lid.upper.left').style.transform.match(/translateY\(([-\d.]+)px/) || [])[1]));
  const sleep = () => page.evaluate(() => SkanEyes.all[0].state().sleep);
  // Awake eyes blink at random: the most open of a few looks 120 ms apart.
  const openLid = async () => { let most = Infinity; for (let i = 0; i < 4; i++) { most = Math.min(most, await lid()); await page.clock.runFor(120); } return most; };
  const shot = name => page.screenshot({ path: path.join(out, name), clip: { x: 500, y: 40, width: 280, height: 170 } });
  await page.mouse.move(700, 300);
  await page.clock.runFor(1000);
  await page.clock.runFor(60000);
  const alone = await openLid();
  check('a minute alone: still awake', alone < -200 && (await sleep()) === 'awake', alone);
  await page.clock.runFor(121000);
  await page.clock.runFor(1500);
  const drowsy = await openLid();
  await shot('newtab-eyes-drowsy.png');
  check('three minutes alone: the eyes droop', drowsy > -150 && drowsy < -40, drowsy);
  await page.clock.runFor(120000);
  await page.clock.runFor(2500);
  const asleep = await lid();
  await shot('newtab-eyes-asleep.png');
  check('... and after five minutes they sleep', asleep > 70 && (await sleep()) === 'asleep', asleep);
  await page.mouse.move(650, 320);
  await page.mouse.move(600, 300);
  await page.clock.runFor(1500);
  check('the pointer does not wake them', (await lid()) > 70 && (await sleep()) === 'asleep', await lid());
  await page.keyboard.type('a');
  await page.evaluate(() => window.__skanproSuggest({ q: 'a', rows: [], mood: null }));
  await page.clock.runFor(500);
  const peek = await page.evaluate(() => Number((document.querySelector('.lid.upper.right').style.transform.match(/translateY\(([-\d.]+)px/) || [])[1]));
  await shot('newtab-eyes-peek.png');
  check('typing makes one eye peek ...', peek < 60, peek);
  await page.clock.runFor(3000);
  check('... and they sleep on', (await lid()) > 70 && (await sleep()) === 'asleep', await sleep());
  const box = await page.locator('#mascot').boundingBox();
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await page.clock.runFor(300);
  check('a press wakes them, with a start', (await sleep()) === 'awake' && (await page.evaluate(() => SkanEyes.all[0].state().mood)) === 'surprised');
  await page.clock.runFor(3000);
  const woken = await openLid();
  check('... and they are awake again', woken < -150, woken);
  // Hidden for five minutes (another tab in front), they are asleep when
  // the tab comes back, and stay so.
  await page.evaluate(() => { Object.defineProperty(document, 'hidden', { configurable: true, get: () => true }); document.dispatchEvent(new Event('visibilitychange')); });
  await page.clock.runFor(310000);
  await page.evaluate(() => { Object.defineProperty(document, 'hidden', { configurable: true, get: () => false }); document.dispatchEvent(new Event('visibilitychange')); });
  await page.clock.runFor(3000);
  check('back after five minutes in the background: asleep', (await sleep()) === 'asleep' && (await lid()) > 70, await lid());
  await close();
}

// Pressed far too often, the eye on the side pressed most gets a pirate's
// patch ("đánh nhiều quá thì nó sẽ bị đui mắt, đui một bên mang bịt mắt
// cướp biển"); pressed again, they duck; held still, it is a hug; two quick
// turns round them make them dizzy, rubbing them tickles.
{
  const { page, errors, close } = await open('newtab', boot());
  const st = () => page.evaluate(() => SkanEyes.all[0].state());
  const box = await page.locator('#mascot').boundingBox();
  const cx = box.x + box.width / 2, cy = box.y + box.height / 2;
  // Held still a second: a hug, blushing.
  await page.mouse.move(cx, cy);
  await page.mouse.down();
  await page.waitForTimeout(1200);
  const hug = await page.evaluate(() => ({ s: SkanEyes.all[0].state(), blush: Number(document.querySelector('#mascot .blush').getAttribute('opacity')) }));
  await page.screenshot({ path: path.join(out, 'newtab-eyes-hug.png'), clip: await clipOf(page) });
  await page.mouse.up();
  check('held still, the logo is hugged and blushes', hug.s.mood === 'hug' && hug.blush > 0.5, hug);
  await page.waitForTimeout(1500);
  // Round and round.
  await page.mouse.move(cx + 160, cy);
  for (let i = 0; i <= 40; i++) {
    const a = i / 40 * Math.PI * 5;
    await page.mouse.move(cx + Math.cos(a) * 160, cy + Math.sin(a) * 110);
    await page.waitForTimeout(16);
  }
  check('two quick turns round them make them dizzy', (await st()).mood === 'dizzy', await st());
  await page.waitForTimeout(2200);
  // Back and forth over them.
  for (let i = 0; i < 10; i++) { await page.mouse.move(cx + (i % 2 ? 50 : -50), cy, { steps: 2 }); await page.waitForTimeout(25); }
  check('rubbing them makes them laugh', (await st()).mood === 'laugh', await st());
  await page.mouse.move(640, 700);
  await page.waitForTimeout(2600);
  // Pressed on the left lens, again and again.
  const lx = box.x + box.width * 270 / 1024, ly = box.y + box.height * 230 / 537;
  let crossAt = null;
  for (let i = 0; i < 13; i++) {
    await page.mouse.click(lx, ly);
    await page.waitForTimeout(70);
    const now = await st();
    if (!crossAt && (now.mood === 'ouch' || now.mood === 'angry')) crossAt = i + 1;
  }
  check('pressed often they get cross first', crossAt !== null && crossAt < 12, crossAt);
  await page.waitForTimeout(1100);
  const blind = await st();
  await page.screenshot({ path: path.join(out, 'newtab-eyes-patch.png'), clip: await clipOf(page) });
  check('... then the left eye gets a pirate\'s patch', blind.patch === 'left' && Number(await page.evaluate(() => document.querySelector('#mascot .patch').getAttribute('opacity'))) > 0.9, blind);
  await page.waitForTimeout(800);
  await page.mouse.click(cx, cy);
  await page.waitForTimeout(40);
  const ducked = await page.evaluate(() => Number((document.getElementById('mascot').style.transform.match(/translate\(([-\d.]+)px/) || [])[1]));
  check('patched, a press makes them duck out of the way', Math.abs(ducked) > 6, ducked);
  check('no errors in the page', errors.length === 0, errors);
  await close();
}

// The patch comes off by itself after a while.
{
  const { page, close } = await open('newtab', boot(), { clock: true });
  const box = await page.locator('#mascot').boundingBox();
  const rx = box.x + box.width * 740 / 1024, ry = box.y + box.height * 232 / 537;
  await page.mouse.move(rx, ry);
  await page.clock.runFor(500);
  for (let i = 0; i < 14; i++) { await page.mouse.click(rx, ry); await page.clock.runFor(60); }
  await page.clock.runFor(1500);
  check('the right lens pressed most: the patch goes on the right', (await page.evaluate(() => SkanEyes.all[0].state().patch)) === 'right');
  await page.mouse.move(640, 700);
  await page.clock.runFor(42000);
  check('... and comes off by itself after 40 s', (await page.evaluate(() => SkanEyes.all[0].state().patch)) === null);
  await close();
}

// The day's hat: Christmas, the new year, Tết.
{
  const { page, close } = await open('newtab', boot());
  // Tết 2030 is 2 February in Vietnam (3 February in China): the 6th is its
  // fifth day, no hat.
  const hats = await page.evaluate(() => [new Date(2026, 11, 24), new Date(2026, 11, 31), new Date(2027, 1, 6), new Date(2027, 1, 8), new Date(2026, 11, 9),
    new Date(2027, 1, 5), new Date(2027, 1, 10), new Date(2030, 1, 1), new Date(2030, 1, 6)].map(d => SkanEyes.occasion(d)));
  check('hats: Christmas, new year, Tết (from its eve to the fourth day, by Vietnam\'s calendar), none on an ordinary day', hats.join() === 'noel,new_year,tet,tet,,tet,,tet,', hats);
  await close();
}
{
  const { page, close } = await open('newtab', boot(), { zone: 'Etc/UTC' });
  await page.clock.setFixedTime(new Date(Date.UTC(2026, 11, 24, 15, 0, 0)));
  await page.evaluate(d => window.__skanproBoot(d), boot());
  await page.waitForTimeout(500);
  check('on Christmas Eve the logo wears a hat', (await page.evaluate(() => SkanEyes.all[0].state().hat)) === 'noel');
  await page.screenshot({ path: path.join(out, 'newtab-eyes-noel.png'), clip: await clipOf(page) });
  await page.clock.setFixedTime(new Date(Date.UTC(2027, 1, 6, 9, 0, 0)));
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'dark' }));
  await page.waitForTimeout(500);
  await page.screenshot({ path: path.join(out, 'newtab-eyes-tet.png'), clip: await clipOf(page) });
  await close();
}

{
  const { page, close } = await open('newtab', boot({ sites: [], blocked: 0 }));
  check('a new profile pins nothing', (await page.locator('.site').count()) === 0);
  check('and says where sites will come from', await page.locator('#empty').isVisible());
  check('no word of YouTube anywhere', !(await page.content()).toLowerCase().includes('youtube'));
  await page.screenshot({ path: path.join(out, 'newtab-empty.png') });
  await close();
}

{
  const { page, close } = await open('newtab', boot({ theme: 'dark', sites: [], blocked: 0, incognito: true }));
  check('an incognito window says what it keeps and what it does not', await page.locator('#incognito').isVisible() && (await page.locator('#incognito h1').textContent()) === 'Bạn đang ẩn danh');
  check('it shows no sites and no line about them', (await page.locator('.site').count()) === 0 && !(await page.locator('#empty').isVisible()));
  check('the glasses are sunglasses there', await page.evaluate(() => getComputedStyle(document.querySelector('.mascot .shades')).display !== 'none'));
  await page.screenshot({ path: path.join(out, 'newtab-incognito.png') });
  await close();
}

{
  const { page, close } = await open('newtab', boot({ theme: 'dark' }), { scale: 1.5 });
  await page.screenshot({ path: path.join(out, 'newtab-dark.png') });
  await close();
}

{
  const { page, close } = await open('newtab', boot({ reduce: true }));
  const box = await page.locator('#mascot').boundingBox();
  await page.mouse.move(box.x + box.width / 2 + 500, box.y);
  await page.mouse.down();
  await page.waitForTimeout(300);
  await page.mouse.up();
  const still = await page.evaluate(() => document.querySelector('.pupil.left').style.transform + document.querySelector('.lid.upper.left').style.transform + document.getElementById('mascot').style.transform);
  check('with less motion asked for, the eyes stay still', still === '', still);
  await page.mouse.dblclick(box.x + box.width / 2, box.y + box.height / 2);
  const shaded = await page.evaluate(() => getComputedStyle(document.querySelector('#mascot .shades')).opacity);
  check('... but a double click still puts sunglasses on, at once', shaded === '1', shaded);
  await close();
}

{
  // Shortcuts turned off in the settings (D-133): the eyes and the box only,
  // even with no history to show (no line about tiles to come).
  const { page, close } = await open('newtab', boot({ shortcuts: false, sites: [] }));
  check('with shortcuts turned off, no tiles and no word about them', !(await page.locator('#sites').isVisible()) && !(await page.locator('#empty').isVisible()));
  const boxAt = (await page.locator('#search').boundingBox()).y;
  check('... and the search box stays where it is', Math.abs(boxAt - 224) < 4, boxAt);
  await page.screenshot({ path: path.join(out, 'newtab-clean.png') });
  await close();
}

{
  // Lively eyes turned off in the settings: the same, without less motion
  // anywhere else.
  const { page, close } = await open('newtab', boot({ lively: false }));
  const box = await page.locator('#mascot').boundingBox();
  await page.mouse.move(box.x + box.width / 2 + 500, box.y);
  await page.mouse.down();
  await page.waitForTimeout(300);
  await page.mouse.up();
  await page.locator('#q').fill('abc');
  await page.waitForTimeout(300);
  const still = await page.evaluate(() => document.querySelector('.pupil.left').style.transform + document.querySelector('.lid.upper.left').style.transform + document.getElementById('mascot').style.transform);
  check('with lively eyes turned off, the eyes stay still', still === '', still);
  check('... and do not look as if they could be pulled', await page.evaluate(() => getComputedStyle(document.getElementById('mascot')).cursor) === 'default');
  await close();
}

{
  const { page, close } = await open('newtab', boot({ lang: 'en' }), { width: 480, height: 760 });
  check('English words in English', (await page.locator('#q').getAttribute('placeholder')) === 'Search Google or type an address');
  await page.screenshot({ path: path.join(out, 'newtab-narrow-en.png') });
  await close();
}

// The day's picture behind the page, and who took it.
{
  const { page, errors, close } = await open('newtab', boot({ mode: 'daily', wallpaper: DAILY }));
  await page.waitForFunction(() => document.documentElement.dataset.wallpaper === '1');
  check('wallpaper: the picture is there once it is decoded', await page.evaluate(() => document.getElementById('backdrop').naturalWidth === 1920));
  check('wallpaper: who took it is said, as a link to Bing', (await page.locator('#credit').textContent()).startsWith('Snow-covered forest') && (await page.locator('#credit').getAttribute('href')).startsWith('https://www.bing.com/'));
  const readable = await page.evaluate(() => getComputedStyle(document.querySelector('.site .name')).color);
  check('wallpaper: the sites\' names are light on it', readable === 'rgba(255, 255, 255, 0.9)', readable);
  await page.waitForTimeout(1200);
  await page.screenshot({ path: path.join(out, 'newtab-wallpaper.png') });
  // The logo leaves the middle of the picture for a perch at the top (D-132).
  const perch = () => page.evaluate(() => {
    const m = document.getElementById('mascot'), r = m.getBoundingClientRect(), s = document.getElementById('search').getBoundingClientRect();
    return { perched: document.documentElement.dataset.perch === '1', spot: m.dataset.perch || '', top: Math.round(r.top), middle: Math.round(r.left + r.width / 2), width: Math.round(r.width), search: Math.round(s.top) };
  });
  const perched = await perch();
  check('wallpaper: the logo goes up to a perch at the top, in the middle of a calm sky', perched.perched && perched.spot === 'middle' && perched.top < 30 && perched.width === 112 && Math.abs(perched.middle - 640) <= 1, perched);
  // Booted again (a tile taken off, a setting changed): the same picture stays.
  await page.evaluate(() => { document.getElementById('backdrop').dataset.mark = 'kept'; });
  await page.evaluate(d => window.__skanproBoot(d), boot({ mode: 'daily', wallpaper: DAILY }));
  check('wallpaper: booting the page again does not load it again', await page.evaluate(() => document.documentElement.dataset.wallpaper === '1' && document.getElementById('backdrop').dataset.mark === 'kept'));
  await page.evaluate(d => window.__skanproBoot(d), boot());
  check('wallpaper: turned off, it goes, and so does the credit', await page.evaluate(() => !document.documentElement.dataset.wallpaper && !document.getElementById('backdrop').hasAttribute('src')) && !(await page.locator('#credit').isVisible()));
  await page.waitForTimeout(1200);
  const home = await perch();
  check('wallpaper: ... and the logo comes home, above the search box', !home.perched && home.width === 188 && home.top > 60, home);
  check('wallpaper: the search box never moved', home.search === perched.search, [home.search, perched.search]);
  check('wallpaper: no errors in the page', errors.length === 0, errors);
  await close();
}

{
  const { page, close } = await open('newtab', boot({ theme: 'dark', mode: 'own', wallpaper: OWN }), { scale: 1.5 });
  await page.waitForFunction(() => document.documentElement.dataset.wallpaper === '1');
  check('wallpaper: one\'s own picture has no credit line', !(await page.locator('#credit').isVisible()));
  await page.waitForTimeout(450);
  await page.screenshot({ path: path.join(out, 'newtab-wallpaper-dark.png') });
  await close();
}

// A picture busy at the top left and in the middle: the logo perches on the calm right.
{
  const { page, errors, close } = await open('newtab', boot({ mode: 'own', wallpaper: BUSY }));
  await page.waitForFunction(() => document.documentElement.dataset.wallpaper === '1');
  await page.waitForTimeout(1200);
  const where = await page.evaluate(() => { const m = document.getElementById('mascot'), r = m.getBoundingClientRect(); return { spot: m.dataset.perch, middle: Math.round(r.left + r.width / 2), top: Math.round(r.top) }; });
  check('perch: on a busy picture the logo goes where it is calm', where.spot === 'right' && Math.abs(where.middle - 1024) <= 1 && where.top < 30, where);
  await page.screenshot({ path: path.join(out, 'newtab-perch-busy.png') });
  // A narrow window has room only in the middle.
  await page.setViewportSize({ width: 560, height: 760 });
  await page.waitForTimeout(1300);
  const narrow = await page.evaluate(() => { const m = document.getElementById('mascot'), r = m.getBoundingClientRect(); return { spot: m.dataset.perch, middle: Math.round(r.left + r.width / 2) }; });
  check('perch: in a narrow window, in the middle', narrow.spot === 'middle' && Math.abs(narrow.middle - 280) <= 1, narrow);
  check('perch: no errors in the page', errors.length === 0, errors);
  await close();
}

// A store theme's picture (D-082): where the theme says, at its own size,
// on the theme's ground, with the theme's colour for the words.
{
  const { page, errors, close } = await open('newtab', boot({ theme: 'night', mode: 'theme', wallpaper: THEME, store: STORE }));
  await page.waitForFunction(() => document.documentElement.dataset.wallpaper === 'placed');
  await page.waitForTimeout(450);
  const placed = await page.evaluate(() => {
    const s = getComputedStyle(document.getElementById('placed'));
    return { image: s.backgroundImage, position: s.backgroundPosition, repeat: s.backgroundRepeat, size: s.backgroundSize, shown: s.opacity };
  });
  check('theme picture: drawn where the theme says, at its own size', placed.image.includes(THEME.url) && placed.position === '50% 100%' && placed.repeat === 'no-repeat' && placed.size === 'auto' && placed.shown === '1', placed);
  check('theme picture: not stretched over the page as other pictures are', await page.evaluate(() => !document.getElementById('backdrop').hasAttribute('src')));
  check('theme picture: no veil over it', (await page.evaluate(() => getComputedStyle(document.querySelector('.veil')).opacity)) === '0');
  const words = await page.evaluate(() => { const s = getComputedStyle(document.querySelector('.site .name')); return { color: s.color, plate: s.backgroundColor }; });
  check('theme picture: the sites\' names sit on plates in the theme\'s colours', words.color === 'rgb(255, 255, 255)' && words.plate === 'rgb(61, 52, 80)', words);
  await page.screenshot({ path: path.join(out, 'newtab-theme.png') });
  // Booted again with the same picture: not loaded again.
  await page.evaluate(() => { document.getElementById('placed').dataset.mark = 'kept'; });
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'night', mode: 'theme', wallpaper: THEME, store: STORE }));
  check('theme picture: booting the page again does not load it again', await page.evaluate(() => document.documentElement.dataset.wallpaper === 'placed' && document.getElementById('placed').style.backgroundImage.includes('/wallpaper/')));
  // A picture made for screens twice as dense is drawn at half its size, tiled as the theme says.
  const twice = { ...THEME, place: { x: 'left', y: 'top', repeat: 'repeat-x', scale: 2 } };
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'night', mode: 'theme', wallpaper: twice, store: { ...STORE, picture: twice.place } }));
  await page.waitForFunction(() => document.getElementById('placed').style.backgroundRepeat === 'repeat-x');
  const dense = await page.evaluate(() => { const s = getComputedStyle(document.getElementById('placed')); return { position: s.backgroundPosition, size: s.backgroundSize }; });
  check('theme picture: one for dense screens is drawn at half its size, where it is put', dense.position === '0% 0%' && dense.size === '600px auto', dense);
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'light' }));
  check('theme picture: the theme taken off, it goes', await page.evaluate(() => !document.documentElement.dataset.wallpaper && document.getElementById('placed').style.backgroundImage === ''));
  check('theme picture: no errors in the page', errors.length === 0, errors);
  await close();
}

{
  // A light theme whose picture sits under the words: they keep its dark colour, with a light halo.
  const middle = { ...THEME, place: { x: 'center', y: 'center', repeat: 'no-repeat', scale: 1 } };
  const { page, close } = await open('newtab', boot({ theme: 'blossom', mode: 'theme', wallpaper: middle, store: { ...STORE, ntp: '#FBE3EA', ntp_text: '#4A1D2C', picture: middle.place } }));
  await page.waitForFunction(() => document.documentElement.dataset.wallpaper === 'placed');
  const words = await page.evaluate(() => { const s = getComputedStyle(document.querySelector('.site .name')); return { color: s.color, plate: s.backgroundColor }; });
  check('theme picture: on a light theme the names stay dark, on light plates', words.color === 'rgb(74, 29, 44)' && words.plate === 'rgb(255, 255, 255)', words);
  // Nothing blocked yet: no line, and so no empty plate where it would be.
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'blossom', blocked: 0, mode: 'theme', wallpaper: middle, store: { ...STORE, ntp: '#FBE3EA', ntp_text: '#4A1D2C', picture: middle.place } }));
  check('theme picture: no empty plate where the blocked count would be', !(await page.locator('#status').isVisible()), await page.locator('#status').textContent());
  await page.waitForTimeout(450);
  await page.screenshot({ path: path.join(out, 'newtab-theme-light.png') });
  await close();
}

// ---------- settings ----------
{
  const { page, said, errors, close } = await open('settings', boot({ page: 'settings' }));
  check('settings: ten accent choices (the system\'s, eight, any other)', (await page.locator('#accent .swatch').count()) === 10);
  check('settings: the system\'s accent is the one chosen', (await page.locator('#accent .swatch.system').getAttribute('aria-checked')) === 'true');
  await page.locator('#accent .swatch[aria-label="#30A46C"]').click();
  check('settings: a swatch asks for its colour', (await said()).some(m => m.t === 'settings.set' && m.key === 'accent' && m.value === '#30A46C'));
  check('settings: the download folder is shown', (await page.locator('#downloads-folder').textContent()) === 'C:\\Users\\An\\Downloads');
  await page.click('#downloads-change');
  check('settings: "Change…" asks for the folder dialog', (await said()).some(m => m.t === 'downloads.pick'));
  check('settings: the shortcut for history is Chrome\'s', await page.locator('#shortcut-list .row', { hasText: STRINGS.vi['shortcut.history'] }).locator('kbd').textContent() === 'CtrlH');
  check('settings: a paused site has a button that looks like one', (await page.locator('#shield-paused-list .btn.small').count()) === 1);
  // The new tab page's eyes and icons, each a switch with a dot that says
  // what on and off do.
  for (const key of ['newtab_shortcuts', 'eyes_lively', 'eyes_feelings', 'sharp_site_icons']) {
    const sw = page.locator(`[data-setting="${key}"]`);
    const row = page.locator(`label.row[data-info="settings.${key}"]`);
    const words = STRINGS.vi[`settings.${key}.on`] || '';
    check(`settings: "${key}" is on, with a dot on what it does`, await sw.isChecked() && (await row.locator('.dot').count()) === 1 && words.length > 20, words);
    await sw.click();
    check(`settings: ... and turning it off asks for that`, (await said()).some(m => m.t === 'settings.set' && m.key === key && m.value === false));
    await sw.click();
  }
  // (Back at the top, once the side's marker has come to rest.)
  await page.evaluate(() => scrollTo(0, 0));
  await page.waitForTimeout(800);
  await page.screenshot({ path: path.join(out, 'settings-light.png') });

  // Every logo on the page has living eyes (D-151): the corner's, the small
  // SKANPro's, About's. They look where the pointer is.
  check('settings: three logos, each built with its eyes', await page.evaluate(() => [...document.querySelectorAll('svg[data-logo]')].every(svg => svg.querySelectorAll('image').length === 3) && SkanEyes.all.length === 3));
  await page.mouse.move(1200, 60);
  await page.waitForTimeout(700);
  const corner = await page.evaluate(() => Number((document.querySelector('.brand .pupil.left').style.transform.match(/translate\(([-\d.]+)px/) || [])[1]));
  check('settings: the corner\'s logo looks at the pointer', corner > 15, corner);
  await page.locator('.brand svg').click();
  // The lid on its way down, waited for (a fixed 60 ms missed it on a busy machine).
  await page.waitForFunction(() => Number((document.querySelector('.brand .lid.upper.left').style.transform.match(/translateY\(([-\d.]+)px/) || [])[1]) > -100, null, { timeout: 600 }).catch(() => {});
  const pressed = await page.evaluate(() => document.querySelector('.brand .lid.upper.left').style.transform);
  check('settings: ... and blinks when pressed', /translateY\((\d|[1-9]\d)/.test(pressed) || /translateY\(-([0-9]|[1-9][0-9])\./.test(pressed), pressed);
  // About (D-152): the motto, the why, the promise, under a living logo.
  await page.locator('#about').scrollIntoViewIfNeeded();
  await page.waitForTimeout(500);
  check('about: the motto and the story are there', (await page.locator('#about .motto').textContent()) === STRINGS.vi['settings.about.motto'] && (await page.locator('#about .story').textContent()).includes('Rust'));
  await page.evaluate(() => window.__skanproUpdate({ on: true, state: 'looking', version: '', pct: 0 }));
  await page.evaluate(() => window.__skanproUpdate({ on: true, state: 'latest', version: '', pct: 0 }));
  await page.waitForTimeout(300);
  check('about: the logos are glad when SKANPro is up to date', await page.evaluate(() => SkanEyes.all.every(m => m.state().mood === 'happy')));
  await page.screenshot({ path: path.join(out, 'settings-about.png'), clip: await clipOf(page, '#about', 0.05) });
  await page.evaluate(() => scrollTo(0, 0));
  await page.waitForTimeout(300);

  // The tabs of the last time (D-140) and cookie boxes (D-143), each with
  // its dot saying what on and off do.
  const dotSays = async (row, words) => {
    await row.locator('.dot').click();
    const says = await page.locator('#bubble').isVisible() && (await page.locator('#bubble').textContent()).includes(words);
    await row.locator('.dot').click();
    return says;
  };
  const reopen = page.locator('label.row[data-info="settings.reopen_tabs"]');
  await reopen.scrollIntoViewIfNeeded();
  check('settings: "Reopen my tabs at startup" is there, off, and its dot names Ctrl+Shift+T', !(await reopen.locator('.switch').isChecked()) && await dotSays(reopen, 'Ctrl+Shift+T'));
  await page.screenshot({ path: path.join(out, 'settings-tabs.png') });
  const cookies = page.locator('label.row[data-info="settings.shield.accept_cookies"]');
  await cookies.scrollIntoViewIfNeeded();
  check('settings: "Answer cookie boxes" is there, on, and its dot says it agrees for the person', (await cookies.locator('.switch').isChecked()) && await dotSays(cookies, 'quảng cáo'));
  await cookies.click();
  check('settings: ... and turning it off asks for that', (await said()).some(m => m.t === 'settings.set' && m.key === 'shield.accept_cookies' && m.value === false));
  await page.screenshot({ path: path.join(out, 'settings-cookies.png') });
  // Pages refused for piled-up cookies (D-145).
  const mend = page.locator('label.row[data-info="settings.privacy.fix_cookies"]');
  await mend.scrollIntoViewIfNeeded();
  check('settings: "Mend pages refused for too many cookies" is there, on, and its dot says a sign-in may go', (await mend.locator('.switch').isChecked()) && await dotSays(mend, 'đăng nhập lại'));
  await page.screenshot({ path: path.join(out, 'settings-fix-cookies.png') });
  // How big pages are shown (D-090).
  await page.locator('#appearance').scrollIntoViewIfNeeded();
  await page.locator('#appearance').screenshot({ path: path.join(out, 'settings-zoom.png') });
  check('settings: the page size offers the steps, 100% chosen', (await page.locator('#zoom_default option').count()) === 13 && (await page.locator('#zoom_default').inputValue()) === '100' && (await page.locator('#zoom_default-pick').textContent()) === '100%');
  // A menu of ours over the select (D-100).
  await page.click('#zoom_default-pick');
  await page.locator('.menu .option', { hasText: /^110%$/ }).click();
  check('settings: a new page size goes to the app as a number', (await said()).some(m => m.t === 'settings.set' && m.key === 'zoom.default' && m.value === 110));
  await page.locator('[data-setting="zoom.per_site"]').uncheck();
  check('settings: remembering sizes can be turned off', (await said()).some(m => m.t === 'settings.set' && m.key === 'zoom.per_site' && m.value === false));
  check('settings: the sites with a size of their own, with it', (await page.locator('#zoom-sites-list li').count()) === 2 && (await page.locator('#zoom-sites-list li').first().textContent()).startsWith('docs.rs 125%'));
  await page.locator('#zoom-sites-list li', { hasText: 'vnexpress.net' }).locator('button').click();
  check('settings: "Forget" names its site', (await said()).some(m => m.t === 'zoom.forget' && m.site === 'vnexpress.net'));
  await page.locator('#zoom-sites').screenshot({ path: path.join(out, 'settings-zoom-sites.png') });

  // Pinned shortcuts (D-093).
  await page.locator('#pins').scrollIntoViewIfNeeded();
  check('settings: the pins, each with its title and site', (await page.locator('#pins-list li').count()) === 2 && (await page.locator('#pins-list li .title').first().textContent()).startsWith('VnExpress') && (await page.locator('#pins-list li .hint').nth(1).textContent()) === 'mail.google.com' && !(await page.locator('#pins-empty').isVisible()));
  check('settings: a pin shows its site\'s icon when it has one', (await page.locator('#pins-list li').nth(1).locator('img').isVisible()) && !(await page.locator('#pins-list li').first().locator('img').isVisible()));
  await page.locator('#pins').screenshot({ path: path.join(out, 'settings-pins.png') });
  await page.locator('#pins-list li', { hasText: 'Gmail' }).locator('button').click();
  check('settings: "Unpin" names its page', (await said()).some(m => m.t === 'pins.remove' && m.url === 'https://mail.google.com/mail/u/0/'));
  await page.locator('[data-setting="pins_shown"]').uncheck();
  check('settings: the pins can be put out of sight until the pointer comes', (await said()).some(m => m.t === 'settings.set' && m.key === 'pins_shown' && m.value === false));
  check('settings: the shortcut for pinning is Chrome\'s', await page.locator('#shortcut-list .row', { hasText: STRINGS.vi['shortcut.pin'] }).locator('kbd').textContent() === 'CtrlD');

  // Clearing browsing data.
  await page.locator('#privacy').scrollIntoViewIfNeeded();
  await page.locator('[data-clear="history"]').uncheck();
  await page.locator('[data-clear="cookies"]').check();
  // The list is SKANPro's own menu (D-100): it opens under its button and
  // the choice goes into the select behind it.
  await page.click('#clear-range-pick');
  check('settings: a list opens as a menu of ours, the current choice ticked', await page.locator('.menu').isVisible() && (await page.locator('.menu .option[aria-selected="true"]').textContent()) === STRINGS.vi['settings.privacy.range.all']);
  await page.screenshot({ path: path.join(out, 'settings-menu.png') });
  await page.locator('.menu .option', { hasText: STRINGS.vi['settings.privacy.range.day'] }).click();
  check('settings: a choice closes it and shows on the button', !(await page.locator('.menu').count()) && (await page.locator('#clear-range-pick').textContent()) === STRINGS.vi['settings.privacy.range.day']);
  await page.click('#clear-go');
  const asked = (await said()).find(m => m.t === 'privacy.clear');
  check('settings: clearing names what and from when', asked && asked.since === 86400 && asked.kinds.history === false && asked.kinds.cookies === true && asked.kinds.cache === true && asked.kinds.downloads === false, asked);
  check('settings: and the button says it is at work', (await page.locator('#clear-go').isDisabled()) && (await page.locator('#clear-go').textContent()) === STRINGS.vi['settings.privacy.clearing']);
  await page.evaluate(() => window.__skanproDone('cleared'));
  check('settings: done, it says so', (await page.locator('#toast-text').textContent()) === STRINGS.vi['settings.privacy.cleared'] && !(await page.locator('#clear-go').isDisabled()));
  await page.screenshot({ path: path.join(out, 'settings-privacy.png') });
  await page.click('#clear-go');
  await page.evaluate(() => window.__skanproDone('clear-failed'));
  check('settings: a failure is said too', (await page.locator('#toast-text').textContent()) === STRINGS.vi['settings.privacy.clear_failed'] && !(await page.locator('#clear-go').isDisabled()));
  await page.locator('#downloads').scrollIntoViewIfNeeded();
  await page.waitForTimeout(700);
  const plate = await page.evaluate(() => {
    const lit = document.querySelector('.side .nav[aria-current="true"]');
    const a = lit.getBoundingClientRect(), b = document.querySelector('.side .pill').getBoundingClientRect();
    return { lit: lit.getAttribute('href'), off: Math.abs(a.top - b.top) + Math.abs(a.left - b.left) + Math.abs(a.width - b.width) };
  });
  check('settings: the plate in the list springs to the part in sight', plate.lit !== '#appearance' && plate.off < 1, plate);
  check('settings: no errors in the page', errors.length === 0, errors);
  await close();
}

// The dots (D-100): every setting says what it does.
{
  const { page, said, errors, close } = await open('settings', boot({ page: 'settings' }));
  const rows = await page.evaluate(() => Array.from(document.querySelectorAll('[data-info]')).filter(r => !r.closest('[hidden]')).map(r => ({ key: r.dataset.info, dot: !!r.querySelector('.dot:not([hidden])') })));
  check('dots: every setting shown has its dot', rows.length >= 30 && rows.every(r => r.dot), rows.filter(r => !r.dot));
  const switches = await page.evaluate(() => Array.from(document.querySelectorAll('label.row[data-info]')).filter(r => r.querySelector('.switch')).map(r => r.dataset.info));
  check('dots: every switch says what on and what off do, in both languages', switches.length >= 18 && switches.every(k => STRINGS.vi[k + '.on'] && STRINGS.vi[k + '.off'] && STRINGS.en[k + '.on'] && STRINGS.en[k + '.off']), switches.filter(k => !(STRINGS.vi[k + '.on'] && STRINGS.vi[k + '.off'] && STRINGS.en[k + '.on'] && STRINGS.en[k + '.off'])));
  const motion = page.locator('label.row[data-info="settings.reduce_motion"]');
  await motion.locator('.dot').click();
  const bubble = page.locator('#bubble');
  check('dots: a press shows what on and off do, off ringed (it is off)', await bubble.isVisible() && (await bubble.locator('.case').count()) === 2 && (await bubble.locator('.tag.now').textContent()) === STRINGS.vi['settings.info.off'] && (await bubble.textContent()).includes(STRINGS.vi['settings.reduce_motion.on']));
  check('... and does not turn the switch', !(await motion.locator('.switch').isChecked()) && !(await said()).some(m => m.t === 'settings.set' && m.key === 'reduce_motion'));
  await page.locator('label.row[data-info="settings.reduce_motion"] .dot').screenshot({ path: path.join(out, 'settings-dot.png') });
  await page.screenshot({ path: path.join(out, 'settings-bubble.png') });
  await motion.locator('.dot').click();
  check('dots: a second press puts it away', !(await bubble.isVisible()));
  await page.locator('label.row[data-info="settings.dock_compact"] .dot').click();
  await page.mouse.click(5, 700);
  check('dots: so does a press elsewhere', !(await bubble.isVisible()));
  await page.locator('label.row[data-info="settings.dock_compact"] .dot').hover();
  await page.waitForTimeout(600);
  check('dots: the pointer resting on a dot shows it too', await bubble.isVisible());
  await page.mouse.move(600, 20);
  await page.waitForTimeout(400);
  check('... and it goes with the pointer', !(await bubble.isVisible()));
  await page.locator('label.row[data-info="settings.dock_compact"] .dot').focus();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Shift+Tab');
  check('dots: from the keyboard, the words come with the focus', await bubble.isVisible());
  await page.keyboard.press('Escape');
  check('... and Esc puts them away', !(await bubble.isVisible()));

  // Searching.
  await page.fill('#find', 'giam chuyen dong');
  check('find: words without their marks find the setting', await motion.isVisible() && !(await page.locator('label.row[data-info="settings.dock_compact"]').isVisible()) && !(await page.locator('#preview').isVisible()));
  check('... and parts with nothing found go, from the list beside as well', !(await page.locator('#shield').isVisible()) && (await page.locator('.side .nav[href="#shield"]').getAttribute('class')).includes('miss'));
  await page.fill('#find', 'Bing');
  check('find: what a dot says is searched as well', await page.locator('[data-info="settings.wallpaper"]').isVisible() && await page.locator('[data-info="settings.search_engine"]').isVisible());
  await page.screenshot({ path: path.join(out, 'settings-find.png') });
  await page.fill('#find', 'zzzz');
  check('find: nothing found says so', await page.locator('#nothing').isVisible() && (await page.locator('#nothing').textContent()).includes('zzzz'));
  await page.locator('#find').press('Escape');
  check('find: Esc empties it and everything comes back', (await page.inputValue('#find')) === '' && await page.locator('#preview').isVisible() && await page.locator('#shield').isVisible());

  // A list from the keyboard.
  await page.locator('#search_engine-pick').focus();
  await page.keyboard.press('ArrowDown');
  check('menus: the arrow key opens the list', await page.locator('.menu').isVisible());
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  check('menus: and Enter chooses', (await said()).some(m => m.t === 'settings.set' && m.key === 'search_engine' && m.value === 'bing'), { said: (await said()).filter(m => m.t === 'settings.set'), menu: await page.locator('.menu').count(), focus: await page.evaluate(() => document.activeElement.className + '#' + document.activeElement.id) });

  // The small SKANPro.
  check('preview: the dock is the size chosen', (await page.locator('#preview').getAttribute('data-dock')) === 'medium');
  await page.locator('.pv-tab').first().click();
  check('preview: a press on a tab brings it in front, as in the dock', (await page.locator('.pv-tab').first().getAttribute('class')).includes('on'));
  const big = boot({ page: 'settings' });
  big.settings.dock_size = 'large';
  big.settings.dock_compact = true;
  await page.evaluate(d => window.__skanproBoot(d), big);
  check('preview: it follows the dock size and compactness', (await page.locator('#preview').getAttribute('data-dock')) === 'large' && (await page.locator('#preview').getAttribute('data-compact')) === '1');
  await page.locator('#preview').screenshot({ path: path.join(out, 'settings-preview-large-compact.png') });

  // The two new switches.
  await page.locator('label.row[data-info="settings.dock_tuck"]').click();
  check('new: "Tuck the dock away" can be turned off', (await said()).some(m => m.t === 'settings.set' && m.key === 'dock_tuck' && m.value === false), { said: (await said()).filter(m => m.t === 'settings.set'), visible: await page.locator('label.row[data-info="settings.dock_tuck"]').isVisible() });
  await page.locator('label.row[data-info="settings.mini_button"]').click();
  check('new: and so can the mini player\'s button', (await said()).some(m => m.t === 'settings.set' && m.key === 'mini_button' && m.value === false));
  const off = boot({ page: 'settings' });
  off.settings.sleep_tabs = false;
  await page.evaluate(d => window.__skanproBoot(d), off);
  check('settings: with tab sleep off, when to let a tab go is greyed', await page.locator('#discard_after_minutes-pick').isDisabled());

  // A row written the old way (name and hint side by side), as other work
  // may add one: it takes the new look, and a hint "On: ... Off: ..."
  // gives the two cases.
  const older = boot({ page: 'settings' });
  older.strings = Object.assign({}, older.strings, {
    'settings.test_older': 'Một công tắc cũ',
    'settings.test_older.hint': 'Thử cách viết cũ. ' + STRINGS.vi['settings.info.off'] + ': mọi thứ như cũ. ' + STRINGS.vi['settings.info.on'] + ': có thêm một điều.',
  });
  await page.evaluate(() => {
    const row = document.createElement('label');
    row.className = 'row';
    row.id = 'older';
    row.innerHTML = '<span class="text"><span data-i18n="settings.test_older"></span><span class="hint" data-i18n="settings.test_older.hint"></span></span><input class="switch" type="checkbox" role="switch" data-setting="reduce_motion">';
    document.querySelector('#appearance .group').append(row);
  });
  await page.evaluate(d => window.__skanproBoot(d), older);
  const oldRow = page.locator('#older');
  check('dots: a row written the old way gets its dot, and its hint goes behind it', await oldRow.locator('.dot').isVisible() && !(await oldRow.locator('.hint').isVisible()) && (await oldRow.locator('.hint').textContent()).startsWith('Thử') && (await oldRow.getAttribute('data-info')) === 'settings.test_older');
  await oldRow.locator('.dot').click();
  const cases = await page.locator('#bubble .case').allTextContents();
  check('... and "Off: ... On: ..." in its hint become the two cases, on first, off ringed', cases.length === 2 && cases[0].includes('có thêm một điều') && cases[1].includes('mọi thứ như cũ') && (await page.locator('#bubble .tag.now').textContent()) === STRINGS.vi['settings.info.off'] && (await page.locator('#bubble p').textContent()) === 'Thử cách viết cũ.', cases);
  await oldRow.locator('.dot').click();
  check('dots: no errors in the page', errors.length === 0, errors);
  await close();
}

{
  const { page, errors, close } = await open('settings', boot({ page: 'settings', theme: 'dark', accent: '#D6409F', pick: false }), { scale: 1.5 });
  check('settings: a chosen accent is marked', (await page.locator('#accent .swatch[aria-label="#D6409F"]').getAttribute('aria-checked')) === 'true');
  check('settings: without a folder dialog, no "Change…" and no "ask where"', !(await page.locator('#downloads-change').isVisible()) && !(await page.locator('label.row[data-needs="pick_folder"]').isVisible()));
  await page.evaluate(d => window.__skanproBoot(d), { ...boot({ page: 'settings', theme: 'dark', accent: '#D6409F', pick: false }), zoom: { sites: [], defaults: ZOOM.defaults }, pins: { list: [], kept: true } });
  check('settings: no list when no site has a size of its own', !(await page.locator('#zoom-sites').isVisible()));
  check('settings: nothing pinned, and how to pin', (await page.locator('#pins-list li').count()) === 0 && (await page.locator('#pins-empty').isVisible()));
  await page.locator('#downloads').scrollIntoViewIfNeeded();
  await page.waitForTimeout(700);
  await page.screenshot({ path: path.join(out, 'settings-dark.png') });
  check('settings (dark): no errors in the page', errors.length === 0, errors);
  await close();
}

// The new tab page's picture in the settings.
{
  const { page, said, errors, close } = await open('settings', boot({ page: 'settings' }));
  check('settings: no picture by default, and no row for one', (await page.locator('[data-setting="wallpaper"] input:checked').getAttribute('value')) === 'off' && !(await page.locator('#wallpaper-row').isVisible()));
  check('settings: the theme colour is called that', (await page.locator('#l-accent').textContent()) === 'Màu chủ đề');
  // "Your picture" with none chosen yet: the file dialog first.
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.locator('[data-setting="wallpaper"] label', { hasText: STRINGS.vi['settings.wallpaper.own'] }).click()]);
  check('settings: "Your picture" asks for a file first', chooser.isMultiple() === false);
  check('settings: and the choice stays where it was until there is one', (await page.locator('[data-setting="wallpaper"] input:checked').getAttribute('value')) === 'off' && !(await said()).some(m => m.t === 'settings.set' && m.key === 'wallpaper'));
  await chooser.setFiles(PICTURE);
  await page.waitForFunction(() => window.__said.some(m => m.t === 'wallpaper.own'));
  const handed = (await said()).find(m => m.t === 'wallpaper.own');
  check('settings: the picture goes to the app as a JPEG', handed.data.startsWith('data:image/jpeg;base64,') && handed.data.length > 10000, handed.data.slice(0, 40));
  // The app keeps it and boots the page again.
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'settings', mode: 'own', wallpaper: OWN, own: true }));
  await page.waitForFunction(() => !document.getElementById('wallpaper-preview').hidden);
  check('settings: then it shows, small, with a way to change it', await page.locator('#wallpaper-choose').isVisible() && await page.locator('#wallpaper-preview').isVisible());
  await page.waitForTimeout(600);
  await page.locator('#appearance').screenshot({ path: path.join(out, 'settings-wallpaper-own.png') });
  // The day's picture: a word about Bing, and who took today's.
  await page.locator('[data-setting="wallpaper"] label', { hasText: STRINGS.vi['settings.wallpaper.daily'] }).click();
  check('settings: "Picture of the day" is asked for', (await said()).some(m => m.t === 'settings.set' && m.key === 'wallpaper' && m.value === 'daily'));
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'settings', mode: 'daily', wallpaper: null, own: true }));
  check('settings: until it comes, it says it is on its way', (await page.locator('#wallpaper-note').textContent()) === STRINGS.vi['settings.wallpaper.waiting'] && !(await page.locator('#wallpaper-choose').isVisible()));
  await page.locator('[data-info="settings.wallpaper"] .dot').click();
  check('settings: its dot says Bing is asked, and rings the choice in force', (await page.locator('#bubble').textContent()).includes('Bing') && (await page.locator('#bubble .tag.now').textContent()) === STRINGS.vi['settings.wallpaper.daily']);
  await page.keyboard.press('Escape');
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'settings', mode: 'daily', wallpaper: DAILY, own: true }));
  await page.waitForFunction(() => !document.getElementById('wallpaper-preview').hidden);
  check('settings: then who took it', (await page.locator('#wallpaper-note').textContent()).startsWith('Snow-covered forest'));
  await page.waitForTimeout(600);
  await page.locator('#appearance').screenshot({ path: path.join(out, 'settings-wallpaper-daily.png') });
  // A picture chosen before comes back without a file dialog.
  await page.locator('[data-setting="wallpaper"] label', { hasText: STRINGS.vi['settings.wallpaper.own'] }).click();
  check('settings: a picture chosen before is taken again without asking', (await said()).some(m => m.t === 'settings.set' && m.key === 'wallpaper' && m.value === 'own'));
  check('settings (wallpaper): no errors in the page', errors.length === 0, errors);
  await close();
}

{
  const { page, close } = await open('settings', boot({ page: 'settings', incognito: true, mode: 'daily', wallpaper: DAILY }));
  check('settings: an incognito window offers no new tab picture', !(await page.locator('[data-setting="wallpaper"]').isVisible()) && !(await page.locator('#wallpaper-row').isVisible()));
  check('settings: nor store themes', !(await page.locator('#store-theme-row').isVisible()));
  await close();
}

// A theme from the Chrome Web Store in the settings (D-082).
{
  const { page, said, errors, close } = await open('settings', boot({ page: 'settings' }));
  check('store theme: without one, the row offers to find one, and its dot says how', await page.locator('#store-theme-row').isVisible() && await page.locator('#store-theme-find').isVisible() && (await page.locator('#store-theme-hint').textContent()) === '');
  await page.locator('#store-theme-row .dot').click();
  check('... (the dot)', (await page.locator('#bubble').textContent()) === STRINGS.vi['settings.store_theme.hint']);
  await page.keyboard.press('Escape');
  check('store theme: and has nothing to take off', !(await page.locator('#store-theme-remove').isVisible()) && !(await page.locator('#wallpaper-theme-choice').isVisible()));
  await page.click('#store-theme-find');
  check('store theme: "Find themes" asks the app to open the store\'s themes', (await said()).some(m => m.t === 'ext.themes'));
  // A theme is used: its colours, its picture behind the new tab page.
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'settings', mode: 'theme', wallpaper: THEME, store: STORE }));
  check('store theme: the one in use is named', (await page.locator('#store-theme-hint').textContent()).includes('“SKANPro Test Theme”'));
  check('store theme: no theme colour is marked while it gives the colours', (await page.locator('#accent .swatch[aria-checked="true"]').count()) === 0);
  check('store theme: its picture is a choice for the new tab page, and the chosen one', await page.locator('#wallpaper-theme-choice').isVisible() && (await page.locator('[data-setting="wallpaper"] input:checked').getAttribute('value')) === 'theme');
  await page.waitForFunction(() => !document.getElementById('wallpaper-preview').hidden);
  check('store theme: shown small, with no way to change it there', !(await page.locator('#wallpaper-choose').isVisible()));
  await page.waitForTimeout(600);
  await page.locator('#appearance').screenshot({ path: path.join(out, 'settings-store-theme.png') });
  await page.click('#store-theme-remove');
  check('store theme: "Remove theme" asks for it to go', (await said()).some(m => m.t === 'settings.set' && m.key === 'store_theme' && m.value === null));
  // A theme without a picture: no picture choice for it.
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'settings', store: { ...STORE, picture: null } }));
  check('store theme: one without a picture offers none', await page.locator('#store-theme-remove').isVisible() && !(await page.locator('#wallpaper-theme-choice').isVisible()));
  check('store theme: no errors in the page', errors.length === 0, errors);
  await close();
}

{
  const { page, close } = await open('settings', boot({ page: 'settings', themes: false }));
  check('store theme: where the store cannot be used, no row for it', !(await page.locator('#store-theme-row').isVisible()));
  await close();
}

// ---------- history ----------
{
  const visit = (url, title, ago, i) => ({ url, title, last: NOW - ago, site: new URL(url).hostname, letter: new URL(url).hostname[0].toUpperCase(), tint: TINTS[i % TINTS.length] });
  const HISTORY = {
    q: '', offset: 0, more: true, icons: { 'github.com': ICONS['github.com'] ?? undefined },
    items: [
      visit('https://github.com/skanpro', 'SKANPro trên GitHub', 120, 1),
      visit('https://vnexpress.net/', 'VnExpress - Báo tiếng Việt nhiều người xem nhất', 3600, 0),
      visit('https://vi.wikipedia.org/wiki/Rust', 'Rust (ngôn ngữ lập trình) – Wikipedia tiếng Việt', 86400 + 200, 2),
    ],
  };
  const { page, said, errors, close } = await open('history', boot({ page: 'history', history: HISTORY }));
  check('history: three visits over two days', (await page.locator('.visit').count()) === 3 && (await page.locator('.day').count()) === 2);
  check('history: today is called today', (await page.locator('.day h2').first().textContent()).startsWith(STRINGS.vi['history.today']));
  await page.fill('#history-q', 'rust');
  await page.waitForTimeout(250);
  check('history: a search asks the app', (await said()).some(m => m.t === 'history.search' && m.q === 'rust' && m.offset === 0));
  await page.evaluate(d => window.__skanproHistory(d), { ...HISTORY, q: 'rust', more: false, items: HISTORY.items.slice(2) });
  check('history: and shows what it found', (await page.locator('.visit').count()) === 1);
  await page.fill('#history-q', '');
  await page.waitForTimeout(250);
  await page.evaluate(d => window.__skanproHistory(d), HISTORY);
  await page.locator('.visit').nth(1).hover();
  await page.screenshot({ path: path.join(out, 'history-light.png') });
  await page.locator('.visit').nth(1).locator('.drop').click();
  await page.waitForTimeout(260);
  check('history: a visit taken off is named to the app', (await said()).some(m => m.t === 'history.remove' && m.url === 'https://vnexpress.net/'));
  check('history: and leaves the list', (await page.locator('.visit').count()) === 2);
  check('history: no errors in the page', errors.length === 0, errors);
  await close();
}

// ---------- downloads ----------
function dl(id, name, state, extra = {}) {
  const parts = name.split('.');
  const ext = parts.length > 1 ? parts.pop().toUpperCase() : '';
  return { id, name, url: `https://files.example.org/${name}`, host: 'files.example.org', state, missing: false, fraction: null, status: '', started: NOW - id * 60, can_pause: true, ext: ext.length <= 4 ? ext : '', tint: TINTS[id % TINTS.length], ...extra };
}
const V = STRINGS.vi;
const DOWNLOADS = {
  q: '', folder: 'C:\\Users\\An\\Downloads',
  items: [
    dl(9, 'SKANPro-ban-thu-4-windows.zip', 'running', { fraction: 0.42, status: '34,2 MB / 81,5 MB, còn 12 giây', host: 'github.com' }),
    dl(8, 'bai-giang-tuan-3.pdf', 'paused', { fraction: 0.7, status: `${V['downloads.paused']}, 2,1 MB / 3 MB` }),
    dl(7, 'video-ky-niem.mp4', 'running', { status: '120 MB' }),
    dl(6, 'hoa-don-thang-11.pdf', 'done', { fraction: 1, status: '412 KB' }),
    dl(5, 'setup.exe', 'failed', { status: V['downloads.failed.network'] }),
    dl(4, 'anh-cuoi-tuan.jpg', 'done', { fraction: 1, status: V['downloads.missing'], missing: true }),
    dl(3, 'README', 'cancelled', { status: V['downloads.cancelled'] }),
    dl(2, 'bang-luong.xlsx', 'done', { fraction: 1, status: '88,4 KB', started: NOW - 86400 - 3600 }),
  ],
};
const row = (page, id) => page.locator('.dl').filter({ has: page.locator('.name', { hasText: DOWNLOADS.items.find(i => i.id === id)?.name ?? `#${id}` }) });

{
  const { page, said, errors, close } = await open('downloads', boot({ page: 'downloads', downloads: DOWNLOADS }));
  check('downloads: eight files over two days', (await page.locator('.dl').count()) === 8 && (await page.locator('.day').count()) === 2);
  check('downloads: where they are saved is said', (await page.locator('#downloads-where').textContent()) === V['downloads.saved_to'].replace('{folder}', 'C:\\Users\\An\\Downloads'));
  check('downloads: "Change…" leads to the settings', (await page.locator('#downloads-change').getAttribute('href')) === 'settings#downloads' && await page.locator('#downloads-change').isVisible());
  const fill = await row(page, 9).locator('.fill').evaluate(el => el.style.transform);
  check('downloads: a file coming has its bar', fill === 'scaleX(0.42)', fill);
  check('downloads: one of no known size has the moving bar', await row(page, 7).evaluate(el => el.classList.contains('unknown')));
  check('downloads: its ending is on its tile', (await row(page, 6).locator('.kind').textContent()) === 'PDF');
  check('downloads: a file with no ending gets an arrow', (await row(page, 3).locator('.kind svg').count()) === 1);
  check('downloads: a file that has gone is struck through', await row(page, 4).evaluate(el => el.classList.contains('missing') && getComputedStyle(el.querySelector('.name')).textDecorationLine === 'line-through'));
  const words = async id => (await row(page, id).locator('.actions .btn').allTextContents()).join('|');
  check('downloads: the buttons fit the state', (await words(9)) === `${V['downloads.pause']}|${V['downloads.cancel']}` && (await words(8)) === `${V['downloads.resume']}|${V['downloads.cancel']}`
    && (await words(6)) === V['downloads.show_in_folder'] && (await words(5)) === V['downloads.retry'] && (await words(4)) === V['downloads.retry'], [await words(9), await words(8), await words(6), await words(5), await words(4)]);
  check('downloads: a file still coming cannot be taken off the list', !(await row(page, 9).locator('.drop').isVisible()));
  await page.screenshot({ path: path.join(out, 'downloads-light.png') });

  await row(page, 6).locator('.dl-file').click();
  check('downloads: a press on a finished file opens it', (await said()).some(m => m.t === 'downloads.open' && m.id === 6));
  const before = (await said()).length;
  await row(page, 9).locator('.dl-file').click({ force: true });
  check('downloads: a press on one still coming does nothing', (await said()).length === before);
  await row(page, 9).locator('.actions .btn').first().click();
  check('downloads: Pause asks for it', (await said()).some(m => m.t === 'downloads.pause' && m.id === 9));
  check('downloads: and waits for the answer', await row(page, 9).locator('.actions .btn').first().isDisabled());
  await row(page, 4).locator('.actions .btn').click();
  check('downloads: a file that has gone can be downloaded again', (await said()).some(m => m.t === 'downloads.retry' && m.id === 4));
  await row(page, 6).locator('.actions .btn').click();
  check('downloads: "Show in folder" asks for it', (await said()).some(m => m.t === 'downloads.show' && m.id === 6));

  // News from the app: the rows change in place.
  await page.evaluate(() => { document.querySelectorAll('.dl').forEach((el, i) => { el.dataset.mark = String(i); }); });
  const update = (items, q = '') => page.evaluate(d => window.__skanproDownloads(d), { ...DOWNLOADS, q, items });
  await update(DOWNLOADS.items.map(i => (i.id === 9 ? { ...i, fraction: 0.8, status: '65,2 MB / 81,5 MB, còn 4 giây' } : i)));
  check('downloads: progress moves the bar of the same row', (await row(page, 9).evaluate(el => el.dataset.mark)) === '0' && (await row(page, 9).locator('.fill').evaluate(el => el.style.transform)) === 'scaleX(0.8)');
  await update(DOWNLOADS.items.map(i => (i.id === 9 ? { ...i, state: 'done', fraction: 1, status: '81,5 MB' } : i)));
  check('downloads: a file that has come lands with a hop', await row(page, 9).evaluate(el => el.classList.contains('landed')));
  check('downloads: and offers to show it', (await words(9)) === V['downloads.show_in_folder'] && !(await row(page, 9).locator('.bar').isVisible()));
  await page.waitForTimeout(80);
  await page.screenshot({ path: path.join(out, 'downloads-landed.png') });
  const arriving = [dl(10, 'tai-lieu-moi.docx', 'running', { fraction: 0.05, status: '120 KB / 2,4 MB' }), ...DOWNLOADS.items.map(i => (i.id === 9 ? { ...i, state: 'done', fraction: 1, status: '81,5 MB' } : i))];
  await update(arriving);
  check('downloads: a new download comes in on top', (await page.locator('.dl').first().locator('.name').textContent()) === 'tai-lieu-moi.docx' && await page.locator('.dl').first().evaluate(el => el.classList.contains('arriving')));
  check('downloads: the others are the same rows', (await row(page, 6).evaluate(el => el.dataset.mark)) === '3');

  // Taking one off: it slides away, then the app hears.
  await row(page, 6).hover();
  await row(page, 6).locator('.drop').click();
  check('downloads: the app hears only once it has slid away', !(await said()).some(m => m.t === 'downloads.remove'));
  await update(arriving);
  await page.waitForTimeout(260);
  check('downloads: then it is named to the app', (await said()).some(m => m.t === 'downloads.remove' && m.id === 6));
  check('downloads: and gone from the page', (await page.locator('.dl').count()) === 8);
  await update(arriving);
  check('downloads: an update still holding it does not bring it back', (await page.locator('.dl').count()) === 8);

  // Searching.
  await page.fill('#downloads-q', 'pdf');
  await page.waitForTimeout(250);
  check('downloads: a search asks the app', (await said()).some(m => m.t === 'downloads.search' && m.q === 'pdf'));
  await update(arriving);
  check('downloads: news for another search is not shown', (await page.locator('.dl').count()) === 8);
  await update(DOWNLOADS.items.filter(i => i.name.endsWith('.pdf') && i.id !== 6), 'pdf');
  check('downloads: what was found is shown', (await page.locator('.dl').count()) === 1);
  check('downloads: "Clear list" is not offered while searching', !(await page.locator('#downloads-clear').isVisible()));
  await page.fill('#downloads-q', 'khong-co');
  await page.waitForTimeout(250);
  await update([], 'khong-co');
  check('downloads: nothing found says so', (await page.locator('#downloads-empty').textContent()) === V['downloads.none_found'].replace('{q}', 'khong-co'));
  await page.fill('#downloads-q', '');
  await page.waitForTimeout(250);
  await update(arriving);

  await page.click('#downloads-clear');
  check('downloads: "Clear list" asks for it', (await said()).some(m => m.t === 'downloads.clear'));
  check('downloads: and says the files stay', (await page.locator('#toast-text').textContent()) === V['downloads.cleared']);
  await page.evaluate(() => window.__skanproDone('missing'));
  check('downloads: a file that cannot be opened is said to have gone', (await page.locator('#toast-text').textContent()) === V['downloads.missing']);
  await page.click('#downloads-folder');
  check('downloads: the folder button opens the folder', (await said()).some(m => m.t === 'downloads.folder'));
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  check('downloads: back in sight, it asks the app to look for files that went', (await said()).some(m => m.t === 'downloads.look'));
  check('downloads: no errors in the page', errors.length === 0, errors);
  await close();
}

{
  // The app still holds an earlier page's search: a fresh page asks again.
  const { page, said, close } = await open('downloads', boot({ page: 'downloads', downloads: { ...DOWNLOADS, q: 'zip', items: DOWNLOADS.items.slice(0, 1) } }));
  check('downloads: a fresh page does not show an old search', (await said()).some(m => m.t === 'downloads.search' && m.q === ''));
  await close();
}

{
  const { page, errors, close } = await open('downloads', boot({ page: 'downloads', theme: 'dark', downloads: DOWNLOADS }), { scale: 1.5 });
  await row(page, 9).hover();
  await page.screenshot({ path: path.join(out, 'downloads-dark.png') });
  check('downloads (dark): no errors in the page', errors.length === 0, errors);
  await close();
}

{
  const { page, close } = await open('downloads', boot({ page: 'downloads', downloads: { ...DOWNLOADS, items: [] }, pick: false }));
  check('downloads: an empty list says what will be there', (await page.locator('#downloads-empty').textContent()) === V['downloads.empty.page']);
  check('downloads: nothing to clear, no "Clear list"', !(await page.locator('#downloads-clear').isVisible()));
  check('downloads: without a folder dialog, no "Change…"', !(await page.locator('#downloads-change').isVisible()));
  await page.screenshot({ path: path.join(out, 'downloads-empty.png') });
  await close();
}

{
  const { page, close } = await open('downloads', boot({ page: 'downloads', lang: 'en', downloads: { ...DOWNLOADS, items: DOWNLOADS.items.map(i => ({ ...i, status: i.status.replace('còn', 'about').replace(/,(\d)/g, '.$1') })) } }), { width: 520, height: 760 });
  await page.screenshot({ path: path.join(out, 'downloads-narrow-en.png') });
  await close();
}

// ---------- the extensions page (D-079) ----------
const EXTENSIONS = {
  on: true, ready: true, looking: false,
  items: [
    {
      id: 'eimadpbcbfnmbkopoojfekhnkhdbieeh', name: 'Dark Reader', version: '4.9.96',
      description: 'Dark mode for every website. Take care of your eyes, use dark theme for night and daily browsing.',
      enabled: true, popup: true, options: true, store: 'chrome', page: 'https://chromewebstore.google.com/detail/eimadpbcbfnmbkopoojfekhnkhdbieeh',
      icon: ICONS['github.com'] ?? null, perms: [V['ext.perm.all_sites']], partly: false, waiting: null,
    },
    {
      id: 'jbkfoedolllekgbhcbcoahefnbanhhlh', name: 'Bitwarden Password Manager', version: '2024.12.0',
      description: 'At home, at work, or on the go, Bitwarden easily secures all your passwords, passkeys, and sensitive information.',
      enabled: true, popup: true, options: false, store: 'edge', page: 'https://microsoftedge.microsoft.com/addons/detail/jbkfoedolllekgbhcbcoahefnbanhhlh',
      icon: null, perms: [V['ext.perm.all_sites'], V['ext.perm.tabs'], V['ext.perm.clipboard_write']], partly: true,
      waiting: { version: '2025.1.0', perms: [V['ext.perm.downloads']] },
    },
    {
      id: 'aapbdbdomjkkjkaonfhkkikfgjllcleb', name: 'Google Dịch', version: '2.0.16',
      description: 'Xem bản dịch dễ dàng khi duyệt web.',
      enabled: false, popup: true, options: true, store: 'chrome', page: 'https://chromewebstore.google.com/detail/aapbdbdomjkkjkaonfhkkikfgjllcleb',
      icon: null, perms: [], partly: false, waiting: null,
    },
  ],
};
{
  const { page, said, errors, close } = await open('extensions', boot({ page: 'extensions', extensions: EXTENSIONS }));
  const card = i => page.locator('#ext-list .ext').nth(i);
  check('extensions: a card each', (await page.locator('#ext-list .ext').count()) === 3);
  check('extensions: the title is the page\'s', (await page.locator('h1').textContent()) === V['ext.title']);
  check('extensions: one that is off is drawn so, its switch off', (await card(2).getAttribute('class')).includes('off') && !(await card(2).locator('.switch').isChecked()));
  check('extensions: its options wait until it is on', await card(2).locator('.ext-options').isDisabled());
  check('extensions: a letter where there is no icon', (await card(1).locator('.ext-icon').textContent()) === 'B');
  check('extensions: what it may do, counted', (await card(1).locator('summary').textContent()) === V['ext.perms'].replace('{n}', '3'));
  check('extensions: nothing asked, said so', (await card(2).locator('summary').textContent()) === V['ext.perms.none']);
  check('extensions: the store it came from', (await card(1).locator('.quiet-link').textContent()) === V['ext.in_store.edge']);
  check('extensions: a newer version that asks for more waits', (await card(1).locator('.ext-wait span').textContent()).startsWith(V['ext.waiting'].replace('{version}', '2025.1.0')));
  await page.screenshot({ path: path.join(out, 'extensions-light.png') });

  // The switch: says so at once, and the card stays the same card when
  // the app answers (so the knob finishes its slide).
  await page.evaluate(() => { document.querySelector('#ext-list .ext').__mark = 1; });
  await card(0).locator('.switch').click();
  const asked = (await said()).find(m => m.t === 'ext.enable');
  check('extensions: the switch asks to turn it off', asked && asked.id === EXTENSIONS.items[0].id && asked.on === false, asked);
  check('extensions: and the card goes grey at once', (await card(0).getAttribute('class')).includes('off'));
  const answered = { ...EXTENSIONS, items: EXTENSIONS.items.map((e, i) => i === 0 ? { ...e, enabled: false } : e) };
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'extensions', extensions: answered }));
  check('extensions: the app\'s answer keeps the card', await page.evaluate(() => document.querySelector('#ext-list .ext').__mark === 1));
  check('extensions: ... and its state', !(await card(0).locator('.switch').isChecked()) && await card(0).locator('.ext-options').isDisabled());

  // What it may do opens, and stays open when the card is built again.
  await card(1).locator('summary').click();
  check('extensions: what it may do opens', (await card(1).locator('.ext-perms li').count()) === 3);
  const newer = { ...answered, items: answered.items.map((e, i) => i === 1 ? { ...e, description: e.description + ' Now faster.' } : e) };
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'extensions', extensions: newer }));
  check('extensions: a card built again stays open where it was', await card(1).locator('.ext-perms').evaluate(d => d.open));
  await page.waitForTimeout(450);
  await page.screenshot({ path: path.join(out, 'extensions-open.png') });

  await card(1).locator('.ext-wait button').click();
  check('extensions: "Update" says yes to the newer version', (await said()).some(m => m.t === 'ext.accept' && m.id === EXTENSIONS.items[1].id));
  await card(2).locator('.quiet-link').evaluate(a => a.getAttribute('target'));
  await page.click('#ext-look');
  check('extensions: "Check for updates" asks, and waits', (await said()).some(m => m.t === 'ext.look') && await page.locator('#ext-look').isDisabled() && (await page.locator('#ext-look-text').textContent()) === V['ext.looking']);
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'extensions', extensions: { ...newer, looking: false } }));
  check('extensions: the look over, the button is back', !(await page.locator('#ext-look').isDisabled()));

  // Removing asks twice.
  const remove = card(1).locator('.btn.danger');
  await remove.click();
  check('extensions: the first press of Remove says what the second does', (await remove.textContent()) === V['ext.remove.sure'] && (await remove.getAttribute('class')).includes('armed'));
  check('extensions: ... and removes nothing yet', !(await said()).some(m => m.t === 'ext.remove'));
  await remove.click();
  await page.waitForTimeout(320);
  check('extensions: the second removes it', (await said()).some(m => m.t === 'ext.remove' && m.id === EXTENSIONS.items[1].id));
  check('extensions: its card has gone', (await page.locator('#ext-list .ext').count()) === 2);
  check('extensions: and a note says so', (await page.locator('#toast-text').textContent()) === V['ext.removed'].replace('{name}', 'Bitwarden Password Manager'));
  // The app's list still has it for a moment: it stays away.
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'extensions', extensions: newer }));
  check('extensions: a card being removed does not come back', (await page.locator('#ext-list .ext').count()) === 2);
  await page.click('#ext-store');
  check('extensions: "Find more" opens the store', (await said()).some(m => m.t === 'ext.store'));
  check('extensions: no errors in the page', errors.length === 0, errors);
  await close();
}
{
  const { page, said, errors, close } = await open('extensions', boot({ page: 'extensions', theme: 'dark', extensions: EXTENSIONS }), { scale: 1.5 });
  await page.locator('#ext-list .ext').nth(1).locator('summary').click();
  await page.waitForTimeout(450);
  await page.screenshot({ path: path.join(out, 'extensions-dark.png') });
  check('extensions (dark): no errors in the page', errors.length === 0, errors);
  await close();
}
{
  const { page, said, close } = await open('extensions', boot({ page: 'extensions', extensions: { on: true, ready: true, looking: false, items: [] } }));
  check('extensions: none yet says how to add one', await page.locator('#ext-empty').isVisible() && (await page.locator('.ext-empty-how').textContent()) === V['ext.empty.how'] && !(await page.locator('#ext-lede').isVisible()));
  check('extensions: none yet, nothing to look for updates of', !(await page.locator('#ext-look').isVisible()) && await page.locator('#ext-store').isVisible());
  await page.click('#ext-empty-store');
  check('extensions: ... with a way to the store', (await said()).some(m => m.t === 'ext.store'));
  await page.screenshot({ path: path.join(out, 'extensions-empty.png') });
  // One arrives while the page is open: it hops in.
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'extensions', extensions: { ...EXTENSIONS, items: EXTENSIONS.items.slice(0, 1) } }));
  check('extensions: one that arrives hops in, and the empty words go', (await page.locator('#ext-list .ext.arriving').count()) === 1 && !(await page.locator('#ext-empty').isVisible()));
  await close();
}
{
  const { page, close } = await open('extensions', boot({ page: 'extensions', incognito: true, extensions: { on: false, incognito: true, items: [] } }));
  check('extensions: in incognito, said, and nothing to press', (await page.locator('#ext-off').textContent()) === V['ext.off.incognito'] && !(await page.locator('#ext-store').isVisible()) && !(await page.locator('#ext-empty').isVisible()));
  await close();
}
{
  const { page, close } = await open('extensions', boot({ page: 'extensions', lang: 'en', extensions: EXTENSIONS }), { width: 560, height: 900 });
  await page.screenshot({ path: path.join(out, 'extensions-narrow-en.png'), fullPage: true });
  await close();
}

// Developer mode and the person's own extensions (D-180).
const MINE = {
  id: 'kpbhnjcmmbdpkkjdpaeabfneehbgoaak', name: 'Bộ đếm chữ của tôi', version: '0.3.1',
  description: 'Đếm chữ trên trang đang mở.', enabled: true, popup: true, options: false, store: 'own', page: null,
  icon: null, perms: [V['ext.perm.tabs']], partly: false, waiting: null, source: 'E:\\Tạo Web SKANPro\\my-extension',
};
const OWN_IDLE = { busy: null, failed: null, done: 0, last: null, id: null, again: false };
{
  const { page, said, errors, close } = await open('extensions', boot({ page: 'extensions', extensions: EXTENSIONS }));
  const group = page.locator('#ext-dev-group');
  check('extensions: developer mode is a row with its switch, off', await group.isVisible() && !(await page.locator('#ext-dev').isChecked()) && !(await group.getAttribute('class')).includes(' on'));
  check('extensions: ... closed, its buttons out of reach', await page.locator('#ext-dev-bar').evaluate(b => b.inert && b.getBoundingClientRect().height < 2));
  check('extensions: ... with a dot that says what it does', await group.locator('.dot').isVisible());
  await group.locator('.dot').click();
  const bubble = await page.locator('#bubble').textContent();
  check('extensions: the dot tells what on and off do', bubble.includes(V['settings.ext_developer.on']) && bubble.includes(V['settings.ext_developer.off']), bubble);
  await page.keyboard.press('Escape');
  check('extensions: no ID on the cards while it is off', (await page.locator('.ext-dev-info').count()) === 0);
  await page.locator('#ext-dev').click();
  check('extensions: the switch turns developer mode on', (await said()).some(m => m.t === 'settings.set' && m.key === 'ext_developer' && m.value === true));
  check('extensions: ... and the bar opens at once', (await group.getAttribute('class')).includes('on') && !(await page.locator('#ext-dev-bar').evaluate(b => b.inert)));
  await page.waitForTimeout(600);
  check('extensions: ... with its two ways in', await page.locator('#ext-own-folder').isVisible() && (await page.locator('#ext-own-folder').textContent()).trim() === V['ext.own.folder'] && (await page.locator('#ext-own-file').textContent()).trim() === V['ext.own.file']);

  // The app's answer: developer mode on, one of the person's own among them.
  const dev = (own, items) => boot({ page: 'extensions', extensions: { ...EXTENSIONS, items, developer: true, own } });
  const items = [MINE, ...EXTENSIONS.items];
  await page.evaluate(d => window.__skanproBoot(d), dev(OWN_IDLE, items));
  const mine = page.locator('#ext-list .ext').first();
  check('extensions: one of the person\'s own says so', (await mine.locator('.ext-badge').textContent()) === V['ext.own.badge'] && (await page.locator('#ext-list .ext-badge').count()) === 1);
  check('extensions: ... has no store link, and a Reload', (await mine.locator('.quiet-link').count()) === 0 && await mine.locator('.ext-reload').isVisible());
  check('extensions: in developer mode every card shows its ID', (await page.locator('#ext-list .ext-id').count()) === 4 && (await mine.locator('.ext-id span').textContent()) === MINE.id);
  check('extensions: ... and one of the person\'s own where it came from', (await mine.locator('.ext-source span').textContent()) === MINE.source && (await page.locator('#ext-list .ext-source').count()) === 1);
  await page.screenshot({ path: path.join(out, 'extensions-dev-light.png') });
  await page.click('#ext-own-folder');
  check('extensions: "Load unpacked" asks the app for the folder dialog', (await said()).some(m => m.t === 'ext.own.folder'));
  await page.click('#ext-own-file');
  check('extensions: "Add .crx or .zip" asks for the file dialog', (await said()).some(m => m.t === 'ext.own.file'));
  await mine.locator('.ext-reload').click();
  check('extensions: Reload asks to copy it again, and its arrow turns', (await said()).some(m => m.t === 'ext.own.reload' && m.id === MINE.id) && (await mine.locator('.ext-reload').getAttribute('class')).includes('turn'));
  await mine.locator('.ext-source').click();
  check('extensions: where it came from opens its folder', (await said()).some(m => m.t === 'ext.own.show' && m.id === MINE.id));

  // Being copied: the bar says so, and its card's arrow keeps turning.
  await page.evaluate(d => window.__skanproBoot(d), dev({ ...OWN_IDLE, busy: MINE.source }, items));
  check('extensions: while one is copied the bar says so and waits', await page.locator('#ext-own-busy').isVisible() && await page.locator('#ext-own-folder').isDisabled() && await page.locator('#ext-own-file').isDisabled());
  check('extensions: ... and its card\'s arrow turns', (await mine.locator('.ext-reload').getAttribute('class')).includes('busy'));
  // Done: a note says so.
  await page.evaluate(d => window.__skanproBoot(d), dev({ ...OWN_IDLE, done: 1, last: MINE.name, id: MINE.id, again: true }, items));
  check('extensions: done, the bar is free again', !(await page.locator('#ext-own-busy').isVisible()) && !(await page.locator('#ext-own-folder').isDisabled()) && !(await mine.locator('.ext-reload').getAttribute('class')).includes('busy'));
  check('extensions: ... and a note says it was reloaded', (await page.locator('#toast-text').textContent()) === V['ext.own.reloaded'].replace('{name}', MINE.name));
  check('extensions: ... and its card lights up', (await mine.getAttribute('class')).includes('landed'));
  // It could not be: why, in words, with the reader's own under them.
  const failed = { source: 'C:\\Users\\An\\Desktop\\half-made', name: 'half-made', why: V['ext.own.why.manifest'], detail: 'manifest.json cannot be read: expected `,` or `}` at line 6 column 3' };
  await page.evaluate(d => window.__skanproBoot(d), dev({ ...OWN_IDLE, done: 1, last: MINE.name, id: MINE.id, failed }, items));
  check('extensions: what went wrong is said, with the details', await page.locator('#ext-own-failed').isVisible() && (await page.locator('#ext-own-failed-title').textContent()) === V['ext.own.failed'].replace('{name}', 'half-made') && (await page.locator('#ext-own-failed-detail').textContent()) === failed.detail);
  await page.waitForTimeout(550);
  await page.screenshot({ path: path.join(out, 'extensions-dev-failed.png') });
  await page.click('#ext-own-retry');
  check('extensions: "Try again" asks again', (await said()).some(m => m.t === 'ext.own.retry'));
  await page.click('#ext-own-dismiss');
  check('extensions: the cross puts it away', (await said()).some(m => m.t === 'ext.own.dismiss') && !(await page.locator('#ext-own-failed').isVisible()));
  // Off again: the bar closes, the IDs go; the person's own stays.
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'extensions', extensions: { ...EXTENSIONS, items, developer: false, own: OWN_IDLE } }));
  check('extensions: off again, the bar closes and the IDs go; one\'s own keeps its Reload', !(await group.getAttribute('class')).includes(' on') && (await page.locator('.ext-dev-info').count()) === 0 && await mine.locator('.ext-reload').isVisible());
  check('extensions (developer mode): no errors in the page', errors.length === 0, errors);
  await close();
}
{
  const failed = { source: 'C:\\x\\old-one', name: 'old-one', why: V['ext.own.why.mv2'], detail: 'the engine refused (0x80004005); manifest v2' };
  const { page, errors, close } = await open('extensions', boot({ page: 'extensions', theme: 'dark', extensions: { ...EXTENSIONS, items: [MINE, ...EXTENSIONS.items], developer: true, own: { ...OWN_IDLE, failed } } }), { scale: 1.5 });
  await page.waitForTimeout(600);
  await page.screenshot({ path: path.join(out, 'extensions-dev-dark.png') });
  check('extensions (developer mode, dark): no errors in the page', errors.length === 0, errors);
  await close();
}
{
  // A new one of the person's own comes last in a long list, below the
  // fold: the page goes down to it, and it lights up.
  const many = [...EXTENSIONS.items, ...EXTENSIONS.items.map((e, i) => ({ ...e, id: String.fromCharCode(97 + i).repeat(32), name: e.name + ' ' + (i + 2) }))];
  const fresh = { ...MINE, id: 'pomnlkjihgfedcbapomnlkjihgfedcba', name: 'Vừa làm xong' };
  const dev = (own, items) => boot({ page: 'extensions', extensions: { ...EXTENSIONS, items, developer: true, own } });
  const { page, errors, close } = await open('extensions', dev(OWN_IDLE, many));
  await page.waitForTimeout(300);
  await page.evaluate(d => window.__skanproBoot(d), dev({ ...OWN_IDLE, done: 1, last: fresh.name, id: fresh.id }, [...many, fresh]));
  await page.waitForTimeout(450);
  await page.screenshot({ path: path.join(out, 'extensions-dev-landed.png') });
  await page.waitForTimeout(450);
  const card = page.locator(`#ext-list .ext[data-id="${fresh.id}"]`);
  const box = await card.evaluate(c => { const r = c.getBoundingClientRect(); return { top: r.top, bottom: r.bottom, below: innerHeight, landed: c.classList.contains('landed') }; });
  check('extensions: one just added below the fold is brought into sight, and lights up', box.top >= 0 && box.bottom <= box.below && box.landed && (await page.evaluate(() => scrollY)) > 0, JSON.stringify(box));
  check('extensions: ... and a note says it was added', (await page.locator('#toast-text').textContent()) === V['ext.own.added'].replace('{name}', fresh.name));
  check('extensions (one added below the fold): no errors in the page', errors.length === 0, errors);
  await close();
}

// ---------- the installer (D-078) ----------
for (const theme of ['light', 'dark']) {
  const { page, said, errors, close } = await open('setup', setupBoot({ theme }), { width: 620, height: 520 });
  check(`setup ${theme}: a tile per drive, the system's chosen`, (await page.locator('.drive').count()) === 3 && (await page.locator('.drive[aria-checked="true"] .drive-name').textContent()) === 'C:');
  check(`setup ${theme}: a drive without room cannot be picked`, await page.locator('.drive[data-letter="E"]').isDisabled());
  check(`setup ${theme}: the folder shown is where it goes`, (await page.locator('#folder').textContent()).endsWith('\\Programs\\SKANPro'));
  await page.screenshot({ path: path.join(out, `setup-${theme}.png`) });
  await page.click('.drive[data-letter="D"]');
  check(`setup ${theme}: picking D puts it in D:\\SKANPro`, (await page.locator('#folder').textContent()) === 'D:\\SKANPro' && (await page.locator('.drive[aria-checked="true"]').getAttribute('data-letter')) === 'D');
  await page.click('#pick');
  check(`setup ${theme}: "Change…" asks for a folder`, (await said()).some(m => m.t === 'setup.pick'));
  await page.evaluate(() => window.__setupFolder('F:\\Apps\\SKANPro'));
  check(`setup ${theme}: a folder picked shows, and no drive tile is chosen`, (await page.locator('#folder').textContent()) === 'F:\\Apps\\SKANPro' && (await page.locator('.drive[aria-checked="true"]').count()) === 0);
  await page.click('.drive[data-letter="D"]');
  await page.uncheck('#desktop');
  await page.click('#go');
  const asked = (await said()).find(m => m.t === 'setup.install');
  check(`setup ${theme}: "Install" sends the folder and the shortcut choice`, asked && asked.folder === 'D:\\SKANPro' && asked.desktop === false, asked);
  check(`setup ${theme}: while it works, the button says so and waits`, await page.locator('#go').isDisabled());
  await page.evaluate(() => window.__setupDone({ ok: false, why: 'running', detail: '' }));
  check(`setup ${theme}: a failure is said, and the button comes back`, (await page.locator('#install-failed').textContent()) === STRINGS.vi['setup.failed.running'] && !(await page.locator('#go').isDisabled()));
  await page.screenshot({ path: path.join(out, `setup-${theme}-failed.png`) });
  await page.click('#go');
  await page.evaluate(() => window.__setupDone({ ok: true, folder: 'D:\\SKANPro' }));
  await page.waitForTimeout(800);
  check(`setup ${theme}: done, it offers to open SKANPro`, await page.locator('#open').isVisible() && !(await page.locator('#install').isVisible()));
  await page.screenshot({ path: path.join(out, `setup-${theme}-done.png`) });
  await page.click('#open');
  check(`setup ${theme}: "Open SKANPro" asks for it`, (await said()).some(m => m.t === 'setup.open'));
  check(`setup ${theme}: no errors in the page`, errors.length === 0, errors);
  await close();
}
{
  const { page, close } = await open('setup', setupBoot({ installed: 'D:\\SKANPro' }), { width: 620, height: 520 });
  check('setup: installed already, it says the data stays, and picks that folder', (await page.locator('#again').isVisible()) && (await page.locator('#folder').textContent()) === 'D:\\SKANPro');
  await page.screenshot({ path: path.join(out, 'setup-again.png') });
  await close();
}
{
  const { page, said, errors, close } = await open('setup', setupBoot({ mode: 'uninstall' }), { width: 520, height: 340 });
  check('uninstall: the remover shows, not the installer', (await page.locator('#uninstall').isVisible()) && !(await page.locator('#install').isVisible()));
  check('uninstall: the data stays unless asked', !(await page.locator('#remove-data').isChecked()));
  await page.screenshot({ path: path.join(out, 'uninstall.png') });
  await page.check('#remove-data');
  await page.click('#remove');
  const asked = (await said()).find(m => m.t === 'uninstall.go');
  check('uninstall: "Uninstall" says whether the data goes', asked && asked.remove_data === true, asked);
  check('uninstall: no errors in the page', errors.length === 0, errors);
  await close();
}

// ---------- updates in the settings (D-078) ----------
{
  const { page, said, close } = await open('settings', boot({ page: 'settings' }));
  check('settings: the update row says SKANPro looks by itself', (await page.locator('#update-state').textContent()) === STRINGS.vi['settings.update.idle']);
  await page.click('#update-look');
  check('settings: "Check for updates" asks to look', (await said()).some(m => m.t === 'update.look'));
  await page.evaluate(() => window.__skanproUpdate({ on: true, state: 'fetching', version: '0.4.1', pct: 42, current: '0.4.0' }));
  check('settings: a download in progress shows how far', (await page.locator('#update-state').textContent()).includes('42') && await page.locator('#update-look').isDisabled());
  await page.evaluate(() => window.__skanproUpdate({ on: true, state: 'ready', version: '0.4.1', pct: 100, current: '0.4.0' }));
  check('settings: ready, the button puts it in place', (await page.locator('#update-look').textContent()) === STRINGS.vi['settings.update.apply']);
  await page.locator('#about').scrollIntoViewIfNeeded();
  await page.screenshot({ path: path.join(out, 'settings-update-ready.png') });
  await page.click('#update-look');
  check('settings: ... and asks for it', (await said()).some(m => m.t === 'update.apply'));
  await page.evaluate(() => window.__skanproUpdate({ on: false, state: 'idle', version: '', pct: 0, current: '0.4.0' }));
  check('settings: a copy that does not update itself says so, without a button', (await page.locator('#update-state').textContent()) === STRINGS.vi['settings.update.off'] && !(await page.locator('#update-look').isVisible()));
  await close();
}

// ---------- saved passwords (D-110) ----------
// As app/passwords.rs `passwords_view` sends them: everything but the passwords.
function login(id, host, user, i, more = {}) {
  const site = host.split('.').slice(-2).join('.');
  return { id, origin: `https://${host}`, host, site, user, note: '', length: 10, created: NOW - 86400 * (40 + i), used: i % 2 ? NOW - 3600 : 0, changed: NOW - 86400 * 40, letter: host.replace(/^www\./, '')[0].toUpperCase(), tint: TINTS[i % TINTS.length], icon: ICONS[site] ?? null, ...more };
}
const LOGINS = [
  login(1, 'accounts.google.com', 'an.nguyen@gmail.com', 0),
  login(2, 'github.com', 'an-nguyen', 1),
  login(3, 'www.facebook.com', 'an.nguyen.92', 2),
  login(4, 'shopee.vn', '0912345678', 3),
  login(5, 'id.zalo.me', '', 4),
  login(6, 'vnexpress.net', 'an@example.com', 5, { note: 'Tài khoản đọc báo' }),
];
const SOURCES = [
  { id: 'chrome/Default', browser: 'chrome', name: 'Google Chrome', profile: 'Người 1', passwords: 214, locked: 214, lock: 'app-bound', history: 5012, bookmarks: 7, used: NOW - 86400 * 30 },
  { id: 'edge/Default', browser: 'edge', name: 'Microsoft Edge', profile: 'Hồ sơ 1', passwords: 38, locked: 0, lock: null, history: 1288, bookmarks: 15, used: NOW - 600 },
  { id: 'coccoc/Default', browser: 'coccoc', name: 'Cốc Cốc', profile: '', passwords: 12, locked: 0, lock: null, history: 340, bookmarks: 0, used: NOW - 86400 * 200 },
  { id: 'firefox/abc.default-release', browser: 'firefox', name: 'Mozilla Firefox', profile: 'default-release', passwords: 9, locked: 9, lock: 'primary-password', history: 77, bookmarks: 3, used: NOW - 86400 * 400 },
];
function pw(more = {}) {
  return { state: 'ready', items: LOGINS, never: ['https://bank.example.vn'], unlocked: false, hello: true, passkeys: [{ id: 'a1b2', site: 'google.com', user: 'an.nguyen@gmail.com', display: 'An Nguyễn', removable: true }, { id: 'c3d4', site: 'github.com', user: 'an-nguyen', display: 'an-nguyen', removable: true }], sources: null, looking: false, taking: null, result: null, undo: null, can_import_files: true, follow: { on: false, from: '', looking: false, report: null }, ...more };
}
{
  const { page, said, errors, close } = await open('passwords', boot({ page: 'passwords', passwords: pw() }));
  check('passwords: a row per sign-in', (await page.locator('.pw-row').count()) === 6);
  check('passwords: no password in the page, only dots', !(await page.content()).includes('hunter') && (await page.locator('.pw-row .secret').first().textContent()) === '••••••••••');
  check('passwords: a sign-in without a name says so', (await page.locator('.pw-row').nth(4).locator('.user').textContent()) === STRINGS.vi['pw.no_user']);
  await page.locator('.pw-row').nth(1).hover();
  await page.waitForTimeout(200);
  await page.screenshot({ path: path.join(out, 'passwords-light.png') });

  // Showing a password: Windows asks first (the app), then it is shown.
  await page.locator('.pw-row').nth(1).locator('[data-act=reveal]').click();
  check('passwords: the eye asks the app to show it', (await said()).some(m => m.t === 'passwords.reveal' && m.id === 2));
  await page.evaluate(() => window.__skanproPw({ kind: 'shown', id: 2, pass: 'Gh-9xP!q2' }));
  check('passwords: once allowed, it is shown in its row', (await page.locator('.pw-row').nth(1).locator('.secret').textContent()) === 'Gh-9xP!q2');
  await page.locator('.pw-row').nth(1).locator('[data-act=copy]').click();
  check('passwords: copying is asked of the app (Windows asks first)', (await said()).some(m => m.t === 'passwords.copy' && m.id === 2 && m.what === 'pass'));
  await page.evaluate(() => window.__skanproPw({ kind: 'copied', what: 'pass' }));
  check('passwords: a note says it was copied', (await page.locator('#toast-text').textContent()) === STRINGS.vi['passwords.copied_pass']);
  await page.screenshot({ path: path.join(out, 'passwords-shown.png') });
  await page.locator('.pw-row').nth(1).locator('[data-act=reveal]').click();
  check('passwords: the eye again hides it', (await page.locator('.pw-row').nth(1).locator('.secret').textContent()).startsWith('•'));

  // Search.
  await page.fill('#pw-q', 'git');
  check('passwords: the search box finds by site', (await page.locator('.pw-row').count()) === 1);
  await page.fill('#pw-q', 'đọc báo');
  check('passwords: ... and by note', (await page.locator('.pw-row').count()) === 1);
  await page.fill('#pw-q', 'zzz');
  check('passwords: nothing found says so', await page.locator('#pw-none-found').isVisible());
  await page.fill('#pw-q', '');

  // A sign-in in its sheet: change the name, the password is kept.
  await page.locator('.pw-row').nth(0).click();
  await page.waitForTimeout(450);
  check('passwords: a row opens its sheet', await page.locator('#pw-sheet').isVisible() && (await page.inputValue('#pw-user')) === 'an.nguyen@gmail.com');
  check('passwords: the password stays hidden in it', (await page.inputValue('#pw-pass')) === '' && (await page.getAttribute('#pw-pass', 'type')) === 'password');
  await page.screenshot({ path: path.join(out, 'passwords-sheet.png') });
  await page.fill('#pw-user', 'an.nguyen.work@gmail.com');
  await page.click('#pw-save');
  const saved = (await said()).filter(m => m.t === 'passwords.save').pop();
  check('passwords: saving the sheet sends the name, and no password when none was typed', saved && saved.id === 1 && saved.user === 'an.nguyen.work@gmail.com' && !('pass' in saved), saved);
  await page.evaluate(() => window.__skanproPw({ kind: 'saved' }));
  await page.waitForTimeout(250);
  check('passwords: saved, the sheet goes', !(await page.locator('#pw-sheet').isVisible()));

  // Its eye in the sheet asks to show it there.
  await page.locator('.pw-row').nth(2).click();
  await page.waitForTimeout(400);
  await page.click('#pw-pass-show');
  check('passwords: the sheet\'s eye asks the app', (await said()).filter(m => m.t === 'passwords.reveal').pop()?.id === 3);
  await page.evaluate(() => window.__skanproPw({ kind: 'shown', id: 3, pass: 'fb-Pass-92' }));
  check('passwords: ... and shows it in the field', (await page.inputValue('#pw-pass')) === 'fb-Pass-92' && (await page.getAttribute('#pw-pass', 'type')) === 'text');
  // Delete, then undo.
  await page.click('#pw-delete');
  check('passwords: Delete asks the app to remove it', (await said()).some(m => m.t === 'passwords.remove' && m.id === 3));
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'passwords', passwords: pw({ items: LOGINS.filter(l => l.id !== 3), undo: 'www.facebook.com' }) }));
  check('passwords: gone, a note offers to undo', await page.locator('#toast-undo').isVisible());
  await page.click('#toast-undo');
  check('passwords: Undo asks for it back', (await said()).some(m => m.t === 'passwords.undo'));

  // Adding one by hand.
  await page.click('#pw-add');
  await page.waitForTimeout(400);
  await page.click('#pw-save');
  check('passwords: an empty sheet says what is missing', await page.locator('#pw-sheet-error').isVisible());
  await page.fill('#pw-url', 'tiki.vn');
  await page.fill('#pw-user', 'an');
  await page.fill('#pw-pass', 'tiki-123');
  await page.click('#pw-pass-show');
  check('passwords: a password being typed is shown at once', (await page.getAttribute('#pw-pass', 'type')) === 'text');
  await page.screenshot({ path: path.join(out, 'passwords-add.png') });
  await page.click('#pw-save');
  const added = (await said()).filter(m => m.t === 'passwords.save').pop();
  check('passwords: a new one is sent with its site and password', added && added.url === 'tiki.vn' && added.pass === 'tiki-123' && !('id' in added), added);
  await page.evaluate(() => window.__skanproPw({ kind: 'saved' }));
  await page.waitForTimeout(250);

  // Passkeys and the sites never saved on.
  check('passwords: the passkeys Windows keeps are listed', (await page.locator('#pw-passkeys .row').count()) === 2);
  await page.locator('#pw-passkeys .row').nth(1).locator('button').click();
  await page.waitForTimeout(400);
  check('passwords: deleting a passkey asks first', await page.locator('#pw-passkey-sheet').isVisible() && (await page.locator('#pw-passkey-title').textContent()).includes('github.com'));
  await page.screenshot({ path: path.join(out, 'passwords-passkey.png') });
  await page.click('#pw-passkey-go');
  check('passwords: ... then asks the app', (await said()).some(m => m.t === 'passwords.passkey.remove' && m.id === 'c3d4'));
  await page.locator('#pw-never .row button').click();
  check('passwords: a site can be taken off the never list', (await said()).some(m => m.t === 'passwords.never' && m.origin === 'https://bank.example.vn'));

  // Windows Hello not set up.
  await page.evaluate(() => window.__skanproPw({ kind: 'locked', why: 'no-hello' }));
  check('passwords: without Windows Hello, the page says how to set it up', await page.locator('#pw-notice').isVisible() && (await page.locator('#pw-notice-act').textContent()) === STRINGS.vi['passwords.notice.no-hello.button']);
  await page.evaluate(() => scrollTo(0, 0));
  await page.screenshot({ path: path.join(out, 'passwords-no-hello.png') });
  await page.click('#pw-notice-act');
  check('passwords: ... and opens Windows\' page for it', (await said()).some(m => m.t === 'passwords.hello'));
  await page.click('#pw-export');
  check('passwords: Export asks the app', (await said()).some(m => m.t === 'passwords.export'));
  check('passwords: no errors in the page', errors.length === 0, errors);
  await close();
}
{
  // Bringing them in.
  const { page, said, errors, close } = await open('passwords', boot({ theme: 'dark', page: 'passwords', passwords: pw({ items: [], never: [], passkeys: null }) }));
  check('passwords: empty, one thing to do', await page.locator('#pw-empty').isVisible() && !(await page.locator('#pw-list').isVisible()) && !(await page.locator('#pw-search').isVisible()));
  await page.waitForTimeout(1200);
  await page.screenshot({ path: path.join(out, 'passwords-empty-dark.png') });
  await page.click('#pw-empty-import');
  await page.waitForTimeout(300);
  check('passwords: Import looks for the browsers on this computer', (await said()).some(m => m.t === 'passwords.scan'));
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'dark', page: 'passwords', passwords: pw({ items: [], never: [], passkeys: null, looking: true }) }));
  check('passwords: ... and says it is looking', await page.locator('#pw-looking').isVisible());
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'dark', page: 'passwords', passwords: pw({ items: [], never: [], passkeys: null, sources: SOURCES }) }));
  check('passwords: a row per browser profile', (await page.locator('.pw-source').count()) === 4);
  const chrome = page.locator('.pw-source').nth(0);
  check('passwords: Chrome\'s locked passwords are said to be locked, and cannot be ticked', (await chrome.locator('.lock').isVisible()) && await chrome.locator('input').nth(0).isDisabled());
  await page.locator('#pw-import-sheet details summary').click();
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(out, 'passwords-import-dark.png') });
  check('passwords: a browser\'s bookmarks bar is counted', (await page.locator('.pw-source').nth(1).locator('.hint').first().textContent()).startsWith('15 '));
  check('passwords: one without bookmarks cannot tick them', await page.locator('.pw-source').nth(2).locator('input').nth(1).isDisabled());
  await page.locator('.pw-source').nth(1).locator('input').nth(2).uncheck();
  await page.locator('.pw-source').nth(1).locator('button').click();
  const take = (await said()).filter(m => m.t === 'passwords.take').pop();
  check('passwords: Import takes what is ticked', take && take.id === 'edge/Default' && take.passwords === true && take.bookmarks === true && take.history === false, take);
  // Every start (D-113): off, the browser used last first in the list.
  check('passwords: importing on every start is offered, off', await page.locator('#pw-follow-part').isVisible() && !(await page.locator('#pw-follow').isChecked()));
  check('passwords: ... from the browser used last, first', (await page.inputValue('#pw-follow-from')) === 'edge/Default' && (await page.locator('#pw-follow-from option').count()) === 4);
  await page.locator('#pw-follow').click();
  check('passwords: turning it on asks the app to follow that browser', (await said()).filter(m => m.t === 'passwords.follow').pop()?.id === 'edge/Default');
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'dark', page: 'passwords', passwords: pw({ items: [], never: [], passkeys: null, sources: SOURCES, follow: { on: true, from: 'edge/Default', looking: false, report: { at: NOW - 120, passwords: 3, pinned: 2, visits: 41, removed: 0, locked: 0 } } }) }));
  check('passwords: followed, its row says so', (await page.locator('.pw-source').nth(1).locator('.following').count()) === 1 && (await page.locator('.following').count()) === 1);
  const followHint = await page.locator('#pw-follow-hint').textContent();
  check('passwords: ... and the last look says what came', followHint.includes('Microsoft Edge') && followHint.includes('41') && followHint.includes(STRINGS.vi['passwords.import.n_bookmarks'].replace('{n}', '2')), followHint);
  // (The switch slides on: the picture once it is there.)
  await page.waitForTimeout(400);
  await page.screenshot({ path: path.join(out, 'passwords-follow-dark.png') });
  await page.selectOption('#pw-follow-from', 'chrome/Default');
  check('passwords: another browser chosen is followed instead', (await said()).filter(m => m.t === 'passwords.follow').pop()?.id === 'chrome/Default');
  await page.locator('#pw-follow').click();
  check('passwords: turned off, it follows none', (await said()).filter(m => m.t === 'passwords.follow').pop()?.id === '');
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'dark', page: 'passwords', passwords: pw({ items: [], never: [], passkeys: null, sources: SOURCES, taking: 'edge/Default' }) }));
  check('passwords: while one is being brought in, the others wait', await page.locator('.pw-source').nth(2).locator('button').isDisabled() && (await page.locator('.pw-source').nth(1).locator('button').textContent()) === STRINGS.vi['passwords.import.taking']);
  // A CSV file, read by the page.
  await page.setInputFiles('#pw-csv', { name: 'Chrome Passwords.csv', mimeType: 'text/csv', buffer: Buffer.from('name,url,username,password,note\ngithub.com,https://github.com/login,an,pa55,\n') });
  await page.waitForTimeout(400);
  const csv = (await said()).filter(m => m.t === 'passwords.csv').pop();
  check('passwords: a CSV file goes to the app as text', csv && csv.text.startsWith('name,url,username,password'), csv && csv.text.slice(0, 40));
  await page.evaluate(d => window.__skanproBoot(d), boot({ theme: 'dark', page: 'passwords', passwords: pw({ items: LOGINS.slice(0, 2), never: [], passkeys: null, sources: SOURCES, result: { from: 'edge/Default', merged: { added: 31, same: 4, updated: 2, kept: 1, skipped: 0 }, locked: 0, failed: 0, visits: 1288 } }) }));
  check('passwords: what the import did is said', (await page.locator('#pw-result-text').textContent()).includes('31') && (await page.locator('#pw-result-text').textContent()).includes('1.288'));
  await page.screenshot({ path: path.join(out, 'passwords-imported-dark.png') });
  check('passwords (import): no errors in the page', errors.length === 0, errors);
  await close();
}
{
  const { page, close } = await open('passwords', boot({ page: 'passwords', incognito: true, passwords: { state: 'incognito' } }));
  check('passwords: an incognito window says where to manage them', await page.locator('#pw-notice').isVisible() && (await page.locator('#pw-notice-title').textContent()) === STRINGS.vi['passwords.notice.incognito'] && await page.locator('#pw-add').isDisabled());
  await close();
}
{
  const { page, said, close } = await open('passwords', boot({ page: 'passwords', passwords: pw({ state: 'unreadable', items: [], never: [], passkeys: null }) }));
  check('passwords: a vault this account cannot open is said so, with a way on', await page.locator('#pw-notice').isVisible() && (await page.locator('#pw-notice-act').textContent()) === STRINGS.vi['passwords.notice.unreadable.button']);
  await page.screenshot({ path: path.join(out, 'passwords-unreadable.png') });
  await page.click('#pw-notice-act');
  check('passwords: ... which sets it aside', (await said()).some(m => m.t === 'passwords.fresh'));
  await close();
}
{
  // The settings' part for them.
  const { page, said, close } = await open('settings', boot({ page: 'settings' }));
  await page.locator('#passwords').scrollIntoViewIfNeeded();
  check('settings: the passwords part has its two switches, on', await page.locator('[data-setting="passwords.offer"]').isChecked() && await page.locator('[data-setting="passwords.fill"]').isChecked());
  await page.locator('[data-setting="passwords.fill"]').click();
  check('settings: a switch is sent to the app', (await said()).some(m => m.t === 'settings.set' && m.key === 'passwords.fill' && m.value === false));
  await page.screenshot({ path: path.join(out, 'settings-passwords.png') });
  // Bringing things in from Edge or Chrome (D-113): a part of its own, in
  // the list at the side; SKANPro never asks by itself.
  check('settings: importing has a part of its own, in the list at the side', (await page.locator('a.nav[href="#import"]').count()) === 1 && (await page.locator('#import h2').textContent()) === STRINGS.vi['settings.import']);
  check('settings: ... with the way to the import page', (await page.locator('#import a[href="passwords#import"]').count()) === 1 && (await page.locator('#import .row .name').first().textContent()) === STRINGS.vi['settings.passwords.import']);
  check('settings: ... and importing on every start, off', (await page.locator('#import [data-setting="passwords.follow"]').count()) === 1 && !(await page.locator('[data-setting="passwords.follow"]').isChecked()));
  await page.locator('a.nav[href="#import"]').click();
  await page.waitForTimeout(500);
  await page.locator('#import [data-setting="passwords.follow"]').click();
  check('settings: ... whose switch is sent to the app', (await said()).some(m => m.t === 'settings.set' && m.key === 'passwords.follow' && m.value === true));
  await page.waitForTimeout(400);
  await page.screenshot({ path: path.join(out, 'settings-import.png') });
  await close();
}

// ---------- the feedback corner (D-190) ----------
// As app/feedback.rs `feedback_view` sends it. The pictures' small copies
// are data: addresses (JPEG), as the app makes them.
const FB_THUMB = 'data:image/jpeg;base64,' + fs.readFileSync(BUSY_PICTURE).toString('base64');
const FB_THUMB2 = 'data:image/jpeg;base64,' + fs.readFileSync(PICTURE).toString('base64');
function fb(more = {}) {
  return { pictures: [], shot: null, making: 0, sending: false, system: 'SKANPro 0.4.8 · Windows 11 24H2 (26100.4349) · 143.0.3650.75 · vi', most: { text: 5000, contact: 200, pictures: 4 }, ...more };
}
{
  const { page, said, errors, close } = await open('feedback', boot({ page: 'feedback', feedback: fb({ shot: { thumb: FB_THUMB, site: 'vnexpress.net' } }) }), { width: 1100, height: 820 });
  await page.waitForTimeout(100);
  check('feedback: the caret waits in the box for the words', await page.evaluate(() => document.activeElement.id === 'fb-text'));
  check('feedback: the page tells the app it is drawn (the app gives it the keyboard)', (await said()).some(m => m.t === 'feedback.ready'));
  check('feedback: the page that was in front is on offer, with its site', await page.locator('#fb-offer').isVisible() && (await page.locator('#fb-offer-site').textContent()) === 'vnexpress.net');
  check('feedback: the line about the system is shown, ticked', (await page.locator('#fb-system-line').textContent()).startsWith('SKANPro 0.4.8') && await page.locator('#fb-system').isChecked());
  check('feedback: both rows under the card have their dot', (await page.locator('.fb-more .dot:not([hidden])').count()) === 2);
  // Its logo is the living one of every page of ours (D-151).
  const fbEyes = () => page.evaluate(() => { const m = SkanEyes.all.find(e => e.svg.id === 'fb-eyes'); return m ? m.state() : null; });
  check('feedback: the logo is alive, as on the new tab page', (await fbEyes()) !== null && (await page.locator('#fb-eyes .lid.upper').count()) === 2);
  await page.waitForTimeout(500);
  await page.screenshot({ path: path.join(out, 'feedback-light.png') });

  await page.click('#fb-send');
  check('feedback: with nothing written, Send says so and sends nothing', (await page.locator('#fb-status').textContent()) === STRINGS.vi['feedback.empty'] && !(await said()).some(m => m.t === 'feedback.send'));
  check('feedback: ... and the caret is back in the box', await page.evaluate(() => document.activeElement.id === 'fb-text'));

  await page.click('#fb-offer-take');
  await page.waitForTimeout(250);
  check('feedback: taking the offer asks the app for it', (await said()).some(m => m.t === 'feedback.shot'));
  check('feedback: ... and the caret goes back to the words', await page.evaluate(() => document.activeElement.id === 'fb-text'));
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'feedback', feedback: fb({ pictures: [{ id: 1, thumb: FB_THUMB, w: 1920, h: 1080, kb: 412 }] }) }));
  check('feedback: the picture shows among the pictures, the offer gone', (await page.locator('.fb-pic').count()) === 1 && !(await page.locator('#fb-offer').isVisible()));

  await page.setInputFiles('#fb-file', { name: 'band.png', mimeType: 'image/png', buffer: fs.readFileSync(THEME_PICTURE) });
  await page.waitForFunction(() => window.__said.some(m => m.t === 'feedback.add'));
  const picked = (await said()).find(m => m.t === 'feedback.add');
  check('feedback: a picked file goes to the app, as a data address', picked && picked.data.startsWith('data:image/png;base64,'));
  await page.evaluate(async () => {
    const blob = await (await fetch('/logo.webp')).blob();
    const carried = new DataTransfer();
    carried.items.add(new File([blob], 'pasted.webp', { type: 'image/webp' }));
    document.dispatchEvent(new ClipboardEvent('paste', { clipboardData: carried, bubbles: true, cancelable: true }));
  });
  await page.waitForTimeout(150);
  check('feedback: a pasted picture goes too', (await said()).filter(m => m.t === 'feedback.add').length === 2);
  const zone = await page.evaluate(async () => {
    const blob = await (await fetch('/logo.webp')).blob();
    const carried = new DataTransfer();
    carried.items.add(new File([blob], 'dropped.webp', { type: 'image/webp' }));
    document.body.dispatchEvent(new DragEvent('dragenter', { dataTransfer: carried, bubbles: true, cancelable: true }));
    const shown = !document.getElementById('fb-dropzone').hidden;
    document.body.dispatchEvent(new DragEvent('drop', { dataTransfer: carried, bubbles: true, cancelable: true }));
    return shown + ' ' + !document.getElementById('fb-dropzone').hidden;
  });
  await page.waitForTimeout(150);
  check('feedback: a picture carried over the page shows where to drop it, and goes when dropped', zone === 'true false' && (await said()).filter(m => m.t === 'feedback.add').length === 3, zone);
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'feedback', feedback: fb({ pictures: [{ id: 1, thumb: FB_THUMB, w: 1920, h: 1080, kb: 412 }, { id: 2, thumb: FB_THUMB2, w: 1200, h: 360, kb: 88 }], making: 1 }) }));
  check('feedback: pictures being made ready hold their place', (await page.locator('.fb-pic').count()) === 2 && (await page.locator('.fb-pic-wait').count()) === 1 && await page.locator('#fb-add').isVisible());
  await page.evaluate(d => window.__skanproBoot(d), boot({ page: 'feedback', feedback: fb({ pictures: [1, 2, 3, 4].map(id => ({ id, thumb: id % 2 ? FB_THUMB : FB_THUMB2, w: 1920, h: 1080, kb: 300 })) }) }));
  check('feedback: with four pictures there is no room for more', (await page.locator('.fb-pic').count()) === 4 && !(await page.locator('#fb-add').isVisible()));
  await page.evaluate(() => window.__skanproFeedback({ t: 'refused', why: 'full' }));
  check('feedback: what the app refuses is said in a note', (await page.locator('#fb-toast').textContent()) === STRINGS.vi['feedback.refused.full']);
  await page.locator('.fb-pic').nth(3).hover();
  await page.locator('.fb-pic').nth(3).locator('.fb-pic-x').click();
  await page.waitForTimeout(250);
  check('feedback: the cross on a picture takes it away', (await said()).some(m => m.t === 'feedback.remove' && m.id === 4));

  const words = 'Nút tải video không hiện trên YouTube Shorts.';
  await page.click('#fb-text');
  await page.keyboard.type(words);
  await page.waitForTimeout(400);
  const reads = await page.evaluate(() => (document.querySelector('#fb-eyes .pupil.left').style.transform.match(/translate\(([-\d.]+)px, ?([-\d.]+)px/) || []).slice(1).map(Number));
  check('feedback: the eyes follow the words being written (along the line, below them)', reads.length === 2 && reads[0] > 5 && reads[1] > 0, reads);
  await page.fill('#fb-contact', 'an@example.com');
  await page.click('#fb-text');
  await page.keyboard.press('Control+Enter');
  const sent = (await said()).find(m => m.t === 'feedback.send');
  check('feedback: Ctrl+Enter sends the words, how to answer, and whether the line goes', sent && sent.message === words && sent.contact === 'an@example.com' && sent.system === true, sent);
  check('feedback: the logo is excited while it goes', (await fbEyes()).mood === 'excited', await fbEyes());
  check('feedback: while it goes, the button says so and is not pressed twice', await page.locator('#fb-send').isDisabled() && (await page.locator('#fb-send-text').textContent()) === STRINGS.vi['feedback.sending'] && await page.evaluate(() => document.getElementById('fb-card').classList.contains('sending')));
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(out, 'feedback-sending.png') });
  await page.evaluate(d => { window.__skanproFeedback({ t: 'failed', why: 'offline' }); window.__skanproBoot(d); }, boot({ page: 'feedback', feedback: fb({ pictures: [{ id: 1, thumb: FB_THUMB, w: 1920, h: 1080, kb: 412 }] }) }));
  check('feedback: ... sad when it could not go', (await fbEyes()).mood === 'sad', await fbEyes());
  check('feedback: without a connection it says so, and the words stay', (await page.locator('#fb-status').textContent()) === STRINGS.vi['feedback.failed.offline'] && (await page.inputValue('#fb-text')) === words && !(await page.locator('#fb-send').isDisabled()));
  await page.screenshot({ path: path.join(out, 'feedback-offline.png') });
  await page.click('#fb-send');
  check('feedback: Send tries again', (await said()).filter(m => m.t === 'feedback.send').length === 2);
  await page.evaluate(d => { window.__skanproFeedback({ t: 'sent', queued: false }); window.__skanproBoot(d); }, boot({ page: 'feedback', feedback: fb() }));
  await page.waitForTimeout(700);
  check('feedback: once it has gone, the page thanks, the words gone and the address kept', await page.locator('#fb-done').isVisible() && !(await page.locator('#fb-card').isVisible()) && (await page.locator('#fb-done-text').textContent()) === STRINGS.vi['feedback.done.delivered'] && (await page.inputValue('#fb-text')) === '' && (await page.inputValue('#fb-contact')) === 'an@example.com');
  check('feedback: ... and loves it once it has gone', (await fbEyes()).mood === 'love', await fbEyes());
  await page.screenshot({ path: path.join(out, 'feedback-sent.png') });
  await page.click('#fb-again');
  check('feedback: "Write another" brings the card back, the caret in it', await page.locator('#fb-card').isVisible() && await page.evaluate(() => document.activeElement.id === 'fb-text') && (await page.locator('.fb-pic').count()) === 0);
  await page.locator('.fb-more .dot').nth(1).click();
  await page.waitForTimeout(400);
  check('feedback: the dot says what the system line holds, and what on and off do', await page.locator('#bubble').isVisible() && (await page.locator('#bubble .case').count()) === 2 && (await page.locator('#bubble p').textContent()) === STRINGS.vi['feedback.system.hint']);
  await page.screenshot({ path: path.join(out, 'feedback-dot.png') });
  await page.keyboard.press('Escape');
  await page.locator('#fb-system-line').click();
  check('feedback: a press on the row unticks the line, which is struck through', !(await page.locator('#fb-system').isChecked()) && await page.evaluate(() => document.getElementById('fb-system-line').classList.contains('off')));
  check('feedback: no errors in the page', errors.length === 0, errors);
  await close();
}
{
  const { page, errors, close } = await open('feedback', boot({ page: 'feedback', lang: 'en', theme: 'dark', feedback: fb({ shot: { thumb: FB_THUMB2, site: 'github.com' }, pictures: [{ id: 1, thumb: FB_THUMB, w: 1920, h: 1080, kb: 412 }] }) }), { width: 900, height: 760 });
  check('feedback (en, dark): its title and words are English', (await page.title()) === 'Feedback' && (await page.locator('h1').textContent()) === 'Feedback');
  await page.keyboard.type('The download button is missing on Shorts.');
  await page.waitForTimeout(500);
  await page.screenshot({ path: path.join(out, 'feedback-dark-en.png') });
  check('feedback (en, dark): no errors in the page', errors.length === 0, errors);
  await close();
}
{
  const { page, errors, close } = await open('feedback', boot({ page: 'feedback', feedback: fb() }), { width: 420, height: 760, scale: 2 });
  await page.screenshot({ path: path.join(out, 'feedback-narrow.png') });
  check('feedback (narrow): nothing wider than the window', await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  check('feedback (narrow): no errors in the page', errors.length === 0, errors);
  await close();
}

// ---------- the task manager ----------
{
  const { page, said, errors, close } = await open('tasks', boot({ page: 'tasks' }));
  await page.waitForTimeout(120);
  check('tasks: the page asks to be measured', (await said()).some(m => m.t === 'tasks.ask'));
  const MB = 1048576;
  await page.evaluate(d => window.__skanproTasks(d), {
    measured: true, memory: 612 * MB, cpu: 4.2, asleep: [1, 2],
    rows: [
      { kind: 'page', tabs: ['YouTube', 'GitHub'], memory: 401 * MB, cpu: 3.1 },
      { kind: 'gpu', tabs: [], memory: 132 * MB, cpu: 12.4 },
      { kind: 'browser', tabs: [], memory: 41 * MB, cpu: 0.3 },
      { kind: 'app', tabs: [], memory: 38 * MB, cpu: null },
    ],
  });
  check('tasks: a row for each part', (await page.locator('#tasks tbody tr').count()) === 4);
  check('tasks: the busy one stands out', (await page.locator('#tasks tbody tr.busy').count()) === 1);
  await page.screenshot({ path: path.join(out, 'tasks-light.png') });
  await page.evaluate(() => window.__skanproTasks({ measured: false, memory: 0, cpu: 0, rows: [], asleep: [] }));
  check('tasks: unmeasured, it says so and shows no table', await page.locator('#tasks-none').isVisible() && !(await page.locator('#tasks-box').isVisible()));
  check('tasks: no errors in the page', errors.length === 0, errors);
  await close();
}

await browser.close();
console.log(failures ? `${failures} failed` : 'all passed');
process.exit(failures ? 1 : 0);
