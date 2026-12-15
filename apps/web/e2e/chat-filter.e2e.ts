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
  for (const width of [1280, 760]) {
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

test('at the default window size the jump to the record shows under the title and works', async ({ page }) => {
  // The admin window's own size; FullPage drops its status line at this height.
  await page.setViewportSize({ width: 1100, height: 720 })
  await mockAdmin(page)
  await page.route('**/api/admin/chat-filter', (r) => r.fulfill({ json: settings }))
  const at = '2026-12-13T10:00:00Z'
  const items = [{ id: '1', at, user_name: 'Viewer', message: 'abc.com', rule: 'links', action: 'ban', timeout_seconds: null, failed: false, undone: false }]
  await page.route('**/api/admin/chat-filter/actions?*', (r) => r.fulfill({ json: { items, today: 1 } }))
  await page.goto('/admin/chat-filter')
  const jump = page.getByRole('button', { name: zh.chatFilter.handledToday.replace('{n}', '1') })
  await expect(jump).toBeInViewport()
  await jump.click()
  await expect(page.getByRole('heading', { name: zh.chatFilter.recent })).toBeFocused()
  await expect(page.locator('tbody tr').first()).toBeInViewport()
})
