// A full page's title block (FullPage.vue): its width, its tabs and where its buttons go, API mocked. That no page scrolls
// sideways or wraps its buttons is in layout.e2e.ts; what stays under the app bar while the page scrolls is in
// long-lists.e2e.ts and rewards.e2e.ts.
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, pathPart, zh } from './fixtures'

const modules = ['viewers', 'roles', 'chat', 'music', 'overlays', 'scenes'].map((id) => ({ id, enabled: true, closed: false }))
const box = async (page: Page, selector: string) => (await page.locator(selector).first().boundingBox())!

async function open(page: Page, path: string, [width, height]: [number, number], chat = false) {
  await page.setViewportSize({ width, height })
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: chat, width: 340, side: 'right' } }))
  await page.goto(`/admin${path}`)
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible()
}

test('a wide window keeps the page at 72rem on the left, chat open or closed; the scene editor takes all of it', async ({ page }) => {
  const size: [number, number] = [1920, 1080]
  await open(page, '/viewers', size)
  const closed = await box(page, 'main')
  expect(closed.width).toBe(72 * 16)
  expect(closed.x).toBe(0)
  await page.locator('.chat-rail').click()
  await expect(page.locator('#chat-dock')).toBeVisible()
  const docked = await box(page, 'main')
  expect([docked.x, docked.width]).toEqual([closed.x, closed.width])

  await page.goto('/admin/scenes')
  await expect(page.locator('main.scenes-page')).toBeVisible()
  expect((await box(page, 'main')).width).toBeGreaterThan(1800)
})

test('the page tabs keep their place from page to page, with and without buttons or a line under the title', async ({ page }) => {
  for (const size of [[1280, 800], [768, 1024]] as [number, number][]) {
    const places = new Set<number>()
    for (const path of ['/viewers', '/roles']) {
      await open(page, path, size)
      await expect(page.locator('.page-tabs')).toBeVisible()
      places.add(Math.round((await box(page, '.page-tabs')).y))
    }
    expect([...places], `${size[0]}px`).toHaveLength(1)
  }
})

test('narrow: the buttons go under the page tabs, and the one with the focus keeps it both ways', async ({ page }) => {
  await open(page, '/viewers', [1280, 800])
  const sync = page.locator('.page-top').getByRole('button', { name: zh.viewers.sync })
  const place = async () => Math.sign((await sync.boundingBox())!.y - (await box(page, '.page-tabs')).y)
  await sync.focus()
  expect(await place()).toBe(-1)
  await page.setViewportSize({ width: 700, height: 800 })
  await expect.poll(place).toBe(1)
  await expect(sync).toBeFocused()
  await page.setViewportSize({ width: 1280, height: 800 })
  await expect.poll(place).toBe(-1)
  await expect(sync).toBeFocused()
})

test('on a phone the first button stays and the rest wait behind ⋯, which gets the focus back', async ({ page }) => {
  await open(page, '/viewers', [390, 844])
  const top = page.locator('.page-top')
  const [history, sync, more] = [zh.viewers.history, zh.viewers.sync, zh.nav.moreActions].map((name) => top.getByRole('button', { name, exact: true }))
  await expect(history).toBeFocused()
  await expect(sync).toBeHidden()
  await more.click()
  await expect(more).toHaveAttribute('aria-expanded', 'true')
  await expect(sync).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(sync).toBeHidden()
  await expect(more).toBeFocused()

  await page.keyboard.press('Enter')
  // ⋯ comes after them in the tab order, so the focus goes to the first one it shows.
  await expect(sync).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(more).toHaveAttribute('aria-expanded', 'false')
  await expect(more).toBeFocused()
})

test('a window that becomes a phone’s, and back, never loses the focus', async ({ page }) => {
  await open(page, '/viewers', [700, 800])
  const top = page.locator('.page-top')
  const [history, sync, more] = [zh.viewers.history, zh.viewers.sync, zh.nav.moreActions].map((name) => top.getByRole('button', { name, exact: true }))
  await sync.focus()
  await page.setViewportSize({ width: 390, height: 800 })
  await expect(more).toBeFocused()
  await page.setViewportSize({ width: 700, height: 800 })
  await expect(history).toBeFocused()

  // The path and the magnifier give way to the tabs at the bottom.
  const magnifier = page.getByRole('banner').getByRole('button', { name: zh.nav.search })
  for (const from of [magnifier, pathPart(page, 1)]) {
    await from.focus()
    await page.setViewportSize({ width: 390, height: 800 })
    await expect(page.locator('.tabs > .more')).toBeFocused()
    await page.setViewportSize({ width: 700, height: 800 })
    await expect(pathPart(page, 0)).toBeFocused()
  }
})

test('page tabs that do not fit: a drag moves the row and opens nothing, the wheel goes on to the page at the end', async ({ page }) => {
  await open(page, '/chat', [390, 480])
  const tabs = page.locator('.page-tabs')
  const left = () => tabs.evaluate((el) => el.scrollLeft)
  const end = await tabs.evaluate((el) => el.scrollWidth - el.clientWidth)
  expect(end).toBeGreaterThan(20)
  await tabs.evaluate((el) => (el.scrollLeft = 0))
  await expect(tabs).toHaveClass(/at-start/)
  const row = await box(page, '.page-tabs')
  const y = row.y + row.height / 2
  await page.mouse.move(row.x + 250, y)
  await page.mouse.down()
  await page.mouse.move(row.x + 150, y, { steps: 5 })
  await page.mouse.up()
  await expect.poll(left).toBeGreaterThan(20)
  await expect(page).toHaveURL(/\/chat$/)
  await expect(tabs).not.toHaveClass(/at-start/)

  await page.mouse.wheel(0, 400)
  await expect.poll(left).toBeGreaterThanOrEqual(end - 1)
  await expect(tabs).toHaveClass(/at-end/)
  expect(await page.evaluate(() => scrollY)).toBe(0)
  await page.mouse.wheel(0, 100)
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(0)

  // A plain click still opens a page.
  await page.evaluate(() => scrollTo(0, 0))
  await tabs.getByRole('link').last().click()
  await expect(page).not.toHaveURL(/\/chat$/)
})

test('a short page on a phone has nothing to scroll', async ({ page }) => {
  for (const path of ['/roles', '/leaderboard']) {
    await open(page, path, [390, 844])
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollHeight - innerHeight), path).toBeLessThanOrEqual(0)
  }
})
