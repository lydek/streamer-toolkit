// 觀眾清單 as the home drawer reads it: today's new viewers, the newest first. The page keeps its own list (store.ts).
import type { components } from '../../../src/api/schema'
import type { Handlers } from '../../contract'
import { grow, login, person } from '../../many'
import { TOTAL_VIEWERS } from './store'

type Item = components['schemas']['ViewerListItem']

const minutesAgo = (n: number) => new Date(Date.now() - n * 60_000).toISOString()
const make = (i: number, display_name: string, user: string, first_chat: boolean): Item => ({
  twitch_user_id: `new-${i}`, display_name, login: user, avatar_url: null, broadcaster: false, moderator: false, subscriber: false, vip: false,
  test: false, group_ids: [], checkins: 0, first_chat, first_seen_at: minutesAgo(4 + i * 17), last_seen_at: minutesAgo(i),
})
const items = grow<Item>([
  make(0, '新朋友', 'new_friend', true),
  make(1, '橘子', 'orange_0', false),
  ...Array.from({ length: 6 }, (_, i) => make(i + 2, person(i + 40), login(i + 40), i % 2 === 0)),
], 200, (i) => make(i, person(i + 40), login(i + 40), i % 2 === 0))

export default {
  '/api/admin/viewers': {
    get: (_, __, query) => {
      const search = (query.get('search') ?? '').toLowerCase()
    },
  },
  },
} satisfies Handlers
