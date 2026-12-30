import { expect, it } from 'vitest'
import { copyName, copyOf, duplicate, navPath, wantedKey } from './store'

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

it('counts the editor as part of the page its template is picked on', () => {
  const at = (path: string, t?: string) => navPath({ path, query: { t } })
  expect(at('/template-editor', 'checkin:cafe')).toBe('/card-style')
  expect(at('/template-editor', 'alerts:default')).toBe('/alerts')
  for (const none of ['gone', 'constructor', '__proto__']) expect(at('/template-editor', none)).toBe('/chat')
  expect(at('/songs', 'checkin:cafe')).toBe('/songs')
})

it('opens the default of the same kind for a template that is gone', () => {
  expect(wantedKey('checkin:cafe')).toBe('checkin:cafe')
  expect(wantedKey('checkin:gone')).toBe('checkin:clean')
  expect(wantedKey('alerts:gone')).toBe('alerts:default')
  for (const t of [undefined, '', 'gone', 'other:gone', 'toString:x']) expect(wantedKey(t)).toBe('chat:default')
})
