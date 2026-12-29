// @vitest-environment node
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { ESLint } from 'eslint'
import { build } from 'vite'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import app from '../vite.config.ts'
import { replaceCopies } from './vite.config.ts'
import { clashingKeys, envFor, folderProblems, isPropFinding, metaProblems, missingKeys, rebase, report, update } from './upstream.mjs'

describe('upstream.mjs', () => {
  it('points a copy’s relative imports at the same app files', () => {
    const source = `import './x.css'\nimport A from './A.vue'\nimport { b } from '../b'\nconst C = () => import('./C.vue')`
    expect(rebase(source, 'apps/web/src/admin/P.vue', 'apps/web/prototype/pages/p/Page.vue')).toBe(
      `import '../../../src/admin/x.css'\nimport A from '../../../src/admin/A.vue'\nimport { b } from '../../../src/b'\n` +
        `const C = () => import('../../../src/admin/C.vue')`,
    )
  })

  it('rebases template literals and globs, from a path typed with backslashes', () => {
    const source = "import(`./Dialog.vue`)\nimport.meta.glob<T>('./x/*.ts')"
    expect(rebase(source, 'apps\\web\\src\\admin\\P.vue', 'apps/web/prototype/pages/p/Page.vue')).toBe(
      "import(`../../../src/admin/Dialog.vue`)\nimport.meta.glob<T>('../../../src/admin/x/*.ts')",
    )
  })

  it('rebases every pattern of a glob list and one that starts on the next line', () => {
    const source = "import.meta.glob(['./a/*.ts', '!./a/x.ts'])\nimport.meta.glob(\n  './b/*.ts',\n)\nimport(\n  './C.vue'\n)"
    expect(rebase(source, 'apps/web/src/admin/P.vue', 'apps/web/prototype/pages/p/Page.vue')).toBe(
      "import.meta.glob(['../../../src/admin/a/*.ts', '!../../../src/admin/a/x.ts'])\n" +
        "import.meta.glob(\n  '../../../src/admin/b/*.ts',\n)\nimport(\n  '../../../src/admin/C.vue'\n)",
    )
  })

  it('rebases a stylesheet’s relative url() too', () => {
    const source = '.a { background: url(./a.png) }\n.b { background: url("../b.png") url(data:x) url(https://x/y.png) }'
    expect(rebase(source, 'apps/web/src/admin/style.css', 'apps/web/prototype/pages/p/style.css')).toBe(
      '.a { background: url(../../../src/admin/a.png) }\n.b { background: url("../../../src/b.png") url(data:x) url(https://x/y.png) }',
    )
  })

  it('reports a page nothing would show', () => {
    expect(folderProblems(['Page.vue', 'page.json', 'Dialog.vue'])).toEqual([])
    expect(folderProblems(['fake.ts', 'zh-TW.json'])).toEqual([])
    for (const files of [['Page.vue'], ['Dialog.vue']]) expect(folderProblems(files)).toHaveLength(1)
    expect(folderProblems(['page.json'], { route: '/x' })).toHaveLength(1)
    expect(folderProblems(['page.json', 'Page.vue'], {})).toHaveLength(1)
    // No route: copies only.
    const copies = { 'Bar.vue': 'apps/web/src/admin/AppBar.vue' }
    expect(folderProblems(['page.json', 'Bar.vue'], { copies })).toEqual([])
    expect(folderProblems(['page.json', 'Bar.vue', 'New.vue'], { copies })).toEqual([])
    expect(folderProblems(['page.json', 'New.vue'], {})).toHaveLength(1)
    expect(metaProblems({ fate: 'app', copies, ahead: { 'Bar.vue': 'More.' } })).toEqual([])
    expect(metaProblems({ fate: 'app' })).toHaveLength(1)
  })

  it('asks what each copy has more than the app, and for nothing else', () => {
    const copies = { 'Bar.vue': 'apps/web/src/admin/AppBar.vue' }
    for (const ahead of [undefined, {}, { 'Bar.vue': ' ' }, { 'Bar.vue': 1 }])
      expect(metaProblems({ fate: 'app', copies, ahead })).toEqual([expect.stringContaining('ahead["Bar.vue"] must say')])
    expect(metaProblems({ fate: 'app', copies, ahead: { 'Bar.vue': 'More.', 'Gone.vue': 'More.' } })).toEqual([expect.stringContaining('ahead["Gone.vue"] is no copy')])
  })

  it('reports keys no locale has, keys two pages disagree on and a bad page.json', () => {
    const locales = [{ a: { b: '1' } }]
    expect(missingKeys(`t('a.b') t(\`a.\${x}\`) t('a.c') t("a.d")`, locales)).toEqual(['a.c', 'a.d'])
    expect(
      clashingKeys([
        ['one', { a: { b: '1', c: '2' } }],
        ['two', { a: { b: '1', c: '3' } }],
      ]),
    ).toEqual(['a.c: one and two'])
    // Text where others have a group, and the other way round; replacing the app's text is fine.
    expect(clashingKeys([['one', { copy: 'x' }], ['two', { copy: { title: 'y' } }]])).toEqual(['copy.title: one and two'])
    expect(clashingKeys([['one', { a: 'x' }]], locales)).toEqual(['a: app and one'])
    expect(clashingKeys([['one', { a: { b: '9' } }]], locales)).toEqual([])
    expect(metaProblems({ route: '/x', fate: 'app' })).toEqual([])
    expect(metaProblems({ route: 'x' })).toHaveLength(2)
  })
})

describe('the template check', () => {
  it('ignores data- and aria- attributes, which are never a component’s props', () => {
    expect(isPropFinding("Object literal may only specify known properties, and ''data-x'' does not exist")).toBe(false)
    expect(isPropFinding("Object literal may only specify known properties, and ''aria-label'' does not exist")).toBe(false)
    expect(isPropFinding("Object literal may only specify known properties, and 'severity' does not exist")).toBe(true)
  })

  it('knows them by the camelCase name vue-tsc gives them, and only by that', () => {
    expect(isPropFinding("Object literal may only specify known properties, and 'dataBot' does not exist")).toBe(false)
    expect(isPropFinding("Object literal may only specify known properties, and 'ariaLabel' does not exist")).toBe(false)
    expect(isPropFinding("Object literal may only specify known properties, and 'database' does not exist")).toBe(true)
    expect(isPropFinding("Object literal may only specify known properties, and 'variant' does not exist")).toBe(true)
  })
})

describe('upstream.mjs on a repo', () => {
  const FILE = 'apps/web/src/admin/Foo.ts'
  const text = (...lines) => `${lines.join('\n')}\n`
  let dir
  let env
  let found
  const put = (path, content) => {
    mkdirSync(dirname(`${dir}/${path}`), { recursive: true })
    writeFileSync(`${dir}/${path}`, content)
  }
  const get = (path) => readFileSync(`${dir}/${path}`, 'utf8').replaceAll('\r\n', '\n')
  const meta = (copies) => put('apps/web/prototype/pages/p/page.json', JSON.stringify({ fate: 'app', copies, ahead: Object.fromEntries(Object.keys(copies).map((k) => [k, 'More.'])) }))
  const copy = 'apps/web/prototype/pages/p/Foo.ts'
  beforeEach(() => {
    vi.spyOn(console, 'log').mockImplementation(() => {})
    dir = mkdtempSync(join(tmpdir(), 'proto-upstream-')).replaceAll('\\', '/')
    found = []
    env = envFor(dir, () => () => found)
    put('apps/web/src/locales/zh-TW/a.json', '{}')
    for (const path of [FILE, copy, `${copy}.base`]) put(path, text('one', 'two', 'three'))
    meta({ 'Foo.ts': FILE })
  })
  afterEach(() => {
    vi.restoreAllMocks()
    rmSync(dir, { recursive: true, force: true })
  })

  it('merges what the app changed into the copy, then is current once accepted', () => {
    expect(report(env, false)).toBe(0)
    put(FILE, text('one app', 'two', 'three'))
    put(copy, text('one', 'two', 'three mine'))
    expect(report(env, false)).toBe(2)
    expect(report(env, true)).toBe(0)
    expect(update(env, 'sync', 'p/Foo.ts')).toBe(0)
    expect(get(copy)).toBe(text('one app', 'two', 'three mine'))
    expect(update(env, 'accept', 'p/Foo.ts')).toBe(0)
    expect(get(`${copy}.base`)).toBe(text('one app', 'two', 'three'))
    expect(report(env, false)).toBe(0)
  })

  it('names a copy that no longer differs from the app, its imports aside', () => {
    const said = () => console.log.mock.calls.flat().filter((line) => line.startsWith('same '))
    put(FILE, text("import { a } from './a'", 'one'))
    put(`${copy}.base`, text("import { a } from './a'", 'one'))
    put(copy, text("import { a } from '../../../src/admin/a'", 'one mine'))
    report(env, false)
    expect(said()).toEqual([])
    put(copy, text("import { a } from '../../../src/admin/a'", 'one'))
    expect(report(env, false)).toBe(0)
    expect(said()).toEqual([expect.stringContaining('p/Foo.ts')])
  })

  it('keeps a conflict marked, calls the copy broken and does not accept it until resolved', () => {
    put(FILE, text('one', 'two app', 'three'))
    put(copy, text('one', 'two mine', 'three'))
    expect(update(env, 'sync', 'p/Foo.ts')).toBe(1)
    expect(get(copy)).toMatch(/^<{7} prototype$/m)
    // Broken, not merely behind: --allow-behind does not pass it.
    expect(report(env, true)).toBe(1)
    expect(() => update(env, 'accept', 'p/Foo.ts')).toThrow('conflict markers')
    expect(() => update(env, 'sync', 'p/Foo.ts')).toThrow('conflict markers')
    expect(get(`${copy}.base`)).toBe(text('one', 'two', 'three'))
    put(copy, text('one', 'two both', 'three'))
    expect(update(env, 'accept', 'p/Foo.ts')).toBe(0)
    expect(report(env, false)).toBe(0)
  })

  it('finds a conflict marker inside a template too', () => {
    put(FILE, '<template>\n  <a />\n</template>\n')
    put(copy, '<template>\n<<<<<<< prototype\n  <b />\n=======\n  <a />\n>>>>>>> app\n</template>\n')
    put(`${copy}.base`, '<template>\n  <a />\n</template>\n')
    expect(report(env, true)).toBe(1)
  })

  it('refuses a copies key that leaves the page folder', () => {
    for (const key of ['../../../src/admin/Foo.ts', '/etc/x', 'C:/x', 'a\\b', 'a/../../b'])
      expect(metaProblems({ fate: 'app', copies: { [key]: FILE }, ahead: { [key]: 'More.' } })).toHaveLength(1)
    expect(metaProblems({ fate: 'app', copies: { 'a/b.ts': FILE }, ahead: { 'a/b.ts': 'More.' } })).toEqual([])
    meta({ '../../../src/admin/Foo.ts': FILE })
    put(`${FILE}.base`, text('one', 'two', 'three'))
    expect(() => update(env, 'sync', 'p/../../../src/admin/Foo.ts')).toThrow('outside the page folder')
    expect(() => update(env, 'accept', 'p/../../../src/admin/Foo.ts')).toThrow('outside the page folder')
    expect(get(FILE)).toBe(text('one', 'two', 'three'))
    expect(report(env, true)).toBe(1)
  })

  it('reports a known finding nothing reports any more, so a new one cannot hide behind it', () => {
    put('apps/web/prototype/pages/p/Bar.vue', '<template><main /></template>\n')
    put('apps/web/prototype/pages/p/known.json', JSON.stringify(['Bar.vue TS1 old']))
    expect(report(env, false)).toBe(2)
    expect(report(env, true)).toBe(0)
    found = ['Bar.vue TS1 old']
    expect(report(env, false)).toBe(0)
    found = ['Bar.vue TS1 old', 'Bar.vue TS2 new']
    expect(report(env, true)).toBe(1)
    // accept <page> makes the known findings exactly today's.
    found = ['Bar.vue TS2 new']
    expect(update(env, 'accept', 'p')).toBe(0)
    expect(JSON.parse(get('apps/web/prototype/pages/p/known.json'))).toEqual(['Bar.vue TS2 new'])
    expect(report(env, false)).toBe(0)
    found = []
    expect(update(env, 'accept', 'p')).toBe(0)
    expect(report(env, false)).toBe(0)
  })

  it('exits 1 with the usage on a mistyped sub-command or option', () => {
    for (const args of [['acept', 'p/Foo.ts'], ['--allow-behnd'], ['--allow-behind', 'sync']]) {
      const run = spawnSync(process.execPath, [resolve(import.meta.dirname, 'upstream.mjs'), ...args], { encoding: 'utf8' })
      expect(run.status).toBe(1)
      expect(run.stderr).toContain('usage:')
    }
  })
})

describe('the app build', () => {
  const web = resolve(import.meta.dirname, '..').replaceAll('\\', '/')
  const config = app({ command: 'build', mode: 'production' })
  const guard = config.plugins.find((p) => p.name === 'no-prototype')
  const entry = `${web}/src/admin/guarded-entry.ts`
  // A real build of one made-up app module, with the app's guard.
  const run = (code) =>
    build({
      configFile: false,
      root: web,
      logLevel: 'silent',
      plugins: [{ name: 'entry', resolveId: (id) => (id === entry ? id : null), load: (id) => (id === entry ? code : null) }, guard],
      worker: config.worker,
      build: { write: false, rollupOptions: { input: entry } },
    })

  it('fails on a prototype file taken as a module or as an asset', { timeout: 60_000 }, async () => {
    await expect(run("import '../../prototype/world.ts'")).rejects.toThrow('must not import the prototype')
    // Small enough to be inlined, and large enough to be written out.
    for (const file of ['env.d.ts', 'world.ts', 'admin/index.html', 'world.ts?no-inline'])
      await expect(run(`console.log(new URL('../../prototype/${file}', import.meta.url).href)`)).rejects.toThrow('must not import the prototype')
    await expect(run("console.log(new URL('../i18n.ts', import.meta.url).href)")).resolves.toBeDefined()
  })

  // A worker is bundled in a pass of its own, which only the worker plugins see.
  it('fails on a prototype file reached through a worker', { timeout: 60_000 }, async () => {
    const world = '../../prototype/world.ts'
    for (const code of [
      `new Worker(new URL(\`${world}\`, import.meta.url), { type: 'module' })`,
      `new Worker(new URL('${world}', import.meta.url), { type: 'module' })`,
      `new SharedWorker(new URL('${world}', import.meta.url), { type: 'module' })`,
      `import W from '${world}?worker'\nnew W()`,
      `import W from '${world}?sharedworker'\nnew W()`,
      `import W from '${world}?worker&inline'\nnew W()`,
    ])
      await expect(run(code)).rejects.toThrow('must not import the prototype')
    await expect(run("new Worker(new URL('../i18n.ts', import.meta.url), { type: 'module' })")).resolves.toBeDefined()
    await expect(run("import W from '../i18n.ts?worker'\nnew W()")).resolves.toBeDefined()
  })

  it('fails on a prototype stylesheet pulled in by a CSS @import', { timeout: 60_000 }, async () => {
    const sheet = `${web}/src/admin/guarded.css`
    const css = (rule) =>
      build({
        configFile: false,
        root: web,
        logLevel: 'silent',
        plugins: [
          {
            name: 'entry',
            resolveId: (id) => (id === entry || id === sheet ? id : null),
            load: (id) => (id === entry ? `import '${sheet}'` : id === sheet ? rule : null),
          },
          guard,
        ],
        build: { write: false, rollupOptions: { input: entry } },
      })
    await expect(css('@import "../../prototype/many-switch.css";')).rejects.toThrow('must not import the prototype')
    // Spellings a text scan misses, and a path in other letters (Windows ignores the case).
    for (const rule of [
      '@import/**/"../../prototype/many-switch.css";',
      '@import URL("../../prototype/many-switch.css");',
      '@import "../../PROTOTYPE/many-switch.css";',
    ])
      await expect(css(rule)).rejects.toThrow('must not import the prototype')
    await expect(css('@import "./style.css";')).resolves.toBeDefined()
  })
})

describe('the app never imports the prototype', () => {
  const eslint = new ESLint({ cwd: resolve(import.meta.dirname, '..') })
  const errors = async (code, filePath) => (await eslint.lintText(code, { filePath }))[0].errorCount

  it('is a lint error in app code, static or dynamic', { timeout: 60_000 }, async () => {
    expect(await errors("import '../../prototype/world'\n", 'src/admin/x.ts')).toBe(1)
    expect(await errors("export { publish } from '../../prototype/world'\n", 'src/admin/x.ts')).toBe(1)
    expect(await errors("export const x = () => import('../../prototype/world')\n", 'src/admin/x.ts')).toBe(1)
    expect(await errors('export const x = () => import(`../../prototype/world`)\n', 'src/admin/x.ts')).toBe(1)
    expect(await errors("export const x = import.meta.glob('../../prototype/*.ts')\n", 'src/admin/x.ts')).toBe(1)
    expect(await errors("export const x = new URL('../../prototype/world.ts', import.meta.url)\n", 'src/admin/x.ts')).toBe(1)
    expect(await errors('export const x = new URL(`../../prototype/world.ts`, import.meta.url)\n', 'src/admin/x.ts')).toBe(1)
    expect(await errors("export const x = new Worker(new URL('../../prototype/world.ts', import.meta.url))\n", 'src/admin/x.ts')).toBe(1)
    expect(await errors('export const x = new SharedWorker(new URL(`../../prototype/world.ts`, import.meta.url))\n', 'src/admin/x.ts')).toBe(1)
    expect(await errors("import W from '../../prototype/world.ts?worker'\nexport const x = new W()\n", 'src/admin/x.ts')).toBe(1)
    expect(await errors("import W from '../../prototype/world.ts?sharedworker'\nexport const x = new W()\n", 'src/admin/x.ts')).toBe(1)
    expect(await errors("import '../prototype/world'\n", 'e2e/x.ts')).toBe(1)
    expect(await errors("import './world'\n", 'prototype/x.ts')).toBe(0)
    // Every page is Page.vue in its own folder.
    expect(await errors('<template><main /></template>\n', 'prototype/pages/x/Page.vue')).toBe(0)
  })
})

describe('copies', () => {
  const tree = (copied) => {
    const dir = mkdtempSync(join(tmpdir(), 'proto-copies-')).replaceAll('\\', '/')
    const put = (path, text) => {
      mkdirSync(dirname(`${dir}/${path}`), { recursive: true })
      writeFileSync(`${dir}/${path}`, text)
    }
    put('app/entry.js', "import name from './part.js'\nglobalThis.name = name")
    put('app/part.js', "export default 'from-the-app'")
    for (const page of copied) {
      put(`apps/web/prototype/pages/${page}/page.json`, JSON.stringify({ fate: 'app', copies: { 'part.js': 'app/part.js' } }))
      put(`apps/web/prototype/pages/${page}/part.js`, "export default 'from-the-copy'")
    }
    return dir
  }
  it('stand in for their source wherever it is imported', { timeout: 60_000 }, async () => {
    const dir = tree(['one'])
    const out = await build({
      configFile: false,
      root: dir,
      logLevel: 'silent',
      plugins: [replaceCopies(`${dir}/apps/web/prototype/pages`)],
      build: { write: false, rollupOptions: { input: `${dir}/app/entry.js` } },
    })
    expect(out.output[0].code).toContain('from-the-copy')
    expect(out.output[0].code).not.toContain('from-the-app')
    rmSync(dir, { recursive: true, force: true })
  })
  // Windows paths ignore case, so an import spelled in other letters is the same file.
  it.skipIf(process.platform !== 'win32')('are found whatever the case of the import', { timeout: 60_000 }, async () => {
    const dir = tree(['one'])
    writeFileSync(`${dir}/app/entry.js`, "import name from './PART.js'\nglobalThis.name = name")
    const out = await build({
      configFile: false,
      root: dir,
      logLevel: 'silent',
      plugins: [replaceCopies(`${dir}/apps/web/prototype/pages`)],
      build: { write: false, rollupOptions: { input: `${dir}/app/entry.js` } },
    })
    expect(out.output[0].code).toContain('from-the-copy')
    rmSync(dir, { recursive: true, force: true })
  })
  // The project may be opened through a subst drive or a junction; Vite's ids are real paths.
  it('are found when the project is opened through a junction', { timeout: 60_000 }, async () => {
    const dir = tree(['one'])
    const link = `${dir}-link`
    symlinkSync(dir, link, 'junction')
    const out = await build({
      configFile: false,
      root: link,
      logLevel: 'silent',
      plugins: [replaceCopies(`${link}/apps/web/prototype/pages`)],
      build: { write: false, rollupOptions: { input: `${link}/app/entry.js` } },
    })
    expect(out.output[0].code).toContain('from-the-copy')
    rmSync(link, { force: true })
    rmSync(dir, { recursive: true, force: true })
  })
  it('warn when a build never uses them', { timeout: 60_000 }, async () => {
    const dir = tree(['one'])
    writeFileSync(`${dir}/app/entry.js`, "globalThis.name = 'alone'")
    const logs = []
    await build({
      configFile: false,
      root: dir,
      logLevel: 'silent',
      plugins: [replaceCopies(`${dir}/apps/web/prototype/pages`)],
      build: { write: false, rollupOptions: { input: `${dir}/app/entry.js`, onLog: (_level, log) => logs.push(log.message) } },
    })
    expect(logs.join('\n')).toContain('pages/one/part.js is not used by this build')
    rmSync(dir, { recursive: true, force: true })
  })
  it('skips a source that is gone and says so', () => {
    const dir = tree(['one'])
    rmSync(`${dir}/app/part.js`)
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    expect(() => replaceCopies(`${dir}/apps/web/prototype/pages`)).not.toThrow()
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('lists app/part.js for part.js, which is not there'))
    warn.mockRestore()
    rmSync(dir, { recursive: true, force: true })
  })
  it('cannot replace one file twice', () => {
    const dir = tree(['one', 'two'])
    expect(() => replaceCopies(`${dir}/apps/web/prototype/pages`)).toThrow('copied twice')
    rmSync(dir, { recursive: true, force: true })
  })
})
