// 觀眾清單 and 自訂身分組: the viewers, the roles the streamer made and what was done to them. The chat, the home drawer
// and the viewer field read the same people.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { amount, at, before, grow, login, many, name, person } from '../../many'
import { changes, checkinIdOf, checkinOf } from '../checkin/fake'
import { countsOf } from '../counters/fake'

type S = components['schemas']
type Item = S['ViewerListItem']
type Role = 'broadcaster' | 'moderator' | 'vip' | 'subscriber'

const group = (id: string, name: string, color: string, show_in_chat = true) => ({ id, name, color, show_in_chat })
let groups = grow([
  group('g1', '繪師', '#f472b6'),
  group('g2', '老觀眾', '#facc15'),
  group('g3', '剪輯師', '#60a5fa', false),
  group('g4', '美術組', '#fb923c'),
  group('g5', '音樂人', '#34d399'),
  group('g6', '遊戲達人', '#a78bfa'),
  group('g7', '抓寶高手', '#f87171', false),
  group('g8', '夜貓子', '#94a3b8'),
  group('g9', '催稿組', '#e879f9'),
  group('g10', '圖庫管理員', '#2dd4bf', false),
  group('g11', '超級無敵長長長長的身分組', '#ffffff'),
], 20, (i) => group(`g${i + 1}`, name(i), at(['#f472b6', '#facc15', '#60a5fa', '#34d399', '#fb923c', '#a78bfa'], i), i % 5 > 0))
let nextGroup = groups.length + 1

const on = (date: string) => `${date}T21:00:00+08:00`
const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString()
let made = 0
function viewer(display_name: string, user: string, first_seen_at: string, last_seen_at: string, roles: Role[] = [], more: Partial<Item> = {}): Item {
  return {
    twitch_user_id: String(1000 + ++made), display_name, login: user, avatar_url: null,
    broadcaster: roles.includes('broadcaster'), moderator: roles.includes('moderator'), vip: roles.includes('vip'), subscriber: roles.includes('subscriber'),
    test: false, group_ids: [], checkins: 0, first_chat: false, first_seen_at, last_seen_at, ...more,
  }
}
const ROLES: Role[][] = [['subscriber'], [], ['vip', 'subscriber'], [], ['moderator'], []]
// Today's new ones first: the home drawer counts them.
let viewers = [
  viewer('新朋友', 'new_friend', minutesAgo(4), minutesAgo(0), [], { first_chat: true }),
  viewer('路人甲', 'passer_by', minutesAgo(21), minutesAgo(1), [], { first_chat: true }),
  ...Array.from({ length: 6 }, (_, i) => viewer(person(i + 400), login(i + 400), minutesAgo(38 + i * 17), minutesAgo(i + 2), [], { first_chat: i % 2 === 0 })),
  viewer('streamer_demo', 'streamer_demo', on('2025-01-05'), minutesAgo(3), ['broadcaster']),
  viewer('小魚', 'fish_tw', on('2025-03-02'), minutesAgo(1), ['subscriber'], { group_ids: ['g1'] }),
  viewer('阿凱', 'kai_0921', on('2025-04-11'), minutesAgo(9), ['moderator', 'subscriber']),
  viewer('莓莓', 'berry_b', on('2025-06-20'), on('2026-11-16'), ['vip', 'subscriber'], { group_ids: ['g2', 'g4', 'g8'] }),
  viewer('橘子', 'orange_juice', on('2025-08-14'), minutesAgo(12), [], { group_ids: ['g2'] }),
  viewer('小雨', 'rainy_day', on('2025-09-03'), minutesAgo(15)),
  viewer('鋼琴貓粉', 'piano_fan', on('2026-02-10'), on('2026-11-16'), ['subscriber']),
  viewer('nightbot', 'nightbot', on('2025-01-06'), minutesAgo(5), ['moderator']),
  viewer('test_bot_01', 'test_bot_01', on('2025-11-10'), on('2025-11-10'), [], { test: true }),
  ...Array.from({ length: Math.max(0, (amount ?? 312) - 17) }, (_, i) =>
    viewer(person(i + 2), login(i + 2), on('2026-10-02'), before(i + 30, 55), ROLES[i % ROLES.length], { group_ids: i % 7 ? [] : [groups[(i / 7) % groups.length]!.id] }),
  ),
]
// One viewer in every role, to see a long list of them.
if (many) viewers.find((v) => v.login === 'fish_tw')!.group_ids = groups.map((g) => g.id)

const find = (id: string) => viewers.find((v) => v.twitch_user_id === id)
/** The viewer who goes by a name in the chat fakes. */
export const viewerNamed = (user: string) => viewers.find((v) => v.display_name === user)
/** The roles shown beside someone's name in chat. */
export const chatRolesOf = (id: string): S['ChatCustomRole'][] =>
  groups.filter((g) => g.show_in_chat && find(id)?.group_ids.includes(g.id)).map(({ id, name, color }) => ({ id, name, color }))

const past = (user: string, at: string, kind: S['ViewerChangeKind'], more: Partial<S['ViewerHistoryEntry']> = {}): S['ViewerHistoryEntry'] =>
  ({ twitch_user_id: viewerNamed(user)?.twitch_user_id ?? '', user_name: user, at, kind, ...more })
let log = grow([
  past('小魚', '2026-11-18T21:05:00+08:00', 'deduction', { amount: 2, reason: '換一首點歌' }),
  past('小魚', '2026-11-16T22:10:00+08:00', 'check_in', { business_day: '2026-11-15', backfilled: true }),
  past('test_bot_01', '2025-11-10T19:02:00+08:00', 'marked_test'),
  past('小魚', '2025-10-02T21:00:00+08:00', 'joined', { group: '繪師' }),
], Infinity, (i) => past(person(i + 2), '2025-10-01T20:30:00+08:00', 'deduction', { amount: 1, reason: name(i) }))
const note = (v: Item, kind: S['ViewerChangeKind'], group?: string) =>
  void log.unshift({ twitch_user_id: v.twitch_user_id, user_name: v.display_name, at: new Date().toISOString(), kind, group })
const history = () =>
  [
    ...changes.flatMap(({ login, entry }) => {
      const v = viewers.find((x) => x.login === login)
      return v ? [{ twitch_user_id: v.twitch_user_id, user_name: v.display_name, ...entry }] : []
    }),
    ...log,
  ].sort((a, b) => Date.parse(b.at) - Date.parse(a.at))

const members = (id: string) => viewers.filter((v) => v.group_ids.includes(id)).length
const missing = () => new Fail('viewers.not_found', 404)
const noGroup = () => new Fail('viewers.group_not_found', 404)
const nameTaken = (name: string, except?: string) => groups.some((g) => g.id !== except && g.name.toLowerCase() === name.trim().toLowerCase())
const shown = (v: Item): Item => ({ ...v, checkins: checkinOf(v.login).total })
/** Puts a viewer in a role or takes them out, noted only when that changed something. */
function member(id: string, groupId: string, on: boolean) {
  const v = find(id)
  const g = groups.find((x) => x.id === groupId)
  if (!v) return missing()
  if (!g) return noGroup()
  if (v.group_ids.includes(g.id) === on) return
  v.group_ids = on ? [...v.group_ids, g.id] : v.group_ids.filter((x) => x !== g.id)
  note(v, on ? 'joined' : 'left', g.name)
}

export default {
  '/api/admin/viewers': {
    get: (_, __, query) => {
      const search = (query.get('search') ?? '').toLowerCase()
      const role = query.get('role') as Role | 'test' | null
      const inGroup = query.get('group')
      const since = Date.parse(query.get('new_since') ?? '')
      const found = viewers
        .filter(
          (v) =>
            `${v.display_name} ${v.login}`.toLowerCase().includes(search) &&
            (!role || v[role]) && (!inGroup || v.group_ids.includes(inGroup)) && !(Date.parse(v.first_seen_at) < since),
        )
        .map(shown)
      const sort = query.get('sort') ?? 'last_seen'
      const way = (query.get('order') ?? (sort === 'viewer' ? 'asc' : 'desc')) === 'asc' ? 1 : -1
      const by = (a: Item, b: Item) =>
        sort === 'viewer' ? a.display_name.localeCompare(b.display_name)
        : sort === 'checkins' ? a.checkins - b.checkins
        : sort === 'first_seen' ? Date.parse(a.first_seen_at) - Date.parse(b.first_seen_at)
        : Date.parse(a.last_seen_at) - Date.parse(b.last_seen_at)
      found.sort((a, b) => way * by(a, b))
      const offset = Number(query.get('offset') ?? 0)
      return {
        items: found.slice(offset, offset + Number(query.get('limit') ?? 50)),
        matching: found.length,
        total: viewers.length,
        show_checkins: true,
        groups: groups.map(({ id, name, color }) => ({ id, name, color })),
      }
    },
  },
  '/api/admin/viewers/avatars': { get: () => ({}) },
  '/api/admin/viewers/history': { get: () => history().slice(0, 100) },
  '/api/admin/viewers/sync': { post: () => ({ viewers: viewers.length }) },
  '/api/admin/viewers/groups': {
    get: () => groups.map((g) => ({ ...g, members: members(g.id) })),
    post: (_, body) => {
      if (!body.name.trim()) return new Fail('viewers.invalid_group_name', 400)
      if (nameTaken(body.name)) return new Fail('viewers.group_name_taken', 409)
      if (groups.length >= 20) return new Fail('viewers.too_many_groups', 409)
      const created = group(`g${nextGroup++}`, body.name.trim(), body.color)
      groups = [...groups, created]
      return { ...created, members: 0 }
    },
  },
  '/api/admin/viewers/groups/{group_id}': {
    put: (id, body) => {
      const g = groups.find((x) => x.id === id)
      if (!g) return noGroup()
      if (!body.name.trim()) return new Fail('viewers.invalid_group_name', 400)
      if (nameTaken(body.name, id)) return new Fail('viewers.group_name_taken', 409)
      Object.assign(g, body, { name: body.name.trim() })
    },
    delete: (id) => {
      if (!groups.some((g) => g.id === id)) return noGroup()
      groups = groups.filter((g) => g.id !== id)
      for (const v of viewers) v.group_ids = v.group_ids.filter((x) => x !== id)
    },
  },
  '/api/admin/viewers/{twitch_user_id}': {
    get: (id) => {
      const v = find(id)
      if (!v) return missing()
      return {
        ...v,
        checkin: checkinOf(v.login),
        counters: countsOf(v.display_name),
        groups: groups.map(({ id, name, color }) => ({ id, name, color, member: v.group_ids.includes(id) })),
        history: history().filter((e) => e.twitch_user_id === id).slice(0, 50),
      }
    },
    delete: (id) => {
      if (!find(id)) return missing()
      viewers = viewers.filter((v) => v.twitch_user_id !== id)
      log = log.filter((e) => e.twitch_user_id !== id)
    },
  },
  '/api/admin/viewers/{twitch_user_id}/checkin-viewer': {
    post: (id) => {
      const v = find(id)
      return v ? { id: checkinIdOf(v.login, v.display_name) } : missing()
    },
  },
  '/api/admin/viewers/{twitch_user_id}/test': {
    put: (id, body) => {
      const v = find(id)
      if (!v) return missing()
      if (v.test !== body.test) note(v, body.test ? 'marked_test' : 'unmarked_test')
      v.test = body.test
    },
  },
  '/api/admin/viewers/{twitch_user_id}/groups/{group_id}': {
    put: (id, _, __, path) => member(id, path[1]!, true),
    delete: (id, _, __, path) => member(id, path[1]!, false),
  },
} satisfies Handlers
