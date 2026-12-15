// The old prototype's demo viewers and custom roles, shared by 觀眾清單 and 自訂身分組. No contract yet, so memory only.
import { reactive } from 'vue'

export interface Group {
  name: string
  color: string
  /** Members, including viewers the demo list does not show. */
  count: number
  show: boolean
}

export interface Viewer {
  name: string
  login: string
  color: string
  /** Twitch's own role: `broadcaster`, `subscriber`, `moderator` or `vip`. */
  twitch?: 'broadcaster' | 'subscriber' | 'moderator' | 'vip'
  groups: Group[]
  test: boolean
  checkins: number
  stamps: number
  card: string
  guessed: number
  firstSeen: string
  lastSeen: string
}

export const groups = reactive<Group[]>([
  { name: '繪師', color: '#f472b6', count: 2, show: true },
  { name: '老觀眾', color: '#facc15', count: 18, show: true },
  { name: '剪輯師', color: '#60a5fa', count: 1, show: false },
])

export const viewers = reactive<Viewer[]>([
  { name: '示範實況主', login: 'demo_streamer', color: '#5a4f3f', twitch: 'broadcaster', groups: [], test: false, checkins: 0, stamps: 0, card: '0 / 10', guessed: 0, firstSeen: '2025/01/05', lastSeen: '今天' },
  { name: '小魚', login: 'fish_tw', color: '#3a3f6b', twitch: 'subscriber', groups: [groups[0]!], test: false, checkins: 47, stamps: 12, card: '7 / 10', guessed: 3, firstSeen: '2025/03/02', lastSeen: '今天' },
  { name: '阿凱', login: 'kai_0921', color: '#3f5a4a', twitch: 'moderator', groups: [], test: false, checkins: 30, stamps: 8, card: '0 / 10', guessed: 0, firstSeen: '2025/04/11', lastSeen: '今天' },
  { name: '莓莓', login: 'berry_b', color: '#5a3f4f', twitch: 'vip', groups: [groups[1]!], test: false, checkins: 13, stamps: 3, card: '3 / 10', guessed: 1, firstSeen: '2025/06/20', lastSeen: '11/16' },
  { name: 'test_bot_01', login: 'test_bot_01', color: '#33384f', groups: [], test: true, checkins: 5, stamps: 5, card: '5 / 10', guessed: 0, firstSeen: '2025/11/10', lastSeen: '11/10' },
])

export const TOTAL_VIEWERS = 312

export const audit = reactive([
  { time: '11/18 21:05', who: '小魚', text: '扣 2 格', note: '換一首點歌' },
  { time: '11/16 22:10', who: '小魚', text: '補登 11/15 的打卡', note: '' },
  { time: '11/10 19:02', who: 'test_bot_01', text: '標為測試帳號', note: '' },
  { time: '10/02 21:00', who: '小魚', text: '加入身分組「繪師」', note: '' },
])

export function log(who: string, text: string, note = '') {
  const d = new Date()
  const two = (n: number) => String(n).padStart(2, '0')
  audit.unshift({ time: `${two(d.getMonth() + 1)}/${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}`, who, text, note })
}

export function removeGroup(group: Group) {
  for (const v of viewers) v.groups = v.groups.filter((g) => g !== group)
  groups.splice(groups.indexOf(group), 1)
}
