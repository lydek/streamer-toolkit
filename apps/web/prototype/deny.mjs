// The dev server lets the null origin (any sandboxed frame, on any site) read what it serves: secrets must be
// refused, other origins get no CORS, and nothing is proxied to a Host.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'

const here = import.meta.dirname
const dir = resolve(here, 'deny-tmp')
const planted = ['.env', '.env.local', '.npmrc', '.yarnrc.yml', 'key.pem', '.git/config', 'target/x.json', 'data/settings.json'].map((f) =>
  resolve(dir, f),
)
let failed = 0
const check = (got, want, what) => {
  if (got !== want) failed++
  console.log(`${got === want ? 'pass' : 'FAIL'}  ${got}  ${what}`)
}
try {
  for (const f of planted) {
    mkdirSync(dirname(f), { recursive: true })
    writeFileSync(f, 'planted')
  }
  // Read by the config: a data folder outside target/ is denied too.
  process.env.DEV_DATA_DIR = resolve(dir, 'data')
  const { createServer } = await import('vite')
  // Its own pre-bundle cache: sharing the one of a prototype server that is running would break the pages open on it.
  const server = await createServer({ configFile: resolve(here, 'vite.config.ts'), cacheDir: resolve(here, '../node_modules/.vite-deny') })
  try {
    await server.listen()
    const origin = server.resolvedUrls.local[0].replace(/\/$/, '')
    const get = (path, from = 'null') => fetch(`${origin}${path}`, { headers: { origin: from } })
    const file = (f) => `/@fs/${f.replaceAll('\\', '/')}?raw`
    check((await get(file(resolve(here, '../package.json')))).status, 200, 'an ordinary file')
    for (const f of planted) check((await get(file(f))).status, 403, f.slice(here.length + 1))
    check((await get('/main.ts')).headers.get('access-control-allow-origin'), 'null', 'CORS for the null origin')
    check((await get('/main.ts', 'https://example.com')).headers.get('access-control-allow-origin'), null, 'no CORS for a site')
    check((await get('/api/admin/general')).status, 404, 'no proxy to a Host')
    check((await get('/templates/built-in/chat/default/style.css')).status, 200, 'a built-in template')
    check((await get('/templates/built-in/chat/default/..%2f..%2f..%2f..%2f..%2fpackage.json')).status, 404, 'nothing else through it')
    // Paths devServer() leaves without a policy, including a file reached through one of them.
    for (const path of ['/api/admin/general', '/api/%2e%2e%2f%2e%2e%2fsrc/overlay/chat/templates/default/template.html', '/admin/'])
      check((await get(path)).headers.get('content-security-policy')?.includes("connect-src 'self';"), true, `CSP on ${path}`)
  } finally {
    await server.close()
  }
} finally {
  rmSync(dir, { recursive: true, force: true })
}
process.exitCode = failed ? 1 : 0
