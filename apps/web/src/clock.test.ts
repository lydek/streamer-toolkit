import { describe, expect, it } from 'vitest'
import { clockText } from './clock'

describe('clockText', () => {
  it.each([
    [0, '0:00:00'],
    [59_900, '0:00:59'],
    [3_600_000, '1:00:00'],
    [-5_000, '0:00:00'],
    [NaN, '0:00:00'],
    [Infinity, '0:00:00'],
  ])('%d ms is %s', (ms, text) => {
    expect(clockText(ms)).toBe(text)
  })
})
