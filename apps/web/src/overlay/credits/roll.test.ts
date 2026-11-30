import { expect, it } from 'vitest'
import { rollSeconds } from './roll'

const none = { startedAt: '', endedAt: null, total: 0, raids: [], subs: [], bits: [], follows: [], redemptions: [], songs: [], chatters: [] }
const names = (n: number) => Array.from({ length: n }, (_, i) => ({ name: `v${i}`, value: null }))

it('rolls a moment plus a heading and a line per name, kinds with nobody left out, at most 3 minutes', () => {
  expect(rollSeconds(none)).toBe(6)
  expect(rollSeconds({ ...none, subs: names(3), follows: names(1) })).toBeCloseTo(6 + (2 + 3 + 2 + 1) * 0.8)
  expect(rollSeconds({ ...none, chatters: names(1000) })).toBe(180)
})
