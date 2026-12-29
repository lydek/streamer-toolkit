// Vite dev server pieces (docs/architecture.md §5 開發模式). Node-only; never part of the browser bundle.
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import type { Plugin, ProxyOptions } from 'vite'
import { isPort } from './src/ports.ts'
import { TWITCH_CDN_HOST } from './src/emote.ts'

// These must match crates/host/src/lib.rs (dev-server.test.ts checks them).
export const ADMIN_CSP =
  "default-src 'none'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost; " +
  `style-src 'self' 'unsafe-inline'; img-src 'self' data: https://${TWITCH_CDN_HOST}; font-src 'self' data:; ` +
  "media-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'"
export const OVERLAY_CSP =
  "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; " +
  `img-src 'self' data: https://${TWITCH_CDN_HOST}; font-src 'self' data:; media-src 'self'; object-src 'none'; ` +
  "base-uri 'none'"
export const PREVIEW_PATHS = [
  '/overlay/chat/',
  '/overlay/alerts/',
  '/overlay/checkin/',
  '/overlay/break/',
  '/overlay/warnings/',
  '/overlay/leaderboard/',
  '/overlay/polls/',
  '/overlay/songs/',
  '/overlay/counter/',
  '/overlay/marathon/',
]

// Nothing from a Host header gets into a policy except a plain host name and port.
const plainHost = (host: string) => /^[\w.-]+(:\d+)?$/.test(host)

/** The admin CSP for a page served as `host`: only the template preview pages may be framed, as the Host does. */
export const adminCsp = (host = '') =>
  `${ADMIN_CSP}; frame-src ${plainHost(host) ? PREVIEW_PATHS.map((p) => `http://${host}${p}`).join(' ') : "'none'"}`

/** The overlay CSP for the page at `url` served as `host`, as the Host builds it (with only this host's WebSocket). */
export const overlayCsp = (url = '', host = '') => {
  const connect = `connect-src 'self'${plainHost(host) ? ` ws://${host}` : ''}`
  if (url.startsWith('/overlay/clip/')) return `${OVERLAY_CSP}; ${connect}; frame-src https://clips.twitch.tv; frame-ancestors 'none'`
  if (url.startsWith('/overlay/chat-window/'))
    return `${OVERLAY_CSP}; ${connect} ipc: http://ipc.localhost; frame-src 'none'; frame-ancestors 'none'`
  return `${OVERLAY_CSP}; ${connect}; frame-src 'none'; frame-ancestors 'self'`
}

/** The CSP the Host sends for the page at `url`, so violations show up while developing. */
export const devCsp = (url = '', host = '') => (url.startsWith('/overlay/') ? overlayCsp(url, host) : adminCsp(host))

/** A dev build's port in a new folder; must match `DEV_DEFAULT_PORT` in apps/desktop/src/main.rs. */
export const DEV_DEFAULT_PORT = 47811
// Vite's proxy matches these as plain prefixes, so the null-origin rule uses the same test.
const HOST_PREFIXES = ['/api', '/ws', '/templates', '/sounds', '/music', '/media', '/checkin']
const isHostPath = (url = '') => HOST_PREFIXES.some((p) => url.startsWith(p))

/**
 * `tauri dev` runs the debug build, whose data folder sits next to the executable; a run with `--data-dir` sets
 * `DEV_DATA_DIR` to the same folder. Both must be absolute (cargo resolves a relative CARGO_TARGET_DIR from its own
 * working directory, not apps/web).
 */
export const devDataDir = (env: Record<string, string | undefined> = process.env) =>
  env.DEV_DATA_DIR
    ? resolve(env.DEV_DATA_DIR)
    : resolve(env.CARGO_TARGET_DIR ?? resolve(import.meta.dirname, '../../target'), 'debug', 'data')

/**
 * `server.fs.deny` entries for a `DEV_DATA_DIR` outside `target/`: it holds the same settings and logs, and the null
 * origin may read whatever Vite serves.
 */
export const devDataDeny = (env: Record<string, string | undefined> = process.env) =>
  env.DEV_DATA_DIR ? [`${resolve(env.DEV_DATA_DIR).replaceAll('\\', '/')}/**`] : []

/** The port saved in the data folder's settings.json; a dev build's default when there is none yet. */
export function hostPort(dataDir: string): number {
  try {
    const { port } = JSON.parse(readFileSync(resolve(dataDir, 'settings.json'), 'utf8'))
    return isPort(port) ? port : DEV_DEFAULT_PORT
  } catch {
    return DEV_DEFAULT_PORT
  }
}

/**
 * `/api`, `/ws`, `/templates`, `/sounds`, `/music`, `/media` and `/checkin` go to the Host. The target is read on
 * every request, not once at startup: Vite starts before the app, and a first run may save a free port instead of
 * the default, or the port page may save a new one.
 */
export function hostProxy(dataDir: string): Record<string, ProxyOptions> {
  const options = (ws: boolean): ProxyOptions => ({
    changeOrigin: true,
    ws,
    // http-proxy copies `proxy.options` into each request's options, so a getter makes the target per request.
    configure: (proxy) =>
      Object.defineProperty(proxy.options, 'target', {
        // 127.0.0.1, not localhost: Node may resolve localhost to ::1, but the Host binds IPv4 only.
        get: () => `http://127.0.0.1:${hostPort(dataDir)}`,
        enumerable: true,
      }),
  })
  return Object.fromEntries(HOST_PREFIXES.map((p) => [p, options(p === '/ws')]))
}

export function devServer(): Plugin {
  return {
    name: 'streamer-toolkit-dev-server',
    configureServer(server) {
      // Added here, these run before Vite's own middlewares (including the proxy).
      server.middlewares.use((req, res, next) => {
        if (!isHostPath(req.url)) {
          // Set here, not in server.headers: Vite applies server.headers last, which would replace the overlay CSP.
          res.setHeader('Content-Security-Policy', devCsp(req.url, req.headers.host))
          if (!req.url?.startsWith('/overlay/')) res.setHeader('Referrer-Policy', 'no-referrer')
          // Sandboxed preview iframes have the null origin and load /@vite/client, /src/... as CORS module scripts.
          res.setHeader('Vary', 'Origin')
          if (req.headers.origin === 'null') res.setHeader('Access-Control-Allow-Origin', 'null')
          // The admin UI is an SPA under /admin/: every page load below it gets its index, as the Host does.
          if (/^\/admin(\/|\?|$)/.test(req.url ?? '') && req.headers.accept?.includes('text/html')) {
            req.url = '/admin/index.html'
          }
        }
        next()
      })
    },
  }
}
