// SKANPro's feedback relay (D-190), a Cloudflare Worker on the owner's
// account.
//
// SKANPro is public, so it can hold no secret: it posts what a person wrote
// and the pictures they added here, and this Worker, which holds the GitHub
// token, turns each into an issue of a private repository, its pictures
// committed beside it. Until the token is set (GET /setup), or while GitHub
// does not answer, feedback waits in KV and a cron sends it on later.
//
// Routes:
//   POST /v1/feedback  multipart/form-data: `meta` (JSON: v, message,
//                      contact, system) and up to four `image` parts, each a
//                      data: URL of a PNG, JPEG or WebP picture.
//                      Answers {ok, id, queued} or {ok: false, error}.
//   GET  /v1/ping      {ok, ready}: whether a token is set and still works.
//   GET  /setup        a form for the owner to hand over the token once.
//   POST /setup        checks the token belongs to the owner, keeps it.
//
// Bindings: KV `STORE` (required); rate limit `PER_SENDER` (optional);
// vars OWNER, REPO (optional). Free-plan friendly: no request parses more
// than a small JSON, and pictures are never decoded or re-encoded here.

const DEFAULTS = { OWNER: 'skan4life', REPO: 'skanpro-feedback' };

export const LIMITS = {
  body: 10 * 1024 * 1024, // the whole request
  text: 5000, // characters of the message
  contact: 200,
  images: 4,
  image: 2 * 1024 * 1024, // one picture, decoded
  perDay: 200, // feedback a day from everybody (KV writes are 1000 a day on the free plan)
  keep: 30 * 24 * 3600, // seconds a waiting feedback is kept
  flush: 5, // waiting feedback sent per cron run
};

const TYPES = { 'image/png': 'png', 'image/jpeg': 'jpg', 'image/webp': 'webp' };

function json(body, status = 200) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store' },
  });
}

function settings(env) {
  return { owner: env.OWNER || DEFAULTS.OWNER, repo: env.REPO || DEFAULTS.REPO };
}

// ----- reading what SKANPro sent -----

// The first bytes of a picture, from the start of its base64.
function head(base64) {
  try {
    const bin = atob(base64.slice(0, 24));
    return Array.from(bin, (c) => c.charCodeAt(0));
  } catch {
    return [];
  }
}

function looksLike(type, b) {
  if (type === 'image/png') return b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47;
  if (type === 'image/jpeg') return b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff;
  if (type === 'image/webp') return String.fromCharCode(...b.slice(0, 4)) === 'RIFF' && String.fromCharCode(...b.slice(8, 12)) === 'WEBP';
  return false;
}

// A short line of plain characters (versions, system names).
function plain(value, most = 80) {
  return typeof value === 'string' ? value.replace(/[^\p{L}\p{N} .,:;()_/+\-]/gu, '').trim().slice(0, most) : '';
}

// What a person wrote: text, no control characters but line breaks.
function text(value, most) {
  if (typeof value !== 'string') return '';
  // eslint-disable-next-line no-control-regex
  return value.replace(/\r\n?/g, '\n').replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, '').trim().slice(0, most);
}

// The feedback in a form, checked; or the reason it is refused.
export async function readForm(form) {
  let meta;
  try {
    meta = JSON.parse(form.get('meta') || '');
  } catch {
    return { error: 'bad' };
  }
  if (!meta || typeof meta !== 'object' || meta.v !== 1) return { error: 'bad' };
  if (typeof meta.message === 'string' && meta.message.length > LIMITS.text) return { error: 'too_long' };
  const message = text(meta.message, LIMITS.text);
  const contact = text(meta.contact, LIMITS.contact).replace(/\n/g, ' ');
  const sys = meta.system && typeof meta.system === 'object' ? meta.system : null;
  const system = sys ? { app: plain(sys.app), os: plain(sys.os), engine: plain(sys.engine), lang: plain(sys.lang, 12) } : null;
  const parts = form.getAll('image');
  if (parts.length > LIMITS.images) return { error: 'too_many' };
  const images = [];
  for (const part of parts) {
    if (typeof part !== 'string') return { error: 'bad' };
    const m = /^data:(image\/(?:png|jpeg|webp));base64,/.exec(part.slice(0, 40));
    if (!m) return { error: 'bad_image' };
    const data = part.slice(m[0].length);
    if (!/^[A-Za-z0-9+/]+={0,2}$/.test(data.slice(-64)) || data.length % 4 !== 0) return { error: 'bad_image' };
    if ((data.length / 4) * 3 > LIMITS.image + 2) return { error: 'too_big' };
    if (!looksLike(m[1], head(data))) return { error: 'bad_image' };
    images.push({ type: m[1], data });
  }
  if (!message && !images.length) return { error: 'empty' };
  return { feedback: { message, contact, system, images } };
}

// ----- GitHub -----

async function github(token, method, path, body) {
  const answer = await fetch(`https://api.github.com${path}`, {
    method,
    headers: {
      authorization: `Bearer ${token}`,
      accept: 'application/vnd.github+json',
      'x-github-api-version': '2022-11-28',
      'user-agent': 'skanpro-feedback-relay',
      ...(body ? { 'content-type': 'application/json' } : {}),
    },
    body,
  });
  let data = null;
  try {
    data = await answer.json();
  } catch {
    // no body
  }
  return { status: answer.status, data };
}

// "@name" would tell that GitHub user; a zero-width space keeps it text.
function quiet(s) {
  return s.replace(/@(?=[A-Za-z0-9-])/g, '@\u200b');
}

export function issueOf(feedback, id, pictures, at) {
  const first = feedback.message.split('\n').find((line) => line.trim()) || '';
  const short = first.length > 72 ? `${first.slice(0, 71).trimEnd()}…` : first;
  const title = short ? `Góp ý: ${short}` : 'Góp ý kèm ảnh';
  const lines = [];
  if (feedback.message) lines.push(quiet(feedback.message), '');
  pictures.forEach((url, i) => lines.push(`![Ảnh ${i + 1}](${url})`, ''));
  lines.push('---');
  const s = feedback.system;
  const about = s ? [s.app && `SKANPro ${s.app}`, s.os, s.engine, s.lang].filter(Boolean).join(' · ') : 'Không kèm thông tin máy';
  lines.push(`<sub>${quiet(about)} · ${at.slice(0, 16).replace('T', ' ')} UTC · ${id}</sub>`);
  if (feedback.contact) lines.push('', `**Liên lạc:** ${quiet(feedback.contact)}`);
  return { title: quiet(title), body: lines.join('\n') };
}

// Sends one feedback on. Returns 'sent'; 'rejected' when GitHub will never
// take it; else why it has to wait ('no_token', 'github_<status>').
export async function deliver(env, feedback, id, at) {
  const token = await tokenOf(env);
  if (!token) return 'no_token';
  const { owner, repo } = settings(env);
  const month = at.slice(0, 7);
  const pictures = [];
  for (let i = 0; i < feedback.images.length; i++) {
    const image = feedback.images[i];
    const path = `images/${month}/${id}-${i + 1}.${TYPES[image.type]}`;
    const body = JSON.stringify({ message: `Feedback ${id}, picture ${i + 1}`, content: image.data });
    const put = await github(token, 'PUT', `/repos/${owner}/${repo}/contents/${path}`, body);
    // 422 is either "it is there already" (an earlier try got this far:
    // GitHub then asks for its sha) or a picture GitHub will never take.
    if (put.status === 422 && !/sha/i.test(String(put.data && put.data.message))) return 'rejected';
    if (put.status !== 201 && put.status !== 200 && put.status !== 422) return failed(env, put.status);
    // HEAD: whatever the repository's first branch is called.
    pictures.push(`https://github.com/${owner}/${repo}/blob/HEAD/${path}?raw=true`);
  }
  const issue = issueOf(feedback, id, pictures, at);
  const made = await github(token, 'POST', `/repos/${owner}/${repo}/issues`, JSON.stringify({ ...issue, labels: ['góp ý'] }));
  if (made.status === 422) return 'rejected';
  if (made.status !== 201) return failed(env, made.status);
  return 'sent';
}

async function failed(env, status) {
  // The token no longer works (taken back, expired, or the repository is
  // gone): /v1/ping says so until a new one is set.
  if (status === 401 || status === 404) await env.STORE.put('config:broken', String(status));
  return `github_${status}`;
}

async function tokenOf(env) {
  if (env.GITHUB_TOKEN) return env.GITHUB_TOKEN;
  return env.STORE.get('config:token');
}

// ----- waiting feedback -----

async function keep(env, id, raw, type, at) {
  await env.STORE.put(`fb:${id}`, raw, { expirationTtl: LIMITS.keep, metadata: { type, at } });
}

async function formOf(raw, type) {
  return new Request('https://relay.invalid/', { method: 'POST', headers: { 'content-type': type }, body: raw }).formData();
}

// Sends on what waits, a few at a time. `older`: only what has waited this
// many milliseconds (a request may still be sending it itself).
export async function flush(env, older = 10 * 60 * 1000, now = Date.now()) {
  const list = await env.STORE.list({ prefix: 'fb:', limit: 50 });
  let sent = 0;
  let tried = 0;
  for (const key of list.keys) {
    if (tried >= LIMITS.flush) break;
    const at = key.metadata && key.metadata.at;
    if (!at || now - Date.parse(at) < older) continue;
    tried++;
    const item = await env.STORE.getWithMetadata(key.name, 'arrayBuffer');
    if (!item.value) continue;
    const read = await readForm(await formOf(item.value, item.metadata.type));
    if (!read.feedback) {
      await env.STORE.delete(key.name);
      continue;
    }
    const result = await deliver(env, read.feedback, key.name.slice(3), at);
    if (result === 'sent' || result === 'rejected') {
      await env.STORE.delete(key.name);
      if (result === 'sent') sent++;
    } else if (result === 'no_token' || result === 'github_401' || result === 'github_404') {
      break;
    }
  }
  return { sent, tried };
}

// ----- the routes -----

function shortId() {
  const bytes = crypto.getRandomValues(new Uint8Array(6));
  return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
}

async function sender(request) {
  const ip = request.headers.get('cf-connecting-ip') || 'unknown';
  const hash = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(`skanpro-feedback:${ip}`));
  return Array.from(new Uint8Array(hash).slice(0, 12), (b) => b.toString(16).padStart(2, '0')).join('');
}

async function allowed(request, env, what) {
  if (!env.PER_SENDER) return true;
  const { success } = await env.PER_SENDER.limit({ key: `${what}:${await sender(request)}` });
  return success;
}

async function underDayCap(env, now) {
  const key = `day:${new Date(now).toISOString().slice(0, 10)}`;
  const n = Number((await env.STORE.get(key)) || 0);
  if (n >= LIMITS.perDay) return false;
  await env.STORE.put(key, String(n + 1), { expirationTtl: 2 * 24 * 3600 });
  return true;
}

async function receive(request, env, ctx, now) {
  const type = request.headers.get('content-type') || '';
  if (!type.toLowerCase().startsWith('multipart/form-data')) return json({ ok: false, error: 'bad' }, 415);
  const length = Number(request.headers.get('content-length') || 0);
  if (length > LIMITS.body) return json({ ok: false, error: 'too_big' }, 413);
  if (!(await allowed(request, env, 'send'))) return json({ ok: false, error: 'busy' }, 429);
  const raw = await request.arrayBuffer();
  if (raw.byteLength > LIMITS.body) return json({ ok: false, error: 'too_big' }, 413);
  let form;
  try {
    form = await formOf(raw, type);
  } catch {
    return json({ ok: false, error: 'bad' }, 400);
  }
  const read = await readForm(form);
  if (!read.feedback) return json({ ok: false, error: read.error }, 400);
  if (!(await underDayCap(env, now))) return json({ ok: false, error: 'busy' }, 429);
  const id = shortId();
  const at = new Date(now).toISOString();
  let result;
  try {
    result = await deliver(env, read.feedback, id, at);
  } catch {
    result = 'github_down';
  }
  if (result === 'rejected') return json({ ok: false, error: 'bad_image' }, 400);
  if (result !== 'sent') await keep(env, id, raw, type, at);
  return json({ ok: true, id, queued: result !== 'sent' });
}

async function ping(env) {
  const token = await tokenOf(env);
  const broken = await env.STORE.get('config:broken');
  return json({ ok: true, ready: !!token && !broken });
}

const PAGE_STYLE = `body{font:16px/1.5 system-ui,sans-serif;max-width:40rem;margin:3rem auto;padding:0 1.25rem;color:#1d1d22}
h1{font-size:1.5rem}ol{padding-left:1.25rem}li{margin:.5rem 0}a{color:#3a5bd9}
input{font:inherit;width:100%;padding:.6rem .75rem;border:1px solid #c9cbd3;border-radius:.6rem;box-sizing:border-box}
button{font:inherit;margin-top:.75rem;padding:.6rem 1.2rem;border:0;border-radius:.6rem;background:#3a5bd9;color:#fff;cursor:pointer}
button:active{transform:scale(.96)}.note{color:#5c5f6a;font-size:.9rem}.bad{color:#b42318}.ok{color:#18794e}`;

function page(title, inner, status = 200) {
  return new Response(`<!doctype html><html lang="vi"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${title}</title><style>${PAGE_STYLE}</style><h1>${title}</h1>${inner}</html>`, {
    status,
    headers: {
      'content-type': 'text/html; charset=utf-8',
      'cache-control': 'no-store',
      'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'",
      'referrer-policy': 'no-referrer',
    },
  });
}

function tokenLink(env) {
  const { repo } = settings(env);
  const q = new URLSearchParams({
    name: 'SKANPro feedback',
    description: `Lets the feedback relay open issues in ${repo}`,
    expires_in: 'none',
    issues: 'write',
    contents: 'write',
  });
  return `https://github.com/settings/personal-access-tokens/new?${q}`;
}

function repoLink(env) {
  const { repo } = settings(env);
  const q = new URLSearchParams({ name: repo, owner: '@me', visibility: 'private', description: 'Góp ý gửi từ SKANPro' });
  return `https://github.com/new?${q}`;
}

function setupForm(env, note = '') {
  const { owner, repo } = settings(env);
  return page(
    'Nhận góp ý của SKANPro',
    `${note}<ol>
<li>Nếu chưa có kho <b>${owner}/${repo}</b>: mở <a href="${repoLink(env)}" target="_blank" rel="noopener">trang tạo kho</a> (đã điền sẵn, riêng tư) và bấm <b>Create repository</b>.</li>
<li>Mở <a href="${tokenLink(env)}" target="_blank" rel="noopener">trang tạo mã của GitHub</a> (đã điền sẵn). Ở <b>Repository access</b> chọn <b>Only select repositories</b>, rồi chọn <b>${owner}/${repo}</b>.</li>
<li>Bấm <b>Generate token</b>, chép mã, dán vào ô dưới đây rồi bấm Lưu.</li>
</ol>
<form method="post"><input name="token" type="password" autocomplete="off" placeholder="github_pat_…" required><button>Lưu</button></form>
<p class="note">Mã chỉ được giữ trong máy chủ này (Cloudflare của ${owner}), không bao giờ nằm trong SKANPro. Chỉ mã của tài khoản ${owner} được nhận.</p>`,
  );
}

async function setup(request, env) {
  if (!(await allowed(request, env, 'setup'))) return page('Chậm lại một chút', '<p>Thử lại sau một phút.</p>', 429);
  let token = '';
  try {
    token = String((await request.formData()).get('token') || '').trim();
  } catch {
    // nothing sent
  }
  if (!/^(github_pat_|ghp_)[A-Za-z0-9_]{20,255}$/.test(token)) return setupForm(env, '<p class="bad">Đó không phải mã GitHub.</p>');
  const { owner, repo } = settings(env);
  const user = await github(token, 'GET', '/user');
  if (user.status !== 200 || !user.data || String(user.data.login).toLowerCase() !== owner.toLowerCase()) {
    return setupForm(env, `<p class="bad">Mã này không phải của tài khoản ${owner}.</p>`);
  }
  const found = await github(token, 'GET', `/repos/${owner}/${repo}`);
  if (found.status !== 200) return setupForm(env, `<p class="bad">Mã này không mở được kho ${owner}/${repo}. Ở bước 2 hãy chọn đúng kho đó.</p>`);
  // The label the issues carry; making it also shows the token may write issues.
  const label = await github(token, 'POST', `/repos/${owner}/${repo}/labels`, JSON.stringify({ name: 'góp ý', color: 'f5a524', description: 'Gửi từ SKANPro' }));
  if (label.status !== 201 && label.status !== 422) return setupForm(env, '<p class="bad">Mã này chưa có quyền Issues: Read and write.</p>');
  await env.STORE.put('config:token', token);
  await env.STORE.delete('config:broken');
  const { sent } = await flush(env, 0);
  return page('Xong', `<p class="ok">Góp ý từ SKANPro giờ sẽ thành issue trong ${owner}/${repo}.${sent ? ` Đã gửi tiếp ${sent} góp ý đang chờ.` : ''}</p>`);
}

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    const now = Date.now();
    if (url.pathname === '/v1/feedback' && request.method === 'POST') return receive(request, env, ctx, now);
    if (url.pathname === '/v1/ping' && request.method === 'GET') return ping(env);
    if (url.pathname === '/setup' && request.method === 'GET') return setupForm(env);
    if (url.pathname === '/setup' && request.method === 'POST') return setup(request, env);
    if (url.pathname === '/' && request.method === 'GET') return new Response('SKANPro feedback relay\n', { headers: { 'content-type': 'text/plain; charset=utf-8' } });
    return json({ ok: false, error: 'not_found' }, 404);
  },
  async scheduled(event, env, ctx) {
    ctx.waitUntil(flush(env));
  },
};
