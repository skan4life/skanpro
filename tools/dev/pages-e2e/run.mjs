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

// The shell's two themes (crates/skanpro-ui/src/theme.rs), as page_data sends them.
const THEMES = {
  light: { dark: false, bg: '#F4F4F6', surface: '#FFFFFF', ink: '#1B1B1F', ink2: '#62626B', ink3: '#9898A1', hairline: 'rgba(27,27,31,0.09)', hover: 'rgba(27,27,31,0.06)', accent: '#0067C0', on_accent: '#FFFFFF' },
  dark: { dark: true, bg: '#232326', surface: '#3B3B40', ink: '#EDEDF0', ink2: '#A2A2AB', ink3: '#70707A', hairline: 'rgba(237,237,240,0.10)', hover: 'rgba(237,237,240,0.08)', accent: '#4CC2FF', on_accent: '#101014' },
};
const TINTS = ['#C2573A', '#3A7CA5', '#4E8D5B', '#8C5BA8', '#B8862B', '#3F8F8A', '#A84F6C', '#5F6CAF'];

function site(host, i, title = '') {
  return { name: host, url: `https://${host}/`, title, letter: host[0].toUpperCase(), tint: TINTS[i % TINTS.length], icon: ICONS[host] ?? null };
}
const SITES = ['vnexpress.net', 'github.com', 'wikipedia.org', 'chatgpt.com', 'tuoitre.vn', 'shopee.vn', 'zingmp3.vn', 'docs.rs'].map((h, i) => site(h, i));

function boot({ lang = 'vi', theme = 'light', sites = SITES, blocked = 1284, reduce = false } = {}) {
  return {
    lang,
    strings: STRINGS[lang],
    version: '0.1.0',
    theme: THEMES[theme],
    settings: { search_engine: 'google', reduce_motion: reduce, language: lang },
    languages: [{ id: 'vi', name: 'Tiếng Việt' }, { id: 'en', name: 'English' }],
    engines: [{ id: 'google', name: 'Google' }, { id: 'bing', name: 'Bing' }],
    features: { shield: true, sleep: true, mini: true },
    sites,
    blocked,
    shield: null,
  };
}

const FILES = { '/newtab': 'newtab.html', '/settings': 'settings.html', '/tasks': 'tasks.html' };
const browser = await chromium.launch();

/** A page of ours, booted with `data`. */
async function open(name, data, { width = 1280, height = 760, scale = 1, motion = 'no-preference' } = {}) {
  const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: scale, reducedMotion: motion });
  await context.addInitScript("Object.defineProperty(window, '__said', { value: [] }); Object.defineProperty(window, 'ipc', { value: Object.freeze({ postMessage: function (s) { window.__said.push(JSON.parse(s)); } }) });");
  await context.route('http://skanpro.localhost/**', route => {
    const address = new URL(route.request().url()).pathname;
    const file = FILES[address] ?? address.slice(1);
    const full = path.join(root, 'assets/pages', file);
    if (!full.startsWith(path.join(root, 'assets/pages')) || !fs.existsSync(full)) return route.fulfill({ status: 404, body: 'Not found' });
    const type = { html: 'text/html; charset=utf-8', css: 'text/css', js: 'text/javascript', webp: 'image/webp' }[file.split('.').pop()];
    return route.fulfill({ contentType: type, body: fs.readFileSync(full) });
  });
  const page = await context.newPage();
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
  check('the search box says what it does', (await page.locator('#search-text').textContent()) === 'Tìm với Google hoặc nhập địa chỉ');
  check('the logo is drawn', await page.evaluate(() => [...document.querySelectorAll('#mascot image')].length === 3));
  await page.mouse.move(640, 400);
  await page.waitForTimeout(150);
  await page.screenshot({ path: path.join(out, 'newtab-light.png') });

  await page.click('#search');
  check('a press on the search box puts the caret in the address bar', (await said()).some(m => m.t === 'page.focus_address'));

  await page.keyboard.press('k');
  check('a key pressed on the page goes to the address bar', (await said()).some(m => m.t === 'page.type' && m.text === 'k'));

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

  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.waitForTimeout(70);
  const blink = await page.evaluate(() => document.querySelector('.pupil.right').style.transform);
  await page.mouse.up();
  const lid = Number((blink.match(/scale\(1,\s*([-\d.]+)\)/) || [])[1]);
  check('a press on the logo makes it blink', lid < 0.6, blink);
  await page.waitForTimeout(600);
  const open_ = Number(((await page.evaluate(() => document.querySelector('.pupil.right').style.transform)).match(/scale\(1,\s*([-\d.]+)\)/) || [])[1]);
  check('and the eyes open again', Math.abs(open_ - 1) < 0.02, open_);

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

{
  const { page, close } = await open('newtab', boot({ sites: [], blocked: 0 }));
  check('a new profile pins nothing', (await page.locator('.site').count()) === 0);
  check('and says where sites will come from', await page.locator('#empty').isVisible());
  check('no word of YouTube anywhere', !(await page.content()).toLowerCase().includes('youtube'));
  await page.screenshot({ path: path.join(out, 'newtab-empty.png') });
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
  check('with less motion asked for, the eyes stay still', (await page.evaluate(() => document.querySelector('.pupil.left').style.transform)) === '');
  await close();
}

{
  const { page, close } = await open('newtab', boot({ lang: 'en' }), { width: 480, height: 760 });
  check('English words in English', (await page.locator('#search-text').textContent()) === 'Search Google or type an address');
  await page.screenshot({ path: path.join(out, 'newtab-narrow-en.png') });
  await close();
}

await browser.close();
console.log(failures ? `${failures} failed` : 'all passed');
process.exit(failures ? 1 : 0);
