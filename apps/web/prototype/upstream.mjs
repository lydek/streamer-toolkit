// Keeps the copied pages honest. pages/<name>/page.json records, per copied file, the app file it came from;
// <file>.base next to the copy is that file as last reconciled with, kept as text so no git history (shallow checkout,
// rebased commits) is needed. Every command writes inside one page's folder only.
//   node upstream.mjs [--allow-behind]              exit 1: broken (bad page.json, missing or clashing i18n key, a template
//                                                   passes a component something new it does not declare, or a copy still
//                                                   holds conflict markers).
//                                                   exit 2: only behind (a source changed, moved or went away) or stale
//                                                   (a known.json entry nothing reports any more); --allow-behind reports it
//                                                   and exits 0.
//                                                   Also names each copy that no longer differs from the app.
//   node upstream.mjs sync <page>/<file> [path]     three-way merges the app's changes into the copy; conflicts stay
//                                                   marked. `path`: the source's new repo path, when it moved.
//   node upstream.mjs accept <page>/<file> [path]   after reading the changes: today's source becomes the copy's base
//                                                   (refused while conflict markers remain)
//   node upstream.mjs accept <page>                 after reading them: today's template findings become the known ones
import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, posix, relative, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

/** Where everything is, from a repo root; tests point it at a temporary tree. `templates` replaces the vue-tsc run. */
export const envFor = (repo, templates) => ({
  root: repo,
  web: resolve(repo, 'apps/web'),
  pagesDir: resolve(repo, 'apps/web/prototype/pages'),
  templates,
})
const slash = (path) => path.replaceAll('\\', '/')
const inRepo = ({ root }, path) => slash(relative(root, path))
// What `git merge-file --diff3` leaves in a file it could not merge.
const hasConflict = (text) => /^(<{7}|\|{7}|={7}|>{7})( |$)/m.test(text ?? '')
const read = (path) => (existsSync(path) ? readFileSync(path, 'utf8').replaceAll('\r\n', '\n') : undefined)
const readJson = (path) => JSON.parse(read(path))
const writeJson = (path, value) => writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`)

/** The app file's relative imports, rewritten to what they are from the copy's path (both repo-relative). */
export function rebase(text, from, copy) {
  const move = (path) => {
    const rel = posix.relative(posix.dirname(copy), posix.join(posix.dirname(slash(from)), path))
    return rel.startsWith('.') ? rel : `./${rel}`
  }
  return (
    text
      .replace(/(\bfrom\s*|\bimport\s*(?:\(\s*)?|\bsrc=)(['"`])(\.\.?\/[^'"`]+)\2/g, (_, lead, quote, path) => `${lead}${quote}${move(path)}${quote}`)
      // CSS `url()`: an image next to the stylesheet.
      .replace(/\burl\(\s*(['"]?)(\.\.?\/[^'")]+)\1\s*\)/g, (_, quote, path) => `url(${quote}${move(path)}${quote})`)
      // `import.meta.glob` takes one pattern or a list, and a pattern may be an exclusion (`!./x`).
      .replace(/\bglob(?:<[^()]*>)?\(\s*(?:\[[^\]]*\]|(['"`])[^'"`]*\1)/g, (call) =>
        call.replace(/(['"`])(!?)(\.\.?\/[^'"`]+)\1/g, (_, quote, not, path) => `${quote}${not}${move(path)}${quote}`),
      )
  )
}

const leaves = (node, prefix = '', out = []) => {
  for (const [key, value] of Object.entries(node)) {
    if (value && typeof value === 'object') leaves(value, `${prefix}${key}.`, out)
    else out.push([prefix + key, value])
  }
  return out
}

/**
 * Keys where the strings merged last would silently win: two pages with different text, or one side with text where
 * another (or the app) has a group of keys. A page may replace the app's own text.
 */
export function clashingKeys(locales, app = []) {
  const texts = new Map() // key: [owner, text]
  const groups = new Map() // key: owner of something below it
  const clashes = []
  for (const [owner, messages] of [...app.map((m) => ['app', m]), ...locales]) {
    for (const [key, value] of leaves(messages)) {
      const above = key.split('.').slice(0, -1).map((_, i, parts) => parts.slice(0, i + 1).join('.'))
      const first = texts.get(key)
      const other = groups.get(key) ?? above.map((k) => texts.get(k)?.[0]).find(Boolean)
      if (other) clashes.push(`${key}: ${other} and ${owner}`)
      else if (first && first[0] !== 'app' && first[1] !== value) clashes.push(`${key}: ${first[0]} and ${owner}`)
      texts.set(key, [owner, value])
      for (const k of above) groups.set(k, owner)
    }
  }
  return clashes
}

/** `t('a.b')` is checked whole; of `t(`a.b.${x}`)` the part before the first `${`. */
export function missingKeys(source, locales) {
  const known = new Set()
  for (const messages of locales)
    for (const [key] of leaves(messages)) {
      const parts = key.split('.')
      parts.forEach((_, i) => known.add(parts.slice(0, i + 1).join('.')))
    }
  return [...source.matchAll(/\bt\(\s*(['"`])([\w.-]+?)(?:\.\$\{|\1)/g)].map(([, , key]) => key).filter((key) => !known.has(key))
}

/**
 * A .vue file is shown only through page.json: as its route's Page.vue, or as a copy that replaces an app file. A
 * folder may hold just fake.ts or strings.
 */
export function folderProblems(files, meta) {
  const page = files.includes('Page.vue')
  if (!files.includes('page.json')) {
    if (page) return ['Page.vue without page.json is never shown']
    return files.some((f) => f.endsWith('.vue')) ? ['needs page.json'] : []
  }
  if (!meta || meta.route !== undefined) return page ? [] : ['has a route but no Page.vue']
  if (page && !meta.copies?.['Page.vue']) return ['Page.vue needs a route in page.json']
  // Components of its own are imported by its copies; with no copy, nothing would show them.
  return Object.keys(meta.copies ?? {}).length || !files.some((f) => f.endsWith('.vue')) ? [] : ['nothing shows its components']
}

// A copy is written below its page's folder; sync and accept write only there.
const leavesFolder = (key) => key.includes('..') || key.includes('\\') || /^([a-zA-Z]:|\/)/.test(key)

export function metaProblems(meta) {
  const problems = []
  for (const key of Object.keys(meta.copies ?? {})) if (leavesFolder(key)) problems.push(`copies key "${key}" must stay inside the page folder`)
  // A copy without a reason is one nobody deletes, and it falls behind the app.
  const ahead = meta.ahead ?? {}
  for (const key of Object.keys(meta.copies ?? {}))
    if (typeof ahead[key] !== 'string' || !ahead[key].trim()) problems.push(`ahead["${key}"] must say what the prototype has that the app does not`)
  for (const key of Object.keys(ahead)) if (!Object.hasOwn(meta.copies ?? {}, key)) problems.push(`ahead["${key}"] is no copy (delete the line)`)
  // No route: the folder only replaces app files.
  const routed = meta.route !== undefined || !Object.keys(meta.copies ?? {}).length
  if (routed && (typeof meta.route !== 'string' || !meta.route.startsWith('/'))) problems.push('route must start with /')
  if (!['app', 'prototype', 'discard'].includes(meta.fate)) problems.push('fate must be app, prototype or discard')
  return problems
}

// A component's prop is never spelled data-… or aria-… in these messages (vue-tsc names an attribute data-x as dataX
// or as 'data-x'), so those say nothing about the app.
// shortcut: a component prop that really is spelled dataX or ariaX is filtered with them; known.json cannot hold it, so look at
// such a component's props by hand when the app renames one.
export const isPropFinding = (message) => !/'{1,2}(data|aria)(-|[A-Z])/.test(message)

const folders = ({ pagesDir }) =>
  existsSync(pagesDir)
    ? readdirSync(pagesDir, { withFileTypes: true })
        .filter((e) => e.isDirectory())
        .map((e) => e.name)
        .sort()
    : []
const files = ({ pagesDir }, page) => readdirSync(resolve(pagesDir, page), { recursive: true }).map(slash)
const metaPath = ({ pagesDir }, page) => resolve(pagesDir, page, 'page.json')
const knownPath = ({ pagesDir }, page) => resolve(pagesDir, page, 'known.json')

// A renamed prop is no error to the ordinary type check or the build. strictTemplates sees it, but also hundreds of
// harmless attributes, so only the pages' own findings count, against each page's known.json.
function templates(env) {
  const { web } = env
  const run = spawnSync(
    process.execPath,
    [resolve(web, 'node_modules/vue-tsc/bin/vue-tsc.js'), '-p', 'prototype/tsconfig.strict.json', '--noEmit', '--pretty', 'false', '--listFiles'],
    { cwd: web, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 },
  )
  const found = [...run.stdout.matchAll(/^(\S+?)\(\d+,\d+\): error (TS\d+): (.*)$/gm)]
  // `error TS…` without a file is the compiler or its settings failing, not a finding.
  if (run.status === null || /^error TS/m.test(run.stdout) || (run.status !== 0 && !found.length))
    throw new Error(`vue-tsc did not run properly: ${run.stderr || run.stdout.slice(0, 2000)}`)
  // A check that does not see a page would pass it.
  const listed = slash(run.stdout)
  for (const page of folders(env))
    for (const f of files(env, page).filter((f) => f.endsWith('.vue')))
      if (!listed.includes(`prototype/pages/${page}/${f}`)) throw new Error(`the template check does not see pages/${page}/${f}`)
  return (page) =>
    found
      .filter(([, file, , message]) => file.startsWith(`prototype/pages/${page}/`) && isPropFinding(message))
      .map(([, file, code, message]) =>
        `${file.slice(`prototype/pages/${page}/`.length)} ${code} ${message.split(' in type ')[0]}`.slice(0, 200),
      )
      .sort()
}

/** `sync` or `accept` of one copy, or `accept <page>` for a page's known template findings. Returns the exit code. */
export function update(env, command, target, movedTo) {
  const { root, pagesDir } = env
  const [page, ...rest] = target.split('/')
  const file = rest.join('/')
  if (!folders(env).includes(page)) throw new Error(`no page folder pages/${page}`)
  if (!file) {
    if (command !== 'accept') throw new Error('sync needs <page>/<file>')
    const found = (env.templates ?? templates)(env)(page)
    if (found.length) writeJson(knownPath(env, page), found)
    else rmSync(knownPath(env, page), { force: true })
    return 0
  }
  const meta = readJson(metaPath(env, page))
  const recorded = meta.copies?.[file]
  if (!recorded) throw new Error(`pages/${page}/page.json has no copies["${file}"]`)
  const copy = resolve(pagesDir, page, file)
  // Whatever page.json says, nothing outside the page's folder is written.
  if (!copy.startsWith(resolve(pagesDir, page) + sep)) throw new Error(`pages/${page}/page.json: "${file}" is outside the page folder`)
  // Repo paths are kept with forward slashes, however the new one was typed.
  const from = slash(movedTo ?? recorded)
  const source = read(resolve(root, from))
  if (source === undefined) throw new Error(`${from} is not there: pass its new path`)
  const base = `${copy}.base`
  // A marked-up copy is no reconciled copy, and merging into one only nests the markers.
  if (hasConflict(read(copy))) throw new Error(`${target} still has conflict markers: resolve them first`)
  const keep = () => {
    writeFileSync(base, source)
    writeJson(metaPath(env, page), { ...meta, copies: { ...meta.copies, [file]: from } })
  }
  if (command === 'accept') {
    keep()
    return 0
  }
  if (read(base) === undefined) throw new Error(`no base for ${target}`)
  const dir = mkdtempSync(join(tmpdir(), 'proto-sync-'))
  const temp = (label, text) => {
    writeFileSync(join(dir, label), text)
    return join(dir, label)
  }
  const merged = spawnSync(
    'git',
    [
      'merge-file', '-p', '--diff3', '-L', 'prototype', '-L', 'base', '-L', 'app',
      temp('ours', read(copy)),
      temp('base', rebase(read(base), recorded, inRepo(env, copy))),
      temp('theirs', rebase(source, from, inRepo(env, copy))),
    ],
    { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 },
  )
  rmSync(dir, { recursive: true, force: true })
  if (merged.status === null || merged.status > 127) throw new Error(merged.stderr)
  writeFileSync(copy, merged.stdout)
  console.log(`${target}: ${merged.status} conflict(s). Resolve, check, then: node upstream.mjs accept ${target}${movedTo ? ` ${movedTo}` : ''}`)
  return merged.status ? 1 : 0
}

/** Prints what is wrong and returns the exit code: 1 broken, 2 behind or stale (0 with allowBehind), else 0. */
export function report(env, allowBehind) {
  const { root, web, pagesDir } = env
  let broken = 0
  let behind = 0
  const fail = (message) => {
    broken++
    console.log(`broken  ${message}`)
  }
  const pages = folders(env)
  const appLocales = readdirSync(resolve(web, 'src/locales/zh-TW')).map((f) => readJson(resolve(web, 'src/locales/zh-TW', f)))
  const pageLocales = pages
    .filter((p) => existsSync(resolve(pagesDir, p, 'zh-TW.json')))
    .map((p) => [p, readJson(resolve(pagesDir, p, 'zh-TW.json'))])
  const sources = () => readdirSync(resolve(web, 'src'), { recursive: true }).map((f) => resolve(web, 'src', f))

  for (const clash of clashingKeys(pageLocales, appLocales)) fail(`clashing i18n key  ${clash}`)
  for (const page of pages) {
    const meta = existsSync(metaPath(env, page)) ? readJson(metaPath(env, page)) : undefined
    for (const problem of folderProblems(files(env, page), meta)) fail(`pages/${page}: ${problem}`)
    if (meta) for (const problem of metaProblems(meta)) fail(`pages/${page}/page.json: ${problem}`)
    for (const f of files(env, page).filter((f) => /\.(vue|ts)$/.test(f)))
      for (const key of missingKeys(read(resolve(pagesDir, page, f)), [...appLocales, ...pageLocales.map(([, m]) => m)]))
        fail(`missing i18n key  pages/${page}/${f}: ${key}`)
    for (const [file, from] of Object.entries(meta?.copies ?? {})) {
      // A key that leaves the folder is already reported above; it is not read.
      if (leavesFolder(file)) continue
      const copy = read(resolve(pagesDir, page, file))
      const base = read(resolve(pagesDir, page, `${file}.base`))
      if (base === undefined || copy === undefined) {
        fail(`pages/${page}/${file}: the copy or its .base is missing (accept ${page}/${file} writes the base)`)
        continue
      }
      if (hasConflict(copy)) fail(`pages/${page}/${file}: conflict markers (resolve them, then accept ${page}/${file})`)
      const source = read(resolve(root, from))
      // Only said: a new copy is the same too, until its design changes.
      if (source !== undefined && copy === rebase(source, from, `apps/web/prototype/pages/${page}/${file}`))
        console.log(`same    ${page}/${file}: no longer differs from ${from} (delete it, its .base and its line in page.json)`)
      else console.log(`ahead   ${page}/${file}: ${meta.ahead?.[file]}`)
      if (source === base) continue
      behind++
      if (source !== undefined) console.log(`behind  ${page}/${file}: ${from} changed`)
      else {
        const same = sources().find((f) => /\.(vue|ts)$/.test(f) && read(f) === base)
        console.log(`behind  ${page}/${file}: ${from} ${same ? `moved to ${inRepo(env, same)}` : 'is gone (deleted, or moved and edited)'}`)
      }
    }
  }
  const found = pages.some((p) => files(env, p).some((f) => f.endsWith('.vue'))) ? (env.templates ?? templates)(env) : () => []
  for (const page of pages) {
    const accepted = existsSync(knownPath(env, page)) ? readJson(knownPath(env, page)) : []
    for (const finding of found(page)) {
      const at = accepted.indexOf(finding)
      if (at >= 0) accepted.splice(at, 1)
      else fail(`template  pages/${page}/${finding}`)
    }
    // Left over, it would hide a later new finding with the same text.
    for (const finding of accepted) {
      behind++
      console.log(`stale   pages/${page}/known.json: ${finding} (accept ${page} rewrites the list)`)
    }
  }
  console.log(broken || behind ? `${broken} broken, ${behind} behind or stale` : `${pages.length} page folder(s), copies are current`)
  return broken ? 1 : behind && !allowBehind ? 2 : 0
}

const USAGE = `usage: node upstream.mjs [--allow-behind]
       node upstream.mjs sync <page>/<file> [path]
       node upstream.mjs accept <page>/<file> [path]
       node upstream.mjs accept <page>`

if (process.argv[1] && fileURLToPath(import.meta.url) === realpathSync(process.argv[1])) {
  const args = process.argv.slice(2)
  const [command, target, movedTo] = args
  const env = envFor(resolve(import.meta.dirname, '../../..'))
  if (command === 'sync' || command === 'accept') process.exitCode = update(env, command, target ?? '', movedTo)
  else if (args.every((a) => a === '--allow-behind')) process.exitCode = report(env, args.length > 0)
  else {
    console.error(`unknown argument: ${args.join(' ')}\n${USAGE}`)
    process.exitCode = 1
  }
}
