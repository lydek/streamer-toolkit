// 聊天過濾's rules, lists and log, shared by its two pages (/chat-filter, /chat-filter-log) so going from one to the
// other keeps what was changed. No backend yet, so memory only.
import { reactive } from 'vue'
import { i18n } from '../../../src/i18n'
import { grow, line, login, person, word } from '../../many'

export const RULES = ['terms', 'links', 'repeats', 'emotes', 'caps', 'chars'] as const
export type Rule = (typeof RULES)[number]

// The old prototype's defaults: repeats and repeated characters are timed out, the rest deleted.
const rule = (action: string, duration: number, unit: string, on: boolean, limits: Record<string, number> = {}, least: Record<string, number> = {}) => ({
  action,
  duration,
  unit,
  on,
  limits,
  least,
})
export const rules = reactive({
  terms: rule('delete', 10, 'm', true),
  links: rule('delete', 10, 'm', true),
  repeats: rule('timeout', 1, 'm', true, { seconds: 30, times: 3 }, { seconds: 1, times: 2 }),
  emotes: rule('delete', 10, 'm', true, { count: 15 }, { count: 1 }),
  caps: rule('delete', 10, 'm', false, { count: 10 }, { count: 5 }),
  chars: rule('timeout', 30, 's', true, { count: 12 }, { count: 3 }),
})

// 封鎖字詞 and 允許的網址: removable tags with a box under them.
const list = (id: 'terms' | 'urls', items: string[], clean: (v: string) => string, valid: (v: string) => boolean) => ({
  id,
  items,
  typed: '',
  clean,
  valid,
  ...(id === 'terms'
    ? { empty: 'chatFilter.noTerms', hint: 'chatFilter.termHint', label: 'chatFilter.addTerm', note: '', bad: 'chatFilter.badTerm', added: 'chatFilter.termAdded', removed: 'chatFilter.termRemoved' }
    : { empty: 'chatFilter.noUrls', hint: 'chatFilter.urlHint', label: 'chatFilter.addUrl', note: 'chatFilter.urlNote', bad: 'chatFilter.badUrl', added: 'chatFilter.urlAdded', removed: 'chatFilter.urlRemoved' }),
})
export const lists = reactive([
  list(
    'terms',
    grow(['廣告字詞', '買粉', '*爆雷*', '代刷', '加我好友', '點我領取', '免費小奇點', '刷觀看', 'follow4follow', '出售帳號', '私訊價格', '代練'], Infinity, word),
    (v) => v.trim(),
    (v) => v.replaceAll('*', '').trim() !== '',
  ),
  list(
    'urls',
    grow(['twitch.tv', 'clips.twitch.tv', 'youtube.com', 'youtu.be'], Infinity, (i) => `${login(i).replaceAll('_', '-')}.example.com`),
    // Down to the domain.
    (v) => v.trim().toLowerCase().replace(/^https?:\/\//, '').replace(/^www\./, '').split(/[/?#]/)[0]!,
    (v) => /^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(v),
  ),
])

// 不受影響的人 beyond the broadcaster and mods, custom roles included, as ticked.
export const exempt = reactive<Record<string, boolean>>({ VIP: true, [i18n.global.t('chatFilter.subscriber')]: true })

export interface Handled {
  at: string
  viewer: string
  message: string
  rule: Rule
  action: 'ban' | 'timeout' | 'delete'
  duration?: number
  unit?: string
  failed?: boolean
  /** What 解除 answers: done, or acted on again since. */
  undo?: 'newer'
  undone?: 'done' | 'newer'
}
/** Actions the Host could not record this session. */
export const failedWrites = 1
export const recent = reactive<Handled[]>(grow<Handled>([
  { at: '11/18 21:35', viewer: 'spam_bot_9', message: '便宜買粉 加我…', rule: 'terms', action: 'ban' },
  { at: '11/18 21:12', viewer: '小雨', message: '哈哈哈哈哈哈哈哈哈哈哈哈', rule: 'chars', action: 'timeout', duration: 30, unit: 's' },
  { at: '11/18 20:58', viewer: '路人甲', message: '看這裡 abc-shop.com', rule: 'links', action: 'delete' },
  { at: '11/18 20:41', viewer: '橘子', message: '晚安晚安', rule: 'repeats', action: 'timeout', duration: 1, unit: 'm', undo: 'newer' },
  { at: '11/17 22:03', viewer: 'spam_bot_3', message: '代刷找我', rule: 'terms', action: 'ban', failed: true },
], Infinity, (i) => ({ at: '11/16 21:00', viewer: person(i), message: line(i), rule: 'links', action: 'delete' })))
