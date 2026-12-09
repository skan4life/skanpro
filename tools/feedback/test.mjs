// Tests of the feedback relay (worker.js), with Node's own fetch types and
// stand-ins for KV, the rate limiter and GitHub.
//
//     node tools/feedback/test.mjs
//
// The same form SKANPro sends (crates/skanpro/src/feedback.rs writes
// tools/feedback/sample.form in its tests) is fed in, so both sides agree.
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import worker, { LIMITS, readForm, issueOf, flush } from './worker.js';

const here = fileURLToPath(new URL('.', import.meta.url));

// ----- stand-ins -----

function kv() {
  const items = new Map();
  const toStored = (value) => (typeof value === 'string' ? value : new Uint8Array(value instanceof ArrayBuffer ? value : value.buffer).slice());
  return {
    items,
    async get(key, type) {
      const item = items.get(key);
      if (!item) return null;
      if (type === 'arrayBuffer') return item.value.buffer;
      return typeof item.value === 'string' ? item.value : new TextDecoder().decode(item.value);
    },
    async getWithMetadata(key, type) {
      const item = items.get(key);
      if (!item) return { value: null, metadata: null };
      return { value: type === 'arrayBuffer' ? item.value.buffer : item.value, metadata: item.metadata };
    },
    async put(key, value, options = {}) {
      items.set(key, { value: toStored(value), metadata: options.metadata || null });
    },
    async delete(key) {
      items.delete(key);
    },
    async list({ prefix }) {
      return { keys: [...items.keys()].filter((k) => k.startsWith(prefix)).map((name) => ({ name, metadata: items.get(name).metadata })) };
    },
  };
}

// GitHub, as far as the relay uses it. `owner`: whose token is good.
function fakeGitHub({ owner = 'skan4life', down = false, badToken = false } = {}) {
  const calls = [];
  const files = new Set();
  const fetch = async (url, init = {}) => {
    const u = new URL(url);
    const call = { method: init.method || 'GET', path: u.pathname, body: init.body ? JSON.parse(init.body) : null, auth: init.headers.authorization };
    calls.push(call);
    const reply = (status, data) => new Response(JSON.stringify(data), { status, headers: { 'content-type': 'application/json' } });
    if (down) return reply(503, { message: 'down' });
    if (badToken || call.auth !== 'Bearer github_pat_GOOD_TOKEN_123456789012345') return reply(401, { message: 'Bad credentials' });
    if (call.path === '/user') return reply(200, { login: owner });
    if (call.path === '/repos/skan4life/skanpro-feedback' && call.method === 'GET') return reply(200, { private: true });
    if (call.path === '/repos/skan4life/skanpro-feedback/labels') return reply(201, {});
    if (call.path.startsWith('/repos/skan4life/skanpro-feedback/contents/') && call.method === 'PUT') {
      if (!/^[A-Za-z0-9+/]*={0,2}$/.test(call.body.content)) return reply(422, { message: 'content is not valid Base64' });
      if (files.has(call.path)) return reply(422, { message: 'Invalid request.\n\n"sha" wasn\'t supplied.' });
      files.add(call.path);
      return reply(201, { content: {} });
    }
    if (call.path === '/repos/skan4life/skanpro-feedback/issues' && call.method === 'POST') return reply(201, { number: calls.length });
    return reply(404, { message: 'Not Found' });
  };
  return { calls, fetch, files };
}

function limiter(limit) {
  const seen = new Map();
  return {
    async limit({ key }) {
      seen.set(key, (seen.get(key) || 0) + 1);
      return { success: seen.get(key) <= limit };
    },
  };
}

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
const JPEG = '/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAP' + 'A'.repeat(30);

function form(meta, images = []) {
  const f = new FormData();
  f.append('meta', JSON.stringify(meta));
  for (const image of images) f.append('image', image);
  return f;
}

async function post(env, body, headers = {}) {
  const request = new Request('https://feedback.example/v1/feedback', { method: 'POST', body, headers: { 'cf-connecting-ip': '203.0.113.9', ...headers } });
  const answer = await worker.fetch(request, env, { waitUntil() {} });
  return { status: answer.status, data: await answer.json() };
}

function env(extra = {}) {
  return { STORE: kv(), ...extra };
}

const tests = [];
const test = (name, fn) => tests.push([name, fn]);

// ----- reading the form -----

test('a message with two pictures is read', async () => {
  const read = await readForm(form({ v: 1, message: '  Nút tải  bị lỗi\r\nở trang này ', contact: 'a@b.c\nx', system: { app: '0.4.8', os: 'Windows 10.0.26100', engine: 'WebView2 143.0', lang: 'vi', extra: 'x' } }, [`data:image/png;base64,${PNG}`, `data:image/jpeg;base64,${JPEG}`]));
  assert.equal(read.feedback.message, 'Nút tải  bị lỗi\nở trang này');
  assert.equal(read.feedback.contact, 'a@b.c x');
  assert.deepEqual(read.feedback.system, { app: '0.4.8', os: 'Windows 10.0.26100', engine: 'WebView2 143.0', lang: 'vi' });
  assert.deepEqual(read.feedback.images.map((i) => i.type), ['image/png', 'image/jpeg']);
});

test('nothing to say is refused', async () => {
  assert.equal((await readForm(form({ v: 1, message: '   ' }))).error, 'empty');
  assert.equal((await readForm(form({ v: 2, message: 'x' }))).error, 'bad');
  const f = new FormData();
  f.append('meta', '{not json');
  assert.equal((await readForm(f)).error, 'bad');
});

test('a picture alone is enough', async () => {
  const read = await readForm(form({ v: 1, message: '' }, [`data:image/png;base64,${PNG}`]));
  assert.equal(read.feedback.images.length, 1);
});

test('what is not a picture is refused', async () => {
  const gif = `data:image/gif;base64,R0lGODlhAQABAAAAACw=`;
  assert.equal((await readForm(form({ v: 1, message: 'x' }, [gif]))).error, 'bad_image');
  // Says PNG, is a JPEG.
  assert.equal((await readForm(form({ v: 1, message: 'x' }, [`data:image/png;base64,${JPEG}`]))).error, 'bad_image');
  assert.equal((await readForm(form({ v: 1, message: 'x' }, ['data:image/png;base64,iVBOR"},"x":"1==']))).error, 'bad_image');
});

test('too much is refused', async () => {
  assert.equal((await readForm(form({ v: 1, message: 'x'.repeat(LIMITS.text + 1) }))).error, 'too_long');
  const five = Array(5).fill(`data:image/png;base64,${PNG}`);
  assert.equal((await readForm(form({ v: 1, message: 'x' }, five))).error, 'too_many');
  const big = `data:image/png;base64,${PNG.slice(0, 20)}${'A'.repeat(Math.ceil((LIMITS.image * 4) / 3 / 4) * 4 + 8)}`;
  assert.equal((await readForm(form({ v: 1, message: 'x' }, [big]))).error, 'too_big');
});

test('mentions in an issue tell nobody', () => {
  const issue = issueOf({ message: 'hi @octocat, see #1', contact: '@me', system: null, images: [] }, 'abc', [], '2026-12-09T22:00:00.000Z');
  assert.ok(!/@octocat/.test(issue.body));
  assert.ok(issue.body.includes('@​octocat'));
  assert.ok(issue.body.includes('Không kèm thông tin máy'));
  assert.equal(issue.title, 'Góp ý: hi @​octocat, see #1');
  const long = issueOf({ message: 'x'.repeat(100), contact: '', system: { app: '0.4.8', os: '', engine: '', lang: 'vi' }, images: [] }, 'abc', ['u'], '2026-12-09T22:00:00.000Z');
  assert.ok(long.title.length <= 'Góp ý: '.length + 72);
  assert.ok(long.body.includes('SKANPro 0.4.8 · vi'));
  assert.ok(long.body.includes('![Ảnh 1](u)'));
});

// ----- the whole way -----

test('with a token, feedback becomes an issue with its pictures', async () => {
  const gh = fakeGitHub();
  globalThis.fetch = gh.fetch;
  const e = env({ GITHUB_TOKEN: 'github_pat_GOOD_TOKEN_123456789012345' });
  const { status, data } = await post(e, form({ v: 1, message: 'Hello' }, [`data:image/png;base64,${PNG}`, `data:image/jpeg;base64,${JPEG}`]));
  assert.equal(status, 200);
  assert.equal(data.ok, true);
  assert.equal(data.queued, false);
  const puts = gh.calls.filter((c) => c.method === 'PUT');
  assert.equal(puts.length, 2);
  assert.match(puts[0].path, /\/contents\/images\/\d{4}-\d{2}\/[0-9a-f]{12}-1\.png$/);
  assert.match(puts[1].path, /-2\.jpg$/);
  assert.equal(puts[0].body.content, PNG);
  const issue = gh.calls.find((c) => c.path.endsWith('/issues'));
  assert.equal(issue.body.title, 'Góp ý: Hello');
  assert.deepEqual(issue.body.labels, ['góp ý']);
  assert.ok(issue.body.body.includes('?raw=true'));
  assert.equal([...e.STORE.items.keys()].filter((k) => k.startsWith('fb:')).length, 0);
});

test('without a token it waits, and goes once the owner sets one', async () => {
  const gh = fakeGitHub();
  globalThis.fetch = gh.fetch;
  const e = env();
  const { data } = await post(e, form({ v: 1, message: 'Waiting' }, [`data:image/png;base64,${PNG}`]));
  assert.equal(data.queued, true);
  assert.equal(gh.calls.length, 0);
  assert.equal([...e.STORE.items.keys()].filter((k) => k.startsWith('fb:')).length, 1);
  let ping = await (await worker.fetch(new Request('https://f/v1/ping'), e, {})).json();
  assert.equal(ping.ready, false);

  // Somebody else's token is refused.
  const other = fakeGitHub({ owner: 'mallory' });
  globalThis.fetch = other.fetch;
  const body = new URLSearchParams({ token: 'github_pat_GOOD_TOKEN_123456789012345' });
  let page = await worker.fetch(new Request('https://f/setup', { method: 'POST', body }), e, {});
  assert.match(await page.text(), /không phải của tài khoản skan4life/);
  assert.equal(await e.STORE.get('config:token'), null);
  // Not a token at all.
  page = await worker.fetch(new Request('https://f/setup', { method: 'POST', body: new URLSearchParams({ token: 'hello' }) }), e, {});
  assert.match(await page.text(), /không phải mã GitHub/);

  // His: kept, and what waited is sent.
  globalThis.fetch = gh.fetch;
  page = await worker.fetch(new Request('https://f/setup', { method: 'POST', body }), e, {});
  const text = await page.text();
  assert.match(text, /Đã gửi tiếp 1 góp ý/);
  assert.ok(!text.includes('GOOD_TOKEN'), 'the page never shows the token');
  assert.equal([...e.STORE.items.keys()].filter((k) => k.startsWith('fb:')).length, 0);
  assert.equal(gh.calls.filter((c) => c.path.endsWith('/issues')).length, 1);
  ping = await (await worker.fetch(new Request('https://f/v1/ping'), e, {})).json();
  assert.equal(ping.ready, true);
});

test('when GitHub is down it waits, and the cron sends it later, once', async () => {
  const down = fakeGitHub({ down: true });
  globalThis.fetch = down.fetch;
  const e = env({ GITHUB_TOKEN: 'github_pat_GOOD_TOKEN_123456789012345' });
  const { data } = await post(e, form({ v: 1, message: 'Later' }, [`data:image/png;base64,${PNG}`]));
  assert.equal(data.queued, true);
  // Too fresh for the cron: the request itself may still be at it.
  const gh = fakeGitHub();
  globalThis.fetch = gh.fetch;
  assert.deepEqual(await flush(e), { sent: 0, tried: 0 });
  assert.deepEqual(await flush(e, 10 * 60 * 1000, Date.now() + 11 * 60 * 1000), { sent: 1, tried: 1 });
  assert.deepEqual(await flush(e, 0), { sent: 0, tried: 0 });
});

test('a picture uploaded by an earlier try is not a failure', async () => {
  const gh = fakeGitHub();
  globalThis.fetch = gh.fetch;
  const e = env({ GITHUB_TOKEN: 'github_pat_GOOD_TOKEN_123456789012345' });
  // The first try puts the picture, then GitHub goes down for the issue.
  let issues = 0;
  globalThis.fetch = async (url, init) => {
    if (new URL(url).pathname.endsWith('/issues') && issues++ === 0) return new Response('{}', { status: 502 });
    return gh.fetch(url, init);
  };
  const { data } = await post(e, form({ v: 1, message: 'Retry' }, [`data:image/png;base64,${PNG}`]));
  assert.equal(data.queued, true);
  assert.deepEqual(await flush(e, 0), { sent: 1, tried: 1 });
});

test('a broken token shows in ping and keeps feedback waiting', async () => {
  const gh = fakeGitHub({ badToken: true });
  globalThis.fetch = gh.fetch;
  const e = env({ GITHUB_TOKEN: 'github_pat_OLD_TOKEN_1234567890123456' });
  const { data } = await post(e, form({ v: 1, message: 'x' }));
  assert.equal(data.queued, true);
  const ping = await (await worker.fetch(new Request('https://f/v1/ping'), e, {})).json();
  assert.equal(ping.ready, false);
});

test('the same sender too often, a day too full, or not a form: refused', async () => {
  globalThis.fetch = fakeGitHub().fetch;
  const e = env({ GITHUB_TOKEN: 'github_pat_GOOD_TOKEN_123456789012345', PER_SENDER: limiter(2) });
  assert.equal((await post(e, form({ v: 1, message: '1' }))).status, 200);
  assert.equal((await post(e, form({ v: 1, message: '2' }))).status, 200);
  const third = await post(e, form({ v: 1, message: '3' }));
  assert.deepEqual([third.status, third.data.error], [429, 'busy']);
  // Another sender is fine.
  assert.equal((await post(e, form({ v: 1, message: '4' }), { 'cf-connecting-ip': '198.51.100.1' })).status, 200);

  const full = env({ GITHUB_TOKEN: 'github_pat_GOOD_TOKEN_123456789012345' });
  await full.STORE.put(`day:${new Date().toISOString().slice(0, 10)}`, String(LIMITS.perDay));
  assert.equal((await post(full, form({ v: 1, message: 'x' }))).status, 429);

  const plain = await post(env(), JSON.stringify({ v: 1, message: 'x' }), { 'content-type': 'application/json' });
  assert.equal(plain.status, 415);
  const huge = await post(env(), form({ v: 1, message: 'x' }), { 'content-length': String(LIMITS.body + 1) });
  assert.equal(huge.status, 413);
  const bad = await post(env(), form({ v: 1, message: '' }));
  assert.deepEqual([bad.status, bad.data.error], [400, 'empty']);
});

test('a picture GitHub will not take is dropped, not kept for ever', async () => {
  const gh = fakeGitHub();
  globalThis.fetch = gh.fetch;
  const e = env({ GITHUB_TOKEN: 'github_pat_GOOD_TOKEN_123456789012345' });
  // Ends like base64 and starts like a PNG; the middle is not base64.
  const odd = `data:image/png;base64,${PNG.slice(0, 40)}"},{${PNG.slice(43)}`;
  const { status, data } = await post(e, form({ v: 1, message: 'x' }, [odd]));
  assert.deepEqual([status, data.error], [400, 'bad_image']);
  assert.equal([...e.STORE.items.keys()].filter((k) => k.startsWith('fb:')).length, 0);
});

test('the setup page links to a token GitHub fills in', async () => {
  const page = await (await worker.fetch(new Request('https://f/setup'), env(), {})).text();
  assert.match(page, /personal-access-tokens\/new\?name=SKANPro\+feedback/);
  assert.match(page, /issues=write/);
  assert.match(page, /contents=write/);
  assert.match(page, /expires_in=none/);
  assert.match(page, /github\.com\/new\?name=skanpro-feedback&amp;owner=%40me&amp;visibility=private|github\.com\/new\?name=skanpro-feedback&owner=%40me&visibility=private/);
});

test('SKANPro\'s own form is read as it is sent', async () => {
  const sample = `${here}sample.form`;
  if (!existsSync(sample)) {
    console.log('  (no sample.form: run cargo test -p skanpro feedback first)');
    return;
  }
  const bytes = readFileSync(sample);
  const boundary = bytes.toString('latin1').split('\r\n')[0].slice(2);
  const f = await new Request('https://f/', { method: 'POST', headers: { 'content-type': `multipart/form-data; boundary=${boundary}` }, body: bytes }).formData();
  const read = await readForm(f);
  assert.ok(read.feedback, `refused: ${read.error}`);
  assert.equal(read.feedback.message, 'Sample: the dock stops bouncing ✓ "quoted"');
  assert.equal(read.feedback.contact, 'someone@example.com');
  assert.equal(read.feedback.system.lang, 'vi');
  assert.deepEqual(read.feedback.images.map((i) => i.type), ['image/png', 'image/jpeg']);
});

let failed = 0;
for (const [name, fn] of tests) {
  try {
    await fn();
    console.log(`ok   ${name}`);
  } catch (e) {
    failed++;
    console.log(`FAIL ${name}\n     ${e.stack.split('\n').slice(0, 3).join('\n     ')}`);
  }
}
console.log(`${tests.length - failed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
