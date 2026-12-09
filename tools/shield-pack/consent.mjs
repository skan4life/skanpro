// Makes `consent/` for Shield from DuckDuckGo's autoconsent package: what
// answers cookie boxes with "accept all" for the person (D-143; the owner's
// choice of 2026-12-09).
//
//   node tools/shield-pack/consent.mjs <unpacked npm package> <consent folder>
//
// engine.js   the package's dist/autoconsent.playwright.js, unchanged
// rules.json  the package's rules/rules.json, only the rules that can
//             answer "accept all" and only the parts that answering needs
// LICENSE     the package's licence
//
// autoconsent is under the Mozilla Public License 2.0. Its files go into this
// data folder only, which ships beside the program and is never compiled
// into it; rules.json here is a reduced copy of theirs and stays under the
// same licence.
import fs from 'node:fs';
import path from 'node:path';

const [from, out] = process.argv.slice(2);
if (!from || !out) {
  console.error('usage: node consent.mjs <unpacked autoconsent package> <consent folder>');
  process.exit(2);
}
fs.mkdirSync(out, { recursive: true });

const engine = fs.readFileSync(path.join(from, 'dist/autoconsent.playwright.js'), 'utf8');
// What the app counts on: the engine waits for these two names.
for (const name of ['autoconsentSendMessage', 'autoconsentReceiveMessage']) {
  if (!engine.includes(name)) throw new Error(`engine.js no longer speaks of ${name}`);
}
fs.writeFileSync(path.join(out, 'engine.js'), engine);

const all = JSON.parse(fs.readFileSync(path.join(from, 'rules/rules.json'), 'utf8')).autoconsent;
const KEEP = ['name', 'prehideSelectors', 'detectCmp', 'detectPopup', 'optIn', 'runContext', 'cosmetic', 'minimumRuleStepVersion', 'intermediate'];
const rules = all
  .filter(rule => Array.isArray(rule.optIn) && rule.optIn.length > 0)
  .map(rule => Object.fromEntries(KEEP.filter(key => key in rule).map(key => [key, rule[key]])));
const version = JSON.parse(fs.readFileSync(path.join(from, 'package.json'), 'utf8')).version;
// The names of the rules written as code inside the engine, for the app to
// check its own list of them against.
const index = JSON.parse(fs.readFileSync(path.join(from, 'rules/rule-index.json'), 'utf8'));
const code = index.filter(entry => entry.section === 'code').map(entry => entry.name).sort();
fs.writeFileSync(path.join(out, 'rules.json'), JSON.stringify({ version, code, rules }));
fs.copyFileSync(path.join(from, 'LICENSE'), path.join(out, 'LICENSE'));
console.log(`consent: autoconsent ${version}, ${rules.length} of ${all.length} rules can accept, ${code.length} in the engine's code`);
