// @vitest-environment jsdom
import { expect, it } from 'vitest'
import { setSize } from './editor'
import { lookOf } from './store'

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
