import { expect, it } from 'vitest'
import overlayJson from '../locales/zh-TW/overlay.json?raw'

// Overlay code, not its tests: the test setup gives the shared instance every locale file, so check the file itself.
const sources = import.meta.glob<string>(['./**/*.ts', './**/*.vue', '!./**/*.test.ts'], { eager: true, query: '?raw', import: 'default' })
// All app code, to follow an overlay's imports outside this folder.
const app = import.meta.glob<string>(['../**/*.ts', '../**/*.vue', '!../**/*.test.ts', '!../**/*.d.ts'], { eager: true, query: '?raw', import: 'default' })

// The raw file: the precompiled import turns each message into an object too.
const overlay: unknown = JSON.parse(overlayJson)

function at(path: string): unknown {
  return path.split('.').reduce<unknown>((node, part) => (node as Record<string, unknown> | undefined)?.[part], overlay)
}

it('finds every text key an overlay uses in the overlay-only messages', () => {
  const keys = new Set<string>()
  const prefixes = new Set<string>()
  for (const text of Object.values(sources)) {
    for (const [, , key] of text.matchAll(/\bt\(\s*(['"])((?:(?!\1).)+)\1/g)) keys.add(key)
    for (const [, key, dynamic] of text.matchAll(/\bt\(\s*`([^`$]*)(\$\{)?/g)) (dynamic ? prefixes : keys).add(key)
  }
  // Forms the scan cannot read: a key from a variable, <i18n-t>, te(), tm(), rt().
  const unread = Object.entries(sources).flatMap(([file, text]) =>
    [...text.matchAll(/\bt\(\s*(?![`'"])|<i18n-t\b|\b(?:te|tm|rt)\(/g)].map((m) => `${file}: ${m[0]}`))
  expect(unread).toEqual([])
  // Guards the scan itself: today there are 7 fixed keys and 5 built from a value.
  expect(keys.size).toBeGreaterThanOrEqual(7)
  expect(prefixes.size).toBeGreaterThanOrEqual(5)
  expect([...keys].filter((k) => typeof at(k) !== 'string')).toEqual([])
  // `overlay.polls.${status}`: the group is in overlay.json, and overlay.json alone owns its namespace (locales.test.ts).
  expect([...prefixes].filter((p) => !p.endsWith('.') || typeof at(p.slice(0, -1)) !== 'object')).toEqual([])
})

it('keeps overlays off the admin window code and its full locale', () => {
  const code = new Map(Object.entries(app).map(([file, text]) => [new URL(file, 'file:///src/overlay/').pathname, text]))
  const resolve = (path: string) => [path, `${path}.ts`, `${path}.vue`, `${path}/index.ts`].find((p) => code.has(p))
  // Every module an overlay page loads, following value imports (not `import type`) from each main.ts.
  const seen = new Set([...code.keys()].filter((p) => /^\/src\/overlay\/[^/]+\/main\.ts$/.test(p)))
  for (const file of seen) {
    const text = code.get(file)!
    const specs = text.matchAll(/^\s*(?:import|export)\s+(?!type\b)(?:[^'";]*?\bfrom\s*)?'(\.[^']+)'|\bimport\(\s*'(\.[^']+)'\s*\)/gm)
    for (const [, spec, lazy] of specs) {
      const found = resolve(new URL(spec ?? lazy, `file://${file}`).pathname)
      if (found) seen.add(found)
    }
  }
  expect(seen).toContain('/src/clock.ts')
  expect(seen).toContain('/src/overlay/i18n.ts')
  expect([...seen].filter((p) => p.startsWith('/src/admin/') || p === '/src/i18n.ts')).toEqual([])
})
