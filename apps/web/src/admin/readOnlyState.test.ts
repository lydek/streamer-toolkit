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

// The same for a module's own ref handed out by a function: `return x` or `return { x }`.
const OWN = /^(?:const|let)\s+(\w+)\s*=\s*(?:ref|reactive|shallowRef|shallowReactive)\s*(?:<[^(]*>)?\s*\(/gm
const handedOut = (text: string) =>
  [...text.matchAll(OWN)].map((m) => m[1]).filter((name) => new RegExp(`return ${name}\\s*(?:\\n|$)|return \\{(?:[^}]*,)?\\s*(?:\\w+:\\s*)?${name}\\s*[,}]`).test(text))

it('returns no writable module ref from a function of src/admin', () => {
  expect(handedOut('const a = ref(1)\nfunction f() {\n  return a\n}')).toEqual(['a'])
  expect(handedOut('const a = ref<string>()\nfunction f() {\n  return { b, a }\n}')).toEqual(['a'])
  expect(handedOut('const a = ref(1)\nfunction f() {\n  return { a: readonly(a), b: a.value }\n}')).toEqual([])
  const found = Object.entries(sources).flatMap(([path, text]) => handedOut(text).map((name) => `${path}: ${name}`))
  expect(found).toEqual([])
})
