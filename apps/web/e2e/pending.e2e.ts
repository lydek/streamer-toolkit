// The nav's waiting counts, API mocked: song requests waiting for review and redemptions not yet fulfilled.
import { expect, test } from '@playwright/test'
import { mockAdmin, pathList, pathPart, zh } from './fixtures'

const modules = ['songs', 'redemption', 'counter'].map((id) => ({ id, enabled: true, closed: false }))
/** A tab's accessible name: its own name, then the screen-reader phrase for `n` waiting items. */
const named = (name: string, n: number) => new RegExp(`^${name}\\s*${zh.nav.pending.replace('{n}', String(n))}$`)

test('opened on another page, the path counts the songs waiting for review and every unfulfilled redemption of the toolkit’s rewards', async ({ page }) => {
  await mockAdmin(page, { modules })
  const songs = (ids: string[]) => ids.map((id) => ({ id, title: `Song ${id}`, artist: '', viewer: null }))
  // The queued one waits for its turn only, so it is not counted.
  await page.route('**/api/admin/song-requests', (r) =>
    r.fulfill({ json: { singing: null, queued: songs(['q1']), sung: [], reviews: songs(['r1', 'r2']), unsettled: [] } }),
  )
  await page.route('**/api/admin/redemptions*', (r) => {
    const query = new URL(r.request().url()).searchParams
    const total = query.get('status') === 'unfulfilled' && query.get('managed') === 'true' ? 12 : 99
    return r.fulfill({ json: { total, failed_writes: 0, items: [] } })
  })
  await page.goto('/admin/counters')
  // The first part counts the other groups together, and says so.
  const elsewhere = zh.nav.pendingElsewhere.replace('{n}', '2')
  await expect(pathPart(page, 0)).toHaveAccessibleName(new RegExp(`^${zh.nav.groups.interact}\\s*${elsewhere}$`))
  await expect(pathPart(page, 0).locator('.pending-count')).toHaveAttribute('title', elsewhere)
  await pathPart(page, 0).click()
  await expect(pathList(page).getByRole('link', { name: named(zh.nav.groups.song, 2) })).toBeVisible()
  await expect(pathList(page).getByRole('link', { name: named(zh.nav.groups.interact, 12) })).toBeVisible()
  await page.keyboard.press('Escape')
  // The categories of 互動 show the count on 頻道點數, the one holding the redemption records.
  await pathPart(page, 1).click()
  await expect(pathList(page).getByRole('link', { name: named(zh.nav.categories.points, 12) })).toBeVisible()
})

test('a feature that is off shows no count', async ({ page }) => {
  await mockAdmin(page, { modules: [{ id: 'songs', enabled: true, closed: false }] })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: { singing: null, queued: [], sung: [], reviews: [], unsettled: [] } }))
  await page.goto('/admin/')
  await pathPart(page, 0).click()
  await expect(pathList(page).getByRole('link', { name: zh.nav.groups.song, exact: true })).toBeVisible()
  await expect(page.getByRole('navigation', { name: zh.nav.label }).locator('.pending-count')).toHaveCount(0)
})

test('on a phone the count sits on the bottom tab’s icon, not under its name', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: { singing: null, queued: [], sung: [], reviews: [], unsettled: [] } }))
  await page.route('**/api/admin/redemptions*', (r) => r.fulfill({ json: { total: 2, failed_writes: 0, items: [] } }))
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/counters')
  const tab = page.getByRole('navigation', { name: zh.nav.label }).getByRole('link', { name: named(zh.nav.groups.interact, 2) })
  const [t, badge, icon] = await Promise.all([tab.boundingBox(), tab.locator('.pending-count').boundingBox(), tab.locator('i').first().boundingBox()])
  expect(badge!.y).toBeLessThan(icon!.y + icon!.height)
  expect(badge!.y + badge!.height).toBeLessThanOrEqual(t!.y + t!.height)
  expect(badge!.x).toBeGreaterThan(icon!.x)
})
