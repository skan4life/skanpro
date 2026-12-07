// Makes resources.json for Shield from a checkout of uBlock Origin: its
// scriptlets (what filter lists run inside pages) and its stand-in
// resources (what a blocked request is answered with), in the shape the
// filter engine (Brave's adblock-rust) reads.
//
//   node tools/shield-pack/resources.mjs <uBlock checkout> <resources.json>
//
// uBlock Origin is GPLv3. Its code goes into this data file only, which
// ships beside the program and is never compiled into it (DECISIONS.md,
// D-006).
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const [ubo, out] = process.argv.slice(2);
if (!ubo || !out) {
  console.error('usage: node resources.mjs <uBlock checkout> <resources.json>');
  process.exit(2);
}
const load = file => import(pathToFileURL(path.resolve(ubo, file)).href);

// The permission bit a list needs before it may use a scriptlet that
// rewrites what pages receive. `skanpro-shield` gives it to uBlock Origin's
// own lists only.
const TRUSTED = 1;
const base64 = text => Buffer.from(text, 'utf8').toString('base64');

const resources = [];
const taken = new Set();
const { builtinScriptlets } = await load('src/js/resources/scriptlets.js');
for (const scriptlet of builtinScriptlets) {
  const aliases = scriptlet.aliases || [];
  resources.push({
    name: scriptlet.name,
    aliases,
    // A `.fn` is a helper other scriptlets depend on, never run by itself.
    kind: { mime: scriptlet.name.endsWith('.fn') ? 'fn/javascript' : 'application/javascript' },
    content: base64(scriptlet.fn.toString()),
    dependencies: scriptlet.dependencies || [],
    ...(scriptlet.requiresTrust ? { permission: TRUSTED } : {}),
  });
  [scriptlet.name, ...aliases].forEach(name => taken.add(name));
}
const scriptlets = resources.length;

const mimes = {
  js: 'application/javascript', gif: 'image/gif', png: 'image/png', html: 'text/html', css: 'text/css',
  json: 'application/json', mp3: 'audio/mp3', mp4: 'video/mp4', txt: 'text/plain', xml: 'text/xml',
};
const { default: redirects } = await load('src/js/redirect-resources.js');
for (const [name, details] of redirects) {
  const file = path.join(ubo, 'src/web_accessible_resources', name);
  if (taken.has(name) || !fs.existsSync(file)) continue;
  const aliases = [].concat(details.alias || []).filter(alias => !taken.has(alias));
  resources.push({
    name,
    aliases,
    kind: { mime: mimes[name.split('.').pop()] || 'application/octet-stream' },
    content: fs.readFileSync(file).toString('base64'),
  });
  [name, ...aliases].forEach(n => taken.add(n));
}

fs.mkdirSync(path.dirname(path.resolve(out)), { recursive: true });
fs.writeFileSync(out, JSON.stringify(resources));
console.log(`${scriptlets} scriptlets, ${resources.length - scriptlets} stand-ins, ${fs.statSync(out).size} bytes`);
if (scriptlets < 100) {
  console.error('far fewer scriptlets than uBlock Origin has: its layout must have changed');
  process.exit(1);
}
