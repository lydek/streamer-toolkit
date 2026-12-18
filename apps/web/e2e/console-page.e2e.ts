// The remote console page on a paired OBS dock or browser: pairing, the live status and actions, revoked and
// reconnecting (the console listener's API and `/ws/console` mocked).
import { type Page, type WebSocketRoute, expect, test } from '@playwright/test'
import { zh } from './fixtures'

const r = zh.remote
const fill = (s: string, values: Record<string, string | number>) =>
  Object.entries(values).reduce((text, [k, v]) => text.replaceAll(`{${k}}`, String(v)), s)

interface Console {
  calls: { method: string; path: string; body: unknown }[]
  sockets: WebSocketRoute[]
  setPaired: (paired: boolean) => void
  /** Holds session answers until the returned function runs. */
  holdSession: () => () => void
}

const snapshot = (overrides: Record<string, unknown[]> = {}) => ({
  type: 'snapshot',
  version: 1,
  seq: 100,
  payload: {
    'twitch.status': [{ type: 'twitch.status', seq: 1, payload: { status: { state: 'signed_in' }, eventsub_connected: true, irc_connected: true } }],
    'obs.status': [{ type: 'obs.status', seq: 2, payload: { state: 'connected', reason: null } }],
    'stream.status': [{ type: 'stream.status', seq: 3, payload: { state: 'live', startedAt: new Date(Date.now() - 3_600_000).toISOString(), viewers: 3 } }],
    'presentation.queue': [{ type: 'presentation.queue', seq: 4, payload: { stage: 'alerts', current: null, waiting: [], gapMs: 1000 } }],
    'obs.state': [{ type: 'obs.state', seq: 5, payload: { scene: '遊戲', scenes: [{ name: '遊戲', items: [] }, { name: '聊天', items: [] }], inputs: [], streaming: true, recording: false, studioMode: false, preview: null, transitions: [], transition: null } }],
    'counter.values': [{ type: 'counter.values', seq: 6, payload: { counters: [{ id: 'k', name: '死亡次數', value: 12 }] } }],
    'screen.break': [{ type: 'screen.break', seq: 7, payload: { shown: false, text: '休息', endText: '', endsAt: null, mode: 'minutes', minutes: 10, untilTime: '20:00' } }],
    'bgm.player': [{ type: 'bgm.player', seq: 9, payload: { state: 'stopped', playlist: 'p1', track: null } }],
    'counter.marathon': [{ type: 'counter.marathon', seq: 10, occurredAt: new Date().toISOString(), payload: { running: true, paused: false, remainingMs: 3_600_000 } }],
    'chat.message': [{ id: 'c1', type: 'chat.message', seq: 8, occurredAt: '2026-11-30T10:00:00.000Z', payload: { userId: 'u', userName: '小魚', text: '<b>晚安</b>', broadcasterId: 'b' } }],
    ...overrides,
  },
})

/** Opens the page with the console mocked; `paired` decides the first session answer. */
async function open(page: Page, paired: boolean, overrides: Record<string, unknown[]> = {}): Promise<Console> {
  let isPaired = paired
  let held = Promise.resolve()
  const c: Console = {
    calls: [],
    sockets: [],
    setPaired: (p) => (isPaired = p),
    holdSession: () => {
      let release!: () => void
      held = new Promise((r) => (release = r))
      return release
    },
  }
  await page.route('**/api/console/session', async (route) => {
    await held
    return isPaired ? route.fulfill({ json: { id: 'd1', name: 'OBS 停駐視窗' } }) : route.fulfill({ status: 401 })
  })
  await page.route('**/pair', (route) => {
    const body = route.request().postDataJSON()
    c.calls.push({ method: 'POST', path: '/pair', body })
    if (route.request().headers()['x-toolkit-console'] !== '1') return route.fulfill({ status: 403 })
    if (body.name.trim() === '') return route.fulfill({ status: 400, json: { code: 'console.name_invalid' } })
    if (body.code.replace(/\s/g, '') !== '48291736') return route.fulfill({ status: 401, json: { code: 'console.pair_failed' } })
    isPaired = true
    return route.fulfill({ json: { id: 'd1', name: body.name } })
  })
  await page.route('**/api/console/sounds', (route) =>
    route.fulfill({ json: { sounds: [{ id: 's1', label: '叮咚', volume: 100, used_by: [], duration_ms: 1000 }], slots: {}, volume: 100 } }),
  )
  await page.route(/\/api\/console\/(?!session|sounds$)/, (route) => {
    const req = route.request()
    c.calls.push({ method: req.method(), path: new URL(req.url()).pathname, body: req.postData() ? req.postDataJSON() : undefined })
    if (req.headers()['x-toolkit-console'] !== '1') return route.fulfill({ status: 403 })
    if (req.url().endsWith('/chat/send')) return route.fulfill({ status: 400, json: { code: 'chat.send_refused' } })
    return route.fulfill({ status: 204 })
  })
  await page.routeWebSocket(/\/ws\/console$/, (ws) => {
    c.sockets.push(ws)
    ws.send(JSON.stringify(snapshot(overrides)))
  })
  await page.goto('/console/')
  return c
}

test('an unpaired device sees only the pairing form; a code with a space pairs it', async ({ page }) => {
  const c = await open(page, false)
  await expect(page.getByRole('heading', { name: r.pair.title })).toBeVisible()
  await expect(page.getByRole('heading', { name: r.queue.title })).toHaveCount(0)
  await page.getByLabel(r.pair.code).fill('1111 2222')
  await page.getByRole('button', { name: r.pair.submit }).click()
  await expect(page.getByRole('alert').filter({ hasText: r.pair.failed })).toBeVisible()
  await expect(page.getByRole('alert').filter({ hasText: r.pair.failed })).toHaveCSS('user-select', 'text')
  await expect(page.getByLabel(r.pair.code)).toHaveAttribute('aria-invalid', 'true')

  await page.getByLabel(r.pair.code).fill('4829 1736')
  await page.getByRole('button', { name: r.pair.submit }).click()
  await expect(page.getByRole('heading', { name: r.queue.title })).toBeVisible()
  expect(c.calls.filter((x) => x.path === '/pair').map((x) => x.body)).toEqual([
    { code: '1111 2222', name: r.pair.defaultName },
    { code: '4829 1736', name: r.pair.defaultName },
  ])
})

test('paired: status in words, the scene on air, viewer text as text', async ({ page }) => {
  await open(page, true)
  await expect(page.getByText(r.status.twitchOn, { exact: true })).toBeVisible()
  await expect(page.getByText(r.status.obsOn, { exact: true })).toBeVisible()
  await expect(page.getByText(new RegExp(`${fill(r.status.live, { time: '' })}1:00:\\d\\d`))).toBeVisible()
  await expect(page.getByRole('button', { name: '遊戲' })).toHaveAttribute('aria-pressed', 'true')
  await expect(page.getByRole('button', { name: '聊天' })).toHaveAttribute('aria-pressed', 'false')
  await expect(page.getByRole('region', { name: r.queue.title }).getByText(r.queue.empty)).toBeVisible()
  const log = page.getByRole('log', { name: r.chat.title })
  await expect(log).toContainText('<b>晚安</b>')
  await expect(log.locator('b', { hasText: '晚安' })).toHaveCount(0)
  // Only chat can be highlighted, not the interface.
  await expect(log.locator('li').first()).toHaveCSS('user-select', 'text')
  await expect(page.getByRole('heading', { name: r.queue.title })).toHaveCSS('user-select', 'none')
  await expect(page.getByRole('button', { name: r.queue.skip })).toHaveCSS('user-select', 'none')
  await expect(page.locator('.notice')).toHaveCSS('user-select', 'none')
  await expect(page.getByRole('textbox', { name: r.chat.say })).toHaveCSS('user-select', 'text')
})

test('each action goes to its console endpoint with the console header', async ({ page }) => {
  const c = await open(page, true)
  const actions: [string, string, unknown][] = []
  const press = async (name: string | RegExp) => page.getByRole('button', { name, exact: typeof name === 'string' }).click()
  await press(r.queue.skip)
  await expect(page.getByRole('status').filter({ hasText: r.queue.skipped })).toBeVisible()
  await press(r.queue.stop)
  await press('聊天')
  await press('叮咚')
  await press(r.sounds.stop)
  await press(r.music.play)
  await press(r.music.next)
  await press(fill(r.counters.addLabel, { name: '死亡次數' }))
  await press(r.marathon.pause)
  await press(r.marathon.add)
  await page.getByRole('switch', { name: r.break.toggle }).click()
  await page.getByLabel(r.chat.say).fill('大家好')
  await press(r.chat.send)
  await expect(page.getByRole('status').filter({ hasText: zh.errors.chat.send_refused })).toBeVisible()
  for (const call of c.calls) actions.push([call.method, call.path, call.body])
  expect(actions).toEqual([
    ['POST', '/api/console/queue/skip', undefined],
    ['POST', '/api/console/queue/stop', undefined],
    ['PUT', '/api/console/obs/scene', { scene: '聊天' }],
    ['POST', '/api/console/sounds/s1/play', undefined],
    ['POST', '/api/console/sounds/stop', undefined],
    ['POST', '/api/console/music/player', { action: 'play' }],
    ['POST', '/api/console/music/player', { action: 'next' }],
    ['POST', '/api/console/counters/k/add', { delta: 1 }],
    ['POST', '/api/console/counters/marathon/pause', { paused: true }],
    ['POST', '/api/console/counters/marathon/add', { minutes: 5 }],
    ['POST', '/api/console/screen-tools/break/show', { minutes: 10 }],
    ['POST', '/api/console/chat/send', { text: '大家好' }],
  ])
})

test('with OBS and Twitch down, scenes and chat are closed and say why', async ({ page }) => {
  await open(page, true, {
    'obs.status': [{ type: 'obs.status', seq: 2, payload: { state: 'reconnecting', reason: null } }],
    'twitch.status': [{ type: 'twitch.status', seq: 1, payload: { status: { state: 'signed_out' }, eventsub_connected: false, irc_connected: false } }],
  })
  await expect(page.getByText(r.status.obsOff, { exact: true })).toBeVisible()
  await expect(page.getByText(r.status.twitchOff, { exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: '聊天' })).toBeDisabled()
  await expect(page.getByText(r.scenes.obsDown)).toBeVisible()
  await expect(page.getByLabel(r.chat.say)).toBeDisabled()
  await expect(page.getByText(r.chat.twitchDown)).toBeVisible()
})

test('a dropped connection says it is reconnecting; a revoked device is told so on the pairing form', async ({ page }) => {
  const c = await open(page, true)
  await expect(page.getByRole('heading', { name: r.queue.title })).toBeVisible()
  // The session check after a close answers at once; held, the notice stays long enough to be seen.
  const release = c.holdSession()
  await c.sockets[0].close()
  await expect(page.getByRole('status').filter({ hasText: r.reconnecting })).toBeVisible()
  release()
  // Back: the next socket's snapshot clears it.
  await expect(page.getByRole('status').filter({ hasText: r.reconnecting })).toBeHidden({ timeout: 5000 })

  c.setPaired(false)
  await c.sockets.at(-1)!.close()
  await expect(page.getByRole('alert').filter({ hasText: r.pair.revoked })).toBeVisible({ timeout: 5000 })
  await expect(page.getByRole('heading', { name: r.pair.title })).toBeVisible()
})

test('fits a 300px dock without scrolling sideways', async ({ page }) => {
  await page.setViewportSize({ width: 300, height: 900 })
  await open(page, true)
  await expect(page.getByRole('heading', { name: r.chat.title })).toBeVisible()
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true)
})

test('the emergency stop never waits for another action, and a failed break switch goes back', async ({ page }) => {
  const c = await open(page, true)
  // Twitch takes its time with a chat message.
  let answer: (() => void) | undefined
  await page.route('**/api/console/chat/send', (route) => new Promise<void>((done) => (answer = () => void route.fulfill({ status: 200, json: { message_id: 'm' } }).then(done))))
  await page.route('**/api/console/screen-tools/break/show', (route) => route.fulfill({ status: 500, json: { code: 'overlays.storage_failed' } }))
  await page.getByLabel(r.chat.say).fill('大家好')
  await page.getByRole('button', { name: r.chat.send }).click()
  await expect(page.getByRole('button', { name: r.chat.send })).toBeDisabled()
  await page.getByRole('button', { name: r.queue.stop }).click()
  await expect(page.getByRole('status').filter({ hasText: r.queue.stopped })).toBeVisible()
  expect(c.calls.map((x) => x.path)).toContain('/api/console/queue/stop')
  answer?.()

  const toggle = page.getByRole('switch', { name: r.break.toggle })
  await toggle.click()
  await expect(page.getByRole('status').filter({ hasText: zh.errors.overlays.storage_failed })).toBeVisible()
  await expect(toggle).not.toBeChecked()
})
