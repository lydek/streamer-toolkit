// The conditions journeys.mjs walks every journey under: how much data there is, the window size and the look.
import { AUDIT_VIEWPORTS } from '../e2e/layoutChecks.ts'

const SIZES = [[1920, 1080], ...AUDIT_VIEWPORTS]
const DATA = ['一般', '空', '大量']
const THEMES = ['system', 'contrast', 'mocha', 'graphite', 'sakura-night', 'daylight', 'milktea', 'sakura', 'slate', 'contrast-light']

// What the Host would answer for a look, by path.
const text = (percent) => ({ '/api/admin/text-size': percent })
const bottomTabs = { '/api/admin/tab-bar': { groups: ['home', 'song', 'chat', 'interact', 'media', 'viewers'], position: 'bottom' } }
const chatClosed = { '/api/admin/chat-dock': { open: false, width: 340, side: 'right' } }

const make = ([width, height], data = '一般', look = '', settings = {}) => ({
  name: [`${width}×${height}`, data === '一般' ? '' : `資料${data}`, look].filter(Boolean).join('・'), width, height, data, look, settings,
})

export const BASE = make([1280, 720])

/** Data and size are crossed, since a long list hurts most in a small window; a look is tried on one or two sizes. */
export const CASES = [
  BASE,
  ...DATA.flatMap((data) => SIZES.map((size) => make(size, data))).filter((c) => c.name !== BASE.name),
  ...[[1280, 720], [390, 844]].flatMap((size) => [
    make(size, '一般', '文字 90%', text(90)),
    make(size, '一般', '文字 150%', text(150)),
    make(size, '一般', '底部分頁列', bottomTabs),
  ]),
  make([1280, 720], '一般', '收起聊天室', chatClosed),
  make([320, 640], '大量', '文字 150%', text(150)),
  ...THEMES.map((theme) => make([1280, 720], '一般', `主題 ${theme}`, { '/api/admin/theme': theme })),
]

// The lists that grow with use, and how long each is for a busy channel. Below what the app allows (50 rewards, 20 timers,
// 100 commands), where adding one is off on purpose. A 0 is only emptied, never filled up. The running poll is not here: the
// fake has to know there is none, or it refuses a new one (`?contest=none`).
export const LISTS = {
  '/api/admin/bot/commands': { '': 60 },
  '/api/admin/bot/timers': { '': 18 },
  '/api/admin/rewards': { '': 45 },
  '/api/admin/sounds': { sounds: 60 },
  '/api/admin/song-list': { songs: 300, more: 0, found: 0 },
  '/api/admin/song-requests': { queued: 40, reviews: 20, sung: 60 },
  '/api/admin/counters': { '': 30 },
  '/api/admin/feed': { '': 50 },
  '/api/admin/polls/templates': { '': 20 },
  '/api/admin/shoutouts': { '': 50 },
}

/**
 * Runs in the page before anything else: changes what the fake Host answers, so no page's fake needs a second set of
 * data. Added rows come after the real ones and are only shown: the fake does not know them.
 */
export function changeAnswers({ data, settings, lists }) {
  const LONG = '名稱特別長的項目，用來看版面會不會被撐開或切掉'
  const first = new Map()
  const resize = (path, key, value, size) => {
    const at = `${path} ${key}`
    if (data === '大量') {
      if (!Array.isArray(value) || !value.length) return value
      const added = Array.from({ length: Math.max(0, size - value.length) }, (_, i) => {
        const row = structuredClone(value[i % value.length])
        for (const k of ['id', 'twitch_id']) if (row[k]) row[k] = `many-${i}`
        for (const k of ['title', 'name', 'label', 'words']) if (row[k]) row[k] += i % 3 ? ` ${i}` : ` ${i} ${LONG}`
        return row
      })
      return [...value, ...added]
    }
    // 空: what was there at the first look is gone; what the journey adds stays.
    const keyOf = (row) => JSON.stringify(row?.id ?? row)
    const list = Array.isArray(value) ? value : [value]
    if (!first.has(at)) first.set(at, new Set(list.map(keyOf)))
    const left = list.filter((row) => !first.get(at).has(keyOf(row)))
    return Array.isArray(value) ? left : (left[0] ?? null)
  }
  const wrap = (answer) => async (input, init) => {
    const response = await answer(input, init)
    const { pathname } = new URL(input instanceof Request ? input.url : input, location.href)
    const method = input instanceof Request ? input.method : (init?.method ?? 'GET')
    if (method !== 'GET' || !response.ok) return response
    let body
    if (pathname in settings) body = settings[pathname]
    else if (data !== '一般' && pathname in lists) {
      body = await response.json()
      for (const [key, size] of Object.entries(lists[pathname])) {
        if (key) body[key] = resize(pathname, key, body[key], size)
        else body = resize(pathname, key, body, size)
      }
      // The song list's own counts follow its rows.
      if ('linked' in body) {
        const all = [...body.songs, ...body.more]
        Object.assign(body, { total: all.length, linked: all.filter((s) => s.youtube_url).length })
      }
    } else return response
    return new Response(JSON.stringify(body), { status: 200, headers: { 'content-type': 'application/json' } })
  }
  let current = window.fetch
  Object.defineProperty(window, 'fetch', { configurable: true, get: () => current, set: (answer) => (current = wrap(answer)) })
}
