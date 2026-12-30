// @vitest-environment jsdom
import { expect, it } from 'vitest'
import { applied, change, commit, setSize } from './editor'
import { IMPORTED, KINDS, type Kind, MAX_CSS_BYTES } from './model'
import { add, draftOf, duplicate, library, lookOf, remove, setAlertTemplate, shownOf } from './store'

it('sizes a part within its range, and leaves it when there was no width to measure by', () => {
  const st = structuredClone(lookOf('checkin:night'))
  const clean = structuredClone(st)
  for (const value of [0 / 0, 1 / 0, -1 / 0]) setSize(st, 'titleSize', value)
  // Not made a copy or marked as changed either.
  expect(st).toEqual(clean)
  setSize(st, 'titleSize', 30.4)
  expect(st.vals.titleSize).toBe(30)
  setSize(st, 'titleSize', 900)
  expect(st.vals.titleSize).toBe(48)
})

it('keeps what OBS shows of a template whose files broke, and is whole again once that is restored', () => {
  const st = draftOf('chat:neon')
  expect(st).toMatchObject({ errors: true, dirty: true })
  expect(st.hist).toHaveLength(1)
  applied(st)
  expect(st).toMatchObject({ errors: false, dirty: false })
  expect(library.entries['chat:neon']).not.toHaveProperty('errors')
})

it.each(Object.keys(IMPORTED) as Kind[])('imports a %s sample that has a look of its own', (kind) => {
  const { v = {} } = IMPORTED[kind]
  for (const [key, value] of Object.entries(v)) expect(KINDS[kind].defaults).toHaveProperty(key, expect.not.stringMatching(`^${value}$`))
})

it('gives a new template a first version for OBS, unless its files are broken', () => {
  add('chat:new', { name: 'new', v: { gap: 3 } }, 'chat:default')
  expect(library.entries['chat:new']!.fresh).toBe(false)
  expect(draftOf('chat:new')).toMatchObject({ dirty: false, hist: [{ snap: { vals: { gap: 3 } } }] })
  expect(shownOf('chat:new')!.vals.gap).toBe(3)

  add('chat:bad', { name: 'bad', errors: true }, 'chat:default')
  const copy = duplicate('chat:bad', 'copy')
  for (const key of ['chat:bad', copy]) {
    expect(library.entries[key]!.fresh).toBe(true)
    expect(shownOf(key)).toBeUndefined()
  }
})

it('gives a copy of a draft that cannot be applied no first version, whatever the reason', () => {
  add('chat:big', { name: 'big' }, 'chat:default')
  const st = draftOf('chat:big')
  st.css = 'a'.repeat(MAX_CSS_BYTES + 1)
  const css = duplicate('chat:big', 'copy')
  st.css = ''
  st.tall = true
  const tall = duplicate('chat:big', 'copy')
  for (const key of [css, tall]) {
    expect(library.entries[key]!.fresh).toBe(true)
    expect(shownOf(key)).toBeUndefined()
  }
  // The one it was made from goes on showing what it had.
  expect(shownOf('chat:big')).toBeDefined()
})

it('shows what was applied last outside the editor, not the draft', () => {
  const st = draftOf('chat:compact')
  const before = st.vals.gap
  // The first edit makes a copy, whose first version is the built-in one as it was.
  st.vals.gap = 17
  change(st)
  commit(st)
  expect(st.key).not.toBe('chat:compact')
  expect(shownOf(st.key)!.vals.gap).toBe(before)
  applied(st)
  expect(shownOf(st.key)!.vals.gap).toBe(17)
})

it('puts the alert kinds that used a deleted template back on the default', () => {
  add('alerts:mine', { name: 'mine' }, 'alerts:default')
  setAlertTemplate('raid', 'alerts:mine')
  setAlertTemplate('cheer', 'alerts:banner')
  remove('alerts:mine')
  expect(library.alertKinds).toEqual({ cheer: 'alerts:banner' })
  setAlertTemplate('cheer')
  expect(library.alertKinds).toEqual({})
})
