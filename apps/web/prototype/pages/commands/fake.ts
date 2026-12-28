// 聊天機器人: the old prototype's commands, timed messages and automatic replies. One fake serves the three pages.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { MAX_AMOUNT, at, grow, line, name, word } from '../../many'
import { counterNames } from '../counters/fake'
import { BRACES, VALUES, randomRange } from '../../../src/admin/varValues'

type Schemas = components['schemas']
type Command = Schemas['BotCommandView'] & { reply_en?: string }

let count = 0
const command = (name: string, reply: string, extra: Partial<Command> = {}): Command => ({
  id: `c${++count}`,
  name,
  reply,
  more: [],
  allowed: 'everyone',
  cooldown_seconds: 30,
  viewer_cooldown_seconds: 0,
  enabled: true,
  ...extra,
})
let commands = [
  command('discord', '歡迎加入 Discord：discord.gg/xxxx', { reply_en: 'Join our Discord: discord.gg/xxxx', viewer_cooldown_seconds: 300 }),
  command('歌單', '歌單在這裡：example.com/songs', { allowed: 'subscriber', cooldown_seconds: 60, enabled: false }),
  command('運勢', '{觀眾} 今天大吉！做什麼都很順，記得把握機會。', { more: ['{觀眾} 今天小吉，慢慢來，好事會自己找上門。', '{觀眾} 今天諸事不宜……那就留在聊天室陪主播吧。'] }),
]

commands = grow(commands, Infinity, (i) => command(word(i), line(i), { allowed: at(['everyone', 'subscriber', 'moderator'] as const, i) }))

const other = (module: string, name: string, allowed: Schemas['Allowed'] = 'everyone', fixed = false): Schemas['OtherCommandView'] => ({ module, name, allowed, fixed })
const others = [
  other('checkin', '打卡'),
  other('songs', '點歌'),
  other('music', 'play', 'subscriber'),
  other('clips', 'so', 'moderator', true),
  other('clips', 'replay', 'moderator', true),
  other('counter', '抽獎'),
  other('counter', '抽獎 +1', 'moderator'),
  other('counter', '抓包'),
  other('counter', '抓包 +1', 'moderator'),
]

others.push(...grow<Schemas['OtherCommandView']>([], Infinity, (i) => other(at(['counter', 'music', 'songs', 'clips'], i), word(i + MAX_AMOUNT))))

const soon = (minutes: number) => new Date(Date.now() + minutes * 60_000).toISOString()
let timers: Schemas['BotTimerView'][] = [
  { id: 't1', name: 'Discord 宣傳', message: '還沒加入 Discord 嗎？輸入 !discord 看連結', every_minutes: 15, min_chat_lines: 10, enabled: true, next_at: soon(4) },
  { id: 't2', name: '喝水提醒', message: '大家記得喝水 💧', every_minutes: 30, min_chat_lines: 5, enabled: true, next_at: soon(12) },
]

timers = grow(timers, Infinity, (i) => ({ id: `tm${i}`, name: name(i), message: line(i), every_minutes: 5 + (i % 12) * 5, min_chat_lines: i % 20, enabled: i % 4 > 0, next_at: soon(i) }))

let greetings: Schemas['BotGreetings'] = {
  follow: { enabled: true, message: '謝謝 {觀眾} 的追隨，歡迎！' },
  first_chat: { enabled: false, message: '歡迎 {觀眾} 第一次來聊天！' },
  // The old prototype's line has a {次數}; the Host has no such variable (docs/modules/chat-bot.md), so it is left out.
  returning: { enabled: true, message: '{觀眾} 歡迎回來！', days: 7, post: false },
  sub: { enabled: true, message: '感謝 {觀眾} 的訂閱！' },
  bits: { enabled: true, small: '謝謝 {觀眾} 的 {數量} 小奇點！', medium: '哇！{觀眾} 送了 {數量} 小奇點，太感謝了！', large: '{觀眾} 你是大老闆！{數量} 小奇點！' },
  raid: { enabled: true, message: '感謝 {觀眾} 帶著 {數量} 人揪團！' },
}

// What the Host fills in, with the sample values it would have.
function filled(body: Schemas['BotPreviewBody']): Schemas['BotPreview'] {
  // Only a command has one, with or without words after it.
  const target = body.args == null ? undefined : body.args.trim().split(/\s+/)[0]?.replace(/^@+/, '') || body.viewer || undefined
  const values: Record<string, string | undefined> = {
    user: body.viewer ?? undefined,
    觀眾: body.viewer ?? undefined,
    args: body.args ?? undefined,
    參數: body.args ?? undefined,
    target,
    amount: body.amount?.toString(),
    數量: body.amount?.toString(),
    對象: target,
    followage: '3 個月',
    追隨時間: '3 個月',
    uptime: '1 小時 23 分鐘',
    直播時長: '1 小時 23 分鐘',
  }
  const left = new Set<string>()
  const text = body.template.replace(BRACES, (typed, name: string) => {
    const [, prefix, given] = /^(random|隨機|pick|抽|count|計數):(.*)/s.exec(name) ?? []
    const kind = { random: 'random', 隨機: 'random', pick: 'pick', 抽: 'pick', count: 'count', 計數: 'count' }[prefix ?? '']
    if (kind && VALUES[kind]!(given!) && (kind !== 'count' || counterNames().includes(given!))) {
      if (kind === 'pick') return given!.split('|').map((o) => o.trim()).find(Boolean)!
      if (kind === 'count') return '7'
      const { min, max, places } = randomRange(given!)!
      const step = 10 ** places
      const low = Math.round(min * step)
      return ((low + Math.floor(Math.random() * (Math.round(max * step) - low + 1))) / step).toFixed(places)
    }
    const value = values[name]
    if (value !== undefined) return value
    left.add(typed)
    return typed
  })
  return { left: [...left], text: text.trim() || null }
}

const commandInvalid = (body: Schemas['BotCommandBody']) => !body.name.replace(/^!/, '').trim() || !body.reply.trim()
const timerInvalid = (body: Schemas['BotTimerBody']) =>
  !body.name.trim() || !body.message.trim() || body.every_minutes < 5 || body.every_minutes > 120 || body.min_chat_lines < 0 || body.min_chat_lines > 100
const named = (body: Schemas['BotCommandBody']) => ({ ...body, name: body.name.trim().replace(/^!/, '') })
// A name another command has, ignoring case: one of the bot's own or another feature's. The Host answers 409 `commands.taken`
// with the owner (CommandTakenBody); a Fail carries only the code, so the app's message misses `{feature}` and `{label}`.
// The page checks the lists first, so only a race reaches it.
const taken = (name: string, except?: string) =>
  commands.some((c) => c.id !== except && c.name.toLowerCase() === name.toLowerCase()) || others.some((o) => o.name.toLowerCase() === name.toLowerCase())

type Greeting = Record<string, unknown>
const trimmed = (g: Greeting) => Object.fromEntries(Object.entries(g).map(([k, v]) => [k, typeof v === 'string' ? v.trim() : v]))
// The Host refuses a message over 500 characters, an empty one that is switched on (the 回訪 one only when it posts), and 回訪 days outside 1-365.
const greetingInvalid = (g: Greeting) => {
  const messages = Object.values(g).filter((v): v is string => typeof v === 'string')
  const days = typeof g.days === 'number' ? g.days : 1
  return messages.some((m) => [...m].length > 500) || (g.enabled === true && g.post !== false && messages.some((m) => !m)) || days < 1 || days > 365
}

export default {
  '/api/admin/bot/commands': {
    get: () => commands,
    post: (_, body) => {
      if (commandInvalid(body)) return new Fail('bot.invalid', 400)
      if (taken(named(body).name)) return new Fail('commands.taken', 409)
      const added = { ...named(body), more: body.more ?? [], id: `c${++count}` }
      commands = [...commands, added]
      return added
    },
  },
  '/api/admin/bot/commands/{id}': {
    put: (id, body) => {
      const old = commands.find((c) => c.id === id)
      if (!old) return new Fail('bot.not_found', 404)
      if (commandInvalid(body)) return new Fail('bot.invalid', 400)
      if (taken(named(body).name, id)) return new Fail('commands.taken', 409)
      // A rewritten reply drops its English line.
      const next: Command = { ...named(body), id, reply_en: body.reply === old.reply ? old.reply_en : undefined }
      commands = commands.map((c) => (c.id === id ? next : c))
      return next
    },
    delete: (id) => {
      if (!commands.some((c) => c.id === id)) return new Fail('bot.not_found', 404)
      commands = commands.filter((c) => c.id !== id)
    },
  },
  '/api/admin/bot/other-commands': { get: () => others },
  '/api/admin/bot/status': { get: () => ({ dropped: 0 }) },
  // As the Host: one message of up to 500 characters.
  '/api/admin/bot/preview': { post: (_, body) => ([...body.template].length > 500 ? new Fail('bot.invalid', 400) : filled(body)) },
  '/api/admin/bot/timers': {
    get: () => timers,
    post: (_, body) => {
      if (timerInvalid(body)) return new Fail('bot.invalid_timer', 400)
      const added = { ...body, id: `t${++count}`, next_at: body.enabled ? soon(body.every_minutes) : null }
      timers = [...timers, added]
      return added
    },
  },
  '/api/admin/bot/timers/{id}': {
    put: (id, body) => {
      if (!timers.some((t) => t.id === id)) return new Fail('bot.not_found', 404)
      if (timerInvalid(body)) return new Fail('bot.invalid_timer', 400)
      const next = { ...body, id, next_at: body.enabled ? soon(body.every_minutes) : null }
      timers = timers.map((t) => (t.id === id ? next : t))
      return next
    },
    delete: (id) => {
      if (!timers.some((t) => t.id === id)) return new Fail('bot.not_found', 404)
      timers = timers.filter((t) => t.id !== id)
    },
  },
  '/api/admin/bot/greetings': {
    get: () => greetings,
    put: (_, body) => {
      const next = Object.fromEntries(Object.entries(body).map(([kind, g]) => [kind, trimmed(g as Greeting)])) as Schemas['BotGreetings']
      if (Object.values(next).some((g) => greetingInvalid(g as Greeting))) return new Fail('bot.invalid_greetings', 400)
      greetings = next
      return greetings
    },
  },
} satisfies Handlers
