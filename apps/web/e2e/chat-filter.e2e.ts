// 聊天過濾 layout in a real browser, API mocked.
import { expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

const rule = { enabled: false, action: 'delete', timeout_seconds: 600 }
const settings = {
  terms: rule,
  links: rule,
  repeats: { ...rule, action: 'timeout', timeout_seconds: 60, seconds: 30, times: 3 },
  emotes: { ...rule, count: 15 },
  caps: { ...rule, count: 10 },
  chars: { ...rule, action: 'timeout', timeout_seconds: 30, count: 12 },
  blocked_terms: [],
  allowed_urls: [],
  exempt: { vips: true, subscribers: true, groups: [] },
}

test('every rule row is as tall as the others, with or without number boxes', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/chat-filter', (r) => r.fulfill({ json: settings }))
  await page.goto('/admin/chat-filter')
  const rows = page.locator('.cf-row[data-rule]')
  await expect(rows).toHaveCount(6)
  for (const width of [1280, 1100, 760]) {
    await page.setViewportSize({ width, height: 900 })
    const heights = await rows.evaluateAll((els) => els.map((el) => el.getBoundingClientRect().height))
    expect(Math.max(...heights) - Math.min(...heights), `${width}px: ${heights.join(', ')}`).toBeLessThanOrEqual(1)
  }
})

test('on a phone each rule has its switch beside its name and the action under it; wider, it stays as it was', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/chat-filter', (r) => r.fulfill({ json: settings }))
  await page.goto('/admin/chat-filter')
  const rows = page.locator('.cf-row[data-rule]')
  await expect(rows).toHaveCount(6)
  // Per rule: where the name, the switch and the action picker sit.
  const boxes = () =>
    rows.evaluateAll((els) =>
      els.map((row) => {
        const box = (sel: string) => {
          const b = row.querySelector(sel)!.getBoundingClientRect()
          return { mid: b.top + b.height / 2, top: b.top, bottom: b.bottom, left: b.left, right: b.right }
        }
        return { name: box('.cf-name'), toggle: box('.p-toggleswitch'), action: box('.action') }
      }),
    )
  for (const width of [390, 360]) {
    await page.setViewportSize({ width, height: 844 })
    for (const r of await boxes()) {
      expect(Math.abs(r.toggle.mid - r.name.mid), `${width}px`).toBeLessThan(12)
      expect(r.action.top, `${width}px`).toBeGreaterThanOrEqual(r.toggle.bottom - 1)
      expect(Math.max(r.toggle.right, r.action.right), `${width}px`).toBeLessThanOrEqual(width)
    }
  }
  // Wide: the name on the left, the action and the switch on one line to its right.
  await page.setViewportSize({ width: 1280, height: 900 })
  for (const r of await boxes()) {
    expect(r.action.left).toBeGreaterThan(r.name.right)
    expect(Math.abs(r.toggle.mid - r.action.mid)).toBeLessThan(12)
  }
  await expect(page.getByRole('heading', { name: zh.chatFilter.rules })).toBeVisible()
})

test('at the default window size the way to the record shows under the title and works', async ({ page }) => {
  // The admin window's own size; FullPage drops its status line at this height.
  await page.setViewportSize({ width: 1100, height: 720 })
  await mockAdmin(page)
  await page.route('**/api/admin/chat-filter', (r) => r.fulfill({ json: settings }))
  const at = '2026-12-13T10:00:00Z'
  const items = [{ id: '1', at, user_name: 'Viewer', message: `abc.com ${'spam '.repeat(120)}`, rule: 'links', action: 'ban', timeout_seconds: null, failed: false, undone: false }]
  await page.route('**/api/admin/chat-filter/actions?*', (r) => r.fulfill({ json: { items, today: 1 } }))
  await page.goto('/admin/chat-filter')
  const link = page.getByRole('link', { name: zh.chatFilter.handledToday.replace('{n}', '1') })
  await expect(link).toBeInViewport()
  await link.click()
  await expect(page).toHaveURL(/\/chat-filter-log$/)
  await expect(page.locator('tbody tr').first()).toBeInViewport()
  // A long message keeps to two lines, and takes the focus to be read in full.
  const message = page.locator('td.msg .clamp')
  const height = () => message.evaluate((el) => el.getBoundingClientRect().height)
  const folded = await height()
  expect(folded).toBeLessThan(60)
  await message.focus()
  await expect.poll(height).toBeGreaterThan(folded)
})

test('the lists scroll inside a card as tall as the rules, and a word just added is scrolled into sight', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await mockAdmin(page)
  let now = { ...settings, blocked_terms: Array.from({ length: 60 }, (_, i) => `word${i}`) }
  await page.route('**/api/admin/chat-filter', async (r) => {
    if (r.request().method() === 'PUT') now = r.request().postDataJSON()
    await r.fulfill({ json: now })
  })
  await page.goto('/admin/chat-filter')
  const box = page.locator('.list-box[data-list="terms"]')
  await expect(box.locator('tr[data-item]')).toHaveCount(60)
  const heights = await page.evaluate(() => ['.split > :first-child', '.lists'].map((s) => document.querySelector(s)!.getBoundingClientRect().height))
  expect(Math.abs(heights[0]! - heights[1]!)).toBeLessThanOrEqual(1)
  await expect(box.locator('tr[data-item="word59"]')).not.toBeInViewport()

  await page.getByRole('textbox', { name: zh.chatFilter.addTerm }).fill('newest')
  await page.keyboard.press('Enter')
  await expect(box.locator('tr[data-item="newest"]')).toBeInViewport()
  // The allowed sites are the card's other tab.
  await page.getByRole('tab', { name: zh.chatFilter.urls }).click()
  await expect(page.getByRole('textbox', { name: zh.chatFilter.addUrl })).toBeVisible()
  await expect(box).toBeHidden()
})
