// Does the built prototype start, does every page of the app and of a page folder show, and does each home tile open its
// drawer in every stage?
// Run after a build; it also opens the home page with `?many`. It renders only what a route or
// a home tile reaches: a copy that shows behind another click (a dialog, a tab, the app bar's menus) is not opened here
// (docs/dev.md says what accept.mjs adds).
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { resolve } from 'node:path'
import { chromium } from '@playwright/test'
import { preview } from 'vite'

const here = import.meta.dirname
const pages = resolve(here, 'pages')
// `/a/:b(x|y)` is visited as `/a/x`.
const concrete = (route) => route.replace(/:\w+\(([^|)]+)[^)]*\)/g, '$1')
const routes = (existsSync(pages) ? readdirSync(pages) : [])
  .map((name) => resolve(pages, name, 'page.json'))
  .filter(existsSync)
  .map((file) => JSON.parse(readFileSync(file, 'utf8')).route)
  .filter(Boolean)

const site = await preview({ configFile: resolve(here, 'vite.config.ts') })
const origin = site.resolvedUrls.local[0].replace(/\/$/, '')
const browser = await chromium.launch()
const page = await browser.newPage()
const errors = []
let drawers = 0
let pagesOpened = 0
page.on('pageerror', (e) => errors.push(e.message.split('\n')[0]))
// A production build only logs what a component throws in render, a watcher or a handler.
page.on('console', (m) => m.type() === 'error' && errors.push(`console: ${m.text().split('\n')[0]} (${new URL(page.url()).pathname})`))
try {
  // `/setup` is a page of the app's that every build has. The unbuilt pages (their routes have a guard) must open too: the
  // app only lets them in dev mode, which this build has to claim.
  await page.goto(`${origin}/admin/setup`)
  const known = await page.evaluate(() =>
    document
      .querySelector('#app')
      .__vue_app__.config.globalProperties.$router.getRoutes()
      .map((r) => ({ path: r.path, guarded: !!r.beforeEnter, moved: !!r.redirect })),
  )
  // The app's pages with no folder here answer from the fakes too: they must open as well.
  const own = known.filter((r) => !r.guarded && !r.moved && !r.path.startsWith('/:')).map((r) => r.path)
  const unbuilt = known.filter((r) => r.guarded).map((r) => r.path)
  const all = new Set([...own, ...unbuilt, ...routes])
  pagesOpened = all.size
  for (const route of all) {
    await page.goto('about:blank')
    await page.goto(`${origin}/admin${concrete(route)}`)
    const shown = await page
      .waitForFunction(
        (want) => {
          const router = document.querySelector('#app')?.__vue_app__?.config.globalProperties.$router
          const matched = router?.currentRoute.value.matched[0]
          if (matched?.path !== want || !matched.instances.default) return false
          // The page's own nodes only: the shell around it (chat dock, bar) has headings of its own.
          let tree = matched.instances.default.$.subTree
          while (tree.component) tree = tree.component.subTree
          for (let node = tree.el; node; node = tree.anchor && node !== tree.anchor ? node.nextSibling : null)
            if (node.nodeType !== Node.COMMENT_NODE && node.textContent.trim()) return true
          return false
        },
        route,
        { timeout: 10_000 },
      )
      .then(
        () => true,
        () => false,
      )
    if (!shown) errors.push(`${route} did not show`)
    const unknown = await page.evaluate(() => window.__fake.unknown)
    if (unknown.length) console.log(`unanswered on ${route}: ${[...new Set(unknown)].join(', ')}`)
  }
  // The shell's drawers are no route: open each tile of the home page once in every stage.
  await page.goto('about:blank')
  await page.goto(`${origin}/admin/`)
  await page.waitForSelector('button[data-drawer-tile]', { timeout: 10_000 }).catch(() => {})
  const stages = page.locator('.stage-tabs button')
  const count = await stages.count()
  if (!count) errors.push('the home page shows no stage')
  for (let at = 0; at < count; at++) {
    // 下播後 has a session to show only once the faked stream ended.
    if (at === count - 1) await page.$eval('.proto-amount [data-live="false"]', (b) => b.click())
    await stages.nth(at).click()
    const stage = await stages.nth(at).innerText()
    // 下播後 can mask its numbers: 遮起來 has more to go wrong than 顯示.
    const numbers = page.locator('.stage-switch .p-togglebutton')
    if (await numbers.count()) {
      await numbers.nth(1).click()
      await page.waitForSelector('button[data-drawer-tile]', { timeout: 5000 }).catch(() => {})
    } else if (at === count - 1) errors.push(`${stage} has no switch for its numbers`)
    const tiles = await page.$$eval('button[data-drawer-tile]', (buttons) => buttons.map((b) => b.dataset.drawerTile))
    if (!tiles.length) errors.push(`the home page shows no tile in ${stage}`)
    for (const id of tiles) {
      await page.click(`button[data-drawer-tile="${id}"]`)
      const closer = '[data-drawer-close]'
      const opened = await page.waitForSelector(closer, { state: 'visible', timeout: 5000 }).then(
        () => true,
        () => false,
      )
      if (!opened) {
        errors.push(`the ${id} tile did not open its drawer in ${stage}`)
        continue
      }
      drawers++
      await page.click(closer)
      await page.waitForSelector(closer, { state: 'detached', timeout: 5000 }).catch(() => errors.push(`the ${id} drawer did not close in ${stage}`))
    }
  }
  const unknown = await page.evaluate(() => window.__fake.unknown)
  if (unknown.length) console.log(`unanswered on the home page: ${[...new Set(unknown)].join(', ')}`)
  // The many-items data: every fake grows its lists when the module loads.
  const query = '?many=300'
  await page.goto('about:blank')
  await page.goto(`${origin}/admin/${query}`)
  const shown = await page.waitForSelector('button[data-drawer-tile]', { timeout: 10_000 }).then(
    () => true,
    () => false,
  )
  if (!shown) errors.push(`the home page with ${query} shows no tile`)
  // Its lists come after the tiles: what they throw has to arrive before the browser closes.
  await page.waitForTimeout(500)
} finally {
  await browser.close()
  await new Promise((done) => site.httpServer.close(done))
}
console.log(errors.length ? errors.join('\n') : `ok: ${pagesOpened} page(s), ${drawers} drawer(s)`)
process.exitCode = errors.length ? 1 : 0
