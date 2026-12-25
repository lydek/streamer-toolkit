// What the shell does when its own lists get long: modes behind "More", and failures piling up as toasts
// (API and `/ws/admin` mocked).
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, pushAdmin, zh } from './fixtures'

async function withModes(page: Page, n: number) {
  await mockAdmin(page)
  const modes = Array.from({ length: n }, (_, i) => ({
    id: `m${i}`,
    name: `mode ${i}`,
    // The first has an icon of its own: where only icons show, those that share one all wait behind "More".
    icon: i ? 'star' : 'moon',
    scene: 'Main',
    sources: [],
    audio: [],
    music: null,
    chat: null,
    rest: null,
    warnings: null,
  }))
  await page.route('**/api/admin/modes', (r) => r.fulfill({ json: { modes, active: null } }))
  await page.goto('/admin/settings/general')
  // The page is a lazy chunk and takes the focus when it mounts, which must not come after the menu's.
  await expect(page.locator('main h1')).toBeAttached()
  // The buttons need OBS to name a scene.
  await pushAdmin(page, {
    id: 'obs-1',
    type: 'obs.state',
    version: 1,
    seq: 1,
    occurredAt: '2026-12-17T10:00:00.000Z',
    source: 'obs',
    payload: { scene: 'Main', scenes: [], inputs: [], streaming: false, recording: false },
  })
  // The bar measures its buttons again for the new state; a click during that could land on a button being replaced.
  await expect(page.locator('.modes button[aria-pressed]').first()).toBeEnabled()
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))))
}

for (const [width, height] of [
  [1280, 500],
  [375, 768],
]) {
  test(`thirty modes all fit behind "More" at ${width}x${height}, and Esc gives the focus back`, async ({ page }) => {
    await page.setViewportSize({ width, height })
    await withModes(page, 30)
    const more = page.locator('[aria-controls="modes-more"]')
    await more.click()
    const menu = page.locator('#modes-more')
    await expect(menu.getByRole('searchbox', { name: zh.nav.searchModes })).toBeFocused()
    // Measured once it has finished growing in.
    await expect.poll(() => menu.evaluate((el) => el.getAnimations().length)).toBe(0)
    const box = (await menu.boundingBox())!
    expect(box.y).toBeGreaterThanOrEqual(0)
    expect(box.y + box.height).toBeLessThanOrEqual(height)
    // The last one is reached by scrolling inside the menu.
    const last = menu.getByRole('menuitem').last()
    await last.evaluate((el) => (el.parentElement!.scrollTop = el.parentElement!.scrollHeight))
    const item = (await last.boundingBox())!
    expect(item.y + item.height).toBeLessThanOrEqual(box.y + box.height + 1)

    await menu.getByRole('searchbox').fill('mode 29')
    await expect(menu.getByRole('menuitem')).toHaveCount(1)
    await page.keyboard.press('Escape')
    await expect(menu).toHaveCount(0)
    await expect(more).toBeFocused()

    // A later measurement draws "More" anew: the focus stays on it.
    await pushAdmin(page, {
      id: 'obs-2',
      type: 'obs.status',
      version: 1,
      seq: 2,
      occurredAt: '2026-12-17T10:00:01.000Z',
      source: 'obs',
      payload: { state: 'reconnecting', reason: null },
    })
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))))
    await expect(more).toBeFocused()
  })
}

test('Save is in reach in a mode dialog taller than the window', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 500 })
  await mockAdmin(page)
  const mode = {
    id: 'm0',
    name: 'long',
    icon: 'star',
    scene: 'Main',
    sources: [],
    audio: Array.from({ length: 30 }, (_, i) => ({ input: `input ${i}`, volume_db: null })),
    music: null,
    chat: null,
  }
  await page.route('**/api/admin/modes', (r) => r.fulfill({ json: { modes: [mode], active: null } }))
  await page.goto('/admin/modes')
  await page.getByRole('button', { name: zh.modes.editOf.replace('{name}', 'long') }).click()
  const dialog = page.locator('dialog.mode-dialog')
  expect(await dialog.evaluate((el) => el.scrollHeight - el.clientHeight)).toBeGreaterThan(200)
  const save = dialog.getByRole('button', { name: zh.modes.save })
  await expect(save).toBeInViewport({ ratio: 1 })
  await dialog.evaluate((el) => (el.scrollTop = el.scrollHeight))
  await expect(save).toBeInViewport({ ratio: 1 })
})

test('the search box of a long list inside a settings card does not widen a phone', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 768 })
  await mockAdmin(page, { modules: [{ id: 'checkin', enabled: true, closed: false }] })
  const dead = Array.from({ length: 20 }, (_, i) => ({
    event_id: `d${i}`,
    reward_title: `reward ${i}`,
    user_name: `viewer ${i}`,
    occurred_at: '2026-12-17T10:00:00Z',
    failed_at: '2026-12-17T10:05:00Z',
    error: 'e2e',
    attempts: 5,
  }))
  await page.route('**/api/admin/checkin/outbox', (r) => r.fulfill({ json: { pending: 0, oldest_pending_at: null, dead_letters: dead } }))
  await page.goto('/admin/settings/features')
  const search = page.getByRole('searchbox', { name: zh.checkin.outbox.search })
  await search.waitFor({ state: 'attached' })
  // The list sits in the feature's folded settings.
  await search.evaluate((el) => {
    for (let at = el.parentElement; at; at = at.parentElement) if (at instanceof HTMLDetailsElement) at.open = true
  })
  if (!(await search.isVisible())) await page.locator('[aria-controls]').filter({ hasText: zh.modules.names.checkin }).first().click()
  await expect(search).toBeVisible()
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0)
})
