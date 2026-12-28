// The app bar away from a phone: one line where giving way can make it, and the same place from page to page, API mocked.
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, twitchStatus, zh } from './fixtures'

const ME = { client_id: 'cid', status: { state: 'signed_in' as const, user_id: '42', login: 'me' } }
const mode = (id: string, name: string, icon: string) => ({ id, name, icon, scene: 'Live', sources: [], audio: [], music: null, chat: null, rest: null, warnings: null })
const profile = (name: string, active: boolean) => ({ name, active, disabled_modules: [], hotkeys: [], bgm_scene_rules: [] })

/** Live, OBS not connected, three modes (two of them with the same icon) and two profiles; `chat`: the docked panel. */
async function open(page: Page, path = '/admin/', chat = false) {
  await mockAdmin(page, { overview: ME })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: chat, width: 340 } }))
  await page.route('**/api/admin/modes', (r) =>
    r.fulfill({ json: { modes: [mode('a', '唱歌', 'microphone'), mode('b', '休息', 'moon'), mode('c', '睡前', 'moon')], active: 'a' } }),
  )
  await page.route('**/api/admin/profiles', (r) => r.fulfill({ json: [profile('唱歌台', true), profile('遊戲台', false)] }))
  const event = (type: string, source: string, payload: unknown) => [{ id: type, type, version: 1, seq: 1, occurredAt: '', source, payload }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: {
          'chat.message': [], 'presentation.queue': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
          'obs.status': event('obs.status', 'obs', { state: 'reconnecting' }),
          'obs.state': [],
          'stream.status': event('stream.status', 'twitch', { state: 'live', startedAt: new Date(Date.now() - 3600_000).toISOString(), viewers: 42 }),
          'twitch.status': [twitchStatus(ME)],
        },
      }),
    ),
  )
  await page.goto(path)
  await expect(page.getByRole('banner').locator('.live-pill')).toBeVisible()
  await expect(page.getByRole('banner').locator('.profile')).toBeVisible()
  await expect(page.getByRole('banner').locator('.modes')).toBeVisible()
}

/** How many lines the bar's parts take. */
const lines = (page: Page) =>
  page.locator('.bar-top').evaluate((top) => {
    const mids = [...top.querySelectorAll<HTMLElement>(':scope > .brand, :scope > .crumb, .bar-status > *, .bar-tools > *')]
      .filter((e) => e.offsetParent)
      .map((e) => e.getBoundingClientRect())
      .map((r) => r.top + r.height / 2)
      .sort((a, b) => a - b)
    return mids.filter((m, i) => !i || m - mids[i - 1] > 12).length
  })

for (const [width, most] of [
  [1920, 1],
  [1280, 1],
  [1024, 2],
  [768, 2],
  [620, 2],
] as const)
  for (const path of ['/admin/', '/admin/overlay-look'])
    test(`at ${width}px the bar on ${path} takes at most ${most} line(s), the mode in use and the stop in view`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 })
      await open(page, path)
      await expect.poll(() => lines(page)).toBeLessThanOrEqual(most)
      const bar = page.getByRole('banner')
      await expect(bar.locator('.modes').getByRole('button', { name: '唱歌', exact: true })).toBeInViewport({ ratio: 1 })
      await expect(bar.getByRole('button', { name: zh.queue.stop })).toBeInViewport({ ratio: 1 })
      expect(await page.locator('.bar-top').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
      // The parts of the path neither run into each other nor into the tools.
      const parts = await page.locator('.crumb button.seg, .bar-tools').evaluateAll((els) =>
        els.filter((e) => (e as HTMLElement).offsetParent).map((e) => e.getBoundingClientRect()).map((r) => [r.left, r.right]),
      )
      expect(parts.slice(1).filter(([left], i) => left! < parts[i]![1]! - 1)).toEqual([])
    })

test('in a narrow window the parts of the path never lie over each other, with a count beside the group', async ({ page }) => {
  await open(page, '/admin/song-rules')
  // More than fits in two digits, waiting in another group.
  await page.route('**/api/admin/redemptions*', (r) => r.fulfill({ json: { total: 120, failed_writes: 0, items: [] } }))
  await page.reload()
  const path = page.locator('nav.crumb')
  for (const width of [600, 620, 640, 641, 660, 680, 700, 728, 760, 832]) {
    await page.setViewportSize({ width, height: 800 })
    const over = () =>
      path.evaluate((nav) => {
        const parts = [...nav.querySelectorAll('ol > li > .slash, ol > li > .seg > :not(.sr-only), ol > li > .stack > button > *')]
          .map((e) => e.getBoundingClientRect())
          .filter((r) => r.width > 1)
        const right = nav.getBoundingClientRect().right
        return parts.filter((r, i) => r.right > (parts[i + 1]?.left ?? right) + 0.5).length
      })
    await expect.poll(over, `${width}px`).toBe(0)
    await expect(path.locator('.pending-count')).toBeVisible()
    // The page's name stays readable, and the group keeps its name for screen readers.
    await expect.poll(() => path.locator('.stack > button .label').first().evaluate((e) => e.clientWidth), `${width}px`).toBeGreaterThan(30)
    await expect(path.locator('ol > li').first().getByRole('button')).toHaveAccessibleName(new RegExp(`^${zh.nav.groups.song}\\s`))
  }
})

test('modes shown as icons only never repeat one: the two moons wait behind 更多', async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 800 })
  await open(page)
  const modes = page.getByRole('banner').locator('.modes')
  await expect(modes.locator('button[aria-pressed]')).toHaveCount(1)
  await modes.getByRole('button', { name: zh.nav.more }).click()
  await expect(page.locator('#modes-more').getByRole('menuitem')).toHaveCount(2)
})

test('the logo goes home', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, '/admin/commands')
  await page.getByRole('banner').locator('.logo').click()
  await expect(page).toHaveURL(/\/admin\/$/)
})

for (const chat of [true, false])
  test(`the bar's buttons stay put from a page to the chat log and back, the chat panel ${chat ? 'docked' : 'closed'}, and its height never jumps`, async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 800 })
    await open(page, '/admin/chat', chat)
    const places = () =>
      page.locator('.bar-top').evaluate((top) => [...top.querySelectorAll('.bar-tools > *')].map((e) => Math.round(e.getBoundingClientRect().left)))
    const before = await places()
    await page.evaluate(() => {
      const heights = new Set<number>()
      Object.assign(window, { barHeights: heights })
      const bar = document.querySelector<HTMLElement>('.app-bar')!
      const frame = () => (heights.add(bar.offsetHeight), requestAnimationFrame(frame))
      frame()
    })
    const tabs = page.locator('.page-tabs')
    await tabs.getByRole('link', { name: zh.pages.chatLog.name, exact: true }).click()
    await expect(page).toHaveURL(/chat-log$/)
    await expect(page.locator('#chat-dock, .chat-rail')).toHaveCount(0)
    await expect.poll(places).toEqual(before)
    await tabs.getByRole('link', { name: zh.pages.chatTemplates.name, exact: true }).click()
    await expect(page.locator('#chat-dock, .chat-rail')).toHaveCount(1)
    await expect.poll(places).toEqual(before)
    expect(await page.evaluate(() => (window as unknown as { barHeights: Set<number> }).barHeights.size)).toBe(1)
  })
