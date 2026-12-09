// The saved-passwords script (assets/scripts/keys.js, D-110) in a real
// browser engine (Chromium, through Playwright), as the browser runs it:
// after page.js, in every top-level page. Sign-in pages of several shapes
// (one step, two steps, no form, a framework that keeps its own state, a
// new password and its repeat) are answered here; nothing goes out.
//
//   tools/dev/keys-e2e.sh
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const PAGE = fs.readFileSync(path.join(root, 'assets/scripts/page.js'), 'utf8');
const KEYS = fs.readFileSync(path.join(root, 'assets/scripts/keys.js'), 'utf8');
const out = path.join(root, 'target/keys-e2e');
fs.mkdirSync(out, { recursive: true });

let failures = 0;
function check(name, ok, detail) {
  if (!ok) failures++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${ok || detail === undefined ? '' : '  ' + JSON.stringify(detail)}`);
}

const STYLE = '<style>body{font:15px system-ui;margin:40px} input{display:block;margin:8px 0 14px;padding:8px;width:280px} button{padding:8px 16px}</style>';
const PAGES = {
  '/login': `${STYLE}<h1>Sign in</h1><form action="/home" method="post"><label>Email<input id="u" name="email" type="email" autocomplete="username"></label><label>Password<input id="p" type="password" name="password"></label><button id="go">Sign in</button></form><form><input id="q" name="q" type="search" placeholder="Search"></form>`,
  '/home': `${STYLE}<h1>Welcome</h1><p>Signed in.</p>`,
  '/wrong': `${STYLE}<h1>Wrong password</h1><form action="/home" method="post"><input id="u" name="login" type="text"><input id="p" type="password"><button>Sign in</button></form>`,
  // Two steps: the name, then the password (as Google's own).
  '/step1': `${STYLE}<form action="/step2" method="post"><input id="u" name="identifier" type="email"><button id="next">Next</button></form>`,
  '/step2': `${STYLE}<form action="/home" method="post"><input id="p" type="password" name="Passwd"><button id="go">Next</button></form>`,
  // No form at all; a button the page's script listens to; the inputs'
  // values kept by the page itself, as React does.
  '/app': `${STYLE}<div id="box"><input id="u" placeholder="Phone or email"><input id="p" type="password" placeholder="Password"><div role="button" id="go" tabindex="0">Log in</div></div>
    <script>
      window.state = { u: '', p: '' };
      for (const id of ['u', 'p']) document.getElementById(id).addEventListener('input', e => { window.state[id] = e.target.value; });
      document.getElementById('go').addEventListener('click', () => { if (window.state.p) { history.pushState({}, '', '/app/home'); document.getElementById('box').remove(); } });
    </script>`,
  // A new account: the new password and its repeat; no list here.
  '/signup': `${STYLE}<form action="/home" method="post"><input id="u" name="username"><input id="p1" type="password" autocomplete="new-password"><input id="p2" type="password" autocomplete="new-password"><button id="go">Create</button></form>`,
  // A password field in a frame: the frame is not the page.
  '/framed': `${STYLE}<p>Outer</p><iframe src="/inner" width="400" height="200"></iframe>`,
  '/inner': `${STYLE}<input id="p" type="password">`,
};

const browser = await chromium.launch();

async function open(at, { scale = 1 } = {}) {
  const context = await browser.newContext({ viewport: { width: 900, height: 640 }, deviceScaleFactor: scale });
  await context.addInitScript("Object.defineProperty(window, '__said', { value: [] }); Object.defineProperty(window, 'ipc', { value: Object.freeze({ postMessage: function (s) { window.__said.push(JSON.parse(s)); } }) });");
  await context.addInitScript(PAGE);
  await context.addInitScript(KEYS);
  await context.route('**/*', route => {
    const url = new URL(route.request().url());
    const body = PAGES[url.pathname] ?? PAGES['/home'];
    return route.fulfill({ contentType: 'text/html; charset=utf-8', body: `<!doctype html><html><body>${body}</body></html>` });
  });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', e => errors.push(String(e)));
  await page.goto(at);
  const said = () => page.evaluate(() => window.__said);
  const saidOf = async t => (await said()).filter(m => m.t === t);
  return { page, said, saidOf, errors, close: () => context.close() };
}

// ---------- one step ----------
{
  const { page, said, saidOf, errors, close } = await open('https://login.example/login');
  await page.waitForTimeout(400);
  check('after loading, the page says it asks for a password', (await saidOf('pw.form')).some(m => m.pass === true));
  await page.click('#u');
  const field = (await saidOf('pw.field')).pop();
  const box = await page.locator('#u').boundingBox();
  check('a click in the name field says where it is', field && field.kind === 'user' && Math.abs(field.x - box.x) < 1 && Math.abs(field.y - box.y) < 1 && Math.abs(field.w - box.width) < 1, field);
  check('... and how big CSS pixels are', field && field.dpr === 1, field);
  await page.click('#p');
  await page.waitForTimeout(300);
  check('the password field too, as a password', (await saidOf('pw.field')).pop()?.kind === 'pass');
  const before = (await said()).length;
  await page.click('#q');
  await page.waitForTimeout(350);
  const after = (await said()).slice(before);
  check('a search box is no sign-in field', !after.some(m => m.t === 'pw.field'), after);
  check('leaving the password field puts the list away', after.some(m => m.t === 'pw.away'), after);

  // The browser fills in the account the person picked.
  await page.click('#u');
  const filled = await page.evaluate(() => window.__skanproKeys.fill('https://login.example', 'an@example.com', 's3cret!'));
  check('the browser fills in a picked account', filled === true && (await page.inputValue('#u')) === 'an@example.com' && (await page.inputValue('#p')) === 's3cret!');
  check('... and the list goes', (await said()).slice(-1)[0]?.t === 'pw.away');
  await page.fill('#u', '');
  await page.fill('#p', '');
  const elsewhere = await page.evaluate(() => window.__skanproKeys.fill('https://evil.example', 'x', 'y'));
  check('never into a page of another origin', elsewhere === false && (await page.inputValue('#p')) === '');
  await page.evaluate(() => { try { window.__skanproKeys = { fill: () => 'mine' }; } catch (e) {} try { delete window.__skanproKeys; } catch (e) {} });
  check('a page cannot put its own filler in its place', await page.evaluate(() => typeof window.__skanproKeys.fill === 'function' && window.__skanproKeys.fill('https://evil.example') === false));

  // Typing: the list goes; emptied, it comes back.
  await page.click('#u');
  await page.keyboard.type('b');
  check('typing puts the list away', (await said()).slice(-1)[0]?.t === 'pw.away');
  await page.keyboard.press('Backspace');
  check('an emptied field brings it back', (await said()).slice(-1)[0]?.t === 'pw.field');
  await page.keyboard.press('Escape');
  check('Escape puts it away', (await said()).slice(-1)[0]?.t === 'pw.away');
  await page.keyboard.press('ArrowDown');
  check('the down arrow brings it back', (await said()).slice(-1)[0]?.t === 'pw.field');

  // Scrolling: where the field is now.
  await page.evaluate(() => { document.body.style.height = '3000px'; });
  await page.mouse.wheel(0, 120);
  await page.waitForTimeout(200);
  const moved = (await saidOf('pw.move')).pop();
  check('scrolling says where the field went', moved && moved.y < field.y - 50, moved);

  // Signing in.
  await page.fill('#u', 'an@example.com');
  await page.fill('#p', 'hunter2');
  await page.screenshot({ path: path.join(out, 'login.png') });
  await Promise.all([page.waitForURL('**/home'), page.click('#go')]);
  check('no errors in the page', errors.length === 0, errors);
  await close();
}
{
  // What the form sent, read before the page goes.
  const { page, close } = await open('https://login.example/login');
  await page.fill('#u', 'an@example.com');
  await page.fill('#p', 'hunter2');
  await page.evaluate(() => document.querySelector('form').addEventListener('submit', e => e.preventDefault()));
  await page.press('#p', 'Enter');
  const sent = await page.evaluate(() => window.__said.filter(m => m.t === 'pw.sent'));
  check('a sign-in sent says the name and the password, once', sent.length === 1 && sent[0].user === 'an@example.com' && sent[0].pass === 'hunter2', sent);
  await close();
}

// ---------- after a fill ----------
{
  const { page, said, close } = await open('https://login.example/login');
  await page.click('#u');
  await page.evaluate(() => window.__skanproKeys.fill('https://login.example', 'an@example.com', 's3cret!'));
  // The browser gives the page the keyboard back: the field has it again.
  const before = (await said()).length;
  await page.evaluate(() => { document.activeElement.blur(); document.getElementById('u').focus(); });
  await page.waitForTimeout(300);
  check('the keyboard coming back to the filled field does not put the list up again', !(await said()).slice(before).some(m => m.t === 'pw.field'), (await said()).slice(before));
  await page.click('#u');
  check('... a press on it does', (await said()).slice(-1)[0]?.t === 'pw.field');
  await close();
}

// ---------- the engine's own list of what was typed before ----------
{
  const { page, saidOf, close } = await open('https://login.example/login');
  check('a page with a sign-in form says so once it is read', (await saidOf('pw.here')).length === 1);
  await page.click('#u');
  check('a name field is left as the page made it while SKANPro keeps nothing for the site', (await page.getAttribute('#u', 'autocomplete')) === 'username');
  check('a word from another site changes nothing', (await page.evaluate(() => window.__skanproKeys.known('https://evil.example'))) === false && (await page.getAttribute('#u', 'autocomplete')) === 'username');
  check('told that SKANPro keeps sign-ins here, the name field stops offering what was typed before', (await page.evaluate(() => window.__skanproKeys.known('https://login.example'))) === true && (await page.getAttribute('#u', 'autocomplete')) === 'off');
  check('... the password field and the search box stay as they were', (await page.getAttribute('#p', 'autocomplete')) === null && (await page.getAttribute('#q', 'autocomplete')) === null);
  await page.click('#p');
  await page.click('#u');
  check('... and it is still the name field', (await saidOf('pw.field')).pop()?.kind === 'user');
  await close();
}
{
  // A name field made after the page was told: quieted when pressed.
  const { page, saidOf, close } = await open('https://accounts.example/step1');
  check('a page whose name field has no such mark says nothing at first', (await saidOf('pw.here')).length === 0);
  await page.evaluate(() => window.__skanproKeys.known('https://accounts.example'));
  await page.evaluate(() => { const f = document.querySelector('form'); const i = document.createElement('input'); i.id = 'u2'; i.name = 'identifier'; i.type = 'email'; f.replaceChild(i, document.getElementById('u')); });
  await page.click('#u2');
  check('a name field the page makes later is quieted when pressed, and is the name field', (await page.getAttribute('#u2', 'autocomplete')) === 'off' && (await saidOf('pw.field')).pop()?.kind === 'user');
  await close();
}
{
  const { page, saidOf, close } = await open('https://example.org/home');
  check('a page with no sign-in says nothing', (await saidOf('pw.here')).length === 0);
  await close();
}

// ---------- two steps ----------
{
  const { page, saidOf, close } = await open('https://accounts.example/step1');
  await page.click('#u');
  check('a name asked for alone is a sign-in field', (await saidOf('pw.field')).pop()?.kind === 'user');
  await page.fill('#u', 'an@example.com');
  await page.evaluate(() => document.querySelector('form').addEventListener('submit', e => e.preventDefault()));
  await page.click('#next');
  check('the first step says the name', (await saidOf('pw.user')).pop()?.user === 'an@example.com');
  check('... and nothing of a password', (await saidOf('pw.sent')).length === 0);
  await close();
}

// ---------- no form, a framework's own state ----------
{
  const { page, saidOf, close } = await open('https://app.example/app');
  await page.click('#u');
  check('a field with no form, before a password field, is the name', (await saidOf('pw.field')).pop()?.kind === 'user');
  await page.evaluate(() => window.__skanproKeys.fill('https://app.example', 'an@example.com', 'pa55'));
  check('filling in reaches the page\'s own state', await page.evaluate(() => window.state.u === 'an@example.com' && window.state.p === 'pa55'));
  await page.click('#go');
  const sent = (await saidOf('pw.sent')).pop();
  check('a press on a button with no form sends the sign-in', sent && sent.user === 'an@example.com' && sent.pass === 'pa55', sent);
  await page.waitForTimeout(1700);
  check('the form gone, the page says so', (await saidOf('pw.form')).pop()?.pass === false);
  await close();
}

// ---------- a new account ----------
{
  const { page, saidOf, close } = await open('https://new.example/signup');
  await page.click('#p1');
  check('no list for a new password', (await saidOf('pw.field')).length === 0);
  await page.fill('#u', 'an');
  await page.fill('#p1', 'N3w-pass');
  await page.fill('#p2', 'N3w-pass');
  await page.evaluate(() => document.querySelector('form').addEventListener('submit', e => e.preventDefault()));
  await page.click('#go');
  const sent = (await saidOf('pw.sent')).pop();
  check('the new password is the one sent', sent && sent.user === 'an' && sent.pass === 'N3w-pass', sent);
  await close();
}

// ---------- frames ----------
{
  const { page, close } = await open('https://outer.example/framed');
  const frame = page.frames().find(f => f.url().endsWith('/inner'));
  await frame.click('#p');
  await page.waitForTimeout(100);
  const fromFrame = await frame.evaluate(() => window.__said.filter(m => String(m.t).startsWith('pw.')));
  check('a frame inside a page says nothing', fromFrame.length === 0, fromFrame);
  check('and has no filler', await frame.evaluate(() => window.__skanproKeys === undefined));
  await close();
}

// ---------- zoomed, on a sharper screen ----------
{
  const { page, saidOf, close } = await open('https://login.example/login', { scale: 2 });
  await page.click('#p');
  const field = (await saidOf('pw.field')).pop();
  check('on a 200 % screen the page says so', field && field.dpr === 2, field);
  await close();
}

await browser.close();
console.log(failures ? `${failures} failed` : 'all passed');
process.exit(failures ? 1 : 0);
