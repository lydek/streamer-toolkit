// The old prototype's demo viewers and custom roles, shared by 觀眾清單 and 自訂身分組. No contract yet, so memory only.
import { reactive } from 'vue'
import { at, grow, login, many, name, person } from '../../many'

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

export const groups = reactive<Group[]>(grow<Group>([
  { name: '繪師', color: '#f472b6', count: 2, show: true },
  { name: '老觀眾', color: '#facc15', count: 18, show: true },
  { name: '剪輯師', color: '#60a5fa', count: 1, show: false },
  { name: '美術組', color: '#fb923c', count: 4, show: true },
  { name: '音樂人', color: '#34d399', count: 3, show: true },
  { name: '遊戲達人', color: '#a78bfa', count: 6, show: true },
  { name: '抓寶高手', color: '#f87171', count: 2, show: false },
  { name: '夜貓子', color: '#94a3b8', count: 9, show: true },
  { name: '催稿組', color: '#e879f9', count: 1, show: true },
  { name: '圖庫管理員', color: '#2dd4bf', count: 2, show: false },
  { name: '超級無敵長長長長的身分組', color: '#ffffff', count: 1, show: true },
], Infinity, (i) => ({ name: name(i), color: at(['#f472b6', '#facc15', '#60a5fa', '#34d399', '#fb923c', '#a78bfa', '#f87171', '#94a3b8', '#e879f9', '#2dd4bf', '#ffffff', '#000000'], i), count: i % 5 ? i : 180 + i, show: i % 3 > 0 })))

export const viewers = reactive<Viewer[]>(grow<Viewer>([
  { name: '示範實況主', login: 'demo_streamer', color: '#5a4f3f', twitch: 'broadcaster', groups: [], test: false, checkins: 0, stamps: 0, card: '0 / 10', guessed: 0, firstSeen: '2025/01/05', lastSeen: '今天' },
  { name: '小魚', login: 'fish_tw', color: '#3a3f6b', twitch: 'subscriber', groups: [groups[0]!], test: false, checkins: 47, stamps: 12, card: '7 / 10', guessed: 3, firstSeen: '2025/03/02', lastSeen: '今天' },
  { name: '阿凱', login: 'kai_0921', color: '#3f5a4a', twitch: 'moderator', groups: [], test: false, checkins: 30, stamps: 8, card: '0 / 10', guessed: 0, firstSeen: '2025/04/11', lastSeen: '今天' },
  { name: '莓莓', login: 'berry_b', color: '#5a3f4f', twitch: 'vip', groups: [groups[1]!], test: false, checkins: 13, stamps: 3, card: '3 / 10', guessed: 1, firstSeen: '2025/06/20', lastSeen: '11/16' },
  { name: 'test_bot_01', login: 'test_bot_01', color: '#33384f', groups: [], test: true, checkins: 5, stamps: 5, card: '5 / 10', guessed: 0, firstSeen: '2025/11/10', lastSeen: '11/10' },
], Infinity, (i) => ({ name: person(i), login: login(i), color: '#3a3f6b', twitch: at(['subscriber', 'moderator', 'vip', undefined] as const, i), groups: groups.slice(i % 9, (i % 9) + (i % 4)), test: false, checkins: i % 90, stamps: i % 12, card: `${i % 10} / 10`, guessed: i % 5, firstSeen: '2025/07/01', lastSeen: '11/02' })))

// The viewers the store holds with a many-items amount asked for; the fixed demo number otherwise.
export const TOTAL_VIEWERS = many ? viewers.length : 312
if (many) viewers[1]!.groups = groups.slice(0, 40)

export const audit = reactive(grow([
  { time: '11/18 21:05', who: '小魚', text: '扣 2 格', note: '換一首點歌' },
  { time: '11/16 22:10', who: '小魚', text: '補登 11/15 的打卡', note: '' },
  { time: '11/10 19:02', who: 'test_bot_01', text: '標為測試帳號', note: '' },
  { time: '10/02 21:00', who: '小魚', text: '加入身分組「繪師」', note: '' },
], Infinity, (i) => ({ time: '10/01 20:30', who: person(i), text: '扣 1 格', note: name(i) })))

export function log(who: string, text: string, note = '') {
  const d = new Date()
  const two = (n: number) => String(n).padStart(2, '0')
  audit.unshift({ time: `${two(d.getMonth() + 1)}/${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}`, who, text, note })
}

export function removeGroup(group: Group) {
  for (const v of viewers) v.groups = v.groups.filter((g) => g !== group)
  groups.splice(groups.indexOf(group), 1)
}
