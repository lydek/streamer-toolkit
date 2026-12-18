// Does the built prototype start, does each page folder's route show its page, and does each home tile open its drawer?
// Run after a build; it also opens the home page with `?many` and each `?nav=` style. It renders only what a route or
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
page.on('pageerror', (e) => errors.push(e.message.split('\n')[0]))
try {
  // `/setup` is a page of the app's that every build has. An unbuilt page (its route has a guard) must open too: the
  // app only lets them in dev mode, which this build has to claim.
  await page.goto(`${origin}/admin/setup`)
  const unbuilt = await page.evaluate(() =>
    document
      .querySelector('#app')
      .__vue_app__.config.globalProperties.$router.getRoutes()
      .find((r) => r.beforeEnter)?.path,
  )
  for (const route of new Set(['/setup', ...(unbuilt ? [unbuilt] : []), ...routes])) {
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
  // The shell's drawers (pages/shell) are no route: open each tile of the home page once.
  await page.goto('about:blank')
  await page.goto(`${origin}/admin/`)
  const tiles = await page
    .waitForSelector('button[data-drawer-tile]', { timeout: 10_000 })
    .then(() => page.$$eval('button[data-drawer-tile]', (buttons) => buttons.map((b) => b.dataset.drawerTile)))
    .catch(() => [])
  if (!tiles.length) errors.push('the home page shows no tile')
  for (const id of tiles) {
    await page.click(`button[data-drawer-tile="${id}"]`)
    const closer = '[data-drawer-close]'
    const opened = await page.waitForSelector(closer, { state: 'visible', timeout: 5000 }).then(
      () => true,
      () => false,
    )
    if (!opened) {
      errors.push(`the ${id} tile did not open its drawer`)
      continue
    }
    drawers++
    await page.click(closer)
    await page.waitForSelector(closer, { state: 'detached', timeout: 5000 }).catch(() => errors.push(`the ${id} drawer did not close`))
  }
  const unknown = await page.evaluate(() => window.__fake.unknown)
  if (unknown.length) console.log(`unanswered on the home page: ${[...new Set(unknown)].join(', ')}`)
  // The comparison switches: the many-items data (every fake grows its lists when the module loads) and each nav style.
  const navs = [...readFileSync(resolve(here, 'pages/shell/navStyle.ts'), 'utf8').matchAll(/\{ id: '(\w+)', label:/g)].map((m) => m[1])
  for (const query of ['?many=300', ...navs.map((n) => `?nav=${n}`)]) {
    await page.goto('about:blank')
    await page.goto(`${origin}/admin/${query}`)
    const shown = await page.waitForSelector('button[data-drawer-tile]', { timeout: 10_000 }).then(
      () => true,
      () => false,
    )
    if (!shown) errors.push(`the home page with ${query} shows no tile`)
  }
} finally {
  await browser.close()
  await new Promise((done) => site.httpServer.close(done))
}
console.log(errors.length ? errors.join('\n') : `ok: ${routes.length} page(s), ${drawers} drawer(s)`)
process.exitCode = errors.length ? 1 : 0
