// The docked chat panel: docked and saved on wide windows, a slide-in panel below 1100px (API and `/ws/admin` mocked).
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, scrollsSideways, toLiveHome, twitchStatus, zh } from './fixtures'
import type { WebSocketRoute } from '@playwright/test'

const ME = { client_id: 'cid', status: { state: 'signed_in' as const, user_id: '42', login: 'me' } }
/** The Twitch status every snapshot here carries: signed in as `me`. */
const STATUS = { 'twitch.status': [twitchStatus(ME)] }
/** The `/ws/admin` sockets `open` served, for pushing later events. */
let sockets: WebSocketRoute[] = []

const chat = (seq: number, userName: string, text: string) => ({
  id: `c${seq}`,
  type: 'chat.message',
  version: 1,
  seq,
  occurredAt: '2026-11-18T10:00:00.000Z',
  source: 'twitch',
  payload: { color: null, fragments: [{ type: 'text', text }], text, userId: `u${seq}`, userLogin: userName.toLowerCase(), userName, badges: [], highlighted: false },
})

/** Opens home with the panel's saved state `saved`; returns the bodies of every save. */
async function open(page: Page, saved: { open: boolean; width: number } | null = null) {
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  const puts: unknown[] = []
  await page.route('**/api/admin/chat-dock', (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: saved })
    saved = r.request().postDataJSON()
    puts.push(saved)
    return r.fulfill({ status: 204 })
  })
  sockets = []
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    sockets.push(ws)
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 2,
        payload: { 'chat.message': [chat(1, 'Fish', 'hello everyone'), chat(2, 'Kai', '@me can you sing')], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], ...STATUS },
      }),
    )
  })
  await page.goto('/admin/')
  await toLiveHome(page)
  return puts
}

/** Below 1100px, in the app bar; a wide window has the closed panel's tab at its side instead. */
const chatButton = (page: Page) => page.getByRole('banner').getByRole('button', { name: zh.dock.title, exact: true })
const chatTab = (page: Page) => page.locator('.chat-rail')
const panel = (page: Page) => page.getByRole('complementary', { name: zh.dock.title })

test('a panel never saved starts closed under 1440px', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const puts = await open(page)
  await expect(chatTab(page)).toBeVisible()
  await expect(panel(page)).toHaveCount(0)
  expect(puts).toEqual([])
})

test('docked by default, and the pages still fit; closing saves it, and opening docks it again', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 800 })
  const puts = await open(page)
  await expect(panel(page)).toBeVisible()
  await expect(chatButton(page)).toHaveCount(0)
  await expect(panel(page).getByText('hello everyone')).toBeVisible()
  expect(await scrollsSideways(page)).toBe(false)
  expect(puts).toEqual([])

  await panel(page).getByRole('button', { name: zh.dock.close }).click()
  await expect(panel(page)).toHaveCount(0)
  await expect(chatTab(page)).toBeFocused()
  await expect.poll(() => puts.at(-1)).toEqual({ open: false, width: 340, side: 'right' })

  await chatTab(page).click()
  await expect(panel(page)).toBeFocused()
  await expect.poll(() => puts.at(-1)).toEqual({ open: true, width: 340, side: 'right' })
})

test('the reward list stays open while it is read again after a failure', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 800 })
  await open(page)
  let down = true
  await page.route('**/api/admin/rewards', (r) =>
    down ? r.fulfill({ status: 500, json: { code: 'internal' } }) : r.fulfill({ json: [{ id: 'r1', title: '喝水', cost: 100, manageable: true }] }),
  )
  await page.route('**/api/admin/sounds', (r) => r.fulfill({ json: { sounds: [], slots: {}, built_in_volumes: {} } }))
  await page.route('**/api/admin/checkin/settings', (r) => r.fulfill({ json: { reward_id: null } }))
  await panel(page).getByRole('button', { name: zh.dock.rewards.open }).click()
  const list = panel(page).getByRole('group', { name: zh.dock.rewards.title })
  down = false
  // A real press: the notice, and the button with it, is gone before the press reaches the document.
  await list.getByRole('button', { name: zh.loadFailed.retry }).click()
  await expect(list.getByText('喝水')).toBeVisible()
  await expect(list).toBeFocused()
})

test('a saved "closed" stays closed', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, { open: false, width: 340 })
  await expect(chatTab(page)).toBeVisible()
  await expect(panel(page)).toHaveCount(0)
})

test('chat opened by hand at 1280px still leaves the home page without a sideways scroll', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, { open: true, width: 340 })
  await expect(panel(page)).toBeVisible()
  expect(await scrollsSideways(page)).toBe(false)
})

test('the saved state comes back after a restart, and the edge resizes from the keyboard', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const puts = await open(page, { open: true, width: 400 })
  await expect(panel(page)).toBeVisible()
  expect(Math.round((await panel(page).boundingBox())!.width)).toBe(400)

  const edge = panel(page).getByRole('separator', { name: zh.dock.resize })
  await edge.focus()
  await page.keyboard.press('ArrowLeft')
  await expect(edge).toHaveAttribute('aria-valuenow', '420')
  await expect.poll(() => puts.at(-1)).toEqual({ open: true, width: 420, side: 'right' })
})

test('filters and search narrow the messages; without the chat scope, sending offers to grant it', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, { open: true, width: 340 })
  await panel(page).getByRole('button', { name: zh.dock.filter.mentions }).click()
  await expect(panel(page).getByText('@me can you sing')).toBeVisible()
  await expect(panel(page).getByText('hello everyone')).toHaveCount(0)

  await panel(page).getByRole('button', { name: zh.dock.filter.all }).click()
  await panel(page).getByRole('button', { name: zh.dock.searchButton, exact: true }).click()
  await panel(page).getByRole('searchbox', { name: zh.dock.searchInput }).fill('hello')
  await expect(panel(page).getByText('hello everyone')).toBeVisible()
  await expect(panel(page).getByText('@me can you sing')).toHaveCount(0)

  // 管理員和 VIP, 第一次聊天 and !指令 work as on the chat log page; neither viewer here is any of them.
  await panel(page).getByRole('searchbox', { name: zh.dock.searchInput }).fill('')
  for (const f of [zh.dock.filter.mods, zh.dock.filter.first, zh.dock.filter.commands]) {
    await panel(page).getByRole('button', { name: f }).click()
    await expect(panel(page).getByText('hello everyone')).toHaveCount(0)
  }
  await panel(page).getByRole('button', { name: zh.dock.filter.all }).click()
  await expect(panel(page).getByText('hello everyone')).toBeVisible()
  // Signed in without user:write:chat: the box is disabled and says why, beside a button to grant the scope.
  const box = panel(page).getByRole('textbox', { name: zh.dock.sendInChat })
  await expect(box).toBeDisabled()
  await expect(box).toHaveAttribute('placeholder', zh.dock.needsScope)
  await expect(panel(page).getByRole('button', { name: zh.dock.grant })).toBeVisible()
})

test('"mentions me" follows signing in to another account without a reload', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, { open: true, width: 340 })
  await panel(page).getByRole('button', { name: zh.dock.filter.mentions }).click()
  await expect(panel(page).getByText('@me can you sing')).toBeVisible()

  // The Host pushes the new sign-in.
  const other = twitchStatus({ client_id: 'cid', status: { state: 'signed_in', user_id: '7', login: 'other' } }, 50)
  for (const ws of sockets) ws.send(JSON.stringify(other))
  await expect(panel(page).getByText('@me can you sing')).toHaveCount(0)
})

test('below 1100px it slides in from the chat button, takes focus, and Esc closes it without saving', async ({ page }) => {
  await page.setViewportSize({ width: 820, height: 1000 })
  const puts = await open(page, { open: true, width: 340 })
  await expect(panel(page)).toHaveCount(0)
  await chatButton(page).click()
  await expect(panel(page)).toBeVisible()
  await expect(panel(page)).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(panel(page)).toHaveCount(0)
  await expect(chatButton(page)).toBeFocused()
  expect(puts).toEqual([])
})

test('events lists every alert that arrived, even one no OBS overlay plays', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
  const received = {
    id: 'a1',
    type: 'alert.received',
    version: 1,
    seq: 2,
    occurredAt: '2026-11-19T10:00:00.000Z',
    source: 'twitch',
    payload: { kind: 'follow', userId: '7', userLogin: 'fan', userName: 'Fan', durationMs: 6000, sound: { kind: 'built_in', volume: 100 } },
  }
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: { 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] },
      }),
    )
    ws.send(JSON.stringify(received))
  })
  await page.goto('/admin/')
  await panel(page).getByRole('button', { name: zh.dock.filter.events }).click()
  await expect(panel(page).getByText(/Fan/)).toBeVisible()
})

test('redemptions are listed with their points, in the panel and on the log page, from before and as they come in', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
  await page.route('**/api/admin/chat/log?*', (r) =>
    r.fulfill({ json: { messages: [], truncated: false, events: [{ id: 'r1', at: '2026-11-19T10:00:00.000Z', kind: 'redemption', userName: 'Kai', reward: '喝水提醒', cost: 200 }] } }),
  )
  const records: object[] = []
  await page.route('**/api/admin/redemptions?*', (r) => r.fulfill({ json: { items: records, total: records.length, failed_writes: 0 } }))
  const sockets: { send: (m: string) => void }[] = []
  const event = (type: string, payload: object) => ({ id: type, type, version: 1, seq: 2, occurredAt: '', source: 'twitch', payload })
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    sockets.push(ws)
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: { 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [event('stream.status', { state: 'offline', startedAt: null, viewers: null })], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] },
      }),
    )
  })
  await page.goto('/admin/')
  const alerts = panel(page).locator('[data-alert]')
  await expect(alerts).toHaveText(/Kai 兌換了「喝水提醒」\s*200 點/)
  records.push({ id: 'r2', twitch_id: 't2', redeemed_at: '2026-11-19T10:05:00.000Z', updated_at: '', user_name: 'Rain', user_login: 'rain', reward_id: 's', reward_title: '點歌', reward_cost: 1500, user_input: '晴天', status: 'unfulfilled', played: [], settle_error: null })
  sockets.forEach((ws) => ws.send(JSON.stringify(event('redemption.changed', { id: 'r2' }))))
  await expect(alerts.last()).toHaveText(/Rain 兌換了「點歌」\s*1,500 點/)
  // 事件 lists the newest first.
  await panel(page).getByRole('button', { name: zh.dock.filter.events }).click()
  await expect(panel(page).getByRole('log').getByRole('listitem').first()).toHaveText(/Rain 兌換了「點歌」\s*1,500 點/)
  // The log page lists the same ones, those from before it opened too, with what the viewer wrote.
  await panel(page).getByRole('button', { name: zh.dock.openFullPage }).click()
  const log = page.getByRole('list', { name: zh.chatLog.lines }).getByRole('listitem')
  await expect(log).toHaveText([/Kai 兌換了「喝水提醒」 200 點/, /Rain 兌換了「點歌」「晴天」 1,500 點/])
})

test('chat from before a restart shows first, and a message a moderator deletes keeps a marker', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
  await page.route('**/api/admin/chat/messages', (r) =>
    r.fulfill({
      json: [
        { id: 'old1', sentAt: '2026-11-18T09:00:00.000Z', deleted: false, payload: { ...chat(9, 'Ann', 'from yesterday').payload } },
        { id: 'old2', sentAt: '2026-11-18T09:01:00.000Z', deleted: true, payload: { ...chat(9, 'Spam', '').payload } },
      ],
    }),
  )
  // Each part of the page opens its own socket; the removal goes to all of them.
  const sockets: { send: (m: string) => void }[] = []
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    sockets.push(ws)
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: { 'chat.message': [chat(1, 'Fish', 'hello everyone')], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] },
      }),
    )
  })
  await page.goto('/admin/')
  const log = panel(page).getByRole('log')
  await expect(log.getByText('from yesterday')).toBeVisible()
  await expect(log.getByText(zh.chat.deleted)).toHaveCount(1)
  const order = await log.locator('.msg').allTextContents()
  expect(order.findIndex((t) => t.includes('from yesterday'))).toBeLessThan(order.findIndex((t) => t.includes('hello everyone')))

  for (const ws of sockets) ws.send(JSON.stringify({ id: 'r', type: 'chat.removed', version: 1, seq: 2, occurredAt: '', source: 'twitch', payload: { messageId: 'c1' } }))
  await expect(log.getByText('hello everyone')).toHaveCount(0)
  await expect(log.getByText(zh.chat.deleted)).toHaveCount(2)
})

test('badge images, shared chat with 只看本頻道, and display settings that are saved', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 400 } }))
  const saved: unknown[] = []
  await page.route('**/api/admin/chat-display', (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: null })
    saved.push(r.request().postDataJSON())
    return r.fulfill({ status: 204 })
  })
  await page.route('**/api/admin/chat/badges', (r) =>
    r.fulfill({ json: [{ setId: 'moderator', id: '1', title: 'Moderator', url: 'https://static-cdn.jtvnw.net/badges/mod' }] }),
  )
  // A 1x1 transparent PNG stands in for Twitch's CDN.
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=', 'base64')
  await page.route('https://static-cdn.jtvnw.net/**', (r) => r.fulfill({ body: png, contentType: 'image/png' }))
  const mod = { ...chat(1, 'Kai', 'hello from here'), payload: { ...chat(1, 'Kai', 'hello from here').payload, twitchBadges: [{ setId: 'moderator', id: '1', info: '' }] } }
  const shared = {
    ...chat(2, 'Neko', 'hi from the other channel'),
    payload: { ...chat(2, 'Neko', 'hi from the other channel').payload, sharedFrom: { userId: '99', userLogin: 'pianocat', userName: 'PianoCat' } },
  }
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 2,
        payload: { 'chat.message': [mod, shared], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], ...STATUS },
      }),
    ),
  )
  await page.goto('/admin/')
  const log = panel(page).getByRole('log')
  await expect(log.getByRole('img', { name: 'Moderator' })).toBeVisible()
  await expect(panel(page).getByText(zh.chat.shared.replace('{channels}', 'PianoCat'))).toBeVisible()
  await expect(log.getByText(zh.chat.sharedFrom.replace('{channel}', 'PianoCat'))).toBeVisible()

  await panel(page).getByRole('button', { name: zh.chat.ownOnly }).click()
  await expect(log.getByText('hi from the other channel')).toHaveCount(0)
  await expect(log.getByText('hello from here')).toBeVisible()

  await panel(page).getByRole('button', { name: zh.chat.display.title }).click()
  await panel(page).getByRole('checkbox', { name: zh.chat.display.badges }).uncheck()
  await expect(log.getByRole('img', { name: 'Moderator' })).toHaveCount(0)
  await expect.poll(() => saved.at(-1)).toEqual({ style: 'standard', avatars: true, badges: false, time: true, events: true, textSize: 100 })
})

test('with chat docked at 1280px the home drawer sits beside the tiles and covers none, as when wider; the tile pressed stays where it was', async ({ page }) => {
  await mockAdmin(page, {
    overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } },
    modules: [{ id: 'chat', enabled: true, closed: false }, { id: 'alerts', enabled: true, closed: false }, { id: 'sound', enabled: true, closed: false }],
  })
  let docked = true
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: docked, width: 340 } }))
  const main = page.locator('.layout > main')
  const aside = page.locator('aside.drawer-aside:not([hidden])')
  const openDrawer = async () => {
    await page.goto('/admin/')
    await expect(page.locator('[data-drawer-tile]').first()).toBeVisible()
    const tile = page.locator('[data-drawer-tile]').last()
    await tile.scrollIntoViewIfNeeded()
    const before = (await tile.boundingBox())!.y
    await tile.click()
    await expect(aside).toBeVisible()
    // Once the tiles and the drawer have slid into place.
    await expect.poll(() => page.evaluate(() => document.getAnimations().filter((a) => a.playState === 'running').length)).toBe(0)
    expect(Math.abs((await tile.boundingBox())!.y - before)).toBeLessThanOrEqual(1)
  }
  const beside = async () => {
    const [m, a] = await Promise.all([main.boundingBox(), aside.boundingBox()])
    expect(a!.x).toBeGreaterThanOrEqual(m!.x + m!.width - 1)
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true)
  }

  // Short enough for home to scroll.
  await page.setViewportSize({ width: 1280, height: 450 })
  await openDrawer()
  await beside()
  // Still sticky under the app bar.
  const a = await aside.boundingBox()
  await page.mouse.move(400, 300)
  await page.mouse.wheel(0, 300)
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(0)
  await expect.poll(async () => Math.round((await aside.boundingBox())!.y)).toBe(Math.round(a!.y))

  docked = false
  await page.setViewportSize({ width: 1440, height: 900 })
  await openDrawer()
  await beside()
})

test('at 340px wide every chat filter shows whole, wrapping to a second line instead of being cut off', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, { open: true, width: 340 })
  const filters = panel(page).locator('.filters')
  await expect(filters.getByRole('button').first()).toBeVisible()
  const cut = await filters.evaluate((row) => {
    const edge = row.getBoundingClientRect().right
    return [...row.querySelectorAll('button')].filter((b) => b.getBoundingClientRect().right > edge + 0.5).map((b) => b.textContent)
  })
  expect(cut).toEqual([])
  expect(await filters.evaluate((row) => row.scrollWidth <= row.clientWidth)).toBe(true)
})

test('in the display settings each label sits right over its control, and 頭像, 徽章, 時間 and 事件 share one row', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, { open: true, width: 340 })
  await panel(page).getByRole('button', { name: zh.chat.display.title }).click()
  const menu = panel(page).getByRole('group', { name: zh.chat.display.title })
  await expect(menu).toBeVisible()
  const layout = await menu.evaluate((el) => {
    const box = (e: Element) => e.getBoundingClientRect()
    // Each label and its control: the control starts right under the label, at the same left edge.
    const pairs = [...el.querySelectorAll('.group')].map((g) => {
      const [label, control] = [box(g.children[0]), box(g.children[1])]
      return control.top >= label.bottom - 1 && control.top - label.bottom <= 8 && Math.abs(control.left - label.left) <= 1
    })
    const checks = [...el.querySelectorAll('.check')].map((c) => Math.round(box(c).top))
    return { pairs, oneRow: new Set(checks).size === 1, checks: checks.length, first: el.querySelector('.group-label')!.textContent }
  })
  expect(layout).toEqual({ pairs: [true, true, true], oneRow: true, checks: 4, first: zh.chat.display.side })
})

test('alerts sit among the chat lines by time, marked when simulated; 事件 off shows chat only, and the list survives closing the panel', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  let dockState: { open: boolean; width: number } = { open: true, width: 340 }
  await page.route('**/api/admin/chat-dock', (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: dockState })
    dockState = r.request().postDataJSON()
    return r.fulfill({ status: 204 })
  })
  const saved: unknown[] = []
  await page.route('**/api/admin/chat-display', (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: null })
    saved.push(r.request().postDataJSON())
    return r.fulfill({ status: 204 })
  })
  const at = (s: number) => `2026-11-18T10:00:${String(s).padStart(2, '0')}.000Z`
  const message = (seq: number, name: string, text: string, s: number) => ({ ...chat(seq, name, text), occurredAt: at(s) })
  const alert = (id: string, seq: number, name: string, s: number, source = 'twitch') => ({
    id, type: 'alert.received', version: 1, seq, occurredAt: at(s), source,
    payload: { kind: 'follow', userId: id, userLogin: name.toLowerCase(), userName: name, durationMs: 6000, sound: { kind: 'built_in', volume: 100 } },
  })
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [message(1, 'Fish', 'first line', 0)], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } }))
    ws.send(JSON.stringify(alert('a1', 2, 'Fan', 10)))
    ws.send(JSON.stringify(message(3, 'Kai', 'after the follow', 20)))
    ws.send(JSON.stringify(alert('a2', 4, 'Sim', 30, 'simulation')))
  })
  await page.goto('/admin/')
  await toLiveHome(page)
  const log = panel(page).getByRole('log', { name: zh.chat.log })
  const rows = log.locator('.msg')
  await expect(rows).toHaveCount(4)
  // In time order, the follows standing apart from the chat lines; only the simulated one is marked.
  expect(await rows.evaluateAll((els) => els.map((e) => [e.hasAttribute('data-alert'), (e.textContent ?? '').includes('first line') ? 'chat1' : (e.textContent ?? '').includes('after the follow') ? 'chat2' : 'alert', !!e.querySelector('[data-simulated]')]))).toEqual([
    [false, 'chat1', false], [true, 'alert', false], [false, 'chat2', false], [true, 'alert', true],
  ])

  // Closing and opening the panel keeps them.
  await panel(page).getByRole('button', { name: zh.dock.close }).click()
  await expect(panel(page)).toHaveCount(0)
  await chatTab(page).click()
  await expect(log.locator('[data-alert]')).toHaveCount(2)

  // 事件 off: chat only in 全部, saved; the 事件 filter still lists them.
  await panel(page).getByRole('button', { name: zh.chat.display.title }).click()
  await panel(page).getByRole('checkbox', { name: zh.chat.display.events }).uncheck()
  await expect(log.locator('[data-alert]')).toHaveCount(0)
  await expect(log.locator('.msg')).toHaveCount(2)
  await expect.poll(() => (saved.at(-1) as { events?: boolean } | undefined)?.events).toBe(false)
  await panel(page).getByRole('button', { name: zh.chat.display.title }).click()
  await panel(page).getByRole('button', { name: zh.dock.filter.events }).click()
  await expect(panel(page).locator('.events li')).toHaveCount(2)
})

test('a new alert still scrolls the chat to the end once 100 alerts are kept', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
  const alert = (n: number) => ({
    id: `a${n}`, type: 'alert.received', version: 1, seq: n + 1, occurredAt: new Date(Date.UTC(2026, 10, 18, 10, 0, n)).toISOString(), source: 'twitch',
    payload: { kind: 'follow', userId: `u${n}`, userLogin: `fan${n}`, userName: `Fan${n}`, durationMs: 6000, sound: { kind: 'built_in', volume: 100 } },
  })
  const sockets: import('@playwright/test').WebSocketRoute[] = []
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    sockets.push(ws)
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } }))
    for (let n = 1; n <= 100; n++) ws.send(JSON.stringify(alert(n)))
  })
  await page.goto('/admin/')
  await toLiveHome(page)
  const log = panel(page).getByRole('log', { name: zh.chat.log })
  await expect(log.locator('[data-alert]')).toHaveCount(100)
  for (const ws of sockets) ws.send(JSON.stringify(alert(101)))
  await expect(log.locator('[data-alert]').last()).toContainText('Fan101')
  await expect.poll(() => log.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight <= 2)).toBe(true)

  // Paused at the limit: a new alert drops the oldest from the list, but what is on screen stays as it was.
  await panel(page).getByRole('button', { name: zh.dock.pauseScroll }).click()
  for (const ws of sockets) ws.send(JSON.stringify(alert(102)))
  await page.waitForTimeout(300)
  await expect(log.locator('[data-alert]')).toHaveCount(100)
  await expect(log.locator('[data-alert]').first()).toContainText('Fan2')
  await panel(page).getByRole('button', { name: zh.dock.resumeScroll }).click()
  await expect(log.locator('[data-alert]').last()).toContainText('Fan102')
})

test('pausing keeps the alerts already shown after the last chat line', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
  const follow = {
    id: 'a1', type: 'alert.received', version: 1, seq: 2, occurredAt: '2026-11-18T10:00:30.000Z', source: 'twitch',
    payload: { kind: 'follow', userId: 'u1', userLogin: 'fan', userName: 'Fan', durationMs: 6000, sound: { kind: 'built_in', volume: 100 } },
  }
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [{ ...chat(1, 'Fish', 'before the follow'), occurredAt: '2026-11-18T10:00:00.000Z' }], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } }))
    ws.send(JSON.stringify(follow))
  })
  await page.goto('/admin/')
  await toLiveHome(page)
  const log = panel(page).getByRole('log', { name: zh.chat.log })
  await expect(log.locator('[data-alert]')).toHaveCount(1)
  await panel(page).getByRole('button', { name: zh.dock.pauseScroll }).click()
  await expect(panel(page).getByRole('button', { name: zh.dock.resumeScroll })).toBeVisible()
  await expect(log.locator('[data-alert]')).toHaveCount(1)

  // Still paused: the search and filters keep applying to the alerts kept.
  await panel(page).getByRole('button', { name: zh.dock.searchButton, exact: true }).click()
  await panel(page).getByRole('searchbox', { name: zh.dock.searchInput }).fill('nobody')
  await expect(log.locator('[data-alert]')).toHaveCount(0)
  await panel(page).getByRole('searchbox', { name: zh.dock.searchInput }).fill('')
  await expect(log.locator('[data-alert]')).toHaveCount(1)
  // Another filter, then back to 全部: the alerts are still there.
  await panel(page).getByRole('button', { name: zh.dock.filter.mentions }).click()
  await panel(page).getByRole('button', { name: zh.dock.filter.all }).click()
  await expect(log.locator('[data-alert]')).toHaveCount(1)
})

test('chat shows Twitch badge and emote images, a coloured initial circle without an avatar, and names when images fail', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 400 } }))
  await page.route('**/api/admin/chat/badges', (r) =>
    r.fulfill({ json: [
      { setId: 'broadcaster', id: '1', title: 'Broadcaster', url: 'https://static-cdn.jtvnw.net/badges/v1/broadcaster/2' },
      { setId: 'vip', id: '1', title: 'VIP', url: 'https://static-cdn.jtvnw.net/badges/v1/vip-broken/2' },
    ] }),
  )
  await page.route('**/api/admin/viewers/avatars*', (r) => r.fulfill({ json: {} }))
  // A 1×1 PNG for the images that load; the "broken" ones fail.
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=', 'base64')
  await page.route('https://static-cdn.jtvnw.net/**', (r) => (r.request().url().includes('broken') || r.request().url().includes('/404/') ? r.abort() : r.fulfill({ body: png, contentType: 'image/png' })))
  const line = (seq: number, userId: string, name: string, color: string | null, fragments: unknown[], badges: unknown[]) => ({
    ...chat(seq, name, fragments.map((f) => (f as { text: string }).text).join('')),
    payload: { color, fragments, text: fragments.map((f) => (f as { text: string }).text).join(''), userId, userLogin: name.toLowerCase(), userName: name, badges: [], twitchBadges: badges, highlighted: false },
  })
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 3, payload: { 'chat.message': [
      line(1, '42', 'me', null, [{ type: 'text', text: 'hi ' }, { type: 'emote', text: 'Kappa', emoteId: '25' }, { type: 'text', text: ' all' }], [{ setId: 'broadcaster', id: '1', info: '' }]),
      line(2, '7', '小魚', '#FFFF00', [{ type: 'emote', text: 'BrokenEmote', emoteId: '404' }, { type: 'emote', text: 'Odd', emoteId: '../x' }], [{ setId: 'vip', id: '1', info: '' }]),
    ], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], ...STATUS } })),
  )
  await page.goto('/admin/')
  await toLiveHome(page)
  const lines = panel(page).locator('.line')
  await expect(lines).toHaveCount(2)
  const [mine, fish] = [lines.nth(0), lines.nth(1)]
  // The broadcaster's badge is Twitch's image, not the word 實況主.
  await expect(mine.locator('img.badge-img[alt="Broadcaster"]')).toBeVisible()
  await expect(mine.getByText(zh.chat.broadcaster, { exact: true })).toHaveCount(0)
  // The emote is an image named on hover, between the words.
  await expect(mine.locator('img.emote')).toHaveAttribute('src', 'https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0')
  await expect(mine.locator('img.emote')).toHaveAttribute('title', 'Kappa')
  // No avatar: a circle with the first character, on a darkened name colour.
  const circle = fish.locator('.viewer-avatar.initial')
  await expect(circle).toHaveText('小')
  expect(await circle.evaluate((el) => getComputedStyle(el).backgroundColor)).not.toBe('rgb(255, 255, 0)')
  // A badge or emote image that fails shows its name; an odd emote ID never becomes an image.
  await expect(fish.locator('.badge')).toHaveText('VIP')
  await expect(fish).toContainText('BrokenEmote')
  await expect(fish).toContainText('Odd')
  await expect(fish.locator('img.emote')).toHaveCount(0)
})

test('in the comfortable style the initial circle letter grows with the circle', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, { open: true, width: 340 })
  await page.route('**/api/admin/chat-display', (r) => r.fulfill({ json: { style: 'comfortable', avatars: true, badges: true, time: true, events: true, textSize: 100 } }))
  await page.route('**/api/admin/viewers/avatars*', (r) => r.fulfill({ json: {} }))
  await page.reload()
  await toLiveHome(page)
  const circle = panel(page).locator('.viewer-avatar.initial').first()
  await expect(circle).toBeVisible()
  // Half the circle's size, whatever the style.
  const [size, font] = await circle.evaluate((el) => [el.getBoundingClientRect().height, parseFloat(getComputedStyle(el.querySelector('.letter')!).fontSize)])
  expect(Math.abs(font - size / 2)).toBeLessThanOrEqual(0.5)
})
