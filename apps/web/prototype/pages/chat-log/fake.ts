// Chat history for the log page and the docked panel. The old prototype draws different lines in the two, so each line
// says which one shows it (`demo`); the rest only make up its 128. Dated 11/16 as its gap notices are.
import type { components } from '../../../src/api/schema'
import type { Handlers } from '../../contract'
import { publish } from '../../world'
import { FLOW_KEPT, at as pick, grow, line, person } from '../../many'

type Schemas = components['schemas']
type Payload = Schemas['ChatMessagePayload'] & { returningDays?: number; demo?: 'log' | 'dock' | 'earlier'; demoEmote?: boolean; initial?: string }

const at = (hour: number, minute: number, day = 16, second = 0) => new Date(2026, 10, day, hour, minute, second).toISOString()

// The old prototype's badges: a shield for mods and a camera for the broadcaster, drawn as shapes.
const SHAPES: Record<string, string> = {
  shield: '<path d="M9 3.5 14 5v4c0 3-2.2 4.8-5 5.8C6.2 13.8 4 12 4 9V5z" fill="none" stroke="#12131c" stroke-width="1.6"/>',
  camera: '<path d="M3.5 5.5h7v7h-7zM11.5 8l3-2v6l-3-2z" fill="none" stroke="#12131c" stroke-width="1.5"/>',
}
const badge = (label: string, color: string) =>
  `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18"><rect width="18" height="18" rx="3" fill="${color}"/>${SHAPES[label] ?? `<text x="9" y="12.5" font-size="${label.length > 1 ? 8 : 11}" font-family="sans-serif" font-weight="700" text-anchor="middle" fill="#12131c">${label}</text>`}</svg>`,
  )}`
const BADGES: [setId: string, id: string, title: string, label: string, color: string][] = [
  ['broadcaster', '1', '實況主', 'camera', '#f87171'],
  ['moderator', '1', '管理員', 'shield', '#4ade80'],
  ['vip', '1', 'VIP', '★', '#f472b6'],
  ['founder', '0', '創始者', '⚑', '#facc15'],
  ['bits', '1000', '小奇點 1K', '1K', '#facc15'],
  ['subscriber', '0', '訂閱', '♥', '#d6b4fc'],
  ...[3, 6, 12, 24].map((m): [string, string, string, string, string] => ['subscriber', String(m), `訂閱 ${m} 個月`, `♥${m}`, '#d6b4fc']),
]

const PEOPLE: Record<string, { color: string | null; badges?: string[] }> = {
  小魚: { color: '#7dd3fc', badges: ['founder/0', 'subscriber/12'] },
  阿凱: { color: '#86efac', badges: ['moderator/1', 'subscriber/24'] },
  莓莓: { color: '#f9a8d4', badges: ['vip/1', 'subscriber/6'] },
  橘子: { color: '#fdba74', badges: ['bits/1000'] },
  小雨: { color: '#a5b4fc' },
  路人甲: { color: null },
  streamer_demo: { color: '#d6b4fc', badges: ['broadcaster/1', 'subscriber/0'] },
  鋼琴貓粉: { color: '#c4b5fd', badges: ['subscriber/3'] },
  pianocat: { color: '#5eead4', badges: ['broadcaster/1'] },
}
const LINES = ['今天唱什麼？', '晚安～', '剛剛那首好好聽', '主播喝水', '+1', '第一次來，這裡好熱鬧', '打卡', '那個特效好可愛', '可以點歌嗎', '哈哈哈哈哈']

const INITIALS: Record<string, string> = { 阿凱: '凱', 小魚: '魚', 莓莓: '莓', 橘子: '橘', 小雨: '雨', 路人甲: '路', streamer_demo: '主', pianocat: '琴', 鋼琴貓粉: '粉' }

const shared = (login: string) => ({ userId: login, userLogin: login, userName: login })

let count = 0
function message(name: string, text: string, sentAt: string, extra: Partial<Payload> = {}, deleted = false): Schemas['StoredChatMessage'] {
  const who = PEOPLE[name] ?? { color: null }
  const twitchBadges = (who.badges ?? []).map((b) => ({ setId: b.split('/')[0]!, id: b.split('/')[1]!, info: '' }))
  const payload: Payload = {
    userId: name === 'streamer_demo' ? '1' : name, userLogin: name, userName: name, color: who.color, text,
    fragments: [{ type: 'text', text }], badges: [], twitchBadges, highlighted: false, firstChat: false, ...extra,
  }
  const roles = who.badges ?? []
  if (roles.some((b) => b.startsWith('moderator'))) payload.badges.push('moderator')
  if (roles.some((b) => b.startsWith('vip'))) payload.badges.push('vip')
  if (roles.some((b) => b.startsWith('subscriber') || b.startsWith('founder'))) payload.badges.push('subscriber')
  return { id: `m${++count}`, sentAt, deleted, payload }
}

// The log page's own lines. The old file names each avatar by a different character of the name.
const logged = (name: string, text: string, sentAt: string, extra: Partial<Payload> = {}, deleted = false) =>
  message(name, text, sentAt, { demo: 'log', initial: INITIALS[name], ...extra }, deleted)
const nightbot = (text: string, minute: number, extra: Partial<Payload> = {}) => logged('nightbot', text, at(21, minute), extra)

// The docked panel, as the old file generates it: 30 turns, every 7th one an event.
const PANEL = ['小魚', '阿凱', '莓莓', '橘子', '小雨', '路人甲']
const PANEL_BADGE: Record<string, [setId: string, id: string, role: 'moderator' | 'vip' | 'subscriber']> = {
  阿凱: ['moderator', '1', 'moderator'], 莓莓: ['vip', '1', 'vip'], 小魚: ['subscriber', '12', 'subscriber'],
}
const panel: Schemas['StoredChatMessage'][] = []
const panelEvents: ReturnType<typeof event>[] = []
const turnAt = (tick: number) => at(21, Math.floor(tick / 2), 16, (tick % 2) * 30)
for (let tick = 1; tick <= 30; tick++) {
  const name = PANEL[(tick - 1) % PANEL.length]!
  if (tick % 7 === 0) {
    const kind = (['resubscribe', 'cheer', 'redemption', 'raid'] as const)[(tick / 7) % 4]!
    panelEvents.push(event(kind, kind === 'raid' ? 'nightowl_tw' : name, turnAt(tick), { months: 6, bits: 100, viewers: 12, ...(kind === 'redemption' ? { reward: '喝水提醒', cost: 200 } : {}) }, `dock-${tick}`))
    continue
  }
  const text = tick % 9 === 0 ? '@streamer_demo 可以點晴天嗎' : tick % 11 === 0 ? '!打卡' : LINES[(tick * 7) % LINES.length]!
  const [setId, id, role] = PANEL_BADGE[name] ?? []
  panel.push(
    message(tick % 13 === 0 ? '新朋友' : name, text, turnAt(tick), {
      demo: 'dock',
      color: tick % 13 === 0 ? null : (PEOPLE[name]?.color ?? null),
      twitchBadges: setId ? [{ setId, id: id!, info: '' }] : [],
      badges: role ? [role] : [],
      firstChat: tick % 13 === 0,
      demoEmote: tick % 5 === 0,
      ...(tick % 6 === 0 ? { sharedFrom: shared('pianocat') } : {}),
    }),
  )
}

const lines = [
  nightbot('歡迎來到聊天室', 0, { sharedFrom: shared('nightowl_tw') }),
  nightbot('記得追隨喔', 1),
  nightbot('!discord 看連結', 2),
  nightbot('點歌用頻道點數「點歌」', 3),
  logged('阿凱', '晚安～今天唱什麼', at(21, 30)),
  logged('鋼琴貓粉', '從貓貓台過來打招呼！', at(21, 31, 16, 30), { sharedFrom: shared('pianocat') }),
  logged('路人甲', '第一次來，這裡好熱鬧', at(21, 32), { firstChat: true }),
  logged('小魚', '@streamer_demo 可以點晴天嗎', at(21, 33)),
  logged('streamer_demo', '好喔等等唱', at(21, 34, 16, 30)),
  logged('pianocat', '等等一起唱合唱！', at(21, 34, 16, 40), { sharedFrom: shared('pianocat') }),
  logged('小雨', '!打卡', at(21, 35)),
  logged('spam_bot_9', '', at(21, 35), {}, true),
  logged('橘子', '主播喝水', at(21, 36), { returningDays: 23, demoEmote: true }),
  logged('莓莓', '歡迎揪團的大家！', at(21, 37)),
]
let history = [
  ...Array.from({ length: 128 - lines.length - panel.length }, (_, i) => message(PANEL[i % PANEL.length]!, LINES[i % LINES.length]!, at(20, 30 + (i % 30)), { demo: 'earlier' })),
  ...panel,
  ...lines,
].sort((a, b) => a.sentAt.localeCompare(b.sentAt))
history = grow(history, Infinity, (i) => message(person(i % 60), line(i), at(20 + (i % 3), i % 60, 16, i % 59), { demo: 'earlier' })).sort((a, b) => a.sentAt.localeCompare(b.sentAt))

function event(kind: Schemas['LogEvent']['kind'], userName: string, sentAt: string, extra: Partial<Schemas['LogEvent']>, id = `ev-${kind}`) {
  return { id, kind, userName, at: sentAt, ...extra }
}
const events = [
  event('resubscribe', '莓莓', at(21, 31), { months: 6, message: '最喜歡這裡了' }),
  event('redemption', '橘子', at(21, 34), { reward: '喝水提醒', cost: 200 }),
  event('cheer', '阿凱', at(21, 35), { bits: 100, message: '加油' }),
  event('raid', 'nightowl_tw', at(21, 37), { viewers: 12 }),
]

events.push(...grow<(typeof events)[number]>([], Infinity, (i) => event('redemption', person(i), at(20 + (i % 3), i % 60), { reward: line(i), cost: 200 }, `ev-many${i}`)))

let pinned: Schemas['PinnedMessage'] | null = { messageId: 'pin-0', userName: 'streamer_demo', text: '今天唱歌回！點歌用頻道點數「點歌」' }
const pin = (next: Schemas['PinnedMessage'] | null) => {
  pinned = next
  publish('chat.pinned', { pinned })
}

/** Marks the lines and says so, as the Host does once Twitch reports them gone. */
function remove(gone: Schemas['ChatRemovedPayload']) {
  for (const m of history) if (m.id === gone.messageId || (m.payload.userId === gone.userId && !m.payload.sharedFrom)) m.deleted = true
  publish('chat.removed', gone)
}

const FLOW_EVENTS = ['redemption', 'cheer', 'resubscribe'] as const
const FLOW_COLORS = ['#7dd3fc', '#86efac', '#f9a8d4', '#fdba74', '#1e3a8a', null]
/** A chat line on every beat, one of the names too dark to read as it is; now and then a first message, an event or a removal. */
export const flow = {
  every: 1,
  arrive(i: number) {
    const now = new Date().toISOString()
    const sent = message(person(i % 200), line(i), now, { color: pick(FLOW_COLORS, i), firstChat: i % 40 === 0, highlighted: i % 25 === 0 })
    history = [...history, sent].slice(-2000)
    publish('chat.message', sent.payload satisfies Schemas['ChatMessagePayload'], { id: sent.id })
    if (i % 12 === 0) events.push(event(pick(FLOW_EVENTS, i / 12), person(i), now, { bits: 100, months: 6, ...(i % 36 === 0 ? { reward: '喝水提醒', cost: 200 } : {}) }, `ev-flow${i}`))
    if (events.length > FLOW_KEPT) events.shift()
    if (i % 60 === 0) {
      remove({ messageId: history.at(-10)!.id })
    }
  },
}

export const snapshot = () => ({ 'chat.pinned': [{ payload: { pinned } }] })

export default {
  '/api/admin/chat/messages': { get: () => history },
  '/api/admin/chat/log': {
    get: (_, __, query) => {
      const from = query.get('from')
      const to = query.get('to')
      // The dock asks for the stream running now, by the real clock: it gets the panel's own events.
      if (from && from > at(23, 59)) return { messages: [], events: panelEvents, truncated: false }
      const within = (sentAt: string) => (!from || sentAt >= from) && (!to || sentAt <= to)
      return { messages: history.filter((m) => within(m.sentAt)), events: events.filter((e) => within(e.at)), truncated: false }
    },
  },
  '/api/admin/chat/periods': {
    get: () => grow([16, 14], 120, (i) => 14 - i).map((day) => ({ kind: 'stream' as const, from: at(20, 0, day), to: at(23, 30, day), firstAt: at(20, 0, day), messages: 128 })),
  },
  '/api/admin/chat/gaps': {
    get: () => [
      { from: at(21, 2), to: at(21, 5), messages: 12, removals: 1, firstMarks: 0, estimated: false },
      { from: at(22, 40), to: at(23, 10), messages: 0, removals: 0, firstMarks: 0, estimated: true },
    ],
  },
  '/api/admin/chat/bots': { get: () => ['nightbot'] },
  '/api/admin/chat/badges': { get: () => BADGES.map(([setId, id, title, label, color]) => ({ setId, id, title, url: badge(label, color) })) },
  '/api/admin/chat/send': {
    post: (_, body) => {
      const sent = message('streamer_demo', body.text, new Date().toISOString())
      history = [...history, sent]
      // The stored message and the live event share one id (the contract), so pin and removal find it.
      publish('chat.message', sent.payload satisfies Schemas['ChatMessagePayload'], { id: sent.id })
      return { message_id: sent.id }
    },
  },
  '/api/admin/chat/pin': {
    put: (_, body) => {
      const found = history.find((m) => m.id === body.message_id)
      pin({ messageId: body.message_id, userName: found?.payload.userName ?? '', text: found?.payload.text ?? null })
    },
  },
  '/api/admin/chat/pin/{message_id}': { delete: () => pin(null) },
  '/api/admin/chat/messages/{message_id}': { delete: (messageId) => remove({ messageId }) },
  // Twitch clears what a viewer said when they are timed out or banned.
  '/api/admin/chat/bans': { post: (_, body) => remove({ userId: body.user_id }) },
} satisfies Handlers
