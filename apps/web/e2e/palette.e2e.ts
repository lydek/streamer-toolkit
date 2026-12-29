// The page search (Ctrl+K) and where the keyboard is after it, API mocked.
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

const search = (page: Page) => page.getByRole('dialog', { name: zh.nav.search })
const box = (page: Page) => search(page).getByRole('combobox')
const magnifier = (page: Page) => page.getByRole('banner').getByRole('button', { name: zh.nav.search })

async function goTo(page: Page, name: string) {
  await page.keyboard.press('Control+k')
  await expect(box(page)).toBeFocused()
  await box(page).fill(name)
  await page.keyboard.press('Enter')
  await expect(search(page)).toHaveCount(0)
}

test('Ctrl+K opens a page by part of its name; closed without one, the focus goes back', async ({ page }) => {
  await mockAdmin(page)
  await page.goto('/admin/commands')
  // A page takes the focus when it opens: the search opens after that.
  await expect(page.getByRole('heading', { level: 1, name: zh.pages.commands.name })).toBeVisible()
  await magnifier(page).click()
  await expect(box(page)).toBeFocused()
  // One Esc, though the field holds text.
  await box(page).fill('x')
  await page.keyboard.press('Escape')
  await expect(search(page)).toHaveCount(0)
  await expect(magnifier(page)).toBeFocused()

  // What opened it is still there on the new page: the focus stays.
  await magnifier(page).click()
  await box(page).fill(zh.pages.viewers.name.slice(0, 3))
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/viewers$/)
  await expect(page.getByRole('heading', { level: 1, name: zh.pages.viewers.name })).toBeVisible()
  await expect(magnifier(page)).toBeFocused()
})

test('typing goes back to the first match, in sight, however far down the list was', async ({ page }) => {
  await mockAdmin(page)
  await page.goto('/admin/')
  await magnifier(page).click()
  await page.keyboard.press('ArrowUp')
  const picked = search(page).getByRole('option', { selected: true })
  await expect.poll(() => search(page).getByRole('listbox').evaluate((l) => l.scrollTop)).toBeGreaterThan(0)
  await expect(picked).toBeInViewport()
  // A word most pages have in where they sit.
  await box(page).fill(zh.nav.groups.interact)
  await expect(search(page).getByRole('option').first()).toHaveAttribute('aria-selected', 'true')
  await expect(picked).toBeInViewport()
  expect(await search(page).getByRole('listbox').evaluate((l) => l.scrollTop)).toBe(0)
})

test('opened from inside a page, the focus lands on the new page; on home, in the bar', async ({ page }) => {
  await mockAdmin(page)
  await page.goto('/admin/checkin-rules')
  await page.locator('main button, main input').last().focus()
  await goTo(page, zh.pages.viewers.name)
  await expect(page).toHaveURL(/viewers$/)
  await expect(page.locator('main').locator(':focus')).toHaveCount(1)

  await goTo(page, zh.nav.groups.home)
  await expect(page).toHaveURL(/\/admin\/$/)
  await expect(magnifier(page)).toBeFocused()

  // A phone has no magnifier: the name takes it, also where the logo alone stands for it.
  for (const width of [390, 320]) {
    await page.setViewportSize({ width, height: 800 })
    await page.goto('/admin/checkin-rules')
    await page.locator('main button, main input').last().focus()
    await goTo(page, zh.nav.groups.home)
    const name = page.getByRole('banner').locator('.brand-name')
    await expect(name).toBeFocused()
    expect((await name.boundingBox())!.width).toBeGreaterThan(20)
  }
})

test('it stays shut over an open dialog and while a hotkey is recorded', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/hotkeys', (r) => r.fulfill({ json: { enabled: true, bindings: [], unlock: { combo: 'Ctrl+Alt+U', taken: false } } }))
  await page.goto('/admin/settings/hotkeys')
  await page.getByRole('main').getByRole('button', { name: zh.hotkeys.add }).click()
  await page.locator('#hk-capture').focus()
  await page.keyboard.press('Control+k')
  await expect(page.getByRole('dialog')).toHaveCount(1)
  await expect(search(page)).toHaveCount(0)
})
