import { expect, it } from 'vitest'

// A page's styles stay loaded after leaving it, and a new chat line makes the browser look at every `:has()` rule
// again. A rule that then styles "any element here" (`:has(…) > :first-child`) restyles the whole chat list each time.
const sources = import.meta.glob<string>(['../**/*.vue', '../**/*.css'], { eager: true, query: '?raw', import: 'default' })
const HAS = String.raw`:has\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)`

it('what a :has() rule styles has a name: a class, an element or an attribute', () => {
  const rules = Object.entries(sources).flatMap(([path, source]) =>
    [...source.matchAll(new RegExp(`${HAS}([^,{}]*)`, 'g'))].map(([rule, styled]) => ({ rule: `${path}: ${rule.trim()}`, styled: styled!.trim() })),
  )
  // The scan found the rules, so an empty list means something.
  expect(rules.length).toBeGreaterThan(20)
  expect(rules.filter(({ styled }) => /(^|[\s>+~])(\*|:(first|last|nth|only)-)[^\s>+~]*$/.test(styled)).map(({ rule }) => rule)).toEqual([])
})

it('a chat line has no :has(): there are up to 1000 of them', () => {
  // Its comment may name it, with nothing between the brackets.
  expect(sources['./ChatLine.vue']!.includes('<style')).toBe(true)
  expect(sources['./ChatLine.vue']!.match(/:has\([^)]+\)/g)).toBeNull()
})
