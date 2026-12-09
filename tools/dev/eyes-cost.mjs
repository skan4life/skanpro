// What the logo's eyes cost on the new tab page (D-150, D-151), measured
// in Chromium through Playwright: frames drawn and script time while
// nothing happens (blinks come at random, so the span is long), while the
// pointer moves and while a face plays; the page's script memory and its
// count of DOM nodes. Give it an older pages folder to compare.
//
//   node tools/dev/eyes-cost.mjs [pages folder]     (default assets/pages)
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const pages = path.resolve(process.argv[2] || path.join(root, 'assets/pages'));
const strings = JSON.parse(fs.readFileSync(path.join(root, 'assets/locales/vi.json'), 'utf8'));

const browser = await chromium.launch();
const context = await browser.newContext({ viewport: { width: 1280, height: 760 } });
await context.addInitScript(() => {
  Object.defineProperty(window, 'ipc', { value: { postMessage() {} } });
  // Every frame the page asks for is counted.
  const raf = window.requestAnimationFrame.bind(window);
  window.__frames = 0;
  window.requestAnimationFrame = cb => raf(t => { window.__frames++; cb(t); });
});
await context.route('http://skanpro.localhost/**', route => {
  const name = new URL(route.request().url()).pathname.slice(1) || 'newtab';
  const file = path.join(pages, name.includes('.') ? name : name + '.html');
  if (!fs.existsSync(file)) return route.fulfill({ status: 404, body: '' });
  const type = { html: 'text/html; charset=utf-8', css: 'text/css', js: 'text/javascript', webp: 'image/webp' }[file.split('.').pop()];
  return route.fulfill({ contentType: type, body: fs.readFileSync(file) });
});
const page = await context.newPage();
const cdp = await context.newCDPSession(page);
await cdp.send('Performance.enable');
const metrics = async () => Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map(m => [m.name, m.value]));
await page.goto('http://skanpro.localhost/newtab');
await page.evaluate(s => window.__skanproBoot({
  lang: 'vi', strings: s, version: '0', incognito: false, blocked: 0, sites: [], wallpaper: null,
  theme: { dark: false, bg: '#F4F4F6', surface: '#FFFFFF', ink: '#1B1B1F', ink2: '#62626B', ink3: '#9898A1', hairline: '#ddd', hover: '#eee', accent: '#0067C0', danger: '#D93025', on_accent: '#fff' },
  settings: { search_engine: 'google', eyes_lively: true, eyes_feelings: true, newtab_shortcuts: true, reduce_motion: false },
  engines: [{ id: 'google', name: 'Google' }],
}), strings);
await page.waitForTimeout(1500);

async function span(name, ms, during) {
  const before = await metrics();
  await page.evaluate(() => { window.__frames = 0; });
  const t0 = Date.now();
  if (during) await during();
  const left = ms - (Date.now() - t0);
  if (left > 0) await page.waitForTimeout(left);
  const after = await metrics();
  const frames = await page.evaluate(() => window.__frames);
  const secs = ms / 1000;
  console.log(`${name.padEnd(34)} ${String((frames / secs).toFixed(1)).padStart(6)} frames/s   script ${((after.ScriptDuration - before.ScriptDuration) * 1000 / secs).toFixed(2).padStart(6)} ms/s   all work ${((after.TaskDuration - before.TaskDuration) * 1000 / secs).toFixed(2).padStart(6)} ms/s`);
}
await span('still, nothing happens (12 s)', 12000);
await span('pointer moving over the page (3 s)', 3000, async () => {
  for (let i = 0; i < 150; i++) { await page.mouse.move(300 + (i % 50) * 14, 200 + (i % 7) * 30); await page.waitForTimeout(16); }
});
await page.waitForTimeout(1500);
const hasFaces = await page.evaluate(() => !!(window.SkanEyes && SkanEyes.all[0]));
if (hasFaces) {
  await span('a face playing: crying (3 s)', 3000, () => page.evaluate(() => SkanEyes.all[0].feel('cry', 4400)));
  await page.waitForTimeout(3000);
  await span('after the face (6 s)', 6000);
}
const m = await metrics();
console.log(`script memory in use ${(m.JSHeapUsedSize / 1048576).toFixed(2)} MB, DOM nodes ${m.Nodes}`);
await browser.close();
