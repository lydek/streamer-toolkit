import { describe, expect, it } from 'vitest'
import { clockText, countdownText, durationText, formatLength, formatMinSec, shortClockText } from './clock'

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

describe('the other lengths', () => {
  it('writes m:ss without capping the minutes', () => {
    expect(formatMinSec(5)).toBe('0:05')
    expect(formatMinSec(292)).toBe('4:52')
    expect(formatMinSec(3_900)).toBe('65:00')
  })

  it('leaves a short time left empty when it is not known', () => {
    expect(shortClockText(NaN)).toBe('')
    expect(shortClockText(-1)).toBe('0:00')
    expect(shortClockText(90_900)).toBe('1:30')
  })

  it('adds the hours from an hour up, rounding down or to the nearest second', () => {
    expect(durationText(59_600)).toBe('0:59')
    expect(formatLength(59_600)).toBe('1:00')
    expect(durationText(5_025_000)).toBe('1:23:45')
    expect(formatLength(36_000_000)).toBe('10:00:00')
  })

  it('counts a started second down as a whole one', () => {
    expect(countdownText(500)).toBe('00:01')
    expect(countdownText(3_599_001)).toBe('1:00:00')
  })
})
