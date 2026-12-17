// 揪團: the old file's three live channels.
import type { Handlers } from '../../contract'
import type { components } from '../../../src/api/schema'
import { grow, login, name, person } from '../../many'

type S = components['schemas']
const live = (login: string, category: string, viewers: number) => ({ id: login, login, display_name: login, category, viewers })
let settings: S['RaidSettings'] = { exclude_days: 7, message: '我們要揪團去 {頻道} 囉，大家一起來！' }

export default {
  '/api/admin/raids/live': { get: () => ({ excluded: 0, channels: grow([live('pianocat', '唱歌', 32), live('nightowl_tw', '遊戲', 18), live('momo_0802', '雜談', 9)], 100, (i) => ({ ...live(login(i), name(i), 400 - i), display_name: person(i) })) }) },
  '/api/admin/raids/settings': { get: () => settings, put: (_id, body) => (settings = body) },
  '/api/admin/raids': { post: (_id, body) => ({ display_name: body.channel, announce_error: null }), delete: () => {} },
} satisfies Handlers
