// Runs the mini player's script (assets/scripts/mini.js) in a real browser
// engine (Chromium, through Playwright) the way the browser runs it: through
// the engine's DevTools protocol, as a click in the page would (D-063). And
// the part of the script every page gets that tells the browser when a
// video goes into the mini window or leaves it (assets/scripts/page.js).
//
//   tools/dev/mini-e2e.sh
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const MINI = fs.readFileSync(path.join(root, 'assets/scripts/mini.js'), 'utf8');
// The page script as the browser fills it in (app.rs): the words of its
// buttons, and the key of the switch on videos (D-172, D-173).
const KEY = '00112233445566778899aabbccddeeff';
const LABELS = { open: 'Mini player', back: 'Back to the page', video: 'Download video', video_on: true, youtube: false, auto: 'Pop out when you switch tabs', auto_on: 'On', auto_off: 'Off', accent: '#4cc2ff', key: KEY };
const PAGE = fs.readFileSync(path.join(root, 'assets/scripts/page.js'), 'utf8').replace('/*LABELS*/null', JSON.stringify(LABELS));
const GRAB = fs.readFileSync(path.join(root, 'assets/scripts/grab.js'), 'utf8');
const CLIP = fs.readFileSync(path.join(root, 'tools/ci/www/clip.webm'));
// Pictures of the switch on a video, to look at.
const shots = path.join(root, 'target/mini-e2e');
fs.mkdirSync(shots, { recursive: true });

let failures = 0;
function check(name, ok, detail) {
  if (!ok) failures++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${ok || detail === undefined ? '' : '  ' + JSON.stringify(detail)}`);
}

// A video of the test clip. `play`: started by the page; `muted`; `size`:
// its width on the screen; `more`: other attributes.
function video(id, { play = true, muted = false, size = 320, more = '' } = {}) {
  return `<video id="${id}" src="/clip.webm" loop ${play ? 'autoplay' : 'preload="auto"'} ${muted ? 'muted' : ''} width="${size}" ${more}></video>`;
}

// The engine's sound rule is set aside (`--autoplay-policy`), as YouTube's
// is in the browser (D-058): a video plays with sound with nobody clicking.
const browser = await chromium.launch({ args: ['--autoplay-policy=no-user-gesture-required'] });

/** A page made of `body`, with what the browser puts into every page;
 * `frame`: the body of a page of the same site that `body` may show in a
 * frame (`/frame.html`); `at`: the page's address (nothing goes out to
 * the network: every request is answered here). Waits until its videos
 * are where `ready` says. */
async function open(body, { frame = '', ready = 'true', at = 'http://site.test/', button = true, auto = false } = {}) {
  const context = await browser.newContext();
  const page = await context.newPage();
  // The message channel the web view library defines before any script of
  // ours. What is sent stays in the page until it is read: a binding of
  // Playwright's would answer each message with a script run as a click
  // would run it, and the page would count as clicked.
  // As in WebView2, `window.ipc` calls the engine's own function by its
  // name at each call (wry), so a page can put another one there.
  // The browser's one answer here: whether the person wants the mini
  // player's button (D-100) and whether videos go up by themselves (the
  // switch, D-172), as app.rs gives it, a moment later.
  await context.addInitScript("Object.defineProperty(window, '__said', { value: [] }); if (!window.chrome) window.chrome = {}; window.chrome.webview = { postMessage: function (s) { window.__said.push(s); if (JSON.parse(s).t === 'mini.button') setTimeout(function () { window.__skanproMiniButton && window.__skanproMiniButton(" + button + ", " + auto + "); }, 5); } }; Object.defineProperty(window, 'ipc', { value: Object.freeze({ postMessage: function (s) { window.chrome.webview.postMessage(s); } }) });");
  await context.addInitScript(PAGE);
  await context.route('**/*', route => {
    const address = new URL(route.request().url());
    if (address.pathname === '/clip.webm') return route.fulfill({ contentType: 'video/webm', body: CLIP });
    if (address.pathname === '/frame.html') return route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<!doctype html><body>${frame}` });
    return route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<!doctype html><body>${body}` });
  });
  await page.goto(at);
  const cdp = await context.newCDPSession(page);
  // (Not with Playwright's own waiting: it runs its scripts as a click
  // would, and the page would count as clicked for a few seconds after.)
  for (let waited = 0; ; waited += 100) {
    const now = await cdp.send('Runtime.evaluate', { expression: ready, returnByValue: true });
    if (now.result.value === true) break;
    if (waited > 10000) throw new Error(`the page never got ready: ${ready}`);
    await new Promise(done => setTimeout(done, 100));
  }
  /** The browser's ask, and the page's answer (or why there is none). */
  const ask = async (word, gesture = true) => {
    const answer = await cdp.send('Runtime.evaluate', { expression: `(${MINI}\n)(${JSON.stringify(word)})`, userGesture: gesture, awaitPromise: true, returnByValue: true });
    return answer.exceptionDetails ? `threw: ${answer.exceptionDetails.exception?.description ?? answer.exceptionDetails.text}` : answer.result.value;
  };
  /** A script's value, run with no click behind it. */
  const value = async expression => (await cdp.send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true })).result.value;
  /** The id of the video in the window, in the page or in its frames. */
  const inWindow = () => value("(() => { const docs = [document, ...[...document.querySelectorAll('iframe')].map(f => f.contentDocument).filter(Boolean)]; const v = docs.map(d => d.pictureInPictureElement).find(Boolean); return v ? v.id : ''; })()");
  /** What the page has said to the browser so far. */
  const said = async () => (await value('JSON.stringify(window.__said)') ? JSON.parse(await value('JSON.stringify(window.__said)')).map(text => JSON.parse(text)) : []);
  return { page, ask, value, inWindow, said, close: () => context.close() };
}

// Every video of the page has data to show, and plays where it should.
const playing = ids => `[${ids.map(id => `'${id}'`).join(',')}].every(id => { const v = document.getElementById(id); return v && v.readyState > 2 && !v.paused; })`;
const loaded = ids => `[${ids.map(id => `'${id}'`).join(',')}].every(id => { const v = document.getElementById(id); return v && v.readyState > 2; })`;

// ----- one video -----
{
  const p = await open(video('main'), { ready: playing(['main']) });
  let said = await p.ask('open', false);
  check('without a click behind it the engine refuses the window', said === 'refused: NotAllowedError', said);
  said = await p.ask('open');
  check('asked as a click would ask, the video goes into the window', said === 'opened', said);
  check('... the page\'s video', (await p.inWindow()) === 'main');
  check('... and the page tells the browser', (await p.said()).some(m => m.t === 'mini' && m.on === true), await p.said());
  check('asked again, it says it is there already', (await p.ask('open')) === 'already');
  check('... and so it does for the automatic way', (await p.ask('auto')) === 'already');
  check('asked to close, it comes back into the page', (await p.ask('close')) === 'closed');
  check('... and plays on there', await p.value("!document.getElementById('main').paused && !document.pictureInPictureElement"));
  check('... and the page tells the browser', (await p.said()).some(m => m.t === 'mini' && m.on === false), await p.said());
  check('asked to close again, there is nothing to close', (await p.ask('close')) === 'none');
  check('leaving the tab, a video that plays with sound goes into the window by itself', (await p.ask('auto')) === 'opened');
  check('the page\'s own way out is heard too', await (async () => {
    const before = (await p.said()).length;
    await p.value('document.exitPictureInPicture()');
    await p.page.waitForTimeout(200);
    return (await p.said()).slice(before).some(m => m.t === 'mini' && m.on === false);
  })(), await p.said());
  await p.close();
}

// ----- which video -----
{
  const p = await open(video('big-paused', { play: false, size: 640 }) + video('small-playing', { size: 200 }), { ready: `${loaded(['big-paused'])} && ${playing(['small-playing'])}` });
  check('a video that plays comes before a larger one that stands still', (await p.ask('open')) === 'opened' && (await p.inWindow()) === 'small-playing', await p.inWindow());
  await p.close();
}
{
  const p = await open(video('big-muted', { muted: true, size: 640 }) + video('small-sounding', { size: 200 }), { ready: playing(['big-muted', 'small-sounding']) });
  check('a video that sounds comes before a larger muted one', (await p.ask('open')) === 'opened' && (await p.inWindow()) === 'small-sounding', await p.inWindow());
  await p.close();
}
{
  const p = await open(video('small', { size: 200 }) + video('large', { size: 480 }), { ready: playing(['small', 'large']) });
  check('of two that play with sound, the larger on the screen', (await p.ask('open')) === 'opened' && (await p.inWindow()) === 'large', await p.inWindow());
  await p.close();
}

// ----- what the automatic way leaves alone -----
{
  const p = await open(video('paused', { play: false }), { ready: loaded(['paused']) });
  check('the automatic way leaves a video that stands still', (await p.ask('auto')) === 'none');
  check('... which the person can still put there by hand', (await p.ask('open')) === 'opened' && (await p.inWindow()) === 'paused');
  await p.close();
}
{
  const p = await open(video('muted', { muted: true }), { ready: playing(['muted']) });
  check('the automatic way leaves a muted video', (await p.ask('auto')) === 'none');
  await p.close();
}
{
  // A live picture (a camera, a call) is a stream, not a file.
  const p = await open(`<canvas id="c" width="160" height="90"></canvas><video id="live" autoplay width="320"></video>
    <script>
      const c = document.getElementById('c'), g = c.getContext('2d');
      setInterval(() => { g.fillStyle = '#' + Math.floor(Math.random() * 4095).toString(16).padStart(3, '0'); g.fillRect(0, 0, 160, 90); }, 50);
      document.getElementById('live').srcObject = c.captureStream(15);
    </script>`, { ready: playing(['live']) });
  check('the automatic way leaves a live stream (a call would not want it floated)', (await p.ask('auto')) === 'none');
  check('... which the person can put there by hand', (await p.ask('open')) === 'opened');
  await p.close();
}

// ----- what the page says -----
{
  const p = await open(video('main', { more: 'disablepictureinpicture' }), { ready: playing(['main']) });
  check('a video whose page forbids the window stays in the page', (await p.ask('open')) === 'forbidden' && (await p.inWindow()) === '');
  await p.close();
}
{
  const p = await open('<p>No video here.</p><audio src="/clip.webm" autoplay loop></audio>');
  await p.page.waitForTimeout(500);
  check('a page without a video (sound alone has no picture) has none to give', (await p.ask('open')) === 'none' && (await p.ask('auto')) === 'none');
  await p.close();
}
{
  const p = await open(video('main'), { ready: playing(['main']) });
  await p.value("Object.defineProperty(Document.prototype, 'pictureInPictureEnabled', { get: () => false }), true");
  check('an engine without the window says so', (await p.ask('open')) === 'unsupported');
  await p.close();
}

// ----- a frame of the same site -----
{
  const p = await open('<iframe id="f" src="/frame.html" width="700" height="420"></iframe>', {
    frame: video('framed', { size: 640 }),
    ready: "(() => { const d = document.getElementById('f').contentDocument; const v = d && d.getElementById('framed'); return !!v && v.readyState > 2 && !v.paused; })()",
  });
  check('a video in a frame of the same site goes into the window', (await p.ask('auto')) === 'opened' && (await p.inWindow()) === 'framed', await p.inWindow());
  check('... and comes back', (await p.ask('close')) === 'closed' && (await p.inWindow()) === '');
  await p.close();
}

// ----- the button on the video (D-071) -----
// A video worth it (large, and long or live) gets a button at its right
// edge while the pointer is over it; the press is the person's own, so the
// engine opens its window for it.
{
  const p = await open(video('main', { size: 640 }), { ready: playing(['main']) });
  // The test clip is a few seconds long; a real video is longer.
  await p.value("Object.defineProperty(document.getElementById('main'), 'duration', { get: () => 120 }), true");
  const box = await p.value("(() => { const r = document.getElementById('main').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; })()");
  const [left, top, right, bottom] = box;
  const middle = (top + bottom) / 2;
  // Ours: the holder of the button's shadow root, the last element of the document.
  const ours = (x, y) => p.value(`(() => { const el = document.elementFromPoint(${x}, ${y}); return !!el && el === document.documentElement.lastElementChild && el.style.zIndex === '2147483647'; })()`);
  check('no button before the pointer comes', !(await ours(right - 30, middle)));
  await p.page.mouse.move((left + right) / 2, middle);
  await p.page.waitForTimeout(500);
  check('the pointer over the video brings the button to its right edge', await ours(right - 30, middle));
  await p.page.mouse.click(right - 30, middle);
  await p.page.waitForTimeout(500);
  check('pressing it puts the video into the mini player', (await p.inWindow()) === 'main', await p.inWindow());
  check('... and the page tells the browser', (await p.said()).some(m => m.t === 'mini' && m.on === true));
  check('... and the video keeps playing', await p.value("!document.getElementById('main').paused"));
  await p.page.mouse.click(right - 30, middle);
  await p.page.waitForTimeout(500);
  check('pressing it again brings the video back to the page', (await p.inWindow()) === '', await p.inWindow());
  await p.page.mouse.move((left + right) / 2, bottom + 150);
  await p.page.waitForTimeout(1500);
  check('the button goes a moment after the pointer has left the video', !(await ours(right - 30, middle)));
  check('a press on the button does not reach the page (the video did not pause)', await p.value("!document.getElementById('main').paused"));
  // The download button (D-120), under the mini player's.
  check('the page told the browser once that it plays a video', (await p.said()).filter(m => m.t === 'video' && m.a === 'seen').length === 1, await p.said());
  await p.page.mouse.move((left + right) / 2, middle);
  await p.page.waitForTimeout(500);
  check('the download button comes under the mini player\'s', await ours(right - 30, middle + 44));
  await p.page.mouse.click(right - 30, middle + 44);
  await p.page.waitForTimeout(300);
  check('pressing it asks the browser for the qualities', (await p.said()).filter(m => m.t === 'video' && m.a === 'get').length === 1, await p.said());
  check('... the video plays on and stays in the page', (await p.value("!document.getElementById('main').paused")) && (await p.inWindow()) === '');
  await p.value('window.__skanproVideoButton(false), true');
  await p.page.mouse.move((left + right) / 2, middle + 10);
  await p.page.waitForTimeout(500);
  check('turned off in the settings, it is gone and the mini player\'s stays', !(await ours(right - 30, middle + 44)) && (await ours(right - 30, middle)));
  await p.close();
}
{
  // The person turned the button off (D-100): the page asks, hears no,
  // shows nothing; told yes later (the setting changed), it shows.
  const p = await open(video('main', { size: 640 }), { ready: playing(['main']), button: false });
  await p.value("Object.defineProperty(document.getElementById('main'), 'duration', { get: () => 120 }), true");
  // (The download button, D-120, off: it would take the middle alone.)
  await p.value('window.__skanproVideoButton(false), true');
  const r = await p.value("(() => { const r = document.getElementById('main').getBoundingClientRect(); return [r.left, r.right, (r.top + r.bottom) / 2]; })()");
  const ours = () => p.value(`(() => { const el = document.elementFromPoint(${r[1] - 30}, ${r[2]}); return !!el && el === document.documentElement.lastElementChild && el.style.zIndex === '2147483647'; })()`);
  await p.page.mouse.move((r[0] + r[1]) / 2, r[2]);
  await p.page.waitForTimeout(500);
  check('the page asks once whether the button is wanted', (await p.said()).filter(m => m.t === 'mini.button').length === 1);
  check('... and, told no, shows none', !(await ours()));
  await p.value('window.__skanproMiniButton(true), true');
  await p.page.mouse.move((r[0] + r[1]) / 2 + 5, r[2]);
  await p.page.waitForTimeout(500);
  check('told yes after all, it shows the button', await ours());
  await p.value('window.__skanproMiniButton(false), true');
  await p.page.waitForTimeout(300);
  check('told no again, the button goes at once', !(await ours()));
  await p.close();
}
{
  // The switch above the mini player's button (D-172): whether a video
  // that plays with sound goes up by itself when its tab is left. A press
  // is the person's own; it goes to the browser by the engine's own
  // function, taken before the page's scripts ran, with the key (D-173).
  const p = await open(video('main', { size: 640 }), { ready: playing(['main']), auto: false });
  await p.value("Object.defineProperty(document.getElementById('main'), 'duration', { get: () => 120 }), true");
  const [left, top, right, bottom] = await p.value("(() => { const r = document.getElementById('main').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; })()");
  const middle = (top + bottom) / 2;
  const ours = (x, y) => p.value(`document.elementFromPoint(${x}, ${y}) === document.documentElement.lastElementChild`);
  const flips = async () => (await p.said()).filter(m => m.t === 'mini.auto');
  // The page puts a function of its own in the engine's place, to read
  // what goes through.
  await p.value("window.__sniffed = []; window.chrome.webview.postMessage = (function (real) { return function (s) { window.__sniffed.push(s); real(s); }; })(window.chrome.webview.postMessage), true");
  await p.page.mouse.move((left + right) / 2, middle);
  await p.page.waitForTimeout(500);
  check('the switch comes above the mini player\'s button', (await ours(right - 30, middle - 44)) && (await ours(right - 30, middle)));
  await p.page.mouse.move(right - 30, middle - 44);
  await p.page.waitForTimeout(600);
  await p.page.screenshot({ path: path.join(shots, 'switch-off.png') });
  await p.page.mouse.click(right - 30, middle - 44);
  await p.page.waitForTimeout(600);
  await p.page.screenshot({ path: path.join(shots, 'switch-on.png') });
  let f = await flips();
  check('pressing it tells the browser to turn it on, with the key', f.length === 1 && f[0].on === true && f[0].k === KEY, f);
  check('... and the page\'s function in the engine\'s place never saw it', (await p.value('window.__sniffed.length')) > 0 && !(await p.value('JSON.stringify(window.__sniffed)')).includes(KEY), await p.value('window.__sniffed'));
  check('... the press stayed ours: the video plays on, in the page', (await p.value("!document.getElementById('main').paused")) && (await p.inWindow()) === '');
  check('no script of the page can read the key', !(await p.value("[window.__skanproMiniButton, window.__skanproVideoButton, history.pushState, window.WebSocket, document.documentElement.outerHTML].map(String).join('')")).includes(KEY));
  // The browser keeps the choice and tells every page.
  await p.value('window.__skanproMiniButton(true, true), true');
  await p.page.mouse.click(right - 30, middle - 44);
  await p.page.waitForTimeout(300);
  f = await flips();
  check('pressed again, it turns it off', f.length === 2 && f[1].on === false, f);
  await p.value(`(() => { const el = document.documentElement.lastElementChild; el.click(); el.dispatchEvent(new MouseEvent('click', { bubbles: true, composed: true, clientX: ${right - 30}, clientY: ${middle - 44} })); return true; })()`);
  await p.page.waitForTimeout(200);
  check('a press the page makes up changes nothing', (await flips()).length === 2, await flips());
  await p.value('window.__skanproMiniButton(false, true), true');
  await p.page.mouse.move((left + right) / 2, middle + 5);
  await p.page.waitForTimeout(500);
  // (The download button, D-120, takes the middle then.)
  check('with the button off in the settings, no switch either', !(await ours(right - 30, middle - 44)));
  await p.close();
}
{
  // A short clip gets no mini player button; the download button (D-120)
  // takes the middle alone: a press there downloads, it does not open the
  // mini player.
  const p = await open(video('short', { size: 640 }), { ready: playing(['short']) });
  const r = await p.value("(() => { const r = document.getElementById('short').getBoundingClientRect(); return [r.right, (r.top + r.bottom) / 2]; })()");
  await p.page.mouse.move(r[0] - 200, r[1]);
  await p.page.waitForTimeout(500);
  const at = (x, y) => p.value(`document.elementFromPoint(${x}, ${y}) === document.documentElement.lastElementChild`);
  check('a short video (a clip) gets one button, in the middle', (await at(r[0] - 30, r[1])) && !(await at(r[0] - 30, r[1] + 44)));
  await p.page.mouse.click(r[0] - 30, r[1]);
  await p.page.waitForTimeout(300);
  check('... which is the download button, not the mini player\'s', (await p.inWindow()) === '' && (await p.said()).some(m => m.t === 'video' && m.a === 'get'), await p.said());
  await p.close();
}
{
  // A background loop, silent and without controls, is part of the page.
  const p = await open(video('loop', { size: 640, muted: true }), { ready: playing(['loop']) });
  const r = await p.value("(() => { const r = document.getElementById('loop').getBoundingClientRect(); return [r.right, (r.top + r.bottom) / 2]; })()");
  await p.page.mouse.move(r[0] - 200, r[1]);
  await p.page.waitForTimeout(500);
  check('a silent background loop gets no button', !(await p.value(`document.elementFromPoint(${r[0] - 30}, ${r[1]}) === document.documentElement.lastElementChild`)));
  check('... and is not told of as a video', !(await p.said()).some(m => m.t === 'video'), await p.said());
  await p.close();
}
{
  const p = await open(video('small', { size: 200 }), { ready: playing(['small']) });
  await p.value("Object.defineProperty(document.getElementById('small'), 'duration', { get: () => 120 }), true");
  const r = await p.value("(() => { const r = document.getElementById('small').getBoundingClientRect(); return [r.right, (r.top + r.bottom) / 2]; })()");
  await p.page.mouse.move(r[0] - 50, r[1]);
  await p.page.waitForTimeout(500);
  check('nor does a small one', !(await p.value(`document.elementFromPoint(${r[0] - 30}, ${r[1]}) === document.documentElement.lastElementChild`)));
  await p.close();
}

// On YouTube, where the page script also writes the dislike count: both
// parts keep their own names (a name of one once overwrote the other's,
// and the button never came on the one site it is most wanted on).
{
  const p = await open(
    '<ytd-watch-metadata><dislike-button-view-model><button class="yt-spec-button-shape-next yt-spec-button-shape-next--icon-button">no</button></dislike-button-view-model></ytd-watch-metadata>' + video('main', { size: 640 }),
    { ready: playing(['main']), at: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ' });
  await p.value("Object.defineProperty(document.getElementById('main'), 'duration', { get: () => 212 }), true");
  const [left, top, right, bottom] = await p.value("(() => { const r = document.getElementById('main').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; })()");
  const middle = (top + bottom) / 2;
  await p.page.mouse.move((left + right) / 2, middle);
  await p.page.waitForTimeout(500);
  check('on a YouTube video too, the pointer over it brings the button', await p.value(`(() => { const el = document.elementFromPoint(${right - 30}, ${middle}); return !!el && el === document.documentElement.lastElementChild && el.style.zIndex === '2147483647'; })()`));
  await p.page.mouse.click(right - 30, middle);
  await p.page.waitForTimeout(500);
  check('... and pressing it puts the video into the mini player', (await p.inWindow()) === 'main', await p.inWindow());
  check('no download button on YouTube (the owner\'s choice, D-121)', !(await p.value(`(() => { const el = document.elementFromPoint(${right - 30}, ${middle + 44}); return !!el && el === document.documentElement.lastElementChild; })()`)));
  check('the page asks the browser for the video\'s dislike count', (await p.said()).some(m => m.t === 'dislikes' && m.id === 'dQw4w9WgXcQ'), await p.said());
  await p.value("window.__skanproDislikes('dQw4w9WgXcQ', 1234567), true");
  await p.page.waitForTimeout(100);
  const shown = await p.value("document.querySelector('dislike-button-view-model button').textContent");
  check('... and writes the number it is given beside the dislike button', shown.includes('1.2M'), shown);
  await p.close();
}

// On YouTube the switch sits in the player's own row of buttons, before
// the settings wheel (D-172), as the owner pointed. The row here is made
// like YouTube's: the same names, its look roughly.
{
  const glyph = d => `<svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
  const row = [
    ['ytp-subtitles-button', '<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 13h3M13 13h4M7 10h5M14 10h3"/>'],
    ['ytp-settings-button', '<circle cx="12" cy="12" r="3"/><path d="M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.6 5.6l1.8 1.8M16.6 16.6l1.8 1.8M5.6 18.4l1.8-1.8M16.6 7.4l1.8-1.8"/>'],
    ['ytp-size-button', '<rect x="3" y="7" width="18" height="10" rx="1.5"/>'],
    ['ytp-fullscreen-button', '<path d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>'],
  ].map(([name, d]) => `<button class="ytp-button ${name}" style="all:unset;display:flex;align-items:center;justify-content:center;width:48px;height:48px;cursor:pointer">${glyph(d)}</button>`).join('');
  const player = '<style>body{margin:0;background:#0f0f0f}#movie_player{position:relative;width:854px;height:480px;margin:24px;background:#000;overflow:hidden;border-radius:12px}#movie_player video{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}</style>' +
    '<div id="movie_player">' + video('main', { size: 854 }) +
    '<div class="ytp-chrome-bottom" style="position:absolute;left:12px;right:12px;bottom:0;height:56px;background:linear-gradient(transparent,rgba(0,0,0,.55))"><div class="ytp-chrome-controls" style="height:48px;margin-top:4px">' +
    '<div class="ytp-right-controls" style="float:right;display:flex;height:48px;padding:0 6px;border-radius:24px;background:rgba(0,0,0,.35)">' + row + '</div></div></div></div>';
  const p = await open(player, { ready: playing(['main']), at: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', auto: false });
  await p.value("Object.defineProperty(document.getElementById('main'), 'duration', { get: () => 212 }), true");
  // YouTube's player plays and pauses on a press anywhere in it.
  await p.value("document.getElementById('movie_player').addEventListener('click', () => { const v = document.getElementById('main'); v.paused ? v.play() : v.pause(); }), true");
  const [left, top, right, bottom] = await p.value("(() => { const r = document.getElementById('main').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; })()");
  const middle = (top + bottom) / 2;
  await p.page.mouse.move((left + right) / 2, middle);
  await p.page.waitForTimeout(500);
  const before = "(() => { const el = document.querySelector('.ytp-settings-button').previousElementSibling; return !!el && el.tagName === 'SPAN' && !el.classList.length && el.shadowRoot === null; })()";
  check('on YouTube the switch goes into the player\'s row, before the settings wheel', await p.value(before), await p.value("document.querySelector('.ytp-right-controls').innerHTML.slice(0, 300)"));
  check('... the page asked once', (await p.said()).filter(m => m.t === 'mini.button').length === 1, await p.said());
  check('... and none above the mini player\'s button', !(await p.value(`document.elementFromPoint(${right - 30}, ${middle - 44}) === document.documentElement.lastElementChild`)));
  const knob = await p.value("(() => { const r = document.querySelector('.ytp-settings-button').previousElementSibling.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2, r.height]; })()");
  check('... as tall as YouTube\'s own buttons', knob[2] === 48, knob);
  await p.page.mouse.move(knob[0], knob[1]);
  await p.page.waitForTimeout(600);
  await p.page.screenshot({ path: path.join(shots, 'youtube-switch-off.png') });
  await p.page.mouse.click(knob[0], knob[1]);
  await p.page.waitForTimeout(600);
  await p.page.screenshot({ path: path.join(shots, 'youtube-switch-on.png') });
  const f = (await p.said()).filter(m => m.t === 'mini.auto');
  check('pressing it there turns it on, with the key', f.length === 1 && f[0].on === true && f[0].k === KEY, f);
  check('... and YouTube\'s player did not hear the press (the video plays on)', await p.value("!document.getElementById('main').paused"));
  // YouTube makes its row anew: the switch comes back.
  await p.value("document.querySelector('.ytp-settings-button').previousElementSibling.remove(), true");
  await p.page.mouse.move(knob[0] - 100, knob[1] - 100);
  await p.page.waitForTimeout(300);
  check('taken out by the page, it is back at the next move', await p.value(before));
  await p.value('window.__skanproMiniButton(false, true), true');
  await p.page.waitForTimeout(100);
  check('with the button off in the settings, it leaves the row', await p.value("document.querySelector('.ytp-settings-button').previousElementSibling.classList.contains('ytp-subtitles-button')"));
  await p.close();
}

// The dislike count goes to the button in sight (D-141). YouTube keeps
// pages it has shown in the document, hidden, each with a dislike button: a
// short seen on the way comes first in the document, and the count once went
// there and never showed again.
{
  const hiddenShort = '<ytd-shorts hidden style="display:none"><ytd-reel-video-renderer is-active><dislike-button-view-model><button class="yt-spec-button-shape-next yt-spec-button-shape-next--icon-button">x</button></dislike-button-view-model></ytd-reel-video-renderer></ytd-shorts>';
  // Today's names of YouTube's button parts, and the like button's words
  // beside the dislike button, as the shape to copy.
  const watch = '<ytd-watch-flexy video-id="dQw4w9WgXcQ"><ytd-watch-metadata><segmented-like-dislike-button-view-model><like-button-view-model><button class="ytSpecButtonShapeNextHost"><div class="ytSpecButtonShapeNextButtonTextContent">9K</div></button></like-button-view-model>' +
    '<dislike-button-view-model><button id="dis" class="ytSpecButtonShapeNextHost ytSpecButtonShapeNextIconButton"><svg width="20" height="20"></svg></button></dislike-button-view-model></segmented-like-dislike-button-view-model></ytd-watch-metadata></ytd-watch-flexy>';
  const p = await open(hiddenShort + watch, { ready: 'true', at: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ' });
  await p.value("window.__skanproDislikes('dQw4w9WgXcQ', 4321), true");
  await p.page.waitForTimeout(100);
  const inSight = "Array.from(document.querySelectorAll('[data-skanpro=dislikes]')).filter(e => e.getClientRects().length).map(e => e.textContent).join('|')";
  check('the dislike count goes beside the dislike button in sight, not a hidden short\'s', (await p.value(inSight)) === '4.3K' && (await p.value("document.querySelector('ytd-shorts button').textContent")) === 'x', [await p.value(inSight), await p.value("document.querySelector('ytd-shorts').innerHTML")]);
  check('... in a place shaped like the like button\'s words, with today\'s names', await p.value("(() => { const b = document.getElementById('dis'), el = b.querySelector('[data-skanpro=dislikes]'); return el.className === 'ytSpecButtonShapeNextButtonTextContent' && b.classList.contains('ytSpecButtonShapeNextIconLeading') && !b.classList.contains('ytSpecButtonShapeNextIconButton'); })()"), await p.value("document.getElementById('dis').outerHTML"));
  check('... and tells the browser it is shown', (await p.said()).some(m => m.t === 'dislikes.shown' && m.id === 'dQw4w9WgXcQ'), await p.said());
  // YouTube makes its buttons anew: the count comes back by itself.
  await p.value("document.querySelector('[data-skanpro=dislikes]').remove(), true");
  await p.page.waitForTimeout(1800);
  check('when YouTube takes it away, the count is back within two seconds', (await p.value(inSight)) === '4.3K', await p.value("document.getElementById('dis').outerHTML"));
  // A video of another page in sight is not this video's.
  await p.value("document.querySelector('ytd-watch-flexy').setAttribute('video-id', 'aaaaaaaaaaa'), document.querySelector('[data-skanpro=dislikes]').remove(), true");
  await p.page.waitForTimeout(1800);
  check('... but not beside the button of another video', (await p.value(inSight)) === '', await p.value(inSight));
  // The next video in the same page (YouTube keeps the watch page and its
  // buttons): the count of the video before goes at once, the new one is
  // asked for.
  await p.value("document.querySelector('ytd-watch-flexy').setAttribute('video-id', 'dQw4w9WgXcQ'), true");
  await p.page.waitForTimeout(1800);
  const before = await p.value(inSight);
  await p.value("history.pushState({}, '', '/watch?v=bbbbbbbbbbb'), document.querySelector('ytd-watch-flexy').setAttribute('video-id', 'bbbbbbbbbbb'), dispatchEvent(new Event('yt-navigate-finish')), true");
  check('the next video in the same page: the count of the one before goes at once', before === '4.3K' && (await p.value(inSight)) === '', [before, await p.value(inSight)]);
  check('... and the next one\'s is asked for', (await p.said()).some(m => m.t === 'dislikes' && m.id === 'bbbbbbbbbbb'), await p.said());
  await p.value("window.__skanproDislikes('bbbbbbbbbbb', 77), true");
  check('... and shown when it comes', (await p.value(inSight)) === '77', await p.value(inSight));
  await p.close();
}

// ----- what pages tell the browser about the dock (D-070) -----
{
  const p = await open(`<div style="height:4000px">long</div><input id="chat" style="position:fixed;bottom:12px;left:20px;width:400px">`, { ready: 'true' });
  const dock = async () => (await p.said()).filter(m => m.t === 'dock').map(m => m.a + (m.why ? ':' + m.why : ''));
  for (let i = 0; i < 5; i++) await p.value('window.scrollBy(0, 60), true');
  await p.page.waitForTimeout(200);
  check('reading on (scrolling down) asks for the dock to step aside, once', JSON.stringify(await dock()) === '["hide:scroll"]', await dock());
  for (let i = 0; i < 3; i++) await p.value('window.scrollBy(0, -40), true');
  await p.page.waitForTimeout(200);
  check('scrolling back up asks for it again, once', JSON.stringify(await dock()) === '["hide:scroll","show:scroll"]', await dock());
  await p.page.mouse.click(100, (await p.value('innerHeight')) - 24);
  await p.page.waitForTimeout(200);
  check('a field near the bottom taking the keyboard asks it to step aside', (await dock()).at(-1) === 'hide:field', await dock());
  await p.page.keyboard.type('hello');
  await p.page.waitForTimeout(200);
  check('typing in a field does too, once for the words', (await dock()).filter(w => w === 'hide:type').length === 1, await dock());
  await p.page.mouse.move(300, (await p.value('innerHeight')) - 1);
  await p.page.waitForTimeout(200);
  check('the pointer at the bottom edge asks for a look', (await dock()).at(-1) === 'peek', await dock());
  await p.close();
}

// ----- the video codec YouTube is offered (D-084) -----
// This engine (Playwright's Chromium in a container) decodes nothing in
// hardware: on YouTube, AV1 is hidden and VP9 stays; elsewhere nothing
// changes.
{
  const AV1 = 'video/mp4; codecs="av01.0.08M.08"';
  const VP9 = 'video/webm; codecs="vp09.00.51.08"';
  const probe = `(async () => {
    const info = await navigator.mediaCapabilities.decodingInfo({ type: 'media-source', video: { contentType: '${AV1}', width: 1920, height: 1080, bitrate: 2500000, framerate: 30 } });
    return JSON.stringify({ mse: MediaSource.isTypeSupported('${AV1}'), bare: MediaSource.isTypeSupported('video/webm; codecs="av1"'), play: document.createElement('video').canPlayType('${AV1}'), info: info.supported, hw: info.powerEfficient,
      vp9: MediaSource.isTypeSupported('${VP9}'), vp9play: document.createElement('video').canPlayType('${VP9}'), h264: MediaSource.isTypeSupported('video/mp4; codecs="avc1.640028"') });
  })()`;
  const elsewhere = await open('<p>a page', { at: 'https://site.test/' });
  const there = JSON.parse(await elsewhere.value(probe));
  check('elsewhere AV1 is offered as the engine offers it', there.mse === true && there.play !== '' && there.info === true, there);
  await elsewhere.close();
  for (const at of ['https://www.youtube.com/watch?v=dQw4w9WgXcQ', 'https://m.youtube.com/', 'https://www.youtube-nocookie.com/embed/x']) {
    const yt = await open('<p>a video page', { at });
    await yt.page.waitForTimeout(100);
    const got = JSON.parse(await yt.value(probe));
    check(`on ${new URL(at).hostname} AV1 is not offered where it is not decoded in hardware`, got.mse === false && got.bare === false && got.play === '' && got.info === false && got.hw === false, got);
    check(`... and VP9 and H.264 still are`, got.vp9 === true && got.vp9play !== '' && got.h264 === true, got);
    await yt.close();
  }
  const look = await open('<p>a page', { at: 'https://notyoutube.com/' });
  check('a site whose name only ends like YouTube\'s is left alone', JSON.parse(await look.value(probe)).mse === true);
  await look.close();
}

// ----- what the page script finds of a page's video (D-120) -----
{
  const manifest = '<MPD xmlns=\\"urn:mpeg:dash:schema:mpd:2011\\" type=\\"static\\"><Period></Period></MPD>';
  const body = video('main', { size: 640 }) +
    '<meta property="og:video" content="https://cdn.site.test/og/clip.mp4">' +
    '<script>var player = { hls: "https:\\/\\/cdn.site.test\\/v\\/master.m3u8?token=a\\u0026b=1", mpd: "' + manifest.replace(/</g, '\\u003C') + '" };</script>' +
    '<script>var unrelated = "https://cdn.site.test/app.js";</script>';
  const p = await open(body, { ready: playing(['main']), at: 'https://site.test/watch/42' });
  const found = await p.value(GRAB);
  const urls = Object.fromEntries((found.urls || []).map(u => [u.url, u.how]));
  check('it names the page and its title', found.page === 'https://site.test/watch/42' && typeof found.title === 'string', found);
  check('it finds the video element, its size, length and that it plays', found.videos.length === 1 && found.videos[0].w === 192 && found.videos[0].dur > 3 && found.videos[0].playing && !found.videos[0].eme, found.videos);
  check('... and the file it plays', urls['https://site.test/clip.webm'] === 'video', urls);
  check('it reads what the page says of its video', urls['https://cdn.site.test/og/clip.mp4'] === 'meta', urls);
  check('it finds a playlist written into a script, escapes undone', urls['https://cdn.site.test/v/master.m3u8?token=a&b=1'] === 'script', urls);
  check('... and a whole manifest', found.mpds.length === 1 && found.mpds[0].startsWith('<MPD') && found.mpds[0].includes('type="static"'), found.mpds);
  check('... and nothing else of the scripts', !('https://cdn.site.test/app.js' in urls), urls);
  check('it hands over the engine\'s user agent', /Mozilla/.test(found.ua), found.ua);
  check('it changed nothing in the page', await p.value("!document.getElementById('main').paused && document.querySelectorAll('script').length === 2"));
  await p.close();
}

// ----- the colour at the top of the page, which the top bar takes (D-092) -----
{
  /** What the page said of its top so far, after waiting `ms`. */
  const tops = async (p, ms = 400) => {
    await new Promise(done => setTimeout(done, ms));
    return (await p.said()).filter(m => m.t === 'top').map(m => m.c);
  };
  const header = (style, more = '') => `<style>body{margin:0}</style><header style="height:64px;${style}">${more}</header><main style="height:3000px">text`;
  const cases = [
    ['a header\'s own colour', header('background:#1e6b52'), '#1e6b52'],
    ['a page with no colours: white', '<p>text', '#ffffff'],
    ['a page that asks for a dark canvas', '<style>:root{color-scheme:dark}</style><p>text', '#121212'],
    ['a body colour under a see-through header', '<style>body{background:#fafafa;margin:0}</style><header style="height:64px;background:rgba(0,0,0,.4)"></header>', '#fafafa'],
    ['below a thin accent line at the very top', '<style>body{margin:0;background:#fff}</style><div style="height:4px;background:#e00"></div><header style="height:60px;background:#f6f8fa"></header>', '#f6f8fa'],
    ['a picture at the top gives none', '<style>body{margin:0}</style><img src="/clip.webm" style="display:block;width:100%;height:200px">', ''],
    ['a gradient at the top gives none', header('background:linear-gradient(90deg,#123,#456)'), ''],
    ['two of three points agreeing make the colour', '<style>body{margin:0}</style><div style="display:flex;height:64px"><div style="flex:1;background:#202124"></div><div style="width:20%;background:#ff0"></div><div style="flex:1;background:#202124"></div></div>', '#202124'],
  ];
  for (const [name, body, want] of cases) {
    const p = await open(body);
    const said = await tops(p);
    check(`top colour: ${name}`, said.length >= 1 && said[said.length - 1] === want, said);
    await p.close();
  }
  // Said once, not again while nothing changes.
  const page = '<style>body{margin:0}header{position:sticky;top:0;height:64px;background:#fff}header.down{background:#0f0f0f}html.dark body{background:#111}</style>' +
    '<header id="h"></header><main style="height:5000px">text</main>' +
    '<script>addEventListener("scroll", function () { document.getElementById("h").className = scrollY > 100 ? "down" : ""; });</script>';
  const p = await open(page);
  let said = await tops(p);
  check('top colour: said once at the start', said.length === 1 && said[0] === '#ffffff', said);
  await p.value('window.scrollTo(0, 50)');
  said = await tops(p);
  check('... not again for a scroll that changes nothing', said.length === 1, said);
  await p.value('window.scrollTo(0, 400)');
  said = await tops(p);
  check('... and again when a sticky header changes colour on scrolling', said.length === 2 && said[1] === '#0f0f0f', said);
  await p.value('window.scrollTo(0, 0)');
  said = await tops(p);
  check('... and back', said.length === 3 && said[2] === '#ffffff', said);
  await p.value("document.getElementById('h').remove(); document.documentElement.className = 'dark'");
  said = await tops(p);
  check('... and when the page switches a class on its root (a dark mode switch)', said.length === 4 && said[3] === '#111111', said);
  await p.close();
}

// ----- keys the page has first, then the browser (keys.rs, page_first) -----
// Ctrl+K and Ctrl+E (the address bar), Ctrl+0 (the default size, D-090),
// Ctrl+D (pin the page) and Ctrl+Shift+B (keep the pins out, D-093) are
// said to the browser when the page leaves them alone; a page that uses
// one keeps it.
{
  const keys = async (p, ...presses) => {
    for (const press of presses) await p.page.keyboard.press(press);
    await new Promise(done => setTimeout(done, 200));
    return (await p.said()).filter(m => m.t === 'pagekey').map(m => `${m.code}${m.shift ? '+shift' : ''}`);
  };
  let p = await open('<p>text');
  check('page keys: Ctrl+D and Ctrl+Shift+B are said to the browser', JSON.stringify(await keys(p, 'Control+d', 'Control+Shift+b')) === '["KeyD","KeyB+shift"]', await keys(p));
  check('... and the others of ours, Ctrl+Shift+D, Ctrl+B and Ctrl+Shift+K are not', JSON.stringify(await keys(p, 'Control+Shift+d', 'Control+b', 'Control+Shift+k')) === '["KeyD","KeyB+shift"]', await keys(p));
  await p.close();
  // A web mail's Ctrl+D (delete): the page keeps it.
  p = await open('<p>mail<script>addEventListener("keydown", function (e) { if (e.ctrlKey && e.code === "KeyD") e.preventDefault(); });</script>');
  check('... but not a key the page uses itself', JSON.stringify(await keys(p, 'Control+d', 'Control+k')) === '["KeyK"]', await keys(p));
  await p.close();
}

await browser.close();
console.log(`${failures} failed`);
process.exit(failures ? 1 : 0);
