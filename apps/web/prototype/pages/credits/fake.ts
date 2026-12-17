// 感謝名單: the old file's seven groups.
import type { Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'
import { grow, person } from '../../many'

type S = components['schemas']
const names = (...list: (string | [string, number])[]) => list.map((n) => (typeof n === 'string' ? { name: n, value: null } : { name: n[0], value: n[1] }))
const credits = (): S['Credits'] => ({
  startedAt: new Date(Date.now() - 2 * 3600e3).toISOString(), endedAt: null, total: 27,
  raids: names(['nightowl_tw', 12]),
  subs: names(...grow<string>([], Infinity, person), '阿凱', '莓莓', '小雨', '橘子', '路人甲'),
  bits: names(['莓莓', 100], ['阿凱', 1100]),
  follows: names(...grow<string>([], Infinity, person), '新朋友', 'cat_lover', 'momo_0802'),
  redemptions: names(...grow<string>([], Infinity, person), '小魚', '橘子', '阿凱', '莓莓', '小雨', '路人甲', '新朋友', 'cat_lover', 'momo_0802'),
  songs: names(...grow<string>([], Infinity, person), '小魚', '橘子', '阿凱', '莓莓', '小雨', '路人甲'),
  chatters: names(...grow<string>([], Infinity, person), ['小魚', 212], '阿凱', '莓莓'),
})
let backgrounds: S['CreditsBackground'][] = []

export default {
  '/api/admin/credits': { get: () => credits() },
  '/api/admin/credits/play': { post: () => credits() },
  '/api/admin/credits/backgrounds': { get: () => backgrounds },
  '/api/admin/credits/backgrounds/{name}': { delete: (name) => void (backgrounds = backgrounds.filter((b) => b.name !== name)) },
} satisfies Handlers
