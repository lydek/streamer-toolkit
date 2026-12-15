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

for (const theme of ['lavender', 'daylight']) {
  test(`新增獎勵 opens a dialog with a thin border over a dimmed page (${theme})`, async ({ page }) => {
    await mockAdmin(page)
    await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [] }))
    await page.route('**/api/admin/theme', (r) => r.fulfill({ json: theme }))
    await page.goto('/admin/rewards')
    await page.getByRole('button', { name: zh.rewards.add }).click()
    const dialog = page.locator('dialog.sheet[open]')
    await expect(dialog).toBeVisible()
    const look = await dialog.evaluate((d) => {
      const s = getComputedStyle(d)
      return { border: s.borderTopWidth, color: s.borderTopColor, text: s.color, backdrop: getComputedStyle(d, '::backdrop').backgroundColor }
    })
    expect(look.border).toBe('1px')
    // Not the browser's frame in the text colour, and the page behind is dimmed.
    expect(look.color).not.toBe(look.text)
    expect(look.backdrop).toBe('rgba(0, 0, 0, 0.6)')
  })
}

for (const [width, height] of [
  [1280, 800],
  [360, 740],
] as const) {
  test(`the buttons of a dialog are spaced from the fields above and from each other (${width}px)`, async ({ page }) => {
    await mockAdmin(page)
    await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [] }))
    await page.setViewportSize({ width, height })
    await page.goto('/admin/rewards')
    await page.getByRole('button', { name: zh.rewards.add }).click()
    const actions = page.locator('dialog.sheet[open] .sheet-actions')
    await expect(actions).toBeVisible()
    const look = await actions.evaluate((el) => {
      const s = getComputedStyle(el)
      const kids = [...el.children].map((c) => c.getBoundingClientRect())
      const above = el.previousElementSibling!.getBoundingClientRect()
      return {
        display: s.display,
        gap: s.columnGap,
        marginTop: s.marginTop,
        // Side by side or wrapped below: the clear space between neighbours, never touching.
        touching: kids.slice(1).some((r, i) => Math.max(r.left - kids[i].right, r.top - kids[i].bottom) < 8),
        fromAbove: el.getBoundingClientRect().top - above.bottom,
      }
    })
    expect(look).toMatchObject({ display: 'flex', gap: '8px', marginTop: '16px', touching: false })
    // On a phone the row sticks to the sheet's bottom edge, over the scrolled fields.
    if (width >= 600) expect(look.fromAbove).toBeGreaterThanOrEqual(8)
  })
}

test('on a phone each reward is a card: its lines start at the card’s edge, and 接管 ends the card on the right', async ({ page }) => {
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
      // The card's own edge: the row header (swatch and name) starts there, as in the prototype.
      const edge = tr.querySelector('th')!.getBoundingClientRect().left
      const cells = [...tr.querySelectorAll('td')]
      const action = cells.pop()!
      const takeover = action.querySelector('button')!.getBoundingClientRect()
      // The cells that open a line: cost, 用在 and 要在 Twitch 後台改 on a card this narrow.
      const first = Math.min(...cells.map((td) => td.getBoundingClientRect().left))
      const opening = cells.filter((td) => td.getBoundingClientRect().left - first <= 1)
      const row = tr.getBoundingClientRect()
      return {
        aligned: opening.length === 3 && opening.every((td) => Math.abs(left(td) - edge) <= 1),
        last: cells.every((td) => td.getBoundingClientRect().bottom <= takeover.top + 1),
        right: Math.abs(row.right - parseFloat(getComputedStyle(tr).paddingRight) - takeover.right) <= 1,
      }
    }),
  )
  const card = { aligned: true, last: true, right: true }
  expect(lines).toEqual([card, card])
})
