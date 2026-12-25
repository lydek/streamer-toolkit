// Text size in settings › general: picking previews, 套用 applies and saves (API mocked).
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, scrollsSideways, zh } from './fixtures'

/** Mocks the saved text size `saved`; returns the bodies of every save. */
async function mockTextSize(page: Page, saved: number | null = null) {
  const puts: unknown[] = []
  await page.route('**/api/admin/text-size', (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: saved })
    saved = r.request().postDataJSON()
    puts.push(saved)
    return r.fulfill({ status: 204 })
  })
  return puts
}
const rootSize = (page: Page) => page.evaluate(() => document.documentElement.style.fontSize)

test('picking a size only changes the preview; 套用 applies it to the window and saves it', async ({ page }) => {
  await mockAdmin(page)
  const puts = await mockTextSize(page)
  await page.goto('/admin/settings/general')
  const select = page.getByRole('combobox', { name: zh.settings.textSize })
  const apply = page.locator('.text-size').getByRole('button', { name: zh.settings.textSizeApply })
  const preview = page.locator('#text-size-preview')
  const before = await preview.evaluate((el) => getComputedStyle(el).fontSize)
  await expect(apply).toBeDisabled()

  await select.click()
  await expect(page.getByRole('option')).toHaveText(['90%', '100%', '110%', '120%', '130%', '140%', '150%'])
  await page.getByRole('option', { name: '150%' }).click()
  await expect.poll(() => preview.evaluate((el) => getComputedStyle(el).fontSize)).not.toBe(before)
  expect(await rootSize(page)).toBe('')
  expect(puts).toEqual([])

  await apply.click()
  await expect.poll(() => puts).toEqual([150])
  await expect.poll(() => rootSize(page)).toBe('150%')
  await expect(apply).toBeDisabled()
})

test('leaving the section without 套用 keeps the saved size', async ({ page }) => {
  await mockAdmin(page)
  const puts = await mockTextSize(page)
  await page.goto('/admin/settings/general')
  const select = page.getByRole('combobox', { name: zh.settings.textSize })
  await select.click()
  await page.getByRole('option', { name: '150%' }).click()
  await expect(select).toHaveText('150%')
  await page.getByRole('link', { name: zh.settings.features, exact: true }).click()
  await expect(select).toBeHidden()
  await page.getByRole('link', { name: zh.settings.general, exact: true }).click()
  await expect(select).toHaveText('100%')
  expect(await rootSize(page)).toBe('')
  expect(puts).toEqual([])
})

test('the saved size applies on start', async ({ page }) => {
  await mockAdmin(page)
  await mockTextSize(page, 130)
  await page.goto('/admin/')
  await expect.poll(() => rootSize(page)).toBe('130%')
})

test('at 150% no page scrolls sideways at 1280px', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page)
  await mockTextSize(page, 150)
  for (const path of ['/', '/chat', '/alerts', '/checkin', '/redemptions', '/sounds', '/music', '/settings/general', '/settings/features']) {
    await page.goto(`/admin${path}`)
    await expect.poll(() => rootSize(page)).toBe('150%')
    expect(await scrollsSideways(page), path).toBe(false)
  }
})

test('at 150% the docked chat keeps its header buttons in the window', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page)
  await mockTextSize(page, 150)
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340, side: 'right' } }))
  const buttons = page.locator('#chat-dock .head button')
  for (const path of ['/', '/commands', '/scenes']) {
    await page.goto(`/admin${path}`)
    await expect.poll(() => rootSize(page)).toBe('150%')
    await expect(buttons).toHaveCount(5)
    expect(await scrollsSideways(page), path).toBe(false)
    for (const button of await buttons.all()) await expect(button, path).toBeInViewport({ ratio: 1 })
  }
})

/** The height stuck to the window's top: the app bar, plus home's stage row while it is pinned. */
const pinnedTop = (page: Page) =>
  page.evaluate(() => {
    const bar = document.querySelector<HTMLElement>('.app-bar')!
    const top = document.querySelector<HTMLElement>('.page-top, header.top')!
    return bar.offsetHeight + (getComputedStyle(top).position === 'sticky' ? top.offsetHeight : 0)
  })

for (const [width, height, size] of [[1280, 800, 150], [800, 600, 100]]) {
  test(`at ${size}% in ${width}×${height} the pinned header takes at most 35% of the window`, async ({ page }) => {
    await page.setViewportSize({ width, height })
    await mockAdmin(page)
    await mockTextSize(page, size)
    await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340, side: 'right' } }))
    for (const path of ['/', '/commands', '/checkin', '/music']) {
      await page.goto(`/admin${path}`)
      await expect.poll(() => rootSize(page)).toBe(size === 100 ? '' : `${size}%`)
      await expect(page.locator('.page-top, header.top')).toBeVisible()
      await expect.poll(() => pinnedTop(page), path).toBeLessThanOrEqual(height * 0.35)
    }
  })
}

test('at 100% in 1280×800 home\'s stage row stays pinned under the app bar, a page\'s title does not', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page)
  await page.goto('/admin/commands')
  await expect(page.locator('.page-top')).toHaveCSS('position', 'static')
  await page.goto('/admin/')
  await expect(page.locator('header.top')).toHaveCSS('position', 'sticky')
})
