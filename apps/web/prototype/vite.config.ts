// The prototype app (docs/dev.md 原型 app): the app's own source with a faked Host. It may use anything in ../src;
// the app never imports from here (eslint.config.js). Its build output (dist/) is never embedded or shipped.
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { resolve } from 'node:path'
import VueI18nPlugin from '@intlify/unplugin-vue-i18n/vite'
import vue from '@vitejs/plugin-vue'
import { type Plugin, type PreviewServer, type ViteDevServer, defineConfig, normalizePath } from 'vite'
import { devServer } from '../dev-server.ts'
import app from '../vite.config.ts'

const here = import.meta.dirname
const web = resolve(here, '..')

// Same origin only: no Host, no OBS, no Twitch CDN. CSP does not cover navigation (links, window.open).
const CSP =
  "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; " +
  "media-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; frame-src 'self'; object-src 'none'; " +
  "base-uri 'none'; form-action 'none'"
// Only for accept.mjs's negative control, which builds into its own folder.
const noCsp = !!process.env.PROTOTYPE_NO_CSP

// A header on every response as well as the meta tag: a same-origin frame of anything without them (a 404, an HTML file
// under a path devServer() leaves alone) would hand the page that frame's own unrestricted fetch and WebSocket.
const cspHeader = (server: Pick<ViteDevServer | PreviewServer, 'middlewares'>) => {
  if (noCsp) return
  // After devServer(): where it set the app's own policy, both are sent and the browser enforces both.
  server.middlewares.use((_req, res, next) => {
    const own = res.getHeader('Content-Security-Policy')
    res.setHeader('Content-Security-Policy', own ? [String(own), CSP] : CSP)
    next()
  })
}
const csp: Plugin = {
  name: 'prototype-csp',
  configureServer: cspHeader,
  configurePreviewServer: cspHeader,
  transformIndexHtml: {
    order: 'post',
    handler: (html) => (noCsp ? html : html.replace('<head>', `<head>\n    <meta http-equiv="Content-Security-Policy" content="${CSP}" />`)),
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
  const copies = new Map<string, string>()
  for (const dir of existsSync(pages) ? readdirSync(pages) : []) {
    const meta = resolve(pages, dir, 'page.json')
    if (!existsSync(meta)) continue
    const listed = (JSON.parse(readFileSync(meta, 'utf8')) as { copies?: Record<string, string> }).copies ?? {}
    for (const [file, from] of Object.entries(listed)) {
      const source = normalizePath(resolve(pages, '../../../..', from))
      const other = copies.get(source)
      if (other) throw new Error(`prototype: ${from} is copied twice: ${other} and ${dir}/${file}`)
      copies.set(source, normalizePath(resolve(pages, dir, file)))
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
      const copy = copies.get(path!)
      return copy && (query ? `${copy}?${query}` : copy)
    },
  }
}

export default defineConfig(({ command, isPreview }) => ({
  root: here,
  appType: 'mpa',
  publicDir: false,
  // Its own pre-bundle cache, so it does not invalidate the app dev server's.
  cacheDir: resolve(web, 'node_modules/.vite-prototype'),
  define: {
    // The app opens pages not built yet (and loads their example data) in dev mode only; the prototype always does.
    'import.meta.env.DEV': 'true',
    'import.meta.env.MODE': JSON.stringify('development'),
    __DEV_SERVER__: JSON.stringify(command === 'serve' && !isPreview),
  },
  plugins: [
    replaceCopies(resolve(here, 'pages')),
    vue(),
    VueI18nPlugin({ include: [resolve(web, 'src/locales/**'), resolve(here, 'pages/*/zh-TW.json')], dropMessageCompiler: true }),
    devServer(),
    csp,
    previewFallback,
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
    outDir: noCsp ? 'dist/no-csp' : 'dist',
    emptyOutDir: true,
    rollupOptions: {
      input: Object.fromEntries(
        ['admin', 'overlay/chat', 'overlay/alerts', 'overlay/checkin'].map((p) => [p.replace('/', '-'), resolve(here, p, 'index.html')]),
      ),
    },
  },
}))
