// 兌換紀錄: the old file's seven rows (the seventh is 阿凱's 告白氣球 song request, as on the old home page), then filler ones up to its 128; only the start of the date filter is applied.
import { Fail, type Handlers } from '../../contract'
import { publish } from '../../world'
import type { components } from '../../../src/api/schema'
import { FLOW_KEPT, amount, line, login, many, name, person } from '../../many'

type Schemas = components['schemas']
type Record_ = Schemas['RedemptionRecord']
// The old file's day.
const at = (h: number, m: number) => new Date(2026, 10, 18, h, m).toISOString()
const row = (
  n: number, redeemed_at: string, user_name: string, reward_id: string, reward_title: string, reward_cost: number,
  user_input: string, status: Record_['status'], played: Record_['played'] = [],
): Record_ => ({
  id: `x${n}`, twitch_id: `t${n}`, redeemed_at, updated_at: redeemed_at, user_name, user_login: user_name, reward_id,
  reward_title, reward_cost, user_input, status, played, settle_error: null,
})

const FILLER = [['r-song', '點歌', 500], ['r-checkin', '每日打卡', 100], ['r-water', '喝水提醒', 200], ['r-pillow', '丟枕頭', 300]] as const

const items: Record_[] = [
  row(1, at(21, 42), '小魚', 'r-song', '點歌', 500, '晴天 - 周杰倫', 'unfulfilled'),
  row(2, at(21, 30), '阿凱', 'r-checkin', '每日打卡', 100, '', 'fulfilled', [{ what: 'card', result: 'played' }]),
  row(3, at(21, 12), '莓莓', 'r-water', '喝水提醒', 200, '快喝水！！', 'canceled', [{ what: 'sound', result: 'played' }]),
  row(4, at(20, 58), '橘子', 'r-song', '點歌', 500, '小幸運 - 田馥甄', 'unfulfilled'),
  row(5, at(20, 41), '小雨', 'r-checkin', '每日打卡', 100, '', 'fulfilled', [{ what: 'card', result: 'played' }]),
  row(6, at(20, 35), '路人甲', 'r-pillow', '丟枕頭', 300, '', 'fulfilled', [{ what: 'media', result: 'file_missing' }]),
  row(7, at(20, 20), '阿凱', 'r-song', '點歌', 500, '告白氣球 - 周杰倫', 'unfulfilled'),
  ...Array.from({ length: amount === null ? 121 : Math.max(0, amount - 7) }, (_, i) => {
    const [id, title, cost] = FILLER[i % FILLER.length]!
    return row(8 + i, at(20, 13 - i * 7), many ? person(i) : `觀眾${8 + i}`, id, many && i % 11 === 5 ? name(i) : title, cost, many && i % 3 === 0 ? line(i) : '', i % 5 ? 'fulfilled' : 'canceled')
  }),
]

if (many) for (const [i, r] of items.slice(7).entries()) r.user_login = login(i)

let last = items.length
export const flow = {
  every: 10,
  arrive(i: number) {
    const [id, title, cost] = FILLER[i % FILLER.length]!
    const found = row(++last, new Date().toISOString(), person(i), id, i % 11 === 5 ? name(i) : title, cost, i % 3 === 0 ? line(i) : '', i % 2 ? 'fulfilled' : 'unfulfilled')
    // Newest first: past the cap the oldest goes.
    items.unshift(found)
    if (items.length > FLOW_KEPT) items.pop()
    publish('redemption.changed', { id: found.id } satisfies Schemas['RedemptionChangedPayload'])
  },
}

export default {
  '/api/admin/redemptions': {
    get: (_id, _body, query) => {
      const has = (value: string, key: string) => value.toLowerCase().includes(query.get(key)?.toLowerCase() ?? '')
      const status = query.get('status')
      const found = items.filter((r) => has(r.user_name, 'viewer') && has(r.reward_title, 'reward') && (!status || r.status === status) && r.redeemed_at >= (query.get('from') ?? ''))
      const keys = { time: 'redeemed_at', viewer: 'user_name', reward: 'reward_title', cost: 'reward_cost', status: 'status' } as const
      const key = keys[(query.get('sort') ?? 'time') as keyof typeof keys]
      const way = query.get('order') === 'asc' ? 1 : -1
      found.sort((a, b) => way * (a[key] < b[key] ? -1 : a[key] > b[key] ? 1 : 0))
      const offset = Number(query.get('offset') ?? 0)
      const limit = Number(query.get('limit') ?? 50)
      return { items: found.slice(offset, offset + limit), total: found.length, failed_writes: 2 }
    },
  },
  '/api/admin/redemptions/{twitch_id}/status': {
    put: (id, body) => {
      const found = items.find((r) => r.twitch_id === id)
      // The Host answers 404 for one already settled, too.
      if (!found || found.status !== 'unfulfilled') return new Fail('redemptions.not_pending', 404)
      found.status = body.status
      publish('redemption.changed', { id: found.id } satisfies Schemas['RedemptionChangedPayload'])
    },
  },
} satisfies Handlers
