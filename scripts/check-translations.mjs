// Fails when a zh-TW doc (README.md, docs/**/*.md except docs/archive and docs/en) has no
// English translation, when a file under docs/en has no matching source,
// or when an English translation is older than its zh-TW source.
// Translations mirror the source tree under docs/en: docs/<path> -> docs/en/<path>,
// README.md -> docs/en/README.md.
// Each translation must start with: <!-- source: <path from repo root> source-sha256: <hex> -->
// and the source path must be the zh-TW file it mirrors.
// Line endings are normalized so CRLF/LF checkouts hash the same.
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const skipNames = new Set(['node_modules', '.git', 'target']);
const skipPaths = new Set(['docs/archive', 'docs/en']);
const header = /^<!--\s*source:\s*(\S+)\s+source-sha256:\s*([0-9a-f]{64})\s*-->/;
const rel = (p) => path.relative(root, p).split(path.sep).join('/');
const read = (file) => fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, '');
const sha = (file) => createHash('sha256').update(read(file).replace(/\r\n/g, '\n')).digest('hex');
const toEnglish = (src) => (src === 'README.md' ? 'docs/en/README.md' : `docs/en/${src.slice('docs/'.length)}`);
const toSource = (en) => (en === 'docs/en/README.md' ? 'README.md' : `docs/${en.slice('docs/en/'.length)}`);

function walk(dir, onFile, skip = skipPaths) {
  if (!fs.existsSync(dir)) return;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (skipNames.has(e.name) || skip.has(rel(p))) continue;
    if (e.isDirectory()) walk(p, onFile, skip);
    else if (e.name.endsWith('.md')) onFile(p);
  }
}

let failed = 0;
const fail = (msg) => { console.error(msg); failed++; };

// Sources: README.md and docs/ outside docs/en; translations: everything under docs/en.
const sources = [path.join(root, 'README.md')];
const translations = [];
walk(path.join(root, 'docs'), (p) => sources.push(p));
walk(path.join(root, 'docs', 'en'), (p) => translations.push(p), new Set());

// Every zh-TW source must have its own mirrored translation (docs/README.md would collide with README.md).
const sourceSet = new Set(sources.map(rel));
const owner = new Map();
for (const src of sourceSet) {
  const en = toEnglish(src);
  if (owner.has(en)) { fail(`${en}: both ${owner.get(en)} and ${src} map to it; rename one`); continue; }
  owner.set(en, src);
  if (!fs.existsSync(path.join(root, en))) fail(`${en}: missing translation of ${src}`);
}

// Every translation must point at its mirrored source and match its hash.
for (const file of translations) {
  const m = read(file).match(header);
  if (!m) { fail(`${rel(file)}: missing source header on line 1`); continue; }
  const expected = toSource(rel(file));
  if (m[1] !== expected) { fail(`${rel(file)}: source must be ${expected}, found ${m[1]}`); continue; }
  if (!sourceSet.has(expected)) { fail(`${rel(file)}: source ${expected} is not a zh-TW doc`); continue; }
  const source = path.join(root, expected);
  const actual = sha(source);
  if (actual !== m[2]) {
    fail(`${rel(file)}: out of date, ${expected} changed. Re-translate, review, then set source-sha256: ${actual}`);
  }
}

console.log(`${sources.length} source(s), ${translations.length} translation(s) checked, ${failed} problem(s)`);
process.exit(failed ? 1 : 0);
