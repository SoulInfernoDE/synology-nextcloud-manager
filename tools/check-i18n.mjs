#!/usr/bin/env node
// Checks the locale catalogs:
// - every key used in the views and every key the agent sends exists in English,
// - German has every English key (no fallback to English for German users),
// - no catalog has keys the other lacks, and placeables match.
//
//   node tools/check-i18n.mjs

import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';

const root = new URL('..', import.meta.url).pathname;
const read = (p) => readFileSync(join(root, p), 'utf8');

function catalog(lang) {
  const text = read(`locales/${lang}/manager.ftl`);
  const map = new Map();
  let current = null;
  for (const line of text.split('\n')) {
    const m = /^([a-z][a-z0-9_-]*)\s*=\s*(.*)$/.exec(line);
    if (m) {
      current = m[1];
      map.set(current, m[2]);
    } else if (current && /^\s+/.test(line)) {
      map.set(current, map.get(current) + '\n' + line);
    } else if (!line.trim() || line.startsWith('#')) {
      current = null;
    }
  }
  return map;
}

function walk(dir, ext, out = []) {
  for (const name of readdirSync(join(root, dir))) {
    const p = join(dir, name);
    if (name === 'node_modules' || name === 'dist' || name === 'target') continue;
    if (statSync(join(root, p)).isDirectory()) walk(p, ext, out);
    else if (ext.some((e) => name.endsWith(e))) out.push(p);
  }
  return out;
}

const en = catalog('en');
const de = catalog('de');
const problems = [];

// Every check that can pass has a title for the good state and says what was
// checked. No placeables: a passed check has no values.
for (const [, id] of read('crates/ncm-core/src/rules.rs').matchAll(/\bc\.ok\(\s*"([^"]+)"/g))
  for (const end of ['ok', 'ok-why']) {
    const key = `finding-${id.replace(/[._]/g, '-')}-${end}`;
    if (!en.has(key)) problems.push(`en: ${key} is missing (check that can pass)`);
    else if (/\{\s*\$/.test(en.get(key))) problems.push(`en: ${key} needs values`);
  }

// Keys used literally in the views: t('key') and t(`prefix-${…}`) prefixes.
const used = new Set();
const prefixes = new Set();
for (const file of walk('ui', ['.svelte', '.ts'])) {
  const text = read(file);
  for (const m of text.matchAll(/\bt\(\s*'([a-z0-9-]+)'/g)) used.add(m[1]);
  for (const m of text.matchAll(/\bt\(\s*`([a-z0-9-]+)-\$\{/g)) prefixes.add(m[1] + '-');
}

// Keys the agent sends: literals in the Rust sources and finding titles.
// Tests are left out (they use sample values).
const rust = walk('crates', ['.rs'])
  .filter((f) => !f.includes('/tests/') && !f.includes('/examples/'))
  .map((f) => read(f).split('#[cfg(test)]')[0])
  .join('\n');
for (const m of rust.matchAll(/"((?:step|change|error|valid|plan|template|update-blocker|finding)-[a-z0-9-]+)"/g)) {
  if (!m[1].endsWith('-')) used.add(m[1]);
}
for (const m of rust.matchAll(/fail\([^,]+,\s*"([a-z0-9-]+)"\)/g)) used.add(`error-${m[1]}`);
for (const m of rust.matchAll(/c\.(?:add|ok)\(\s*"([a-z_.]+)"/g)) {
  const key = `finding-${m[1].replace(/[._]/g, '-')}`;
  used.add(key);
  if (!rust.includes(`c.ok("${m[1]}"`) || rust.includes(`c.add("${m[1]}"`)) used.add(`${key}-why`);
}
for (const m of rust.matchAll(/\("((?:log-kind)?)",?\s*/g)) void m;
for (const m of rust.matchAll(/=> \("([a-z-]+)", (?:true|false)\)/g)) used.add(`log-kind-${m[1]}`);
for (const m of rust.matchAll(/record\(&app, &caller, "([a-z-]+)"/g)) used.add(`audit-${m[1]}`);

for (const key of used) {
  // Error codes are shown as error-<code>.
  if (!en.has(key) && !en.has(`error-${key}`) && !en.has(`audit-${key}`)) problems.push(`missing in en: ${key}`);
}
for (const prefix of prefixes) {
  if (![...en.keys()].some((k) => k.startsWith(prefix))) problems.push(`no key with prefix ${prefix}`);
}
for (const key of en.keys()) {
  if (!de.has(key)) problems.push(`missing in de: ${key}`);
}
for (const key of de.keys()) {
  if (!en.has(key)) problems.push(`only in de: ${key}`);
}
const vars = (s) => [...(s ?? '').matchAll(/\{\s*\$([a-z_]+)/g)].map((m) => m[1]).sort().join(',');
for (const [key, value] of en) {
  if (de.has(key) && vars(value) !== vars(de.get(key))) problems.push(`placeables differ: ${key} (${vars(value)} / ${vars(de.get(key))})`);
}

if (problems.length) {
  console.error(problems.join('\n'));
  console.error(`\n${problems.length} problem(s)`);
  process.exit(1);
}
console.log(`locale catalogs complete: ${en.size} keys in en and de, ${used.size} keys used by code`);
