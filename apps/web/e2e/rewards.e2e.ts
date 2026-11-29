// 頻道點數 › 獎勵 page layout, with the admin API mocked (the rewards themselves are tested in the Host).
import { expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

/** Where an element's text starts on screen, padding left out. */
const textLeft = (el: Element) => {
  const range = document.createRange()
  range.selectNodeContents(el)
  return range.getBoundingClientRect().left
}

test('the rewards count under the heading lines up with it, not with the card edge', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [] }))
  await page.goto('/admin/rewards')
  const card = page.getByRole('region', { name: zh.rewards.heading })
  const sub = card.locator('.tbl-top .sub').first()
  await expect(sub).toBeVisible()
  for (const [width, height] of [
    [1440, 900],
    [800, 900],
    [390, 844],
  ] as const) {
    await page.setViewportSize({ width, height })
    const [head, count] = await Promise.all([card.getByRole('heading', { name: zh.rewards.heading }).evaluate(textLeft), sub.evaluate(textLeft)])
    expect(Math.abs(count - head), `${width}px`).toBeLessThan(1)
  }
})

test('on a phone each reward’s second line starts under its name, and 接管 stays on that line', async ({ page }) => {
  await mockAdmin(page)
  const reward = (id: string, title: string, cost: number) => ({
    id, title, prompt: '', cost, background_color: '#9146FF', is_enabled: true, is_paused: false, is_user_input_required: false,
    skip_queue: false, cooldown_seconds: null, max_per_stream: null, max_per_user_per_stream: null, manageable: false,
  })
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [reward('a', '每日打卡', 100), reward('b', '點歌一首', 500)] }))
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/rewards')
  const rows = page.locator('tbody tr[data-reward]')
  await expect(rows).toHaveCount(2)
  const lines = await rows.evaluateAll((trs) =>
    trs.map((tr) => {
      const left = (el: Element) => {
        const range = document.createRange()
        range.selectNodeContents(el)
        return range.getBoundingClientRect().left
      }
      const cost = tr.querySelector('td')!
      const takeover = tr.querySelector('td:last-child button')!.getBoundingClientRect()
      const c = cost.getBoundingClientRect()
      return { aligned: Math.abs(left(tr.querySelector('.name b')!) - left(cost)) <= 1, sameLine: takeover.top < c.bottom && c.top < takeover.bottom }
    }),
  )
  expect(lines).toEqual([{ aligned: true, sameLine: true }, { aligned: true, sameLine: true }])
})
