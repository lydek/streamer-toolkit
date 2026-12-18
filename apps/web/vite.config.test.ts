import { describe, expect, it } from 'vitest'
import { woff2Icons } from './vite.config'

type Decl = { prop: string; value: string; remove(): void }

/** A stylesheet of font-face rules, as much of postcss's root as the plugin touches. */
function sheet(file: string, faces: [string, string][][]) {
  const rules = faces.map((pairs) => {
    const decls: Decl[] = pairs.map(([prop, value]) => ({ prop, value, remove() { decls.splice(decls.indexOf(this), 1) } }))
    return decls
  })
  const root = {
    source: { input: { file } },
    walkAtRules: (_: string, visit: (rule: { walkDecls(f: (d: Decl) => void): void }) => void) =>
      rules.forEach((decls) => visit({ walkDecls: (f) => [...decls].forEach(f) })),
  }
  return { root, rules }
}

const SRC = "url(a.eot) format('embedded-opentype'), url(a.woff2) format('woff2')"

describe('woff2Icons', () => {
  it('keeps only the woff2 source of the openicons font', () => {
    const { root, rules } = sheet('openicons.css', [[['font-family', "'openicons'"], ['src', 'url(a.eot)'], ['src', SRC]]])
    woff2Icons.Once(root)
    expect(rules[0].map((d) => d.value)).toEqual(["'openicons'", "url(a.woff2) format('woff2')"])
  })

  it('refuses the icon stylesheet when its font-face is gone', () => {
    const { root } = sheet('node_modules/openicons/openicons.css', [[['font-family', 'other'], ['src', SRC]]])
    expect(() => woff2Icons.Once(root)).toThrow(/no openicons/)
  })

  it('leaves other stylesheets alone', () => {
    const { root } = sheet('app.css', [])
    expect(() => woff2Icons.Once(root)).not.toThrow()
  })
})
