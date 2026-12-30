// The prototype app (docs/dev.md 原型 app): the app's own source with a faked Host. It may use anything in ../src;
// the app never imports from here (eslint.config.js). Its build output (dist/) is never embedded or shipped.
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, realpathSync, writeFileSync } from 'node:fs'
import { createHash } from 'node:crypto'
import { join, resolve } from 'node:path'
import VueI18nPlugin from '@intlify/unplugin-vue-i18n/vite'
import vue from '@vitejs/plugin-vue'
import { type Plugin, type PreviewServer, type ViteDevServer, defineConfig, normalizePath } from 'vite'
import { PREVIEW_PATHS, devServer } from '../dev-server.ts'
import app, { woff2Icons } from '../vite.config.ts'

const here = import.meta.dirname
const web = resolve(here, '..')

// The path a Pages build lives under (`PROTOTYPE_BASE=streamer-toolkit`), '/' otherwise; see SWAPS below.
const raw = process.env.PROTOTYPE_BASE?.replace(/^\/+|\/+$/g, '')
const base = raw ? `/${raw}/` : '/'
// A static host sends no CSP header, so a page's frames could open any file of the site (each is a document with a
// fetch of its own that the policy does not cover): a Pages build lets it frame the overlays only (PROTOTYPE_ORIGIN).
const origin = process.env.PROTOTYPE_ORIGIN
if (origin !== undefined && !/^https?:\/\/[^/\s;']+$/.test(origin)) throw new Error('prototype: PROTOTYPE_ORIGIN must be an origin like https://example.github.io')

// Same origin only: no Host, no OBS, no Twitch CDN. CSP does not cover navigation (links, window.open).
const frames = origin !== undefined && base !== '/' ? `${origin}${base}overlay/` : "'self'"
const CSP =
  "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; " +
  "media-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; frame-src " + frames + "; object-src 'none'; " +
  "base-uri 'none'; form-action 'none'"
// Only for accept.mjs's negative control, which builds into its own folder.
const noCsp = !!process.env.PROTOTYPE_NO_CSP


// TemplateCanvas.vue puts frame.js inline in its sandboxed frame, which inherits the page's policy: that one script is
// allowed by its hash. Loaded by URL it would be a request to this machine from an opaque origin, which some browsers
// block. Read each time, so an edit counts at the next page load.
const withFrameScript = (policy: string) => {
  const hash = createHash('sha256').update(readFileSync(resolve(here, 'pages/template-editor/frame.js'))).digest('base64')
  return policy.replace("script-src 'self'", `script-src 'self' 'sha256-${hash}'`)
}

// A header on every response as well as the meta tag: a same-origin frame of anything without them (a 404, an HTML file
// under a path devServer() leaves alone) would hand the page that frame's own unrestricted fetch and WebSocket.
const cspHeader = (server: Pick<ViteDevServer | PreviewServer, 'middlewares'>) => {
  if (noCsp) return
  // After devServer(): where it set the app's own policy, both are sent and the browser enforces both.
  server.middlewares.use((_req, res, next) => {
    const own = res.getHeader('Content-Security-Policy')
    // The faked Host's sounds and uploaded pictures are blobs, which the app's policy has no need for.
    const app = String(own).replace(/(?:img|media)-src 'self'/g, '$& blob:')
    res.setHeader('Content-Security-Policy', own ? [withFrameScript(app), withFrameScript(CSP)] : withFrameScript(CSP))
    next()
  })
}
const csp: Plugin = {
  name: 'prototype-csp',
  configureServer: cspHeader,
  configurePreviewServer: cspHeader,
  transformIndexHtml: {
    order: 'post',
    handler: (html) => (noCsp ? html : html.replace('<head>', `<head>\n    <meta http-equiv="Content-Security-Policy" content="${withFrameScript(CSP)}" />`)),
  },
}

// devServer() gives the dev server the SPA fallback below /admin/; `vite preview` needs it too.
const previewFallback: Plugin = {
  name: 'prototype-preview-fallback',
  configurePreviewServer(server) {
    server.middlewares.use((req, _res, next) => {
      if (/^\/admin(\/|\?|$)/.test(req.url ?? '') && req.headers.accept?.includes('text/html')) req.url = '/admin/index.html'
      next()
    })
  },
}

// Every file a page.json lists under `copies` stands in for its source wherever the app imports it: that is how a
// design change reaches a component, drawer or helper that is no route of its own.
// shortcut: read once, so restart the dev server after adding a copy; types are not checked across the swap.
export function replaceCopies(pages: string): Plugin {
  // Keyed on the real path (Vite's ids are: a subst drive or a junction would otherwise never match), lower-case: Windows
  // paths are, whatever case an import spells them in.
  const real = (path: string) => normalizePath(existsSync(path) ? realpathSync.native(path) : path)
  const key = (path: string) => path.toLowerCase()
  let building = false
  const copies = new Map<string, string>()
  const names = new Map<string, string>() // copy's key: page/file, for what is said of it
  for (const dir of existsSync(pages) ? readdirSync(pages) : []) {
    const meta = resolve(pages, dir, 'page.json')
    if (!existsSync(meta)) continue
    const listed = (JSON.parse(readFileSync(meta, 'utf8')) as { copies?: Record<string, string> }).copies ?? {}
    for (const [file, from] of Object.entries(listed)) {
      const source = resolve(pages, '../../../..', from)
      // A source that was renamed or deleted would otherwise stop being replaced without a word.
      if (!existsSync(source)) {
        // upstream.mjs reports it (`moved to …`) and the copy is not swapped in: an app-only PR that renames a file must still build.
        console.warn(`prototype: pages/${dir}/page.json lists ${from} for ${file}, which is not there`)
        continue
      }
      const at = key(real(source))
      const other = copies.get(at)
      if (other) throw new Error(`prototype: ${from} is copied twice: ${other} and ${dir}/${file}`)
      copies.set(at, real(resolve(pages, dir, file)))
      names.set(key(real(resolve(pages, dir, file))), `${dir}/${file}`)
    }
  }
  return {
    name: 'prototype-copies',
    enforce: 'pre',
    async resolveId(id, importer, options) {
      if (!importer || !copies.size) return
      const found = await this.resolve(id, importer, { ...options, skipSelf: true })
      if (!found) return
      const [path, query] = found.id.split('?')
      // A resolved id is not always the real path (a symlinked project on Linux): try that too.
      const copy = copies.get(key(path!)) ?? copies.get(key(real(path!)))
      return copy && (query ? `${copy}?${query}` : copy)
    },
    // A copy that nothing imported, by its source's name or its own, is dead weight or a source that moved.
    // Only a build loads every module: the dev server closes having seen just the pages that were opened.
    configResolved(config) {
      building = config.command === 'build'
    },
    buildEnd(error) {
      if (error || !building) return
      const loaded = new Set([...this.getModuleIds()].map((id) => key(id.split('?')[0]!)))
      for (const [copy, name] of names) if (!loaded.has(copy)) this.warn(`prototype: pages/${name} is not used by this build`)
    },
  }
}

// GitHub Pages serves a project site under a path (`PROTOTYPE_BASE=/streamer-toolkit/`), where the app expects the root of
// its origin (`/admin/`, `/overlay/…`, `/templates/…`). Assets follow Vite's `base`; the few places the app spells such a
// URL out are swapped when building, and a swap that no longer matches fails the build instead of shipping a broken link.
// shortcut: text swaps on the app files below; a new hard-coded URL there needs another line here (site.mjs finds it).
const SWAPS: { file: RegExp; from: string; to: string }[] = [
  { file: /\/src\/admin\/router\.ts$/, from: "createWebHistory('/admin/')", to: `createWebHistory('${base}admin/')` },
  ...['TemplatePicker', 'OverlayPreviews'].map((name) => ({ file: new RegExp(`/${name}\\.vue$`), from: ':src="`/overlay/', to: `:src="\`${base}overlay/` })),
  ...['AlertsOverlay', 'ChatOverlay'].map((name) => ({ file: new RegExp(`/${name}\\.vue$`), from: '/templates/built-in/', to: `${base}templates/built-in/` })),
]
const baseSwaps = (): Plugin => {
  const hit = new Set<number>()
  return {
    name: 'prototype-base-swaps',
    apply: 'build',
    enforce: 'pre',
    transform(code, id) {
      // The blocks of an SFC come back as `?vue&…` requests of the text already swapped: once only.
      if (id.includes('?')) return
      const file = normalizePath(id)
      let out = code
      SWAPS.forEach((swap, i) => {
        if (!swap.file.test(file) || !out.includes(swap.from)) return
        out = out.replaceAll(swap.from, swap.to)
        hit.add(i)
      })
      return out === code ? undefined : out
    },
    buildEnd(error) {
      if (error) return
      const missed = SWAPS.filter((_, i) => !hit.has(i)).map((swap) => `${swap.from} (${swap.file.source})`)
      if (missed.length) this.error(`prototype: the app no longer spells ${missed.join(', ')} as vite.config.ts expects (SWAPS)`)
    },
  }
}

// What the Pages site needs besides the built pages: the built-in templates (the Host serves them in the app), a front
// page that is the admin page itself with one script that moves the address to /admin/ (a redirect page would cost a
// second load before the app starts), and 404.html as the admin page, so a link to or a reload of a sub-page opens it. A template's
// HTML is stored as template.txt (the fake answers a request for template.html with it): a file named .html is a page
// anyone can open on a static host, which sends no CSP.

const pagesSite = (outDir: string): Plugin => ({
  name: 'prototype-pages-site',
  apply: 'build',
  closeBundle() {
    const admin = resolve(here, outDir, 'admin/index.html')
    if (!existsSync(admin)) return
    for (const kind of ['chat', 'alerts']) {
      const from = resolve(web, 'src/overlay', kind, 'templates')
      for (const name of existsSync(from) ? readdirSync(from) : []) {
        if (!/^[a-z]+$/.test(name)) continue
        const to = resolve(here, outDir, 'templates/built-in', kind, name)
        mkdirSync(to, { recursive: true })
        for (const [file, as] of [['template.html', 'template.txt'], ['style.css', 'style.css']] as const)
          if (existsSync(join(from, name, file))) copyFileSync(join(from, name, file), join(to, as))
      }
    }
    // The icon font is only found once the stylesheet is read; a preload starts it with the page.
    const font = readdirSync(resolve(here, outDir, 'assets')).find((f) => /^openicons-.*\.woff2$/.test(f))
    if (!font) throw new Error('prototype: the icon font was not found to preload')
    const link = `<link rel="preload" as="font" type="font/woff2" crossorigin href="${base}assets/${font}" />`
    writeFileSync(admin, readFileSync(admin, 'utf8').replace('</head>', `  ${link}\n  </head>`))
    copyFileSync(admin, resolve(here, outDir, '404.html'))
    // The one inline script is allowed in this page's policy by its hash, and nothing else is.
    const script = `history.replaceState(null, '', '${base}admin/' + location.search + location.hash)`
    const hash = createHash('sha256').update(script).digest('base64')
    const front = readFileSync(admin, 'utf8')
      .replace("script-src 'self'", `script-src 'self' 'sha256-${hash}'`)
      .replace(/(<meta http-equiv="Content-Security-Policy"[^>]*\/>)/, `$1\n    <script>${script}</script>`)
    if (!front.includes(hash) || !front.includes(script)) throw new Error('prototype: the front page could not be made from the admin page')
    writeFileSync(resolve(here, outDir, 'index.html'), front)
  },
})

// The Host serves the built-in overlay templates, which the previews draw with; here they come from their sources.
// The pattern names every file there is, so nothing else is reachable through it.
const TEMPLATE = /^\/templates\/built-in\/(chat|alerts)\/([a-z]+)\/(template\.html|style\.css)(\?|$)/
const serveTemplates = (server: Pick<ViteDevServer | PreviewServer, 'middlewares'>) => {
  server.middlewares.use((req, res, next) => {
    const found = TEMPLATE.exec(req.url ?? '')
    const file = found && resolve(web, 'src/overlay', found[1]!, 'templates', found[2]!, found[3]!)
    if (!file || !existsSync(file)) return next()
    res.setHeader('Content-Type', file.endsWith('.css') ? 'text/css; charset=utf-8' : 'text/html; charset=utf-8')
    // The sandboxed preview frames read it.
    res.setHeader('Access-Control-Allow-Origin', 'null')
    res.end(readFileSync(file))
  })
}
const templates: Plugin = { name: 'prototype-templates', configureServer: serveTemplates, configurePreviewServer: serveTemplates }

const outDir = noCsp ? 'dist/no-csp' : base === '/' ? 'dist' : 'dist/pages'

// `--mode app-pages`: the app's own pages on the same fakes, with nothing of the prototype's in their place; audit.mjs
// compares the two.
export default defineConfig(({ command, isPreview, mode }) => ({
  root: here,
  base,
  appType: 'mpa',
  publicDir: false,
  // Its own pre-bundle cache, so it does not invalidate the app dev server's.
  cacheDir: resolve(web, 'node_modules/.vite-prototype'),
  define: {
    // The app opens pages not built yet (and loads their example data) in dev mode only; the prototype always does.
    'import.meta.env.DEV': 'true',
    'import.meta.env.MODE': JSON.stringify('development'),
    __DEV_SERVER__: JSON.stringify(command === 'serve' && !isPreview),
    __APP_PAGES__: JSON.stringify(mode === 'app-pages'),
  },
  css: { postcss: { plugins: [woff2Icons] } },
  plugins: [
    ...(mode === 'app-pages' ? [] : [replaceCopies(resolve(here, 'pages'))]),
    vue(),
    VueI18nPlugin({ include: [resolve(web, 'src/locales/**'), resolve(here, 'pages/*/zh-TW.json')], dropMessageCompiler: true }),
    devServer(),
    csp,
    templates,
    previewFallback,
    ...(base === '/' ? [] : [baseSwaps(), pagesSite(outDir)]),
  ],
  // No proxy. The ports are not strict: parallel sessions each get their own, and Vite prints it.
  server: {
    host: '127.0.0.1',
    port: 5191,
    // devServer() allows the null origin only (the sandboxed preview frames).
    cors: false,
    // Whatever the null origin may read is what Vite serves, so the deny list is the app's own.
    fs: { allow: [web, resolve(web, '../../node_modules')], deny: app({ command: 'serve', mode: 'development' }).server!.fs!.deny },
  },
  preview: { host: '127.0.0.1', port: 4191, cors: { origin: 'null' } },
  build: {
    outDir,
    // A site that ships the bundled packages ships their notices.
    license: base === '/' ? false : { fileName: 'third-party-licenses.md' },
    emptyOutDir: true,
    rollupOptions: {
      input: Object.fromEntries(
        ['admin', ...PREVIEW_PATHS.map((path) => path.slice(1, -1))].map((p) => [p.replace('/', '-'), resolve(here, p, 'index.html')]),
      ),
    },
  },
}))
