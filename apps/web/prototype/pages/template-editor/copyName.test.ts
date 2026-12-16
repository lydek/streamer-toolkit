import { expect, it } from 'vitest'
import { copyName, copyOf, duplicate } from './store'

it.each([
  ['預設', [], '預設的副本'],
  ['預設', ['預設的副本'], '預設的副本 2'],
  ['預設', ['預設的副本', '預設的副本 2'], '預設的副本 3'],
  ['預設的副本', ['預設的副本'], '預設的副本 2'],
  ['預設的副本 2', ['預設的副本', '預設的副本 2'], '預設的副本 3'],
  ['預設的副本的副本', ['預設的副本'], '預設的副本 2'],
  ['預設', ['預設的副本', '預設的副本 3'], '預設的副本 2'],
  ['Neon', [], 'Neon 的副本'],
  ['Neon 的副本', ['Neon 的副本'], 'Neon 的副本 2'],
  ['Neon 2', [], 'Neon 2 的副本'],
  ['的副本', [], '的副本的副本'],
])('a copy of %s next to %j is %s', (name, taken, out) => {
  expect(copyName(name, taken)).toBe(out)
})

it('counts the templates already in the library', () => {
  const first = copyOf('chat', '預設')
  duplicate('chat:default', first)
  expect(first).toBe('預設的副本')
  expect(copyOf('chat', first)).toBe('預設的副本 2')
  expect(copyOf('alerts', '預設')).toBe('預設的副本')
})
