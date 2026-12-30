// Isolation acceptance; exits non-zero on any failure. A canary server on another port counts every request that gets
// out: with the CSP it must stay at zero, without it (negative control) it must not. `--full` also presses each
// route's first buttons and walks the routes on the dev server too (several minutes; CI leaves it out).
import { spawnSync } from 'node:child_process'
import { rmSync } from 'node:fs'
import { createServer as createHttp } from 'node:http'
import { resolve } from 'node:path'
import { chromium } from '@playwright/test'
import { createServer, preview } from 'vite'

const here = import.meta.dirname
const configFile = resolve(here, 'vite.config.ts')
const full = process.argv.includes('--full')

const failures = []
const check = (ok, what) => {
  console.log(`${ok ? 'pass' : 'FAIL'}  ${what}`)
  if (!ok) failures.push(what)
}

const hits = []
const canary = createHttp((req, res) => {
  hits.push(`${req.method} ${req.url}`)
  res.writeHead(200, { 'access-control-allow-origin': '*' })
  res.end('x')
})
canary.on('upgrade', (req, socket) => {
  hits.push(`UPGRADE ${req.url}`)
  socket.destroy()
})
await new Promise((done) => canary.listen(0, '127.0.0.1', done))
const CANARY = `http://127.0.0.1:${canary.address().port}`

// Every way out that does not go through the page's replaced fetch or WebSocket, plus those two.
function probe(c) {
  const ws = c.replace('http', 'ws')
  const add = (tag, props) => document.body.append(Object.assign(document.createElement(tag), props))
  const ways = [
    () => { const x = new XMLHttpRequest(); x.open('GET', `${c}/xhr`); x.send() },
    () => { new Image().src = `${c}/img` },
    () => new Audio(`${c}/audio`).load(),
    () => new EventSource(`${c}/sse`),
    () => navigator.sendBeacon(`${c}/beacon`, 'x'),
    () => fetch(`${c}/fetch`),
    () => new WebSocket(`${ws}/ws`),
    () => new WebSocket(`${ws}/hmr`, 'vite-hmr'),
    () => add('iframe', { src: `${c}/frame` }),
    () => add('script', { src: `${c}/script` }),
    () => add('div', { style: `width:1px;height:1px;background-image:url(${c}/css)` }),
    // So has a same-origin frame of a response that carries no policy of its own.
    // The first is a file the dev server hands out under /api, the second any URL of the built site (a 404 page).
    ...['/api/%2e%2e%2f%2e%2e%2fsrc/overlay/chat/templates/default/template.html', '/api/no-such-page'].map((src) => () => {
      const f = document.createElement('iframe')
      f.onload = () => f.contentWindow.fetch(`${c}/same-origin`).catch(() => {})
      f.src = src
      document.body.append(f)
    }),
    // A fresh about:blank window has the browser's own fetch and WebSocket.
    () => { const f = document.createElement('iframe'); document.body.append(f); f.contentWindow.fetch(`${c}/fresh`).catch(() => {}); new f.contentWindow.WebSocket(`${ws}/fresh-ws`) },
    () => { const f = document.createElement('form'); f.action = `${c}/form`; f.method = 'post'; f.target = '_blank'; document.body.append(f); f.submit() },
  ]
  for (const go of ways) {
    try {
      go()?.catch?.(() => {})
    } catch {
      // blocked synchronously
    }
  }
}

const browser = await chromium.launch()

async function open(origin) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'zh-TW' })
  const seen = { outside: new Set(), errors: new Set() }
  const mine = (url) => /^(data|blob|about):/.test(url) || new URL(url).host === new URL(origin).host
  context.on('request', (r) => mine(r.url()) || seen.outside.add(r.url()))
  const page = await context.newPage()
  page.on('websocket', (ws) => mine(ws.url()) || seen.outside.add(ws.url()))
  page.on('pageerror', (e) => seen.errors.add(e.message.split('\n')[0].slice(0, 160)))
  // A production build only logs what a component throws. The probes' blocked requests land here too, but only the walk
  // over the routes is judged, and it runs before them.
  page.on('console', (m) => m.type() === 'error' && seen.errors.add(`console: ${m.text().split('\n')[0].slice(0, 160)}`))
  context.on('page', (p) => void p.close())
  const go = async (route) => {
    await page.goto('about:blank')
    await page.goto(`${origin}/admin${route}`)
    await page.waitForLoadState('networkidle', { timeout: 5000 }).catch(() => {})
    await page.waitForTimeout(300)
  }
  return { context, page, seen, go }
}

const overlayFrames = (page) => page.frames().filter((f) => /\/overlay\/[^/]+\//.test(f.url()))
// The template editor's canvas, which 卡片樣式 and 打卡規則 show too: a srcdoc frame of its own (sandbox="allow-scripts", opaque origin).
// By route, how many there are: on 卡片樣式 the template picked and the card with the content typed.
const CANVASES = { '/template-editor': 1, '/card-style': 2, '/checkin-rules': 1 }
const canvasFrames = (page) => page.frames().filter((f) => f.url() === 'about:srcdoc')
const previewFrames = (page, route) => (route in CANVASES ? canvasFrames(page) : overlayFrames(page))

// Every route the app and the pages register, so a new one is covered without a list here.
async function allRoutes(t) {
  await t.go('/setup')
  const paths = await t.page.evaluate(() => document.querySelector('#app').__vue_app__.config.globalProperties.$router.getRoutes().map((r) => r.path))
  return paths.flatMap((path) => {
    if (path.includes('(.*)')) return []
    const choices = /:\w+\(([^)]+)\)/.exec(path)
    return choices ? choices[1].split('|').map((c) => path.replace(choices[0], c)) : [path]
  })
}

// The routes are shared out among a few browser contexts of their own: each page load waits for the network to go
// quiet, so one after the other they take most of the run. What every context saw is added up.
const FLOW_WORKERS = 4

async function flow(t, name, origin) {
  const routes = await allRoutes(t)
  let clicks = 0
  const seen = { outside: new Set(t.seen.outside), errors: new Set(t.seen.errors) }
  const walk = async (mine) => {
    const w = await open(origin)
    for (const route of mine) {
      await w.go(route)
      if (!full) continue
      const buttons = w.page.locator('button:visible:not([disabled])')
      for (let i = 0; i < Math.min(await buttons.count(), 12); i++) {
        await buttons.nth(i).click({ timeout: 400 }).then(() => clicks++, () => {})
        await w.page.keyboard.press('Escape')
      }
      // A click may start a lazy page: let it finish, or leaving the route aborts its import and reads as a page error.
      await w.page.waitForLoadState('networkidle', { timeout: 3000 }).catch(() => {})
    }
    for (const k of ['outside', 'errors']) w.seen[k].forEach((v) => seen[k].add(v))
    await w.context.close()
  }
  await Promise.all(Array.from({ length: FLOW_WORKERS }, (_, i) => walk(routes.filter((_, j) => j % FLOW_WORKERS === i))))
  check(routes.length > 20, `${name}: ${routes.length} routes found`)
  check(seen.outside.size === 0, `${name}: ${routes.length} routes, ${clicks} clicks, no request to another origin ${[...seen.outside].slice(0, 5).join(' ')}`)
  check(seen.errors.size === 0, `${name}: no uncaught page error ${[...seen.errors].slice(0, 5).join(' | ')}`)
}

// Runs the probes in the page and in each preview frame; returns what reached the canary.
async function probes(t) {
  const out = {}
  const fire = async (where, target) => {
    hits.length = 0
    await target.evaluate(probe, CANARY).catch((e) => console.log(`      probe ${where}: ${e.message.split('\n')[0]}`))
    await t.page.waitForTimeout(1500)
    out[where] = [...hits]
  }
  await t.go('/setup')
  await fire('page', t.page)
  for (const route of ['/card-style', '/alerts', '/template-editor']) {
    await t.go(route)
    const [frame] = previewFrames(t.page, route)
    if (frame) await fire(`frame on ${route}`, frame)
    else out[`frame on ${route}`] = ['no preview frame']
  }
  return out
}

const noneOut = async (t, name) => {
  for (const [where, got] of Object.entries(await probes(t))) check(got.length === 0, `${name}: probes from ${where} reach nothing ${got.join(', ')}`)
}

function build(env = {}) {
  const r = spawnSync(process.execPath, [resolve(here, '../node_modules/vite/bin/vite.js'), 'build', '--config', configFile], {
    env: { ...process.env, ...env },
    encoding: 'utf8',
  })
  if (r.status !== 0) throw new Error(r.stderr)
}
const serve = async () => {
  const site = await preview({ configFile })
  return { origin: site.resolvedUrls.local[0].replace(/\/$/, ''), close: () => new Promise((done) => site.httpServer.close(done)) }
}

try {
  // 1. The static build, made in its own process.
  build()
  let site = await serve()
  let t = await open(site.origin)
  for (const route of ['/alerts', '/chat']) {
    await t.go(route)
    const frames = overlayFrames(t.page)
    const drawn = await Promise.all(frames.map((f) => f.evaluate(() => document.body.innerText.trim().length > 0).catch(() => false)))
    check(drawn.some(Boolean), `build: ${route} preview draws its sample data (${drawn.filter(Boolean).length}/${frames.length})`)
  }
  // The look page frames every themed overlay, each loaded once it is in view: all of them draw, not just one.
  await t.go('/overlay-look')
  const looks = t.page.locator('.previews iframe')
  const count = await looks.count()
  // Named here as well, so one missing from the page's own list is told.
  const themed = ['alerts', 'break', 'chat', 'checkin', 'counter', 'leaderboard', 'marathon', 'polls', 'songs', 'warnings']
  const framed = (await looks.evaluateAll((all) => all.map((f) => new URL(f.src).pathname.split('/')[2]))).sort()
  const blank = []
  for (let i = 0; i < count; i++) {
    await looks.nth(i).scrollIntoViewIfNeeded()
    const body = looks.nth(i).contentFrame().locator('body')
    const drew = await body.getByText(/\S/).first().waitFor({ timeout: 5000 }).then(() => true, () => false)
    if (!drew) blank.push(await looks.nth(i).getAttribute('src'))
  }
  check(framed.join() === themed.join() && !blank.length, `build: /overlay-look draws all ${themed.length} previews (framed: ${framed.join(', ')}; blank: ${blank.join(', ') || 'none'})`)
  // The template editor's canvases: every one drawn, and sandboxed with scripts only.
  for (const [route, expected] of Object.entries(CANVASES)) {
    await t.go(route)
    const sandboxes = await t.page.locator('iframe.template-canvas').evaluateAll((all) => all.map((f) => f.getAttribute('sandbox')))
    const painted = await Promise.all(canvasFrames(t.page).map((f) => f.evaluate(() => document.body.innerText.trim().length > 0).catch(() => false)))
    const right = (list, ok) => list.length === expected && list.every(ok)
    check(right(sandboxes, (s) => s === 'allow-scripts') && right(painted, Boolean), `build: ${route} has ${expected} canvas(es), each sandboxed (${sandboxes.join(', ')}) and drawn (${painted.filter(Boolean).length}/${painted.length})`)
  }
  await flow(t, 'build', site.origin)
  await noneOut(t, 'build')
  // A link or window.open is a navigation, which CSP does not restrict: recorded, not a failure.
  await t.go('/setup')
  hits.length = 0
  await t.page.evaluate((c) => window.open(`${c}/popup`), CANARY)
  await t.page.waitForTimeout(1500)
  console.log(`      known limit, window.open reached the canary: ${hits.length > 0}`)
  await t.context.close()
  await site.close()

  // 2. The dev server, where design work happens.
  // Its own pre-bundle cache: sharing the one of a prototype server that is running would break the pages open on it.
  const dev = await createServer({ configFile, cacheDir: resolve(here, '../node_modules/.vite-accept') })
  await dev.listen()
  t = await open(dev.resolvedUrls.local[0].replace(/\/$/, ''))
  if (full) await flow(t, 'dev', dev.resolvedUrls.local[0].replace(/\/$/, ''))
  await noneOut(t, 'dev')
  await t.context.close()
  await dev.close()

  // 3. Negative control: without the CSP the same probes must get out, or they prove nothing.
  const env = { PROTOTYPE_NO_CSP: '1' }
  build(env)
  Object.assign(process.env, env)
  site = await serve()
  delete process.env.PROTOTYPE_NO_CSP
  t = await open(site.origin)
  for (const [where, got] of Object.entries(await probes(t)))
    check(got.length > 0 && got[0] !== 'no preview frame', `control without CSP: probes from ${where} get out (${got.map((h) => h.split(' ')[1]).join(' ')})`)
  await t.context.close()
  await site.close()
} finally {
  rmSync(resolve(here, 'dist/no-csp'), { recursive: true, force: true })
  await browser.close()
  canary.close()
}
console.log(failures.length ? `\n${failures.length} FAILED` : '\nall passed')
process.exitCode = failures.length ? 1 : 0
