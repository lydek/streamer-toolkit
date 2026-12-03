import { expect, it } from 'vitest'

// Shared admin state is changed only through its module's functions; an exported ref or reactive is writable
// from any component. Export `readonly(x)` or a `computed` instead (see drawer.ts).
const sources = import.meta.glob<string>(['./**/*.ts', '!./**/*.test.ts'], { eager: true, query: '?raw', import: 'default' })
const WRITABLE = /export\s+(?:const|let)\s+\w+\s*=\s*(?:ref|reactive|shallowRef|shallowReactive)\s*(?:<[^(]*>)?\s*\(/

it('exports no writable ref or reactive from src/admin', () => {
  expect(Object.keys(sources).length).toBeGreaterThan(10)
  const found = Object.entries(sources)
    .filter(([, text]) => WRITABLE.test(text))
    .map(([path]) => path)
  expect(found).toEqual([])
})
