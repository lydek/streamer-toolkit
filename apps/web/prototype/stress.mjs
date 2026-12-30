// Opens the prototype's live pages while data keeps coming in (world.ts, `startFlow`) and reports what the streamer
// would feel: things that move under the pointer, a focus that is lost, frames that stall, and memory that only grows.
// It reports, it is no gate: the exit code is 1 only when a page throws, runs wide or could not be measured.
//   node apps/web/prototype/stress.mjs [--rate 20] [--seconds 5] [--soak 30] [--only /songs,/redemptions]
// Run after proto:build. Frame times are this computer's in headless Chromium, not WebView2's: compare two runs, not a limit.
import { resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { chromium } from '@playwright/test'
import { preview } from 'vite'

const { values: args } = parseArgs({ options: { rate: { type: 'string', default: '20' }, seconds: { type: 'string', default: '5' }, soak: { type: 'string', default: '30' }, only: { type: 'string' } } })
// A typo (`5s`) would measure nothing and look like a clean run.
const [RATE, SECONDS, SOAK] = ['rate', 'seconds', 'soak'].map((name) => {
  const n = Number(args[name])
  if (!(n > 0 && Number.isFinite(n))) throw new Error(`--${name} takes a number above 0, not "${args[name]}"`)
  return n
})
const PAGES = args.only?.split(',') ?? ['/', '/chat-log', '/alert-log', '/redemptions', '/songs', '/singing-booth', '/alerts', '/polls', '/counters', '/checkin', '/viewers', '/leaderboard', '/obs-sources',
  // A drawer: the home page and the start of its tile's name.
  '/#兌換紀錄', '/#點歌', '/#投票與預測', '/#打卡']
// The widest has the chat docked beside the page. The phone run also keeps a control focused; the others do not, since
// the browser scrolls to hold a focused control still, which would hide what a pointer sees move.
const SIZES = [[1920, 1080], [1366, 768], [390, 844]]

const site = await preview({ configFile: resolve(import.meta.dirname, 'vite.config.ts') })
const origin = site.resolvedUrls.local[0].replace(/\/$/, '')
const browser = await chromium.launch({ args: ['--js-flags=--expose-gc'] })

/** Runs in the page before it: counts requests, stalled frames and layout shifts. */
const watch = () => {
  const m = (window.__m = { requests: 0, long: [], frames: [], shifts: [] })
  let fetch = window.fetch
  Object.defineProperty(window, 'fetch', { get: () => (...a) => (m.requests++, fetch(...a)), set: (f) => (fetch = f) })
  new PerformanceObserver((l) => l.getEntries().forEach((e) => m.long.push(e.duration))).observe({ type: 'longtask' })
  const label = (n) => (n?.nodeType === 1 ? n : n?.parentElement)?.closest('[class], main')
  new PerformanceObserver((l) => {
    for (const e of l.getEntries()) for (const s of e.sources) {
      const el = label(s.node)
      m.shifts.push({ who: el ? `${el.tagName.toLowerCase()}.${[...el.classList].slice(0, 2).join('.')}` : '?', by: Math.round(s.currentRect.y - s.previousRect.y) })
    }
  }).observe({ type: 'layout-shift' })
  let last
  requestAnimationFrame(function tick(t) {
    if (last) m.frames.push(t - last)
    last = t
    requestAnimationFrame(tick)
  })
}

/** Opens the page for `use`, and closes it whatever happens: one left open would keep its data flowing beside the others. */
async function withPage(route, [width, height], use) {
  const context = await browser.newContext({ viewport: { width, height }, locale: 'zh-TW' })
  try {
    const page = await context.newPage()
    const errors = []
    page.on('pageerror', (e) => errors.push(e.message.split('\n')[0]))
    page.on('console', (c) => c.type() === 'error' && errors.push(c.text().split('\n')[0]))
    await page.addInitScript(watch)
    const [path, tile] = route.split('#')
    await page.goto(`${origin}/admin${path}`)
    await page.waitForTimeout(1500)
    if (await page.evaluate(() => document.querySelector('#app').__vue_app__.config.globalProperties.$router.currentRoute.value.matched.some((m) => m.path.includes('(.*)')))) throw new Error('沒有這一頁')
    if (tile) {
      await page.locator('main').getByRole('button', { name: new RegExp(`^${tile} `) }).first().click({ timeout: 5000 })
      await page.waitForTimeout(700)
    }
    return await use({ context, page, errors })
  } finally {
    await context.close()
  }
}

const press = (route, size) => withPage(route, size, async ({ page, errors }) => {
  // The controls on screen as the flow starts, the last of them focused: where are they when it ends?
  await page.evaluate(([drawer, focused]) => {
    const inside = drawer ? ':is(aside.drawer-aside:not([hidden]), dialog.drawer-dialog[open])' : 'main'
    const seen = [...document.querySelectorAll(`${inside} :is(button, a, input, select, [role=switch])`)].filter((e) => e.checkVisibility({ visibilityProperty: true }) && !e.disabled && e.getBoundingClientRect().top < innerHeight)
    if (!seen.length) throw new Error('畫面上沒有任何按鈕或欄位')
    window.__seen = seen.map((el) => ({ el, y: el.getBoundingClientRect().y, name: el.getAttribute('aria-label') ?? el.textContent.trim() }))
    // Whose row a click on each row's button would reach.
    window.__whose = (x, y) => document.elementFromPoint(x, y)?.closest('tr, li')?.dataset.whose
    window.__rows = seen.filter((e) => e.tagName === 'BUTTON' && e.closest('tr, li')).map((el, i) => {
      const { x, y, width, height } = el.getBoundingClientRect()
      const row = el.closest('tr, li')
      row.dataset.whose ??= `row ${i}`
      return { el, x: x + width / 2, y: y + height / 2, name: `${el.getAttribute('aria-label') ?? el.textContent.trim()}（${row.innerText.trim().replace(/\s+/g, ' ').slice(0, 24)}）` }
    }).map((b) => ({ ...b, whose: window.__whose(b.x, b.y) })).filter((b) => b.whose)
    // The mouse is on the middle one (moved below): only its own list can be held still for it.
    const listOf = (el) => el.closest('ul, ol, table')
    const middle = window.__rows[Math.floor(window.__rows.length / 2)]
    window.__rows = window.__rows.filter((b) => listOf(b.el) === listOf(middle.el))
    const focus = focused ? seen.filter((e) => e.tagName === 'BUTTON').at(-1) : undefined
    focus?.focus({ preventScroll: true })
    window.__focus = focus
    Object.assign(window.__m, { requests: 0, long: [], frames: [], shifts: [] })
    window.__at = middle && { x: middle.x, y: middle.y }
  }, [route.includes('#'), size[0] < 600])
  // On its way to press: it moves all the while, as a list left alone does catch up (steadyRows.ts).
  const at = await page.evaluate(() => window.__at)
  if (at) await page.mouse.move(at.x, at.y)
  await page.evaluate((rate) => window.__fake.flow(rate), RATE)
  for (let i = 0; i < SECONDS * 2; i++) {
    if (at) await page.mouse.move(at.x + (i % 2 ? 1 : -1), at.y)
    await page.waitForTimeout(500)
  }
  const r = await page.evaluate(() => {
    window.__fake.flow(0)
    const m = window.__m
    const gone = window.__seen.filter((s) => !s.el.isConnected)
    const moved = window.__seen.filter((s) => s.el.isConnected && Math.abs(s.el.getBoundingClientRect().y - s.y) > 4)
    const shifts = {}
    for (const { who, by } of m.shifts) {
      const seen = (shifts[who] ??= { times: 0, by: 0 })
      seen.times++
      seen.by = Math.max(seen.by, Math.abs(by))
    }
    const frames = m.frames.sort((a, b) => a - b)
    return {
      seen: window.__seen.length, gone: gone.map((g) => g.name), moved: moved.map((g) => g.name),
      other: window.__rows.filter((b) => window.__whose(b.x, b.y) !== b.whose).map((b) => b.name), rows: window.__rows.length,
      focus: window.__focus ? (document.activeElement === window.__focus ? 'kept' : `lost: ${window.__focus.getAttribute('aria-label') ?? window.__focus.textContent.trim()}`) : 'none',
      shifts: Object.entries(shifts).sort((a, b) => b[1].times - a[1].times).slice(0, 4).map(([who, s]) => `${who} ×${s.times} ≤${s.by}px`),
      requests: m.requests, long: m.long.length, longest: Math.round(Math.max(0, ...m.long)), p95: Math.round(frames[Math.floor(frames.length * 0.95)] ?? 0),
      wide: document.documentElement.scrollWidth - innerWidth,
    }
  })
  return { route, width: size[0], errors: [...new Set(errors)], ...r }
})

/** Heap (after a collection), nodes and listeners at even points of a long flow, walking between pages all the while. */
const soak = (rate, walk) => withPage('/', SIZES[0], async ({ context, page, errors }) => {
  const cdp = await context.newCDPSession(page)
  await cdp.send('Performance.enable')
  const rows = []
  const take = async () => {
    await cdp.send('HeapProfiler.collectGarbage')
    const m = Object.fromEntries((await cdp.send('Performance.getMetrics')).metrics.map((x) => [x.name, x.value]))
    rows.push({ beats: await page.evaluate(() => window.__fake.beats()), mb: Math.round(m.JSHeapUsedSize / 1e5) / 10, nodes: m.Nodes, listeners: m.JSEventListeners })
  }
  await page.evaluate((r) => window.__fake.flow(r), rate)
  const end = Date.now() + SOAK * 1000
  let walked = 0
  const go = (to) => page.evaluate((to) => document.querySelector('#app').__vue_app__.config.globalProperties.$router.push(to), to).catch((e) => errors.push(`${to}：${e.message.split('\n')[0]}`))
  for (let next = 0; Date.now() < end; ) {
    if (walk) await go(WALK[walked++ % WALK.length])
    await page.waitForTimeout(walk ? 150 : 500)
    if (Date.now() >= next) {
      await take()
      next = Date.now() + (SOAK * 1000) / 5
    }
  }
  await page.evaluate(() => window.__fake.flow(0))
  await go('/')
  await page.waitForTimeout(500)
  await take()
  return { rate, walked, errors: [...new Set(errors)], rows }
})

const WALK = PAGES.filter((p) => !p.includes('#'))
const jobs = PAGES.flatMap((route) => SIZES.map((size) => [route, size]))
const results = []
let long = []
try {
  // Six at a time: enough to finish in a minute, few enough that the pages do not stall each other.
  await Promise.all(Array.from({ length: 6 }, async () => {
    for (let job; (job = jobs.shift()); ) results.push(await press(...job).catch((e) => ({ route: job[0], width: job[1][0], broken: e.message.split('\n')[0] })))
  }))
  // Only then the long runs, which would slow the frames measured above.
  const failed = (rate) => (e) => ({ rate, walked: 0, errors: [e.message.split('\n')[0]], rows: [] })
  if (!args.only) long = await Promise.all([soak(200, false).catch(failed(200)), soak(50, true).catch(failed(50))])
} finally {
  await browser.close()
  await site.close()
}

console.log(`每秒 ${RATE} 筆，各 ${SECONDS} 秒`)
for (const r of results.sort((a, b) => a.route.localeCompare(b.route) || b.width - a.width)) {
  if (r.broken) {
    console.log(`${r.route} ${r.width}px  沒量到：${r.broken}`)
    continue
  }
  console.log(`${r.route} ${r.width}px  滑鼠指標下換了列 ${r.other.length}/${r.rows}  位移 ${r.moved.length}/${r.seen}  換掉 ${r.gone.length}  焦點 ${r.focus}  請求 ${r.requests}  長任務 ${r.long}（最長 ${r.longest} ms）  影格 p95 ${r.p95} ms${r.wide > 0 ? `  超出寬度 ${r.wide}px` : ''}`)
  if (r.other.length) console.log(`    會按到別列：${r.other.slice(0, 3).join('、')}`)
  if (r.moved.length) console.log(`    移動：${[...new Set(r.moved)].slice(0, 5).join('、')}`)
  if (r.gone.length) console.log(`    換掉：${[...new Set(r.gone)].slice(0, 5).join('、')}`)
  if (r.shifts.length) console.log(`    跳動：${r.shifts.join('、')}`)
  for (const e of r.errors) console.log(`    錯誤：${e}`)
}
for (const s of long) {
  console.log(`長跑：每秒 ${s.rate} 筆${s.walked ? `，換頁 ${s.walked} 次` : '，停在首頁'}`)
  for (const m of s.rows) console.log(`    ${m.beats} 筆  ${m.mb} MB  節點 ${m.nodes}  監聽 ${m.listeners}`)
  for (const e of s.errors) console.log(`    錯誤：${e}`)
}
process.exit(results.some((r) => r.broken || r.errors.length || r.wide > 0) || long.some((s) => s.errors.length) ? 1 : 0)
