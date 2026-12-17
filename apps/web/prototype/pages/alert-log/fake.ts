// 最近事件: the old file's three rows.
import { Fail, type Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'
import { at as pick, before, grow, person } from '../../many'

type S = components['schemas']
const at = (h: number, m: number) => new Date(new Date().setHours(h, m, 0, 0)).toISOString()
const row = (
  id: string,
  occurredAt: string,
  outcome: S['Outcome'],
  kind: S['AlertKindName'],
  userName: string,
  extra: Partial<S['AlertPayload']>,
): S['RecentAlertBody'] => ({
  id,
  occurredAt,
  outcome,
  source: 'twitch',
  payload: { kind, userId: id, userLogin: id, userName, durationMs: 6000, sound: { kind: 'built_in', volume: 60 }, ...extra },
})

const recent = [
  row('a1', at(21, 40), 'played', 'subscribe', '阿凱', { tier: 1 }),
  row('a2', at(21, 31), 'sound_missing', 'cheer', '莓莓', { bits: 100 }),
  row('a3', at(20, 58), 'cleared', 'raid', '小雨', { viewers: 12 }),
]

recent.push(...grow<S['RecentAlertBody']>([], Infinity, (i) => row(`am${i}`, before(i + 1), pick(['played', 'sound_missing', 'cleared'] as const, i), pick(['follow', 'subscribe', 'cheer', 'raid'] as const, i), person(i), { bits: 100, viewers: 12, tier: 1 })))

export default {
  '/api/admin/alerts/recent': { get: () => recent },
  // A replay is not written to the log again.
  '/api/admin/alerts/recent/{id}/replay': {
    post: (id) => (recent.some((r) => r.id === id) ? undefined : new Fail('alerts.not_found', 404)),
  },
} satisfies Handlers
