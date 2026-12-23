// How much made-up data the fakes hold, from the URL: `?many=300` fills each list that grows with use up to 300 items,
// `?many` (or `?data=many`) is 30, and no query (or `?many=0`) leaves every fake as it was. The URL is the only place
// it is kept, so it survives a reload and needs no storage (a sandboxed frame has none). Imports nothing: fakes use
// this, and they are evaluated before any app code.
export const MAX_AMOUNT = 2000
/** Rows a list keeps while data flows into it (the Host keeps or sends no more either), so a long run measures the app's
 *  memory and not the fakes'. A list that starts longer keeps its length. */
export const FLOW_KEPT = 200

/** The amount a query string asks for; `null` for the default data. */
export function amountOf(search: string): number | null {
  const query = new URLSearchParams(search)
  const value = query.get('many') ?? (query.get('data') === 'many' ? '' : null)
  if (value === null) return null
  const n = Math.trunc(Number(value))
  if (value.trim() === '' || !Number.isFinite(n)) return 30
  return n === 0 ? null : Math.min(MAX_AMOUNT, Math.max(1, n))
}

/** `href` asking for `n` items (clamped), or for the default data with `null`. */
export function withAmount(href: string, n: number | null): string {
  const url = new URL(href)
  url.searchParams.delete('data')
  if (n === null) url.searchParams.delete('many')
  else url.searchParams.set('many', String(Math.min(MAX_AMOUNT, Math.max(1, Math.trunc(n) || 30))))
  return url.href
}

/** Read once, when the page loads; the switcher reloads to change it. */
export const amount = typeof location === 'undefined' ? null : amountOf(location.search)
export const many = amount !== null

/** `list`, and after it as many made-up items as it takes to reach the amount asked for, or `max` if that is less. */
export function grow<T>(list: T[], max: number, make: (i: number) => T): T[] {
  if (amount === null) return list
  const length = Math.max(0, Math.min(amount, max) - list.length)
  return [...list, ...Array.from({ length }, (_, i) => make(list.length + i))]
}

export const at = <T>(list: readonly T[], i: number): T => list[i % list.length]!

// The word lists of each pair have lengths with no common divisor, so the pairs do not repeat before both are used up.
const pair = (a: readonly string[], b: readonly string[], i: number) =>
  at(a, i) + at(b, i) + (i < a.length * b.length ? '' : String(i))

const FIRST = ['小', '阿', '大', '夜', '貓', '星', '月', '雲', '奶', '糖', '海', '山', '風', '雪', '茶', '栗']
const LAST = ['魚', '凱', '莓', '橘子', '雨', '糰子', '麻糬', '布丁', '喵', '熊', '檸檬', '泡芙', '仙貝', '可可', '餅乾', '芋圓', '豆花']
const LONG_PEOPLE = ['每晚準時報到的夜貓子觀眾', '看三年還學不會存檔的人', '路過結果待到關台的路人']
/** A viewer's display name, different for each `i`; every 13th is about as long as Twitch allows. */
export const person = (i: number) => (i % 13 === 6 ? `${at(LONG_PEOPLE, i)}${i}` : pair(FIRST, LAST, i))

const WORDS = ['moon', 'neko', 'tea', 'star', 'cloud', 'panda', 'mochi', 'fox']
/** A Twitch login, different for each `i`, at most 25 characters. */
export const login = (i: number) => (i % 13 === 6 ? `the_longest_owl_${i}` : `${at(WORDS, i)}_tw_${i}`)

const TOPICS = ['開場', '雜談', '抽獎', '歡迎', '喝水', '休息', '遊戲', '唱歌', '生日', '感謝', '公告', '挑戰', '翻車', '打王', '週末']
const KINDS = ['提醒', '時間', '說明', '專用', '慶祝', '大全', '備用', '連結']
/** A short name without spaces, different for each `i`: a command, a tag, a chip. */
export const word = (i: number) => pair(TOPICS, KINDS, i)
/** A name as a streamer would type it, different for each `i`; every 11th is very long. */
export const name = (i: number) => (i % 11 === 5 ? `${word(i)}：週五深夜加長版，開台前記得先確認麥克風和攝影機` : word(i))

const MOODS = ['夜裡的', '遠方的', '小小', '最後的', '夏日', '雨後的', '城市', '未寄出的', '凌晨三點的', '紙上的']
const THINGS = ['星光', '便當', '電車', '告白', '海風', '情歌', '約定', '地圖', '煙火', '貓', '月台']
const ARTISTS = ['南方樂隊', '林小夏', '夜航員', '陳海風', '月台少年', 'Aki', 'Mori', '雨天製作所與深夜合唱團']
export const song = (i: number) => ({
  title: i % 9 === 4 ? `如果很多年以後我們在${pair(MOODS, THINGS, i)}底下再次遇見（重新編曲 Live 版）` : pair(MOODS, THINGS, i),
  artist: at(ARTISTS, i),
})

const LINES = [
  '今天也來了～',
  '這首可以再唱一次嗎',
  '主播記得喝水，已經三個小時了',
  '哈哈哈哈哈剛剛那一段我要剪下來',
  '第一次來，請問平常都是幾點開台？',
  '週末要不要開合作台？上次跟貓貓那場真的很好笑，希望可以再來一次，我會揪朋友一起來看',
  '+1',
  '這張地圖的左邊有隱藏寶箱喔',
  '晚安',
  '歌單網址可以再貼一次嗎？剛剛被洗掉了 https://example.com/a-very-long-song-list-address',
  '加油！下一把一定過',
]
/** A chat line or message text. */
export const line = (i: number) => at(LINES, i)

/** An ISO time `i` steps of `minutes` before now. */
export const before = (i: number, minutes = 7) => new Date(Date.now() - i * minutes * 60_000).toISOString()
