// 打卡名單 and its dialogs, with the old file's four demo viewers and 308 filler ones (312 in all, as its pager showed).
import { Fail, type Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'
import { businessDay as dayOf } from '../../../src/admin/checkins'
import { publish } from '../../world'
import { daysOf } from './days'
import { FLOW_KEPT, amount, before, grow, login, many, name, person } from '../../many'

type S = components['schemas']
let settings: S['CheckinSettingsBody'] = {
  allowed: 'everyone', card_slots: 10, command: '打卡', reset_hour: 6, time_zone: 'Asia/Taipei', reward_id: 'r-checkin',
}
// Judged by the saved rules, as the Host and the page do: before reset_hour it is still yesterday.
const businessDay = () => dayOf(settings.time_zone, settings.reset_hour)

const viewer = (id: string, user_name: string, user_login: string, total: number, available: number, stamps: number, last: string): S['CheckinViewer'] =>
  ({ id, user_name, user_login, total, available, stamps, card_slots: 10, last_check_in: last })

const viewers = [
  viewer('v1', '小魚', 'fish_tw', 47, 12, 7, businessDay()),
  viewer('v2', '阿凱', 'kai_0921', 30, 5, 10, businessDay()),
  viewer('v3', '莓莓', 'berry_b', 13, 3, 3, '2026-11-16'),
  viewer('v4', '橘子', 'orange_juice', 1, 1, 1, '2026-10-02'),
  ...Array.from({ length: amount === null ? 308 : Math.max(0, amount - 4) }, (_, i) =>
    viewer(`v${i + 5}`, many ? person(i) : `觀眾${i + 5}`, many ? login(i) : `viewer_${i + 5}`, 1 + (i % 9), i % 3, 1 + (i % 10), '2026-10-02'),
  ),
]
let today = 24
const imported = (): S['ImportSummary'] => ({ added: 12, updated: 3, skipped: [{ key: '123abc', reason: 'invalid_id' }] })
let failedWrites = 1
const deductions: S['CheckinDeduction'][] = [
  { id: 'd1', viewer_id: 'v1', user_name: '小魚', amount: 2, reason: '換一首點歌', deducted_at: '2026-11-18T21:05:00+08:00' },
]
deductions.push(...grow<S['CheckinDeduction']>([], Infinity, (i) => ({ id: `dm${i}`, viewer_id: `v${i + 5}`, user_name: person(i), amount: 1 + (i % 3), reason: name(i), deducted_at: before(i, 90) })))
const at = (h: number, m: number) => new Date(new Date().setHours(h, m, 0, 0)).toISOString()
const failed = (event_id: string, user_name: string, time: string): S['CheckinDeadLetter'] =>
  ({ event_id, attempts: 5, error: 'database is locked', failed_at: time, occurred_at: time, user_name, reward_title: '每日打卡' })
let dead = grow([failed('e1', '小雨', at(21, 5)), failed('e2', '路人甲', at(20, 47))], Infinity, (i) => failed(`em${i}`, person(i), before(i)))
const recent = (viewer_id: string, user_name: string, stamps: number, minutes: number): S['CheckinRecent'] =>
  ({ viewer_id, user_name, stamps, card_slots: 10, occurred_at: new Date(Date.now() - minutes * 60_000).toISOString() })
const find = (id: string) => viewers.find((v) => v.id === id)
const missing = () => new Fail('checkin.viewer_not_found', 404)
/** What was done to a viewer's check-ins on the pages since they loaded, for the viewer history. */
export const changes: { login: string; entry: Pick<S['ViewerHistoryEntry'], 'at' | 'kind' | 'amount' | 'reason' | 'backfilled' | 'business_day'> }[] = []
const changed = (v: S['CheckinViewer'], entry: Omit<(typeof changes)[number]['entry'], 'at'>) =>
  void changes.unshift({ login: v.user_login, entry: { at: new Date().toISOString(), ...entry } })

/** The check-in half of the viewer list and of a viewer's dialog. */
export const checkinOf = (login: string): S['ViewerCheckin'] => {
  const v = viewers.find((x) => x.user_login === login)
  return { available: v?.available ?? 0, stamps: v?.stamps ?? 0, total: v?.total ?? 0, card_slots: settings.card_slots, business_day: businessDay(), viewer_id: v?.id ?? null }
}
/** The ID of someone's check-in record, made now for someone who never checked in. */
export function checkinIdOf(login: string, name: string) {
  const known = viewers.find((v) => v.user_login === login)
  if (known) return known.id
  viewers.push(viewer(`v${viewers.length + 1}`, name, login, 0, 0, 0, ''))
  return viewers.at(-1)!.id
}

/** Registers a day of a viewer, each only once; false when it already was. */
function checkIn(v: S['CheckinViewer'], date: string) {
  const days = daysOf(v)
  if (days.has(date)) return false
  days.add(date)
  // A day filled in later leaves the last one as it is.
  if (date > (v.last_check_in ?? '')) v.last_check_in = date
  v.total++
  v.available++
  v.stamps = (v.stamps % v.card_slots) + 1
  return true
}

/** Someone checks in: a known viewer who has not today, or every third time a new one while there are few. */
export const flow = {
  every: 20,
  arrive(i: number) {
    const added = i % 3 === 0 && viewers.length < FLOW_KEPT
    if (added) viewers.push(viewer(`v${viewers.length + 1}`, person(i), login(i), 0, 0, 0, ''))
    const day = businessDay()
    const from = added ? viewers.length - 1 : i % viewers.length
    const v = [...viewers.slice(from), ...viewers.slice(0, from)].find((x) => checkIn(x, day))
    // Everyone has been here today.
    if (!v) return
    today++
    publish('checkin.changed', { viewer_id: v.id } satisfies S['CheckinChangedPayload'])
  },
}

export default {
  '/api/admin/checkin/viewers': {
    get: (_id, _body, query) => {
      const search = query.get('search')?.toLowerCase()
      const found = (search ? viewers.filter((v) => `${v.user_name} ${v.user_login}`.toLowerCase().includes(search)) : [...viewers])
      const keys = { viewer: 'user_name', total: 'total', available: 'available', last: 'last_check_in' } as const
      const key = keys[(query.get('sort') ?? 'last') as keyof typeof keys]
      const way = query.get('order') === 'asc' ? 1 : -1
      found.sort((a, b) => way * ((a[key] ?? '') < (b[key] ?? '') ? -1 : (a[key] ?? '') > (b[key] ?? '') ? 1 : 0))
      const offset = Number(query.get('offset') ?? 0)
      const limit = Number(query.get('limit') ?? 50)
      return { items: found.slice(offset, offset + limit), total: found.length, failed_writes: failedWrites }
    },
  },
  '/api/admin/checkin/today': { get: () => ({ business_day: businessDay(), count: today, full_today: 2, recent: [recent('v1', '小魚', 7, 2), recent('v2', '阿凱', 10, 5), recent('v3', '莓莓', 3, 9)] }) },
  '/api/admin/checkin/viewers/{id}/check-ins': {
    get: (id) => {
      const v = find(id)
      return v ? { days: [...daysOf(v)].sort() } : missing()
    },
    post: (id, body) => {
      const v = find(id)
      if (!v) return missing()
      const now = businessDay()
      const added = (body.dates.length ? body.dates : [now]).filter((day) => checkIn(v, day))
      if (added.includes(now)) today++
      for (const day of added) changed(v, { kind: 'check_in', business_day: day, backfilled: day !== now })
      return { added: added.length }
    },
  },
  '/api/admin/checkin/viewers/{id}/card': { post: (id) => (find(id) ? undefined : missing()) },
  '/api/admin/checkin/card/hide': { post: () => {} },
  // The old file's demo result, whatever file is chosen.
  '/api/admin/checkin/import/preview': { post: () => imported() },
  '/api/admin/checkin/import': { post: () => imported() },
  '/api/admin/checkin/viewers/{id}/deductions': {
    post: (id, body) => {
      const v = find(id)
      if (!v) return missing()
      if (body.amount > v.available) return new Fail('checkin.not_enough_stamps', 409)
      v.available -= body.amount
      deductions.unshift({ id: `d${deductions.length + 1}`, viewer_id: id, user_name: v.user_name, amount: body.amount, reason: body.reason ?? '', deducted_at: new Date().toISOString() })
      changed(v, { kind: 'deduction', amount: body.amount, reason: body.reason })
      return { available: v.available }
    },
  },
  '/api/admin/checkin/deductions': { get: () => deductions },
  '/api/admin/checkin/settings': { get: () => settings, put: (_id, body) => (settings = body) },
  '/api/admin/checkin/rewards': {
    get: () => [
      ...grow([], 44, (i) => ({ id: `r-many${i}`, title: name(i) })),
      { id: 'r-checkin', title: '每日打卡' },
      { id: 'r-song', title: '點歌' },
      { id: 'r-water', title: '喝水提醒' },
      { id: 'r-pillow', title: '丟枕頭' },
      { id: 'r-cat', title: '貓咪跳舞' },
      { id: 'r-hydrate', title: 'Hydrate!' },
    ],
  },
  '/api/admin/checkin/outbox': { get: () => ({ pending: 0, oldest_pending_at: null, dead_letters: dead }) },
  '/api/admin/checkin/outbox/{event_id}/retry': { post: (id) => void (dead = dead.filter((d) => d.event_id !== id)) },
  '/api/admin/checkin/outbox/{event_id}/skip': {
    post: (id) => {
      dead = dead.filter((d) => d.event_id !== id)
      failedWrites = 0
    },
  },
} satisfies Handlers
