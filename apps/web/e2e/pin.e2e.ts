// 置頂 and 取消置頂 on the chat log page and the docked panel (API and `/ws/admin` mocked; the Host's side is tested in
// crates/host).
import { type Page, type WebSocketRoute, expect, test } from '@playwright/test'
import { mockAdmin, scrollsSideways, toLiveHome, twitchStatus, zh } from './fixtures'

const chat = (seq: number, text: string, source = 'twitch') => ({
  id: `m${seq}`,
  type: 'chat.message',
  version: 1,
  seq,
  occurredAt: '2026-11-29T10:00:00.000Z',
  source,
  payload: { color: null, fragments: [{ type: 'text', text }], text, userId: 'u1', userLogin: 'fish', userName: 'Fish', badges: [], highlighted: false },
})
const pinned = (messageId: string, text: string) => ({ messageId, userName: 'Fish', text })
const pinnedEvent = (seq: number, value: object | null) =>
  JSON.stringify({ id: `p${seq}`, type: 'chat.pinned', version: 1, seq, occurredAt: '2026-11-29T10:00:01.000Z', source: 'system', payload: { pinned: value } })

/** Mocks a signed-in admin with `scopes`; `sent` lists pin requests, `say` sends what the Host would. */
async function mock(page: Page, { scopes = ['moderator:manage:chat_messages'], refuse = '', pin = null as object | null } = {}) {
  const admin = await mockAdmin(page, { overview: { client_id: 'cid', scopes, status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  const sent: string[] = []
  await page.route('**/api/admin/chat/pin**', (r) => {
    const req = r.request()
    sent.push(`${req.method()} ${new URL(req.url()).pathname} ${req.postData() ?? ''}`.trim())
    return refuse ? r.fulfill({ status: 409, json: { code: refuse } }) : r.fulfill({ status: 204 })
  })
  const sockets: WebSocketRoute[] = []
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    sockets.push(ws)
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 3,
        payload: { 'chat.message': [chat(1, 'hello everyone'), chat(2, 'just a test', 'simulation')], 'chat.pinned': pin ? [JSON.parse(pinnedEvent(3, pin))] : [], 'clip.state': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'twitch.status': [twitchStatus(admin.overview)] },
      }),
    )
  })
  let seq = 3
  return { sent, say: (value: object | null) => sockets.forEach((ws) => ws.send(pinnedEvent(++seq, value))) }
}

const bar = (page: Page) => page.locator('[data-pinned]')

/** As with a mouse: the button shows once the pointer is on the line. */
async function pinIt(page: Page) {
  await page.getByText('hello everyone').first().hover()
  await page.getByRole('button', { name: zh.chat.pin, exact: true }).click()
}

test('pins from the keyboard, shows what the Host says is pinned, and unpins', async ({ page }) => {
  const host = await mock(page)
  await page.goto('/admin/chat-log')
  await expect(page.getByText('just a test')).toBeVisible()
  // The simulated message has no button.
  const button = page.getByRole('button', { name: zh.chat.pin, exact: true })
  await expect(button).toHaveCount(1)
  await button.focus()
  await page.keyboard.press('Enter')
  await expect.poll(() => host.sent).toEqual(['PUT /api/admin/chat/pin {"message_id":"m1"}'])
  // Nothing shows as pinned until the Host says so.
  await expect(bar(page)).toHaveCount(0)

  host.say(pinned('m1', 'hello everyone'))
  await expect(bar(page)).toContainText(`${zh.chat.pinned}：hello everyone`)
  await bar(page).getByRole('button', { name: zh.chat.unpin }).click()
  await expect.poll(() => host.sent.at(-1)).toBe('DELETE /api/admin/chat/pin/m1')
  host.say(null)
  await expect(bar(page)).toHaveCount(0)
})

test("Twitch's refusal says why and shows nothing as pinned", async ({ page }) => {
  await mock(page, { refuse: 'chat.pin_already' })
  await page.goto('/admin/chat-log')
  await pinIt(page)
  await expect(page.getByText(zh.errors.chat.pin_already)).toBeVisible()
  await expect(bar(page)).toHaveCount(0)
})

test('the pin button shows for the pointer and the keyboard, and does not stay after a mouse press', async ({ page }) => {
  const host = await mock(page)
  await page.goto('/admin/chat-log')
  const button = page.getByRole('button', { name: zh.chat.pin, exact: true })
  await expect(button).toHaveCSS('opacity', '0')
  await pinIt(page)
  await expect(button).toHaveCSS('opacity', '1')
  await expect.poll(() => host.sent.length).toBe(1)
  await page.mouse.move(0, 0)
  await expect(button).toBeFocused()
  await expect(button).toHaveCSS('opacity', '0')
  await page.keyboard.press('Shift+Tab')
  await page.keyboard.press('Tab')
  await expect(button).toBeFocused()
  await expect(button).toHaveCSS('opacity', '1')
})

test('without the permission, pressing pin asks for it and sends nothing', async ({ page }) => {
  const host = await mock(page, { scopes: ['user:write:chat'] })
  await page.goto('/admin/chat-log')
  await pinIt(page)
  const list = page.getByRole('dialog', { name: zh.features.scopes.pickTitle })
  await expect(list).toContainText('moderator:manage:chat_messages')
  expect(host.sent).toEqual([])
})

test('the docked panel pins too, and a long pinned message does not scroll a narrow panel sideways', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const host = await mock(page, { pin: pinned('m0', '長'.repeat(200) + 'x'.repeat(200)) })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 260 } }))
  await page.goto('/admin/')
  await toLiveHome(page)
  const panel = page.getByRole('complementary', { name: zh.dock.title })
  await expect(panel.locator('[data-pinned]')).toBeVisible()
  await expect(panel.getByRole('button', { name: zh.chat.unpin })).toBeInViewport()
  expect(await panel.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0)
  expect(await scrollsSideways(page)).toBe(false)

  await panel.getByText('hello everyone').hover()
  await panel.getByRole('button', { name: zh.chat.pin, exact: true }).click()
  await expect.poll(() => host.sent).toEqual(['PUT /api/admin/chat/pin {"message_id":"m1"}'])
})
