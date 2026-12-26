import { expect, it } from 'vitest'
import { perRowChoices } from './perRow'

it('offers only rows that fill up', () => {
  expect(perRowChoices(20, 20)).toEqual([1, 2, 4, 5, 10, 20])
  expect(perRowChoices(60, 20)).toEqual([1, 2, 3, 4, 5, 6, 10, 12, 15, 20])
  expect(perRowChoices(23, 20)).toEqual([1])
})

it('keeps the saved per-row when it no longer fills the rows', () => {
  expect(perRowChoices(23, 20, 5)).toEqual([1, 5])
  expect(perRowChoices(20, 20, 5)).toEqual([1, 2, 4, 5, 10, 20])
})
