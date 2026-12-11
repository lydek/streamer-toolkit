// Does the built prototype start, and does each page folder's route show its page? Run after a build.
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
} finally {
  await browser.close()
  await new Promise((done) => site.httpServer.close(done))
}
console.log(errors.length ? errors.join('\n') : `ok: ${routes.length} page(s)`)
process.exitCode = errors.length ? 1 : 0
