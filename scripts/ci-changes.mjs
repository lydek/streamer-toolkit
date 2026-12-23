// Decides which CI jobs a PR's files can affect; run by the `changes` job in .github/workflows/ci.yml.
// Usage: node scripts/ci-changes.mjs   (lists the files of the PR merge commit and writes web, rust, fakes_ui,
// prototype and prototype_touched to $GITHUB_OUTPUT when set)
// A flag is false only when every changed file is one its job provably ignores, so any path not named here runs every
// job. With rebase-merge main is never re-checked: a wrong `false` lets broken code into main, so list only what is
// verified (ci-changes.test.mjs checks the cross-reads).
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { fileURLToPath } from 'node:url';

// Docs: no check reads them but the translation check, which always runs. docs/decisions.md feeds the frontend license
// allowlist.
export const isDocs = (f) =>
  (!f.includes('/') && f.endsWith('.md')) ||
  (f.startsWith('docs/') && f !== 'docs/decisions.md') ||
  /^(prototype|\.agents|\.claude)\//.test(f);

// The workflows and these rules: a PR that edits them runs everything.
const runsAll = (f) => f.startsWith('.github/') || /^scripts\/ci-changes(\.test)?\.mjs$/.test(f);

// Rust-side files that frontend or script checks read; changing one runs `web`.
export const WEB_READS_RUST = [
  'apps/desktop/Cargo.toml', // scripts/check-version.test.mjs
  'apps/desktop/src/data_folder.rs', // scripts/dev-fake.test.mjs
  'apps/desktop/src/main.rs', // apps/web/dev-server.test.ts
  'apps/desktop/tauri.conf.json', // apps/web/src/admin/SettingsView.vue, scripts/check-version.test.mjs
  'crates/core/src/template_vars.rs', // apps/web/src/admin/BotVarBar.test.ts
  'crates/host/src/card_packs/sample/index.html', // apps/web/src/overlay/checkin/pack.test.ts
  'crates/host/src/lib.rs', // apps/web/dev-server.test.ts
  'crates/host/src/overlay.rs', // apps/web/src/admin/overlayReads.test.ts
  'crates/modules/bot/src/domain/mod.rs', // apps/web/src/admin/BotVarBar.test.ts
];

// apps/web/prototype/ builds on the app's source and nothing imports it back (eslint.config.js), so only the
// `prototype` job checks it. The root prototype/ is the old HTML mock-up (isDocs).
const isPrototype = (f) => f.startsWith('apps/web/prototype/');
const isRust = (f) =>
  /^(crates|apps\/desktop)\//.test(f) || /^(Cargo\.(toml|lock)|rust-toolchain\.toml|deny\.toml)$/.test(f);

const ignored = {
  web: (f) => isPrototype(f) || (!WEB_READS_RUST.includes(f) && isRust(f)),
  // Rust reads apps/web only through dist, dist-port, the built-in templates and the api:gen output in src/api; the
  // Host tests check that built pages exist, not what they contain.
  // The error texts are the exception: a Host test checks every error code the Rust side returns has one.
  rust: (f) =>
    isPrototype(f) ||
    (/^apps\/web\/(src\/admin|src\/locales|e2e)\//.test(f) && !f.startsWith('apps/web/src/locales/zh-TW/errors.json')) ||
    f === 'docs/decisions.md',
  // fakes builds against core and integrations only (dev-dependencies), and no crate depends on it.
  fakes_ui: (f) =>
    /^(apps|scripts|assets)\//.test(f) ||
    /^crates\/(host|modules|arch-tests)\//.test(f) ||
    /^(deny\.toml|package\.json|pnpm-lock\.yaml|pnpm-workspace\.yaml|\.nvmrc|docs\/decisions\.md)$/.test(f),
  // Reads no Rust but what the app's own files read (the About page imports tauri.conf.json's version); its contract is
  // the checked-in apps/web/src/api.
  prototype: (f) => (!WEB_READS_RUST.includes(f) && isRust(f)) || f.startsWith('apps/web/e2e/') || f === 'docs/decisions.md',
};

export function classify(files) {
  const code = files.filter((f) => !isDocs(f));
  // An empty list means the diff could not be read: run everything rather than guess.
  const all = files.length === 0 || code.some(runsAll);
  return Object.fromEntries(Object.entries(ignored).map(([job, skips]) => [job, all || !code.every(skips)]));
}

// A copy that fell behind its app file blocks only a PR that works on the prototype; any other PR just lists it.
export const prototypeTouched = (files) => files.some(isPrototype);

function main() {
  // core.quotepath=false: non-ASCII paths print as they are instead of quoted octal; --no-renames: a rename lists the
  // old path too, so moving a file another check reads still counts.
  const out = execFileSync('git', ['-c', 'core.quotepath=false', 'diff', '--name-only', '--no-renames', 'HEAD^1', 'HEAD'], {
    encoding: 'utf8',
  });
  const files = out.split(/\r?\n/).filter(Boolean);
  const flags = { ...classify(files), prototype_touched: prototypeTouched(files) };
  const lines = Object.entries(flags).map(([job, run]) => `${job}=${run}`);
  console.log(`${files.length} changed file(s): ${lines.join(' ')}`);
  if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, `${lines.join('\n')}\n`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === fs.realpathSync(process.argv[1])) main();
