// The chat bot's message variables (docs/modules/chat-bot.md), by their English names, and where each applies.
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'

/** What the chat would get for a message: filled in by the Host, never sent. */
export const tryMessage = (body: Schemas['BotPreviewBody']) => api(client.POST('/api/admin/bot/preview', { body }))
export const tryError = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

/** How long until a timed message goes out, `at` its next time. */
export function timerDue(at: string, t: (key: string, values?: Record<string, unknown>) => string) {
  const minutes = Math.max(0, Math.round((Date.parse(at) - Date.now()) / 60_000))
  return minutes ? t('bot.timers.inMinutes', { n: minutes }) : t('bot.timers.soon')
}

/** A variable short enough to list: a very long one is cut. */
export const shortVar = (v: string) => (v.length > 16 ? `${v.slice(0, 15)}…` : v)

export type BotVar =
  | 'user' | 'args' | 'target' | 'followage' | 'random' | 'pick' | 'count' | 'uptime' | 'amount'
  // Only in the replies to song requests (docs/modules/songs.md).
  | 'title' | 'artist' | 'position' | 'words' | 'days'

/** What the Host calls each one in a message: not a display string, the bot fills in only these. */
export const VAR_NAMES: Record<BotVar, string> = {
  user: '觀眾',
  args: '參數',
  target: '對象',
  followage: '追隨時間',
  random: '隨機',
  pick: '抽',
  count: '計數',
  uptime: '直播時長',
  amount: '數量',
  title: '歌名',
  artist: '歌手',
  position: '順位',
  words: '輸入',
  days: '天數',
}

/** The part after the `:` a chip inserts, for typing over. */
export const VAR_SAMPLES: Partial<Record<BotVar, string>> = { random: '1-100', pick: '甲|乙', count: '名稱' }

/** The variable as a chip inserts it: by its Chinese name, as in the messages the Host starts with. */
export const token = (v: BotVar) => `{${VAR_NAMES[v]}${VAR_SAMPLES[v] ? `:${VAR_SAMPLES[v]}` : ''}}`

export const COMMAND_VARS: readonly BotVar[] = ['user', 'args', 'target', 'followage', 'random', 'pick', 'count', 'uptime']
export const TIMER_VARS: readonly BotVar[] = ['random', 'pick', 'count', 'uptime']
export const GREETING_VARS: readonly BotVar[] = ['user', 'amount']
export const SONG_REPLY_VARS: readonly BotVar[] = ['user', 'title', 'artist', 'position', 'words', 'days']
