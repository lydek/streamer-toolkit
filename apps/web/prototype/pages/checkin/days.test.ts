import { afterEach, expect, it, vi } from 'vitest'
import { daysOf } from './days'
import checkin, { flow } from './fake'

it('counts each day of a viewer once, and a back-filled day leaves the last one as it is', () => {
  const viewer = () => {
    const page = checkin['/api/admin/checkin/viewers'].get('', undefined, new URLSearchParams({ search: 'fish_tw' }))
    return { ...page.items[0]! }
  }
  const days = checkin['/api/admin/checkin/viewers/{id}/check-ins']
  const register = (...dates: string[]) => days.post('v1', { dates })
  const before = viewer()
  const old = '2020-01-02'
  expect(register(old)).toEqual({ added: 1 })
  expect(viewer()).toMatchObject({ total: before.total + 1, last_check_in: before.last_check_in })
  expect(days.get('v1')).toMatchObject({ days: expect.arrayContaining([old]) })
  for (const again of [[old], []]) expect(register(...again)).toEqual({ added: 0 })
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
  checkin['/api/admin/checkin/viewers/{id}/check-ins'].post('v3', { dates: [] })
  expect(checkin['/api/admin/checkin/viewers'].get('', undefined, new URLSearchParams({ search: 'berry_b' })).items[0]!.last_check_in).toBe('2026-12-22')
  settings.put('', { ...before, time_zone: 'America/New_York', reset_hour: 15 })
  expect(day()).toBe('2026-12-20')
  settings.put('', before)
})

it('lets nobody check in twice a day as data flows in', () => {
  const all = () => checkin['/api/admin/checkin/viewers'].get('', undefined, new URLSearchParams({ limit: '999' })).items.map((v) => ({ ...v }))
  const { business_day: day, count } = checkin['/api/admin/checkin/today'].get()
  const before = new Map(all().map((v) => [v.id, v]))
  for (let i = 0; i < 40; i++) flow.arrive(i)
  const moved = all().filter((v) => v.total !== (before.get(v.id)?.total ?? 0))
  expect(moved).toHaveLength(40)
  for (const v of moved) {
    expect(v.total).toBe((before.get(v.id)?.total ?? 0) + 1)
    expect(before.get(v.id)?.last_check_in).not.toBe(day)
    expect(daysOf(v).has(day)).toBe(true)
  }
  expect(checkin['/api/admin/checkin/today'].get().count).toBe(count + 40)
})
