import { describe, expect, it } from 'vitest'
import { businessDay } from './checkins'

describe('businessDay', () => {
  it('is the date in the check-in time zone, not the computer’s', () => {
    // 2026-11-28 20:00 UTC is 11-29 04:00 in Taipei and still 11-28 in New York.
    const at = new Date('2026-11-28T20:00:00Z')
    expect(businessDay('Asia/Taipei', 0, at)).toBe('2026-11-29')
    expect(businessDay('America/New_York', 0, at)).toBe('2026-11-28')
  })

  it('counts from the reset hour: before it, it is still the day before', () => {
    // 05:59 and 06:00 in Taipei.
    expect(businessDay('Asia/Taipei', 6, new Date('2026-11-28T21:59:00Z'))).toBe('2026-11-28')
    expect(businessDay('Asia/Taipei', 6, new Date('2026-11-28T22:00:00Z'))).toBe('2026-11-29')
  })

  it('rolls back across a month and a year', () => {
    // 2027-01-01 03:00 in Taipei, reset at 06:00.
    expect(businessDay('Asia/Taipei', 6, new Date('2026-12-31T19:00:00Z'))).toBe('2026-12-31')
    // 2026-03-01 01:00 in Taipei.
    expect(businessDay('Asia/Taipei', 4, new Date('2026-02-28T17:00:00Z'))).toBe('2026-02-28')
  })

  it('throws on a zone the browser does not know, so the caller can fall back', () => {
    expect(() => businessDay('Not/AZone', 0)).toThrow(RangeError)
  })
})
