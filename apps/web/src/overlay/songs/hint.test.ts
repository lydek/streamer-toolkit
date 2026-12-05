import { expect, it } from 'vitest'
import { daysAgo } from './hint'

it('counts calendar days in the local time zone, so a song sung before midnight was yesterday', () => {
  const at = (d: number, h: number, m: number) => new Date(2026, 11, d, h, m)
  expect(daysAgo(at(4, 23, 50).toISOString(), at(5, 0, 10))).toBe(1)
  expect(daysAgo(at(5, 0, 5).toISOString(), at(5, 23, 55))).toBe(0)
  expect(daysAgo(at(2, 12, 0).toISOString(), at(5, 9, 0))).toBe(3)
  // A clock set back, or a time that does not parse, is today.
  expect(daysAgo(at(6, 12, 0).toISOString(), at(5, 12, 0))).toBe(0)
  expect(daysAgo('nope', at(5, 12, 0))).toBe(0)
})
