// Starts a release build on an empty data folder and checks that the Host answers with the pages built into the exe.
// Usage: node scripts/smoke-exe.mjs "<path to the exe>"
import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'

const WAIT_MS = 60_000
const exe = process.argv[2]
if (!exe || !existsSync(exe)) throw new Error('usage: node scripts/smoke-exe.mjs "<path to the exe>"')

const dataDir = mkdtempSync(join(tmpdir(), 'streamer-toolkit-smoke-'))
const app = spawn(resolve(exe), ['--data-dir', dataDir], { stdio: 'inherit' })
let ended
app.on('error', (e) => (ended = e.message))
app.on('exit', (code) => (ended ??= `the app ended by itself (exit code ${code})`))

/** A first start saves the port it got: the default one may be taken. */
function savedPort() {
  try {
    return JSON.parse(readFileSync(join(dataDir, 'settings.json'), 'utf8')).port
  } catch {
    return undefined
  }
}

async function page(url) {
  const res = await fetch(url, { signal: AbortSignal.timeout(5000) })
  if (!res.ok) throw new Error(`${url} answered ${res.status}`)
  return res.text()
}

async function check() {
  const until = Date.now() + WAIT_MS
  let last = 'no port saved'
  while (Date.now() < until) {
    if (ended) throw new Error(ended)
    const port = savedPort()
    if (port) {
      try {
        const origin = `http://127.0.0.1:${port}`
        for (const path of ['/admin/', '/overlay/chat/']) {
          const script = /<script[^>]+src="([^"]+)"/.exec(await page(origin + path))?.[1]
          if (!script) throw new Error(`${path} loads no script`)
          await page(new URL(script, origin + path))
        }
        return port
      } catch (e) {
        last = e.message
      }
    }
    await wait(500)
  }
  throw new Error(`no answer after ${WAIT_MS / 1000} s: ${last}`)
}

try {
  console.log(`The app answers on port ${await check()}.`)
} catch (e) {
  console.error(`Smoke test failed: ${e.message}`)
  const logs = join(dataDir, 'logs')
  if (existsSync(logs)) for (const f of readdirSync(logs)) console.error(readFileSync(join(logs, f), 'utf8'))
  process.exitCode = 1
} finally {
  if (app.exitCode === null && app.pid) {
    // With its WebView2 processes, which hold files in the data folder.
    const kill = spawn('taskkill', ['/PID', String(app.pid), '/T', '/F'], { stdio: 'ignore' })
    await new Promise((done) => kill.on('close', done))
  }
  try {
    rmSync(dataDir, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 })
  } catch (e) {
    // The check itself is done: a file still held must not fail it.
    console.warn(`Could not delete ${dataDir}: ${e.message}`)
  }
}
