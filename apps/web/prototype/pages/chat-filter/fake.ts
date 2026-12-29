// 聊天過濾: its rules, lists and what it handled.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { before, grow, line, login, person, word } from '../../many'

type S = components['schemas']

let settings: S['ChatFilterSettings'] = {
  terms: { action: 'delete', enabled: true, timeout_seconds: 600 },
  links: { action: 'delete', enabled: true, timeout_seconds: 600 },
  repeats: { action: 'timeout', enabled: true, timeout_seconds: 60, seconds: 30, times: 3 },
  emotes: { action: 'delete', enabled: true, timeout_seconds: 600, count: 15 },
  caps: { action: 'delete', enabled: false, timeout_seconds: 600, count: 10 },
  chars: { action: 'timeout', enabled: true, timeout_seconds: 30, count: 12 },
  exempt: { vips: true, subscribers: true, groups: [] },
  blocked_terms: grow(['廣告字詞', '買粉', '*爆雷*', '代刷', '加我好友', '點我領取', '免費小奇點', '刷觀看', 'follow4follow', '出售帳號', '私訊價格', '代練'], Infinity, word),
  allowed_urls: grow(['twitch.tv', 'clips.twitch.tv', 'youtube.com', 'youtu.be'], Infinity, (i) => `${login(i).replaceAll('_', '-')}.example.com`),
}

const handled = (id: string, minutes: number, user_name: string, message: string, rule: string, action: S['ChatFilterAction'], more: Partial<S['ChatFilterActionView']> = {}) =>
  ({ id, at: before(1, minutes), user_name, message, rule, action, failed: false, undone: false, ...more })
const actions: S['ChatFilterActionView'][] = grow<S['ChatFilterActionView']>([
  handled('f1', 5, 'spam_bot_9', '便宜買粉 加我…', 'terms', 'ban'),
  handled('f2', 28, '小雨', '哈哈哈哈哈哈哈哈哈哈哈哈', 'chars', 'timeout', { timeout_seconds: 30 }),
  handled('f3', 42, '路人甲', '看這裡 abc-shop.com', 'links', 'delete'),
  handled('f4', 59, '橘子', '晚安晚安', 'repeats', 'timeout', { timeout_seconds: 60 }),
  handled('f5', 60 * 24, 'spam_bot_3', '代刷找我', 'terms', 'ban', { failed: true }),
], Infinity, (i) => handled(`fm${i}`, 60 * 24 + i, person(i), line(i), 'links', 'delete'))
// Twitch holds a later timeout for this one, so it cannot be undone here.
const HELD = 'f4'

export default {
  '/api/admin/chat-filter': { get: () => settings, put: (_, body) => (settings = body) },
  '/api/admin/chat-filter/actions': {
    get: (_, __, query) => ({ items: actions, failed_writes: 1, today: actions.filter((a) => a.at >= (query.get('since') ?? '')).length }),
  },
  '/api/admin/chat-filter/actions/{id}/undo': {
    post: (id) => {
      const found = actions.find((a) => a.id === id)
      if (!found) return new Fail('chat_filter.action_not_found', 404)
      if (id === HELD) return new Fail('chat_filter.newer_action', 409)
      found.undone = true
    },
  },
} satisfies Handlers
