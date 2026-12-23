// Does the prototype work on GitHub Pages? Builds it for a project path and serves it as Pages does: a folder under a
// path, 404.html for what is not there. Every route is opened as a link (a reload of a sub-page is a 404 that 404.html
// answers); nothing may fail to load or leave the path. Run by proto:check; it builds into dist/pages itself. (Not pages.mjs: ./pages would resolve to it.)
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync, statSync } from 'node:fs'
import { createServer } from 'node:http'
import { extname, join, normalize, resolve } from 'node:path'
import { chromium } from '@playwright/test'

const here = import.meta.dirname
const BASE = '/streamer-toolkit/'
const out = resolve(here, 'dist/pages')

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
  '.ttf': 'font/ttf',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
}
// A file under the path, else 404.html with a 404 status, and every response open to any origin: what GitHub Pages does
// (the sandboxed preview frames, whose origin is null, can load the page's scripts and fonts only because of that).
const server = createServer((req, res) => {
  const path = decodeURIComponent((req.url ?? '/').split('?')[0])
  const inside = path.startsWith(BASE) ? normalize(join(out, path.slice(BASE.length))) : null
  let file = inside?.startsWith(out) ? inside : null
  if (file && existsSync(file) && statSync(file).isDirectory()) file = join(file, 'index.html')
  if (file && existsSync(file) && statSync(file).isFile()) {
    res.writeHead(200, { 'Content-Type': TYPES[extname(file)] ?? 'application/octet-stream', 'Access-Control-Allow-Origin': '*' })
    res.end(readFileSync(file))
    return
  }
  res.writeHead(404, { 'Content-Type': TYPES['.html'], 'Access-Control-Allow-Origin': '*' })
  res.end(readFileSync(join(out, '404.html')))
})
await new Promise((ok) => server.listen(0, '127.0.0.1', ok))
const origin = `http://127.0.0.1:${server.address().port}`

const built = spawnSync('pnpm', ['exec', 'vite', 'build', '--config', 'prototype/vite.config.ts', '--logLevel', 'error'], {
  cwd: resolve(here, '..'),
  // The page may frame the overlays and nothing else (the CSP's frame-src names this origin and path).
  env: { ...process.env, PROTOTYPE_BASE: 'streamer-toolkit', PROTOTYPE_ORIGIN: origin },
  stdio: 'inherit',
  shell: process.platform === 'win32',
})
if (built.status !== 0) {
  console.error('site: the build failed')
  process.exit(1)
}


const browser = await chromium.launch()
const page = await browser.newPage()
const problems = []
let opened = 0
const note = (text) => problems.length < 30 && problems.push(text)
page.on('pageerror', (e) => note(`page error: ${e.message.split('\n')[0]}`))
// A production build only logs what a component throws. What failed to load is judged by the response below: a sub-page's
// own 404 is how this host answers a link to it.
const onConsole = (m) => m.type() === 'error' && !m.text().startsWith('Failed to load resource') && note(`console error: ${m.text().split('\n')[0]} (${new URL(page.url()).pathname})`)
page.on('console', onConsole)
// Leaving a page cancels what its iframes were still loading.
page.on('requestfailed', (r) => r.failure()?.errorText !== 'net::ERR_ABORTED' && note(`request failed: ${r.url()} ${r.failure()?.errorText}`))
page.on('request', (r) => {
  const url = new URL(r.url())
  if (!['data:', 'blob:', 'about:'].includes(url.protocol) && (url.origin !== origin || !url.pathname.startsWith(BASE))) note(`left the site: ${r.url()}`)
})
// A 404 for the page itself is a sub-page link answered by 404.html; any other, an iframe's included, is a broken link.
page.on('response', (r) => {
  if (r.status() >= 400 && !(r.request().isNavigationRequest() && r.frame() === page.mainFrame())) note(`${r.status()} ${r.url()}`)
})
const current = () => page.evaluate(() => document.querySelector('#app')?.__vue_app__?.config.globalProperties.$router.currentRoute.value.path)

try {
  // The front page keeps a query and a hash on its way to /admin/, and the router starts on the admin page's home.
  await page.goto(`${origin}${BASE}?q=1#h`)
  await page.waitForURL(`${origin}${BASE}admin/**`, { timeout: 10_000 })
  await page.waitForFunction(() => document.querySelector('#app')?.__vue_app__, null, { timeout: 10_000 })
  if (page.url() !== `${origin}${BASE}admin/?q=1#h`) note(`the front page moved to ${page.url()}`)
  if ((await current()) !== '/') note(`the front page started the router on ${await current()}`)
  // Every route the app and the pages register (as accept.mjs does), a choice like `:tab(a|b)` once per choice.
  const paths = await page.evaluate(() =>
    document
      .querySelector('#app')
      .__vue_app__.config.globalProperties.$router.getRoutes()
      .filter((r) => !r.redirect)
      .map((r) => r.path),
  )
  const routes = paths.flatMap((path) => {
    if (path.includes('(.*)')) return []
    const choices = /:\w+\(([^)]+)\)/.exec(path)
    return choices ? choices[1].split('|').map((c) => path.replace(choices[0], c)) : [path]
  })
  if (routes.length < 20) note(`only ${routes.length} routes found`)
  for (const route of new Set(['/', ...routes])) {
    opened++
    await page.goto('about:blank')
    await page.goto(`${origin}${BASE}admin${route === '/' ? '/' : route}`)
    const shown = await page
      .waitForFunction((want) => document.querySelector('#app')?.__vue_app__?.config.globalProperties.$router.currentRoute.value.path === want && !!document.querySelector('main h1'), route, { timeout: 10_000 })
      .then(
        () => true,
        () => false,
      )
    if (!shown) note(`${route} did not show (route ${await current()})`)
    // Let the previews (iframes, built-in templates) load.
    await page.waitForTimeout(150)
    // What the fake could not answer never reaches the network, so only this shows it: the templates (a path that lost
    // its prefix) and the files of sounds and music.
    // Each preview frame has a fake of its own.
    for (const frame of page.frames()) {
      const unknown = await frame.evaluate(() => window.__fake?.unknown ?? []).catch(() => [])
      for (const request of unknown) if (/templates|sounds|music/.test(request) && !request.includes('/api/')) note(`${route}: the fake did not answer ${request}`)
    }
  }
  // A built-in template is asked for by its .html name and answered from its stored text; the licenses ship with the site.
  const template = await page.evaluate(async (base) => fetch(`${location.origin}${base}templates/built-in/chat/bubble/template.html`).then((r) => r.text()), BASE)
  if (!template.includes('chat bubble')) note('the bubble template did not load')
  if (!existsSync(join(out, 'third-party-licenses.md'))) note('third-party-licenses.md is missing')
  // The front page is the app (a redirect page would cost a second load): it starts at once and moves the address to /admin/.
  const front = readFileSync(join(out, 'index.html'), 'utf8')
  if (!front.includes('id="app"')) note('the front page is not the app')
  const font = /<link rel="preload" as="font"[^>]*href="([^"]+\.woff2)"/.exec(front)?.[1]
  if (!font || !existsSync(join(out, font.replace(BASE, '')))) note('the icon font is not preloaded from the front page')
  if (existsSync(join(out, 'templates/built-in/chat/bubble/template.html'))) note('a template is stored as a .html page')
  // What follows breaks the policy on purpose, which the console reports.
  page.off('console', onConsole)
  // Frames: the overlays only. Any other file of the site is a document with a fetch of its own that the page's policy
  // would not cover, and a static host sends no CSP header of its own.
  const framed = await page.evaluate(
    (base) =>
      new Promise((done) => {
        document.addEventListener('securitypolicyviolation', (e) => done(e.violatedDirective.startsWith('frame-src')), { once: true })
        const frame = document.createElement('iframe')
        frame.src = `${base}templates/built-in/chat/bubble/template.txt`
        document.body.append(frame)
        setTimeout(() => done(false), 3000)
      }),
    BASE,
  )
  if (!framed) note('a page can frame a file that is not an overlay')
  // A sound or track preview asks for no file: the Host's files are not here, and the site's root is another site.
  const preview = await page.evaluate(() => [new Audio('/sounds/x').src, new Audio('/music/x').src])
  if (preview.some((src) => !src.startsWith('blob:'))) note(`a preview asks for a file: ${preview.join(' ')}`)
  // The links inside the app keep the path.
  await page.goto(`${origin}${BASE}admin/`)
  await page.waitForFunction(() => document.querySelector('main h1'), null, { timeout: 10_000 })
  const hrefs = await page.$$eval('a[href^="/"]', (links) => links.map((a) => a.getAttribute('href')))
  for (const href of hrefs) if (!href.startsWith(BASE)) note(`a link leaves the path: ${href}`)
} finally {
  await browser.close()
  server.close()
}
if (problems.length) {
  console.error(`site: ${problems.length} problem(s)\n${[...new Set(problems)].map((p) => `  ${p}`).join('\n')}`)
  process.exit(1)
}
console.log(`ok: ${opened} route(s) open under ${BASE}`)
