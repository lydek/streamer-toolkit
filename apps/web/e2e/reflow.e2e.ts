// Every admin page reflows to the content width without scrolling sideways (WCAG 1.4.10), API mocked.
import { expect, test } from '@playwright/test'
import { emit, invokes, mockAdmin, openAdmin, scrollsSideways, zh } from './fixtures'

const ROUTES = ['/', '/chat-log', '/chat', '/alerts', '/checkin', '/redemptions', '/sounds', '/settings', '/music', '/counters', '/scenes']
const SIZES = [
  [1600, 900],
  [1280, 800],
  [1024, 768],
  [820, 1180],
  [390, 844],
  [360, 700],
] as const

for (const path of ROUTES) {
  test(`${path} never scrolls sideways from 1600px down to 360px`, async ({ page }) => {
    await mockAdmin(page)
    await page.goto(`/admin${path}`)
    await page.locator('main h1').first().waitFor({ state: 'attached' })
    for (const [width, height] of SIZES) {
      await page.setViewportSize({ width, height })
      await expect.poll(() => scrollsSideways(page), `${path} at ${width}px`).toBe(false)
    }
  })
}

test('a queued clip with long names stays inside a 360px page', async ({ page }) => {
  await mockAdmin(page)
  const clip = { id: 'Clip', title: 'A'.repeat(90), broadcasterName: 'B'.repeat(25), durationMs: 30_000, labels: ['Gambling'] }
  await page.route('**/api/admin/clips', (r) =>
    r.fulfill({ json: { queue: [{ entry: 'e1', ...clip }], state: 'stopped', sessionId: 's1', current: clip, elapsedMs: null, media: 'embed' } }),
  )
  await page.route('**/api/admin/clips/settings', (r) => r.fulfill({ json: { bufferSecs: 2, skipLabeled: false, videoMode: false } }))
  const shoutout = { id: 's1', at: '2026-11-30T13:37:00.000Z', channelLogin: 'b', channelName: clip.broadcasterName }
  await page.route('**/api/admin/shoutouts', (r) =>
    r.fulfill({ json: [{ ...shoutout, clip: { id: 'Clip', title: clip.title, durationMs: 30_000 }, shoutoutError: 'shoutout.cooldown', raid: true }] }),
  )
  await page.route('**/api/admin/shoutouts/settings', (r) => r.fulfill({ json: { maxClipSecs: 60, clipDays: 90, autoOnRaid: true } }))
  await page.setViewportSize({ width: 360, height: 700 })
  await page.goto('/admin/shoutouts')
  const remove = page.getByRole('button', { name: zh.shoutouts.removeOf.replace('{clip}', clip.title) })
  await expect(remove).toBeVisible()
  await expect.poll(() => scrollsSideways(page)).toBe(false)
  // The table card clips overflow, so a row too wide would not scroll the page: its last button must still be on screen.
  const box = (await remove.boundingBox())!
  expect(box.x + box.width).toBeLessThanOrEqual(360)
})

test('a narrow redemption page folds its filters behind a toggle, and long names wrap', async ({ page }) => {
  await mockAdmin(page)
  const long = 'Averyveryverylongviewername_without_any_break_at_all'
  await page.route('**/api/admin/redemptions*', (r) =>
    r.fulfill({
      json: {
        total: 1,
        failed_writes: 0,
        items: [
          {
            id: 'r1',
            user_login: long.toLowerCase(),
            user_name: long,
            reward_title: 'A reward title that is long enough to wrap over two lines on a phone',
            reward_cost: 100000,
            user_input: 'x'.repeat(120),
            status: 'unfulfilled',
            redeemed_at: '2026-11-16T10:00:00.000Z',
            updated_at: '2026-11-16T10:00:00.000Z',
          },
        ],
      },
    }),
  )
  await page.goto('/admin/redemptions')
  const toggle = page.getByRole('button', { name: zh.redemption.filtersToggle })
  const form = page.getByRole('form', { name: zh.redemption.filters })
  await expect(toggle).toBeHidden()
  await expect(form).toBeVisible()

  await page.setViewportSize({ width: 360, height: 700 })
  await expect(page.getByText(long)).toBeVisible()
  expect(await scrollsSideways(page)).toBe(false)
  await expect(form).toBeHidden()
  await expect(toggle).toHaveAttribute('aria-expanded', 'false')
  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-expanded', 'true')
  await expect(form).toBeVisible()
  expect(await scrollsSideways(page)).toBe(false)
})

test('below 600px a dialog is a full-width sheet at the bottom', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 700 })
  await openAdmin(page)
  const hint = page.getByRole('dialog', { name: zh.closeHint.message })
  // The listener is registered after mount; the event only reaches the page once it is.
  await expect.poll(async () => (await invokes(page, 'plugin:event|listen')).length).toBeGreaterThan(0)
  await emit(page, 'close-hint', true)
  await expect(hint).toBeVisible()
  // Measured once the slide-up has finished.
  await expect.poll(async () => { const b = (await hint.boundingBox())!; return [Math.round(b.width), Math.round(b.y + b.height)] }).toEqual([360, 700])
  const ok = hint.getByRole('button', { name: zh.closeHint.ok })
  expect((await ok.boundingBox())!.height).toBeGreaterThanOrEqual(44)
})
