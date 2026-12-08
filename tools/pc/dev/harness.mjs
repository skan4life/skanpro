// Tries the note taker of the trial script (tools/pc/note-taker.js, which
// try-on-pc.ps1 carries a copy of) against a Chromium on this machine, the
// way that script talks to a page: /json/list, one WebSocket to the page,
// no Runtime.enable. Prints what comes back: the notes, what the engine
// tells of the tab and (with --net) of the network.
//
//   python3 -m http.server 8765 --directory tools/pc/dev/www &
//   node tools/pc/dev/harness.mjs tools/pc/note-taker.js "http://127.0.0.1:8765/consent.html" 4 --net
//   node tools/pc/dev/harness.mjs tools/pc/note-taker.js "http://127.0.0.1:8765/consent.html?hang" 4
//
// consent.html imitates YouTube's question about cookies and a rule that
// presses its button (with ?hang the page never comes back). --touch tells
// a page whose address has "sound" in it that its user touched it, as the
// trial script's part "again" does (tools/ci/www/sound.html is such a page).
// The Chromium: $CHROME, or the one Playwright brought.
import { spawn } from 'node:child_process';
import { readFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const [, , notesFile, url, secondsText, ...flags] = process.argv;
const seconds = Number(secondsText || 6);
const notes = readFileSync(notesFile, 'utf8');
const port = 9555;
const profile = mkdtempSync(join(tmpdir(), 'v5-profile-'));
const chrome = spawn(process.env.CHROME || '/opt/pw-browsers/chromium', ['--headless=new', '--no-sandbox', `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, '--mute-audio', '--autoplay-policy=document-user-activation-required', 'about:blank'], { stdio: 'ignore' });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let page;
for (let i = 0; i < 100 && !page; i++) {
  try {
    const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
    page = list.find((p) => p.type === 'page');
  } catch { await sleep(100); }
}
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r));
let id = 0;
const waiting = new Map();
const kinds = new Map();
const firsts = [];
ws.addEventListener('message', (e) => {
  const text = String(e.data);
  const m = JSON.parse(text);
  if (m.id) { waiting.get(m.id)?.(m); if (firsts.length < 3) firsts.push('reply starts: ' + text.slice(0, 40)); return; }
  kinds.set(m.method, (kinds.get(m.method) || 0) + 1);
  if (!text.startsWith('{"method":"')) console.log('AN EVENT THAT DOES NOT START WITH ITS METHOD:', text.slice(0, 80));
  if (m.method === 'Runtime.bindingCalled') console.log('NOTE', m.params.name, m.params.payload);
  if (flags.includes('--net') && m.method.startsWith('Network.') && !m.method.includes('data')) {
    const p = m.params;
    console.log('NET', m.method, p.requestId, p.timestamp, p.wallTime ?? '', p.request?.method ?? '', p.request?.url ?? p.response?.url ?? '', p.type ?? '', p.response ? `${p.response.status} [${p.response.statusText}] sw=${p.response.fromServiceWorker}` : '', p.errorText ?? '', p.canceled ?? '', p.blockedReason ?? '', p.redirectResponse ? 'redirected ' + p.redirectResponse.status : '');
  }
  if (m.method === 'Page.frameNavigated') {
    console.log('FRAME', m.params.frame.parentId ? 'child' : 'top', m.params.frame.url, m.params.type);
    if (flags.includes('--touch') && !m.params.frame.parentId && m.params.frame.url.includes('sound')) {
      ws.send(JSON.stringify({ id: ++id, method: 'Runtime.evaluate', params: { expression: "'so told'", returnByValue: true, userGesture: true } }));
      console.log('TOUCH sent');
    }
  }
});
const send = (method, params = {}) => new Promise((resolve) => { const mine = ++id; waiting.set(mine, resolve); ws.send(JSON.stringify({ id: mine, method, params })); });
if (!flags.includes('--no-page-enable')) console.log('Page.enable', JSON.stringify(await send('Page.enable')));
console.log('Network.enable', JSON.stringify(await send('Network.enable', { maxPostDataSize: 0 })));
console.log('Runtime.addBinding', JSON.stringify(await send('Runtime.addBinding', { name: 'skanproTrialNote' })));
console.log('addScript', JSON.stringify(await send('Page.addScriptToEvaluateOnNewDocument', { source: notes })));
console.log('evaluate now', JSON.stringify(await send('Runtime.evaluate', { expression: notes, returnByValue: true })).slice(0, 200));
console.log('navigate', JSON.stringify(await send('Page.navigate', { url })));
for (let i = 0; i < seconds; i++) {
  await sleep(1000);
  await send('Runtime.addBinding', { name: 'skanproTrialNote' });
}
console.log('left in the page', JSON.stringify(await send('Runtime.evaluate', { expression: 'JSON.stringify(window.__skanproTrial || "no note taker")', returnByValue: true })).slice(0, 300));
const cookies = await send('Network.getCookies', {});
console.log('cookies', JSON.stringify(cookies.result.cookies.map((c) => [c.name, c.value.slice(0, 3), c.domain, c.httpOnly])));
console.log('kinds', JSON.stringify([...kinds]));
console.log(firsts.join(' | '));
ws.close();
chrome.kill();
await sleep(300);
process.exit(0);
