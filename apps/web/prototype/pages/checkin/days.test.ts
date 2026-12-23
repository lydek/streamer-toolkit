import { afterEach, expect, it, vi } from 'vitest'
import { daysOf } from './days'
import checkin from './fake'

it('counts each day of a viewer once, and a back-filled day leaves the last one as it is', () => {
  const viewer = () => {
    const page = checkin['/api/admin/checkin/viewers'].get('', undefined, new URLSearchParams({ search: 'fish_tw' }))
    return { ...page.items[0]! }
  }
  const register = (date: string | null) => checkin['/api/admin/checkin/viewers/{id}/check-ins'].post('v1', { date })
  const before = viewer()
  const old = '2020-01-02'
  expect(register(old)).toEqual({ result: 'checked_in' })
  expect(viewer()).toMatchObject({ total: before.total + 1, last_check_in: before.last_check_in })
  expect(daysOf(viewer()).has(old)).toBe(true)
  for (const again of [old, null]) expect(register(again)).toEqual({ result: 'already_checked_in' })
  expect(viewer().total).toBe(before.total + 1)
})

afterEach(() => vi.useRealTimers())

it('registers today by the saved rules, whatever zone and hour they say', () => {
  const settings = checkin['/api/admin/checkin/settings']
  const before = settings.get()
  const day = () => checkin['/api/admin/checkin/today'].get().business_day
  // 03:00 in Taipei.
  vi.useFakeTimers({ now: new Date('2026-12-21T19:00:00Z') })
  expect(day()).toBe('2026-12-21')
  settings.put('', { ...before, reset_hour: 0 })
  expect(day()).toBe('2026-12-22')
  checkin['/api/admin/checkin/viewers/{id}/check-ins'].post('v3', { date: null })
  expect(checkin['/api/admin/checkin/viewers'].get('', undefined, new URLSearchParams({ search: 'berry_b' })).items[0]!.last_check_in).toBe('2026-12-22')
  settings.put('', { ...before, time_zone: 'America/New_York', reset_hour: 15 })
  expect(day()).toBe('2026-12-20')
  settings.put('', before)
})
