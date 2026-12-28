// The chat log page: 即時 and past periods, filters, search, hiding bots and 在 Twitch 開啟 (API, IPC and
// `/ws/admin` mocked).
import { type Page, type Route, type WebSocketRoute, expect, test } from '@playwright/test'
import type { components } from '../src/api/schema'
import { invokes, mockAdmin, twitchStatus, zh, zhError } from './fixtures'

type Schemas = components['schemas']

const payload = (userName: string, text: string, over: object = {}) => ({
  userId: userName.toLowerCase(),
  userLogin: userName.toLowerCase(),
  userName,
  color: null,
  text,
  fragments: [{ type: 'text', text }],
  badges: [],
  highlighted: false,
  ...over,
})
const stored = (id: string, sentAt: string, userName: string, text: string, over: object = {}) => ({
  id,
  sentAt,
  deleted: false,
  payload: payload(userName, text, over),
})

async function open(page: Page, sockets?: WebSocketRoute[], removals: object[] = [], messages: object[] = [], more?: (page: Page) => Promise<void>, scopes = ['user:write:chat']) {
  const overview = { client_id: 'cid', scopes, status: { state: 'signed_in' as const, user_id: '42', login: 'me' } }
  await mockAdmin(page, { overview })
  // The Host's list of known bots, which 隱藏機器人 hides.
  await page.route('**/api/admin/chat/bots', (r) => r.fulfill({ json: ['nightbot', 'streamelements'] }))
  await page.route('**/api/admin/chat/messages', (r) => r.fulfill({ json: [stored('l1', '2026-11-19T12:00:00.000Z', 'Now', 'live hello')] }))
  await page.route('**/api/admin/chat/periods', (r) =>
    r.fulfill({
      json: [
        { kind: 'stream', from: '2026-11-16T12:00:00.000Z', to: '2026-11-16T15:00:00.000Z', firstAt: '2026-11-16T12:01:00.000Z', messages: 3 },
        { kind: 'offline', from: null, to: '2026-11-16T12:00:00.000Z', firstAt: '2026-11-15T09:00:00.000Z', messages: 1 },
      ],
    }),
  )
  const logQueries: string[] = []
  await page.route('**/api/admin/chat/log**', (r) => {
    logQueries.push(new URL(r.request().url()).search)
    return r.fulfill({
      json: {
        messages: [
          stored('m1', '2026-11-16T12:01:00.000Z', 'Fish', '@me can you sing'),
          stored('m2', '2026-11-16T12:03:00.000Z', 'Nightbot', 'Follow the rules'),
          stored('m3', '2026-11-16T12:05:00.000Z', 'Kai', '!打卡', { badges: ['moderator'], userId: '77' }),
          stored('m4', '2026-11-16T12:06:00.000Z', 'Newbie', '第一次來', { firstChat: true }),
        ],
        events: [{ id: 'r1', at: '2026-11-16T12:02:00.000Z', kind: 'redemption', userName: 'Berry', reward: '喝水提醒', cost: 200 }],
        truncated: false,
      },
    })
  })
  if (sockets) {
    await page.routeWebSocket('**/ws/admin', ws => {
      sockets.push(ws)
      ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 10, payload: {
        'twitch.status': [twitchStatus(overview)], 'chat.message': messages, 'chat.removed': removals, 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
      } }))
    })
  }
  await more?.(page)
  await page.goto('/admin/chat-log')
  return logQueries
}

const lines = (page: Page) => page.getByRole('list', { name: zh.chatLog.lines }).getByRole('listitem')
const periodPicker = (page: Page) => page.getByRole('combobox', { name: zh.chatLog.period })
async function pickFilter(page: Page, filter: keyof typeof zh.chatLog.filter) {
  await page.getByRole('combobox', { name: zh.chatLog.filters }).click()
  await page.getByRole('option', { name: zh.chatLog.filter[filter], exact: true }).click()
}

test('即時 shows chat from before the page opened; a past stream shows its messages and events in order', async ({ page }) => {
  const queries = await open(page)
  await expect(lines(page)).toHaveCount(1)
  await expect(lines(page)).toContainText('live hello')
  await expect(lines(page)).toHaveCSS('user-select', 'text')

  await periodPicker(page).click()
  await expect(page.getByRole('option', { name: '11/15（沒有直播）' })).toBeVisible()
  await page.getByRole('option', { name: /^11\/16 .*的直播$/ }).click()
  // Nightbot's line is hidden by default.
  await expect(lines(page)).toHaveCount(4)
  await expect(lines(page).nth(1)).toContainText('Berry 兌換了「喝水提醒」 200 點')
  expect(queries).toEqual(['?from=2026-11-16T12%3A00%3A00.000Z&to=2026-11-16T15%3A00%3A00.000Z'])
})

// A 1×1 picture: the real one's size is the avatar's own CSS.
const PIXEL = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='

for (const style of ['standard', 'compact', 'comfortable']) {
  test(`on a ${style} line the time, the avatar (a letter or a picture) and the name share one centre line`, async ({ page }) => {
    await open(page, undefined, [], [], async (p) => {
      await p.route('**/api/admin/chat-display', (r) =>
        r.request().method() === 'GET' ? r.fulfill({ json: { style, avatars: true, badges: true, time: true, events: true, textSize: 100 } }) : r.fulfill({ status: 204 }),
      )
      // Kai has a picture; Fish keeps the letter.
      await p.route('**/api/admin/viewers/avatars**', (r) => r.fulfill({ json: { '77': PIXEL } }))
    })
    await periodPicker(page).click()
    await page.getByRole('option', { name: /^11\/16 .*的直播$/ }).click()
    await expect(lines(page)).toHaveCount(4)
    await expect(lines(page).nth(2).locator('img.avatar')).toBeVisible()
    // Fish is the first message (a letter), Kai the third (a picture).
    for (const [i, who] of [[0, 'Fish'], [2, 'Kai']] as const) {
      const line = lines(page).nth(i)
      await expect(line).toContainText(who)
      const mids = await line.evaluate((el) => {
        const mid = (sel: string) => {
          const b = el.querySelector(sel)?.getBoundingClientRect()
          return b ? b.top + b.height / 2 : undefined
        }
        return { name: mid('.name')!, time: mid('time'), avatar: mid('.avatar'), badge: mid('.badge, .badge-img') }
      })
      expect(mids.avatar, `${who}'s avatar`).toBeDefined()
      // The badge is there only when Twitch's badge list is (not mocked here); when it is, it lines up too.
      for (const part of ['time', 'avatar', 'badge'] as const) if (mids[part] !== undefined) expect(Math.abs(mids[part] - mids.name), `${style} ${who} ${part}`).toBeLessThanOrEqual(1)
    }
  })
}

test('what chat may be missing is listed with its time range, in the period it belongs to', async ({ page }) => {
  await open(page)
  // Registered after `mockAdmin`, so it answers instead of its empty list.
  const gap = { messages: 0, removals: 0, firstMarks: 0, estimated: false }
  await page.route('**/api/admin/chat/gaps', (r) => r.fulfill({ json: [
    { ...gap, from: '2026-11-16T13:00:00.000Z', to: '2026-11-16T13:02:00.000Z', messages: 3, removals: 1 },
    { ...gap, from: '2026-11-19T12:00:00.000Z', to: '2026-11-19T12:30:00.000Z', estimated: true },
  ] }))
  await page.reload()
  const missing = page.getByRole('list', { name: zh.chat.gaps }).getByRole('listitem')
  // Named in the controls' row; the list opens under it when asked for.
  await expect(missing).toHaveCount(0)
  await page.getByRole('button', { name: zh.chatLog.gapsChip.replace('{n}', '1') }).click()
  // 即時 reaches back to its oldest message, so only the later gap.
  await expect(missing).toHaveCount(1)
  await expect(missing).toContainText('（估算）聊天可能不完整')

  await periodPicker(page).click()
  await page.getByRole('option', { name: /^11\/16 .*的直播$/ }).click()
  await expect(missing).toHaveCount(1)
  await expect(missing).toContainText('缺了 3 則訊息、1 筆刪除狀態')
})

test('filters, search and hiding bots narrow the lines together', async ({ page }) => {
  await open(page)
  await periodPicker(page).click()
  await page.getByRole('option', { name: /^11\/16 .*的直播$/ }).click()
  await expect(lines(page)).toHaveCount(4)

  await pickFilter(page, 'first')
  await expect(lines(page)).toHaveCount(1)
  await expect(lines(page)).toContainText(`${zh.chat.firstChat}`)
  await pickFilter(page, 'mentions')
  await expect(lines(page)).toHaveCount(1)
  await expect(lines(page)).toContainText('@me can you sing')
  await pickFilter(page, 'redemptions')
  await expect(lines(page)).toContainText('喝水提醒')
  await pickFilter(page, 'mods')
  await expect(lines(page)).toContainText('!打卡')

  await pickFilter(page, 'all')
  // With the other display switches, in 顯示.
  await page.getByRole('main').getByRole('button', { name: zh.chat.display.title }).click()
  await expect(page.getByRole('checkbox', { name: zh.chatLog.hideBots })).toBeChecked()
  await page.getByRole('checkbox', { name: zh.chatLog.hideBots }).uncheck()
  await expect(lines(page)).toHaveCount(5)
  await page.getByRole('checkbox', { name: zh.chatLog.hideBots }).check()
  await expect(lines(page)).toHaveCount(4)
  await page.getByRole('searchbox', { name: zh.chatLog.searchLabel }).fill('sing')
  await expect(lines(page)).toHaveCount(1)
})

test('回覆 on a line starts the message with that name, in place of another name', async ({ page }) => {
  await open(page)
  await periodPicker(page).click()
  await page.getByRole('option', { name: /^11\/16 .*的直播$/ }).click()
  const box = page.getByRole('textbox', { name: zh.dock.sendInChat })
  await box.fill('@Berry hello there')
  const line = lines(page).filter({ hasText: 'can you sing' })
  await line.hover()
  await line.getByRole('button', { name: zh.chat.reply, exact: true }).click()
  await expect(box).toHaveValue('@Fish hello there')
  await expect(box).toBeFocused()
})

const DELETE = 'moderator:manage:chat_messages'
const BAN = 'moderator:manage:banned_users'
/** The live view with two lines by Fish and one by Kai, and what the Host was asked to do about them. */
async function moderated(page: Page, scopes: string[], refuse?: { status: number; code: string }) {
  const sent: string[] = []
  const sockets: WebSocketRoute[] = []
  const said = (n: number, userName: string, text: string) => ({
    id: `x${n}`, type: 'chat.message', version: 1, seq: n, occurredAt: new Date().toISOString(), source: 'twitch', payload: payload(userName, text),
  })
  const take = (r: Route) => {
    const req = r.request()
    sent.push(`${req.method()} ${new URL(req.url()).pathname} ${req.postData() ?? ''}`.trim())
    return refuse ? r.fulfill({ status: refuse.status, json: { code: refuse.code } }) : r.fulfill({ status: 204 })
  }
  await open(page, sockets, [], [said(1, 'Fish', 'first line'), said(2, 'Fish', 'second line'), said(3, 'Kai', 'good evening')], async (p) => {
    await p.route('**/api/admin/chat/messages/*', take)
    await p.route('**/api/admin/chat/bans', take)
  }, scopes)
  const press = async (text: string, button: string) => {
    const line = lines(page).filter({ hasText: text })
    await line.hover()
    await line.getByRole('button', { name: button, exact: true }).click()
  }
  const removed = (messageId: string) =>
    sockets.at(-1)!.send(JSON.stringify({ id: `r-${messageId}`, type: 'chat.removed', version: 1, seq: 20, occurredAt: new Date().toISOString(), source: 'twitch', payload: { messageId } }))
  return { sent, press, removed }
}

test('刪除訊息 asks first, and the line changes only once Twitch says it is gone', async ({ page }) => {
  const { sent, press, removed } = await moderated(page, [DELETE])
  await press('first line', zh.chat.deleteMessage)
  const dialog = page.getByRole('dialog', { name: zh.chat.confirm.delete.title.replace('{name}', 'Fish') })
  await dialog.getByRole('button', { name: zh.features.cancel }).click()
  await expect(dialog).toBeHidden()
  expect(sent).toEqual([])

  await press('first line', zh.chat.deleteMessage)
  await dialog.getByRole('button', { name: zh.chat.confirm.delete.ok, exact: true }).click()
  await expect(page.getByText(zh.chat.done.delete.replace('{name}', 'Fish'))).toBeVisible()
  expect(sent).toEqual(['DELETE /api/admin/chat/messages/x1'])
  await expect(lines(page).filter({ hasText: zh.chat.deleted })).toHaveCount(0)
  // The line's buttons go with the message; the focus stays in the list.
  await expect(page.getByRole('list', { name: zh.chatLog.lines })).toBeFocused()
  removed('x1')
  await expect(lines(page).filter({ hasText: zh.chat.deleted })).toHaveCount(1)
  await expect(lines(page).filter({ hasText: 'second line' })).toBeVisible()
})

test('禁言 and 封鎖 ask first and name the viewer', async ({ page }) => {
  const { sent, press } = await moderated(page, [BAN])
  for (const action of ['timeout', 'ban'] as const) {
    await press('good evening', zh.chat[action])
    await page.getByRole('dialog').getByRole('button', { name: zh.chat.confirm[action].ok, exact: true }).click()
    await expect(page.getByText(zh.chat.done[action].replace('{name}', 'Kai'))).toBeVisible()
  }
  expect(sent).toEqual(['POST /api/admin/chat/bans {"user_id":"kai","seconds":600}', 'POST /api/admin/chat/bans {"user_id":"kai"}'])
})

test('a refused 封鎖 says why and nothing as done', async ({ page }) => {
  const { sent, press } = await moderated(page, [BAN], { status: 400, code: 'chat.ban_refused' })
  await press('good evening', zh.chat.ban)
  await page.getByRole('dialog').getByRole('button', { name: zh.chat.confirm.ban.ok, exact: true }).click()
  await expect(page.getByText(zhError('chat.ban_refused'))).toBeVisible()
  await expect(page.getByText(zh.chat.done.ban.replace('{name}', 'Kai'))).toHaveCount(0)
  expect(sent).toHaveLength(1)
})

test('without its permission 刪除訊息 asks for that one and sends nothing', async ({ page }) => {
  const { sent, press } = await moderated(page, [BAN])
  await press('good evening', zh.chat.deleteMessage)
  const list = page.getByRole('dialog', { name: zh.features.scopes.pickTitle })
  await expect(list.getByRole('checkbox', { name: new RegExp(zh.features.chatPin.name) })).toBeChecked()
  expect(sent).toEqual([])
})

test('在 Twitch 開啟 hands only the login to the desktop', async ({ page }) => {
  await open(page)
  await page.getByRole('button', { name: zh.chatLog.openTwitch }).click()
  await expect.poll(() => invokes(page, 'open_twitch_chat')).toEqual([{ cmd: 'open_twitch_chat', args: { login: 'me' } }])
})

test('settings say where 第一次聊天 comes from', async ({ page }) => {
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/diagnostics/connections', (r) =>
    r.fulfill({ json: { twitch_signed_in: true, twitch_latency_ms: 80, eventsub_connected: true, eventsub_subscriptions: null, eventsub_missing: [], obs_connected: false } satisfies Schemas['Connections'] }),
  )
  // In troubleshooting's connections, with the other connection facts (the Twitch card keeps to the account).
  await page.goto('/admin/settings/debug')
  await expect(page.getByText(zh.troubleshoot.firstChatFallback, { exact: true })).toBeVisible()
})

test('reconnect refreshes a selected closed stream after moderation while disconnected', async ({ page }) => {
  const sockets: WebSocketRoute[] = []
  await open(page, sockets)
  await periodPicker(page).click()
  await page.getByRole('option', { name: /^11\/16 / }).click()
  await expect(lines(page).first()).toContainText('@me can you sing')
  for (const ws of sockets.splice(0)) await ws.close()
  await page.route('**/api/admin/chat/log**', r => r.fulfill({ json: {
    messages: [{ ...stored('m1', '2026-11-16T12:01:00.000Z', 'Fish', ''), deleted: true }],
    events: [], truncated: false,
  } }))
  await expect(lines(page)).toHaveCount(1)
  await expect(lines(page)).toContainText(zh.chat.deleted)
})

test('reconnect applies snapshot removals to a past stream before they are stored', async ({ page }) => {
  const sockets: WebSocketRoute[] = []
  const removals: object[] = []
  const queries = await open(page, sockets, removals)
  await periodPicker(page).click()
  await page.getByRole('option', { name: /^11\/16 / }).click()
  await expect(lines(page).first()).toContainText('@me can you sing')
  removals.push({
    id: 'r1', type: 'chat.removed', version: 1, seq: 9, source: 'twitch',
    occurredAt: '2026-11-16T13:00:00Z', payload: { messageId: 'm1' },
  })
  for (const ws of sockets.splice(0)) await ws.close()
  await expect.poll(() => queries.length).toBeGreaterThan(1)
  await expect(lines(page).first()).toContainText(zh.chat.deleted)
  await expect(page.getByText('@me can you sing')).toHaveCount(0)
})

test('live chat retries a failed history read after reconnect', async ({ page }) => {
  const sockets: WebSocketRoute[] = []
  await open(page, sockets)
  await expect(lines(page)).toContainText('live hello')
  await expect.poll(() => sockets.length).toBeGreaterThan(0)
  let recovered = false
  await page.route('**/api/admin/chat/messages', (r) => !recovered
    ? r.fulfill({ status: 500, json: { code: 'chat.storage_failed' } })
    : r.fulfill({ json: [stored('l2', '2026-11-19T12:01:00.000Z', 'Now', 'recovered history')] }))
  for (const ws of sockets.splice(0)) await ws.close()
  const notice = page.getByRole('main').getByText(zh.chat.historyRetry)
  await expect(notice).toBeVisible()
  recovered = true
  await expect(lines(page)).toContainText('recovered history')
  await expect(notice).toHaveCount(0)
})

test('a past period uses first-chat marks from the reconnect snapshot', async ({ page }) => {
  const sockets: WebSocketRoute[] = []
  const messages: object[] = []
  await open(page, sockets, [], messages)
  await periodPicker(page).click()
  await page.getByRole('option', { name: /^11\/16 / }).click()
  await expect(lines(page).first()).toContainText('@me can you sing')
  messages.push({
    id: 'm1', type: 'chat.message', version: 1, seq: 9, source: 'twitch',
    occurredAt: '2026-11-16T12:01:00Z',
    payload: payload('Fish', '@me can you sing', { firstChat: true }),
  })
  for (const ws of sockets.splice(0)) await ws.close()
  await expect(lines(page).first()).toContainText(zh.chat.firstChat)
})

test('an offline period appears after its first message is stored', async ({ page }) => {
  const sockets: WebSocketRoute[] = []
  await open(page, sockets)
  await expect(lines(page)).toContainText('live hello')
  await expect.poll(() => sockets.length).toBeGreaterThan(0)
  await page.route('**/api/admin/chat/periods', (r) => r.fulfill({ json: [{
    kind: 'offline', from: '2026-11-19T11:00:00Z', to: null,
    firstAt: '2026-11-19T12:02:00Z', messages: 1,
  }] }))
  for (const ws of sockets) ws.send(JSON.stringify({
    id: 'offline-first', type: 'chat.message', version: 1, seq: 11, source: 'twitch',
    occurredAt: '2026-11-19T12:02:00Z', payload: payload('Fish', 'offline hello'),
  }))
  await expect(lines(page).filter({ hasText: 'offline hello' })).toBeVisible()
  await periodPicker(page).click()
  await expect(page.getByRole('option', { name: /^11\/19/ })).toBeVisible()
})
