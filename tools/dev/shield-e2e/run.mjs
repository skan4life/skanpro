// Runs what Shield puts into pages in a real browser engine (Chromium,
// through Playwright) and checks what it does to three pages: one that has
// a bit of everything the filter syntax can ask for, and two shaped like
// YouTube's player page, with the real filter lists.
//
//   tools/dev/shield-e2e.sh
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const here = path.dirname(fileURLToPath(import.meta.url));
const [tool, pack] = process.argv.slice(2);

let failures = 0;
function check(name, ok, detail) {
  if (!ok) failures++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${ok || detail === undefined ? '' : '  ' + JSON.stringify(detail)}`);
}

/** What the app would work out for a site. */
function shield(args) {
  return JSON.parse(execFileSync(tool, ['--pack', pack, ...args], { maxBuffer: 64 * 1024 * 1024 }).toString());
}

/** A page with Shield's script in it, the way the app sets one up. `until`:
 * how much of the page to wait for, where that is not all of it. */
async function open(browser, url, html, plan, onSeen, until) {
  const context = await browser.newContext();
  const page = await context.newPage();
  const messages = [];
  const errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  await page.exposeBinding('__post', async ({ page }, text) => {
    const message = JSON.parse(text);
    messages.push(message);
    if (message.t === 'shield.seen' && onSeen) {
      const hide = onSeen(message);
      if (hide) await page.evaluate(hide);
    }
  });
  // The message channel the web view library defines before any script of ours.
  await context.addInitScript("Object.defineProperty(window, 'ipc', { value: Object.freeze({ postMessage: function (s) { window.__post(s); } }) });");
  await context.addInitScript(plan.script);
  await context.route('**/*', route => {
    const address = new URL(route.request().url());
    if (address.href === url) return route.fulfill({ contentType: 'text/html; charset=utf-8', body: html });
    if (address.pathname.startsWith('/youtubei/v1/player')) return route.fulfill({ contentType: 'application/json', body: JSON.stringify(playerResponse()) });
    // A script that takes its time: the page is not read past it meanwhile.
    if (address.pathname === '/slow.js') return void setTimeout(() => route.fulfill({ contentType: 'text/javascript', body: '' }).catch(() => {}), Number(address.searchParams.get('ms')));
    return route.fulfill({ status: 404, body: '' });
  });
  await page.goto(url, until ? { waitUntil: until } : undefined);
  return { page, messages, errors, context };
}

function playerResponse() {
  return {
    playabilityStatus: { status: 'OK' },
    videoDetails: { videoId: 'e2e' },
    streamingData: { formats: [1] },
    adPlacements: [{}],
    playerAds: [{}],
    adSlots: [{}],
  };
}

const browser = await chromium.launch({ args: ['--autoplay-policy=no-user-gesture-required'] });

// ----- 1. A page with a bit of everything -----
{
  const url = 'http://shield.test/';
  const filters = path.join(here, 'filters.txt');
  const plan = shield(['--no-lists', '--user', filters, '--url', url]);
  check('the engine has no complaints', plan.problems.length === 0, plan.problems);
  const seen = { c: [], i: [] };
  const { page, messages, errors } = await open(browser, url, fs.readFileSync(path.join(here, 'page.html'), 'utf8'), plan, message => {
    seen.c.push(...message.c);
    seen.i.push(...message.i);
    const args = ['--no-lists', '--user', filters, '--url', url];
    if (message.c.length) args.push('--classes', message.c.join(','));
    if (message.i.length) args.push('--ids', message.i.join(','));
    return shield(args).hide;
  });
  await page.waitForTimeout(900);
  const state = await page.evaluate(() => {
    const shown = id => { const el = document.getElementById(id); return el ? getComputedStyle(el).display !== 'none' : null; };
    const ids = ['s1', 'p1', 'p2', 'p3', 'u1', 'u2', 'g1', 'taboola-below', 'e1', 'late', 'c1i', 'c2i', 'o1', 'z1', 'z2', 'l1', 'l2', 'r1'];
    const out = {};
    ids.forEach(id => { out[id] = shown(id); });
    out.width = getComputedStyle(document.getElementById('w1')).width;
    out.tracked = document.getElementById('a1').hasAttribute('data-track');
    out.adsEnabled = window.adsEnabled;
    out.atStart = window.atStart;
    let frame;
    try { frame = document.getElementById('blank').contentWindow.adsEnabled; } catch (e) { frame = String(e); }
    out.inEmptyFrame = frame;
    out.leaked = ['proxyApplyFn', 'setConstant', 'safeSelf', 'cfg', 'scriptlets'].filter(name => name in window);
    return out;
  });
  check('a rule for the site hides its element', state.s1 === false, state);
  check('a style rule restyles', state.width === '10px', state.width);
  check('has-text hides the matching element only', state.p1 === false && state.p2 === true, state);
  check('... and one that is added later', state.p3 === false, state);
  check('a pattern and upward(1) hide the parent', state.u1 === false && state.u2 === true, state);
  check('a selector that goes on after a step (b:has-text(t) + i)', state.c1i === false && state.c2i === true, state);
  check('upward(.outer) finds the ancestor', state.o1 === false, state);
  check('matches-css', state.z1 === false && state.z2 === true, state);
  check('min-text-length', state.l1 === false && state.l2 === true, state);
  check('remove-attr takes the attribute off', state.tracked === false, state);
  check('remove() takes the element out', state.r1 === null, state);
  check('general rules: the page reports its classes and ids', seen.c.includes('ad-banner') && seen.i.includes('taboola-below'), seen);
  check('general rules hide by class and by id', state.g1 === false && state['taboola-below'] === false, state);
  check('... also an element added later', state.late === false, state);
  check('... but not what the site was excepted for', state.e1 === true, state);
  check('the scriptlet ran before the page\'s first script', state.atStart === false && state.adsEnabled === false, state);
  check('... and in an empty frame of the page', state.inEmptyFrame === false, state.inEmptyFrame);
  check('nothing of ours is visible to the page', state.leaked.length === 0, state.leaked);
  check('no errors in the page', errors.length === 0, errors);
  check('no error reports from our script', !messages.some(m => m.t === 'shield.error'), messages.filter(m => m.t === 'shield.error'));

  // The app also sends the script after a document, when it cannot tell
  // whether the document started with it. Where it did, the second one
  // must do nothing.
  const once = { sheets: await page.evaluate(() => document.adoptedStyleSheets.length), told: messages.length };
  await page.evaluate(plan.script);
  await page.waitForTimeout(300);
  const twice = { sheets: await page.evaluate(() => document.adoptedStyleSheets.length), told: messages.length };
  check('the script sent a second time into a document does nothing', twice.sheets === once.sheets && twice.told === once.told, { once, twice });

  // Where the document did start without it, the script does its work
  // when it comes: it hides, and what the scriptlets set is what the page
  // reads from then on.
  const late = await open(browser, url, fs.readFileSync(path.join(here, 'page.html'), 'utf8'), { script: '' }, null);
  await late.page.evaluate(plan.script);
  await late.page.waitForTimeout(300);
  const caught = await late.page.evaluate(() => ({ s1: getComputedStyle(document.getElementById('s1')).display, atStart: window.atStart, ads: window.adsEnabled }));
  check('the script sent after a document that started without it still does its work', caught.s1 === 'none' && caught.atStart === true && caught.ads === false, caught);
  const sheets = await late.page.evaluate(() => document.adoptedStyleSheets.length);
  await late.page.evaluate(plan.script);
  await late.page.waitForTimeout(200);
  const again = await late.page.evaluate(() => document.adoptedStyleSheets.length);
  check('... once', sheets > 0 && again === sheets, { sheets, again });

  // The same script in a page of another site does nothing at all.
  const other = await open(browser, 'http://other.test/', fs.readFileSync(path.join(here, 'page.html'), 'utf8'), plan, null);
  await other.page.waitForTimeout(300);
  const untouched = await other.page.evaluate(() => ({ s1: getComputedStyle(document.getElementById('s1')).display, ads: window.adsEnabled }));
  check('on another site the script does nothing', untouched.s1 !== 'none' && untouched.ads === true && other.messages.length === 0, { untouched, messages: other.messages });
}

// ----- 2. A page shaped like YouTube's, with the real lists -----
{
  const url = 'https://www.youtube.com/watch?v=e2e';
  const plan = shield(['--url', url]);
  check('the real lists build without complaints', plan.problems.length === 0 && plan.missing.length === 0, { problems: plan.problems, missing: plan.missing });
  console.log(`      lists built in ${plan.build_ms.toFixed(0)} ms, the script for the site in ${plan.page_ms.toFixed(2)} ms, ${plan.script.length} bytes`);
  // The engine wraps every scriptlet in a `catch` that says nothing. Here
  // they say something, so that a scriptlet that cannot run is noticed.
  const calls = plan.script.split('} catch ( e ) { }').length - 1;
  plan.script = plan.script.split('} catch ( e ) { }').join('} catch ( e ) { window.__scriptletErrors = (window.__scriptletErrors || []).concat(String(e)); }');
  const { page, messages, errors } = await open(browser, url, fs.readFileSync(path.join(here, 'youtube.html'), 'utf8'), plan, null);
  await page.waitForTimeout(400);
  const thrown = await page.evaluate(() => window.__scriptletErrors || []);
  check(`all ${calls} scriptlets of the site run`, calls > 10 && thrown.length === 0, thrown);
  const pruned = await page.evaluate(async () => {
    const has = o => ({ adPlacements: 'adPlacements' in o, playerAds: 'playerAds' in o, adSlots: 'adSlots' in o, video: !!(o.streamingData && o.videoDetails) });
    const out = {};
    const answer = await fetch('/youtubei/v1/player?prettyPrint=false', { method: 'POST', body: '{}' });
    out.fetch = has(JSON.parse(await answer.text()));
    out.xhr = await new Promise((done, fail) => {
      const x = new XMLHttpRequest();
      x.open('POST', '/youtubei/v1/player?key=1');
      x.onload = () => done(has(JSON.parse(x.responseText)));
      x.onerror = fail;
      x.send('{}');
    });
    return out;
  });
  const clean = o => o.video && !o.adPlacements && !o.adSlots;
  // These two say what uBlock Origin's YouTube rules do today. Should they
  // fail after a change to the lists and not to our code, read the rules
  // again (RESEARCH.md 4) before touching anything.
  check('advertising is cut out of fetch answers', clean(pruned.fetch), pruned.fetch);
  check('... and out of XMLHttpRequest answers', clean(pruned.xhr), pruned.xhr);

  // An advertisement starts anyway: the watch steps in.
  await page.evaluate(() => {
    const video = document.getElementById('v');
    video.muted = false;
    video.play().catch(() => {});
    document.getElementById('movie_player').classList.add('ad-showing');
  });
  await page.waitForTimeout(900);
  const during = await page.evaluate(() => {
    const video = document.getElementById('v');
    return { muted: video.muted, at: video.currentTime, length: video.duration, ended: video.ended, skipped: window.skipped };
  });
  check('an advertisement that starts is muted', during.muted === true, during);
  check('... wound to its end', during.ended || during.at >= during.length - 0.3, during);
  check('... its skip button pressed', during.skipped > 0, during);
  check('... and reported, once', messages.filter(m => m.t === 'shield.slip').length === 1, messages);
  await page.evaluate(() => document.getElementById('movie_player').classList.remove('ad-showing'));
  await page.waitForTimeout(500);
  check('the sound comes back with the video', await page.evaluate(() => document.getElementById('v').muted) === false);
  check('no errors in the page', errors.length === 0 && (await page.evaluate(() => window.pageErrors)).length === 0, errors);
}

// ----- 3. The wait YouTube orders, on a page that arrives in pieces -----
// Where its advertisements are not shown, YouTube tells the player to hold
// the video back for some seconds. uBlock Origin's rule against that has the
// video loaded again when it notices the order, but the rule's code rides on
// a script near the end of YouTube's page and the player starts from the
// head: on a fast connection the order has come before the rule listens,
// and the video stands for the whole time (RESEARCH.md 4). Shield's watch
// listens from the start of the page and says the order once more when the
// rule is there.
{
  const plan = shield(['--url', 'https://www.youtube.com/watch?v=e2e']);
  const html = fs.readFileSync(path.join(here, 'youtube-wait.html'), 'utf8');
  // `rule`: how long the page takes to reach the script the rule rides on.
  const visit = async (times, stay) => {
    const url = 'https://www.youtube.com/watch?v=e2e&' + new URLSearchParams(times);
    const { page, messages, errors, context } = await open(browser, url, html.replace('RULE_MS', times.rule), plan, null, 'commit');
    await page.waitForTimeout(stay || times.rule + 1500);
    const seen = await page.evaluate(() => ({
      loads: window.loads,
      // Only the rule stands between Promise.prototype.then and its callers.
      rule: !/^function \w/.test(Function.prototype.toString.call(Promise.prototype.then)),
      errors: window.pageErrors,
    }));
    seen.toast = await page.evaluate(() => window.toastSeen());
    seen.quiet = messages.filter(m => m.t === 'shield.quiet').length;
    if (times.click) {
      // A click somewhere on the page, then a toast the person asked for.
      await page.mouse.click(5, 5);
      await page.waitForTimeout(300);
      seen.afterClick = await page.evaluate(() => window.toastSeen());
      await page.evaluate(() => window.toast('Saved to Watch later'));
      await page.waitForTimeout(100);
      seen.asked = await page.evaluate(() => window.toastSeen());
    }
    seen.errors = seen.errors.concat(errors);
    seen.held = messages.filter(m => m.t === 'shield.slip' && m.what === 'youtube-wait').length;
    await context.close();
    return seen;
  };
  const late = await visit({ sign: 100, rule: 600 });
  // Should this one fail after a change to the lists and not to our code,
  // the rule has changed: read it again (RESEARCH.md 4) before touching
  // anything, the checks below say nothing without it.
  check('uBlock\'s rule against the ordered wait is in the page', late.rule, late);
  check('an order to wait that came before the rule: the video is loaded again, once', late.loads.length === 1, late.loads);
  const early = await visit({ sign: 600, rule: 100 });
  check('an order that came after the rule: the video is loaded again once, by the rule alone', early.rule && early.loads.length === 1, early.loads);
  const none = await visit({ rule: 300 });
  check('no order: a video that waits for its data is left alone', none.rule && none.loads.length === 0, none.loads);
  // The rule goes by what the player holds at the sign. A sign that found
  // the video not held back would not have moved it, had it been there.
  const idle = await visit({ sign: 100, waits: 300, rule: 600 });
  check('a sign before the rule that found the video not held back: a wait that begins later is left alone', idle.rule && idle.loads.length === 0, idle.loads);
  const begun = await visit({ sign: 100, begun: 300, rule: 600 });
  check('an order before the rule, but the video has begun by then: it is left alone', begun.rule && begun.loads.length === 0, begun.loads);
  const left = await visit({ sign: 100, leave: 300, rule: 600 });
  check('an order before the rule for a video the page has left: the next one is left alone', left.rule && left.loads.length === 0, left.loads);
  // Should the order stand all the same (the rule has changed, or never
  // comes), the app is told: it notes it and looks for newer lists.
  check('an order that was undone is not reported', late.held === 0 && early.held === 0, { late: late.held, early: early.held });
  const stuck = await visit({ sign: 100, rule: 60000 }, 6000);
  check('a video that is still held back seconds after the order is reported, once', !stuck.rule && stuck.loads.length === 0 && stuck.held === 1, { rule: stuck.rule, loads: stuck.loads, held: stuck.held });
  const slow = await visit({ rule: 60000 }, 6000);
  check('a video that waits that long without an order is not', slow.held === 0, slow.held);
  // With the order YouTube puts up "Experiencing interruptions?". It is
  // kept out of sight for as long as it stands, and the app told once; a
  // toast the person asks for shows as always.
  const notice = 'hidden Experiencing interruptions?';
  check('YouTube\'s notice of interruptions is kept out of sight', late.toast === notice && early.toast === notice && late.quiet === 1, { late: [late.toast, late.quiet], early: early.toast });
  const clicked = await visit({ sign: 100, rule: 300, click: 1 });
  check('... also after a click on the page', clicked.toast === notice && clicked.afterClick === notice, clicked);
  check('... while a toast the person asks for shows', clicked.asked === 'visible Saved to Watch later', clicked.asked);
  const legacy = await visit({ sign: 100, rule: 300, legacy: 1 });
  check('... also in the older kind of toast', legacy.toast === notice, legacy.toast);
  const later = await visit({ sign: 100, toast: 16000, rule: 300 }, 17000);
  check('... also when it comes long after the order (16 s)', later.toast === notice && later.quiet === 1, later.toast);
  const german = await visit({ sign: 100, toast: 2500, rule: 300, text: 'Unterbrechungen?' }, 3500);
  check('... in a language we do not know, by when it comes', german.toast === 'hidden Unterbrechungen?', german.toast);
  const vietnamese = await visit({ notice: 800, rule: 300, text: 'Bạn đang gặp sự cố gây gián đoạn?' });
  check('... and in Vietnamese by its words, even with no order seen', vietnamese.toast === 'hidden Bạn đang gặp sự cố gây gián đoạn?', vietnamese.toast);
  const other = await visit({ notice: 800, rule: 300, text: 'Saved to Watch later' });
  check('another toast with no order is left alone', other.toast === 'visible Saved to Watch later' && other.quiet === 0, other.toast);
  const all = [late, early, none, idle, begun, left, stuck, slow, clicked, legacy, later, german, vietnamese, other].flatMap(seen => seen.errors);
  check('no errors in these pages', all.length === 0, all);
}

await browser.close();
console.log(`${failures} failed`);
process.exit(failures ? 1 : 0);
