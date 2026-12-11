// @vitest-environment node
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { ESLint } from 'eslint'
import { build } from 'vite'
import { describe, expect, it } from 'vitest'
import app from '../vite.config.ts'
import { replaceCopies } from './vite.config.ts'
import { clashingKeys, folderProblems, isPropFinding, metaProblems, missingKeys, rebase } from './upstream.mjs'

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
    expect(metaProblems({ fate: 'app', copies })).toEqual([])
    expect(metaProblems({ fate: 'app' })).toHaveLength(1)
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
})

describe('the app build', () => {
  const web = resolve(import.meta.dirname, '..').replaceAll('\\', '/')
  const guard = app({ command: 'build', mode: 'production' }).plugins.find((p) => p.name === 'no-prototype')
  const entry = `${web}/src/admin/guarded-entry.ts`
  // A real build of one made-up app module, with the app's guard.
  const run = (code) =>
    build({
      configFile: false,
      root: web,
      logLevel: 'silent',
      plugins: [{ name: 'entry', resolveId: (id) => (id === entry ? id : null), load: (id) => (id === entry ? code : null) }, guard],
      build: { write: false, rollupOptions: { input: entry } },
    })

  it('fails on a prototype file taken as a module or as an asset', { timeout: 60_000 }, async () => {
    await expect(run("import '../../prototype/world.ts'")).rejects.toThrow('must not import the prototype')
    // Small enough to be inlined, and large enough to be written out.
    for (const file of ['env.d.ts', 'world.ts', 'admin/index.html', 'world.ts?no-inline'])
      await expect(run(`console.log(new URL('../../prototype/${file}', import.meta.url).href)`)).rejects.toThrow('must not import the prototype')
    await expect(run("console.log(new URL('../i18n.ts', import.meta.url).href)")).resolves.toBeDefined()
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
  it('cannot replace one file twice', () => {
    const dir = tree(['one', 'two'])
    expect(() => replaceCopies(`${dir}/apps/web/prototype/pages`)).toThrow('copied twice')
    rmSync(dir, { recursive: true, force: true })
  })
})
