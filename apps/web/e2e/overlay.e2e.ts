// The chat overlay against a real Host (crates/host/examples/e2e_host.rs): built-in templates picked through the
// admin API, and the watched user template folder (`custom`).
import { randomUUID } from 'node:crypto'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { type APIRequestContext, type Page, type WebSocketRoute, expect, test } from '@playwright/test'
import { zh } from './fixtures'
import { HOST_PORT } from './ports'

const HOST = `http://127.0.0.1:${HOST_PORT}`
const TEMPLATE_DIR = join(process.env.E2E_DATA_DIR!, 'templates', 'chat')
// The Host never creates the user folder.
mkdirSync(TEMPLATE_DIR, { recursive: true })
const admin = { Authorization: `Bearer ${process.env.E2E_ADMIN_TOKEN}`, Origin: HOST }

// The tests share one Host and template folder; tagged @host, they run one at a time (playwright.config.ts).

const template = (item: string, extra = '') =>
  `${extra}<ul data-chat-list><template data-chat-message>${item}</template></ul>`

const writeTemplate = (html: string) => writeFileSync(join(TEMPLATE_DIR, 'template.html'), html)

/** Sends a simulated chat message with a unique text (the Host's snapshot keeps earlier ones) and returns it. */
async function say(request: APIRequestContext, rest = '') {
  const text = randomUUID() + rest
  const res = await request.post(`${HOST}/api/admin/simulate/chat`, { headers: admin, data: { userName: 'e2e', text } })
  expect(res.status()).toBe(204)
  return text
}

/** Picks the overlay's template, as the admin UI's picker does (`custom` has no UI entry). */
async function select(request: APIRequestContext, selected: string) {
  const res = await request.put(`${HOST}/api/admin/templates/chat`, { headers: admin, data: { selected } })
  expect(res.status()).toBe(204)
}

/** Each test starts from its own user template, so it passes alone and in any order. */
async function start(page: Page, request: APIRequestContext, itemClass: string) {
  writeTemplate(template(`<li class="${itemClass}"><span data-field="text"></span></li>`))
  await select(request, 'custom')
  await page.goto(`${HOST}/overlay/chat/`)
  const text = await say(request)
  await expect(page.locator(`li.${itemClass}`, { hasText: text })).toBeVisible()
  return text
}

test('picking a built-in template applies live, without reloading the overlay', { tag: '@host' }, async ({ page, request }) => {
  await select(request, 'default')
  await page.goto(`${HOST}/overlay/chat/`)
  const text = await say(request)
  await expect(page.locator('ul.chat:not(.bubble):not(.compact) li.message', { hasText: text })).toBeVisible()
  await page.evaluate(() => Object.assign(window, { notReloaded: true }))

  for (const id of ['bubble', 'compact']) {
    await select(request, id)
    await expect(page.locator(`ul.${id} li.message`, { hasText: text })).toBeVisible()
  }
  expect(await page.evaluate(() => 'notReloaded' in window)).toBe(true)
  const status = await request.get(`${HOST}/api/admin/templates/chat`, { headers: admin })
  expect(await status.json()).toEqual({ selected: 'compact', error: null })
})

test('a long word breaks inside the source instead of running out of it', { tag: '@host' }, async ({ page, request }) => {
  await page.setViewportSize({ width: 400, height: 600 })
  // `compact` keeps each message on one line and cuts it with an ellipsis.
  for (const [id, list] of [['default', 'ul.chat:not(.bubble):not(.compact)'], ['bubble', 'ul.bubble']]) {
    await select(request, id)
    await page.goto(`${HOST}/overlay/chat/`)
    const text = await say(request, 'W'.repeat(200))
    // In that template: the overlay may still show another one for a moment.
    const word = page.locator(`${list} li.message [data-field="text"]`, { hasText: text })
    await expect(word).toBeVisible()
    expect(await word.evaluate((el) => el.getBoundingClientRect().right), id).toBeLessThanOrEqual(400)
  }
})

test('the connection status takes the look of each built-in template\'s chat text', { tag: '@host' }, async ({ page, request }) => {
  // Proxies the overlay's WebSocket to the Host, so the test can drop it and refuse reconnects.
  let down = false
  const sockets: WebSocketRoute[] = []
  await page.routeWebSocket(/\/ws\/overlay\?kind=chat$/, (ws) => {
    if (down) return ws.close()
    ws.connectToServer()
    sockets.push(ws)
  })
  await select(request, 'default')
  await page.goto(`${HOST}/overlay/chat/`)
  const text = await say(request)
  const status = page.getByRole('status')
  const look = (el: Element) =>
    (({ color, fontFamily, fontSize, textShadow }) => ({ color, fontFamily, fontSize, textShadow }))(getComputedStyle(el))

  const looks: string[] = []
  for (const [id, list] of [
    ['default', 'ul.chat:not(.bubble):not(.compact)'],
    ['bubble', 'ul.bubble'],
    ['compact', 'ul.compact'],
  ]) {
    await select(request, id)
    // A reconnect's snapshot mounts the template again, hidden until its CSS is in.
    const message = page.locator(`${list} li.message`, { hasText: text }).filter({ visible: true })
    await expect(message).toBeVisible()
    down = true
    sockets.splice(0).forEach((ws) => ws.close())
    await expect(status).toHaveText(zh.overlay.status.closed)
    const expected = await message.locator('[data-field="text"]').evaluate(look)
    // White on the black scene, as each built-in template's chat text is.
    expect(expected.color).toBe('rgb(255, 255, 255)')
    expect(await status.evaluate(look)).toEqual(expected)
    looks.push(JSON.stringify(expected))
    down = false
    await expect(status).toHaveCount(0)
  }
  // The status changed with the template: the three looks differ (shadow, font size).
  expect(new Set(looks).size).toBe(3)
})

test('a template edit applies live, without reloading the overlay', { tag: '@host' }, async ({ page, request }) => {
  const text = await start(page, request, 'first')
  await page.evaluate(() => Object.assign(window, { notReloaded: true }))

  writeTemplate(template('<li class="edited"><b data-field="userName"></b> <span data-field="text"></span></li>'))
  // Messages already shown are redrawn with the new markup.
  await expect(page.locator('li.edited', { hasText: text })).toBeVisible()
  expect(await page.evaluate(() => 'notReloaded' in window)).toBe(true)
})

test('scripts in a template never run: <script>, event attributes, javascript: URLs, .js files', { tag: '@host' }, async ({
  page,
  request,
}) => {
  writeFileSync(join(TEMPLATE_DIR, 'evil.js'), "window.ran = 'file'")
  expect((await request.get(`${HOST}/templates/chat/evil.js`)).status()).toBe(404)

  await start(page, request, 'plain')
  const imageFailed = page.waitForResponse((r) => r.url().includes('/templates/chat/missing.png'))
  writeTemplate(
    template(
      `<li class="safe" onclick="window.ran = 'click'"><span data-field="text"></span></li>`,
      `<script>window.ran = 'inline'</script><script src="evil.js"></script>
       <img src="missing.png" onerror="window.ran = 'onerror'"><a href="javascript:window.ran = 'href'">link</a>`,
    ),
  )
  const item = page.locator('li.safe', { hasText: await say(request) })
  await expect(item).toBeVisible()
  await imageFailed
  await item.click()
  await page.getByText('link', { exact: true }).click()

  expect(await page.evaluate(() => (window as { ran?: string }).ran)).toBeUndefined()
  await expect(page.locator('script[src*="evil"], [onerror], [onclick], [href^="javascript"]')).toHaveCount(0)
})

test('a broken template falls back to the default one', { tag: '@host' }, async ({ page, request }) => {
  const text = await start(page, request, 'custom')
  writeTemplate('<p class="broken">no chat list here</p>')

  // The default template's markup, with the messages already shown.
  await expect(page.locator('li.message', { hasText: text })).toBeVisible()
  await expect(page.locator('.broken, li.custom')).toHaveCount(0)
  const status = await request.get(`${HOST}/api/admin/templates/chat`, { headers: admin })
  expect(await status.json()).toEqual({ selected: 'custom', error: 'template.invalid' })
})

test('the Host counts each overlay kind it serves, ignores what overlays send, and refuses a page without a kind', { tag: '@host' }, async ({ page, request }) => {
  const counts = async () => (await (await request.get(`${HOST}/api/admin/overlays`, { headers: admin })).json()) as Record<string, number>
  const before = await counts()

  await page.goto(`${HOST}/overlay/chat/`)
  await expect.poll(async () => (await counts()).chat).toBe(before.chat + 1)

  // A socket that sends something stays open and changes nothing; one without a kind never opens.
  const opened = await page.evaluate(async () => {
    const open = (url: string) =>
      new Promise<WebSocket | undefined>((resolve) => {
        const ws = new WebSocket(url)
        ws.onopen = () => resolve(ws)
        ws.onerror = () => resolve(undefined)
      })
    const w = window as unknown as { socket?: WebSocket }
    w.socket = await open(`ws://${location.host}/ws/overlay?kind=alerts`)
    w.socket?.send('{"type":"alert"}')
    return [!!w.socket, !!(await open(`ws://${location.host}/ws/overlay`))]
  })
  expect(opened).toEqual([true, false])
  await expect.poll(async () => (await counts()).alerts).toBe(before.alerts + 1)

  await page.goto('about:blank')
  await expect.poll(counts).toEqual(before)
})

test('Twitch emotes are images in every built-in template and a user one, and their name when the image fails', { tag: '@host' }, async ({
  page,
  request,
}) => {
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==', 'base64')
  await page.route('https://static-cdn.jtvnw.net/**', (r) =>
    r.request().url().includes('/404/') ? r.abort() : r.fulfill({ body: png, contentType: 'image/png' }),
  )
  // Proxies the Host, and adds a message with emotes: the simulator sends plain text only.
  let socket: WebSocketRoute | undefined
  await page.routeWebSocket(/\/ws\/overlay\?kind=chat$/, (ws) => {
    ws.connectToServer()
    socket = ws
  })
  await select(request, 'default')
  await page.goto(`${HOST}/overlay/chat/`)
  await expect(page.locator('li.message', { hasText: await say(request) }).filter({ visible: true })).toBeVisible()
  const name = randomUUID()
  socket!.send(
    JSON.stringify({
      id: name,
      type: 'chat.message',
      version: 1,
      // Past every seq of the Host, whose later messages this page then ignores.
      seq: Number.MAX_SAFE_INTEGER,
      occurredAt: new Date().toISOString(),
      source: 'simulation',
      payload: {
        userId: '1',
        userLogin: 'emo',
        userName: name,
        color: null,
        text: 'hi Kappa and BrokenEmote',
        fragments: [
          { type: 'text', text: 'hi ' },
          { type: 'emote', text: 'Kappa', emoteId: '25' },
          { type: 'text', text: ' and ' },
          { type: 'emote', text: 'BrokenEmote', emoteId: '404' },
        ],
        badges: [],
        highlighted: false,
      },
    }),
  )

  const message = page.locator('li', { hasText: name }).filter({ visible: true })
  const emote = message.getByRole('img', { name: 'Kappa' })
  const check = async () => {
    await expect(emote).toHaveAttribute('src', 'https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/3.0')
    await expect(message).toContainText('BrokenEmote')
    await expect(message.locator('img')).toHaveCount(1)
  }
  for (const [selected, list] of [
    ['default', 'ul.chat:not(.bubble):not(.compact)'],
    ['bubble', 'ul.bubble'],
    ['compact', 'ul.compact'],
  ]) {
    await select(request, selected)
    await expect(page.locator(list).filter({ visible: true })).toBeVisible()
    await check()
    // As tall as about one line of text, and inside its message (compact cuts off what sticks out).
    await expect
      .poll(() =>
        emote.evaluate((img) => {
          const box = img.getBoundingClientRect()
          const li = img.closest('li')!.getBoundingClientRect()
          const ratio = box.height / parseFloat(getComputedStyle(img.parentElement!).fontSize)
          return box.top >= li.top - 0.5 && box.bottom <= li.bottom + 0.5 && ratio > 1.2 && ratio < 1.4
        }),
      )
      .toBe(true)
    // The emote does not make its line noticeably taller than a line of text alone.
    const extra = await message.evaluate((li) => {
      const plain = li.cloneNode(true) as Element
      plain.querySelectorAll('img').forEach((img) => img.replaceWith('Kappa'))
      li.after(plain)
      const taller = li.getBoundingClientRect().height - plain.getBoundingClientRect().height
      plain.remove()
      return taller
    })
    expect(extra).toBeLessThan(4)
  }

  writeTemplate(template('<li class="mine"><b data-field="userName"></b> <span data-field="text"></span></li>'))
  await select(request, 'custom')
  await expect(page.locator('li.mine').first()).toBeVisible()
  await check()
})

test('the clip overlay keeps its caption below a player of at least 400x300', { tag: '@host' }, async ({ page }) => {
  // CI cannot reach Twitch, and the layout does not depend on what the embed shows.
  await page.route('https://clips.twitch.tv/**', (r) => r.fulfill({ contentType: 'text/html', body: '' }))
  const clip = { id: 'Clip', durationMs: 30_000, title: '<b>title</b>', broadcasterName: 'channel' }
  const event = { id: 'e1', type: 'clip.state', version: 1, seq: 1, occurredAt: '2026-11-18T10:00:00.000Z', source: 'system', payload: { sessionId: 's1', state: 'loading', clip } }
  await page.routeWebSocket(/\/ws\/overlay/, (ws) => ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'clip.state': [event] } })))
  await page.setViewportSize({ width: 400, height: 372 })
  await page.goto(`${HOST}/overlay/clip/`)

  const player = (await page.locator('iframe').boundingBox())!
  const caption = (await page.locator('.caption').boundingBox())!
  expect(player.width).toBeGreaterThanOrEqual(400)
  expect(player.height).toBeGreaterThanOrEqual(300)
  expect(caption.y).toBeGreaterThanOrEqual(player.y + player.height)
  expect(caption.y + caption.height).toBeLessThanOrEqual(372)
  await expect(page.locator('.caption')).toContainText('<b>title</b>')

  await page.setViewportSize({ width: 400, height: 371 })
  await expect(page.locator('iframe')).toHaveCount(0)
  await expect(page.locator('p[data-notice]')).toBeVisible()
})
