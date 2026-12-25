// 頻道點數 › 獎勵 page layout, with the admin API mocked (the rewards themselves are tested in the Host).
import { type Page, expect, test } from '@playwright/test'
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

for (const theme of ['quiet', 'daylight']) {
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

const manyRewards = Array.from({ length: 40 }, (_, i) => ({
  id: `r${i}`, title: `獎勵 ${i}`, prompt: '', cost: 100 + i, background_color: '#9146FF', is_enabled: true, is_paused: false,
  is_user_input_required: false, skip_queue: false, cooldown_seconds: null, max_per_stream: null, max_per_user_per_stream: null, manageable: true,
}))

/** All 40 rows on one page, for a table longer than the window. */
async function showAll(page: Page) {
  await page.locator('[data-page-size]').first().click()
  await page.getByRole('option').last().click()
  await expect(page.locator('tbody tr[data-reward]')).toHaveCount(40)
}

test('a long table scrolls with the page, its search row and column names pinned under the page title, the action corner on top', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: manyRewards }))
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/admin/rewards')
  const wrap = page.locator('.tbl-wrap').first()
  await showAll(page)
  await expect(wrap.locator('thead th')).toHaveCount(7)
  await expect(wrap).toHaveCSS('overflow-x', 'clip')
  await page.evaluate(() => scrollTo(0, 900))
  const at = await wrap.evaluate((el) => {
    const ths = [...el.querySelectorAll('thead th')]
    // The pinned heading row with the search and the pages, itself under the page title.
    const bar = document.querySelector('.tbl-top.bar-pin')!.getBoundingClientRect()
    const under = bar.bottom
    const corner = ths.at(-1)!.getBoundingClientRect()
    return {
      scrolled: el.scrollTop,
      barAt: Math.abs(bar.top - document.querySelector('.page-top')!.getBoundingClientRect().bottom),
      inner: el.scrollHeight - el.clientHeight,
      page: document.scrollingElement!.scrollTop,
      tops: ths.map((th) => Math.round(th.getBoundingClientRect().top - under)),
      bg: ths.map((th) => getComputedStyle(th).backgroundColor !== 'rgba(0, 0, 0, 0)'),
      // What the browser draws at the corner's centre: the header itself, not a row's pinned action cell.
      top: document.elementFromPoint(corner.left + corner.width / 2, corner.top + corner.height / 2)?.closest('th, td')?.tagName,
    }
  })
  expect(at.scrolled).toBe(0)
  expect(at.inner).toBeLessThanOrEqual(1)
  expect(at.page).toBeGreaterThan(0)
  expect(at.barAt).toBeLessThanOrEqual(1)
  expect(at.tops.every((t) => Math.abs(t) <= 1)).toBe(true)
  expect(at.bg.every(Boolean)).toBe(true)
  expect(at.top).toBe('TH')
})

test('a table wider than its card scrolls sideways with its actions pinned, and pins its names again once it fits', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: manyRewards }))
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/admin/rewards')
  await showAll(page)
  const wrap = page.locator('.tbl-wrap').first()
  const table = wrap.locator(':scope > .table')
  await expect(wrap).toHaveCSS('overflow-x', 'clip')
  await table.evaluate((el) => (el.style.minWidth = '2400px'))
  await expect(wrap).toHaveCSS('overflow-x', 'auto')
  const at = await wrap.evaluate((el) => {
    el.scrollLeft = 400
    const cell = el.querySelector('tbody td:last-child')!
    return { left: el.scrollLeft, actions: el.getBoundingClientRect().right - cell.getBoundingClientRect().right }
  })
  expect(at.left).toBe(400)
  expect(Math.abs(at.actions)).toBeLessThanOrEqual(1)
  await table.evaluate((el) => (el.style.minWidth = ''))
  await expect(wrap).toHaveCSS('overflow-x', 'clip')
})

test('on a phone a long table is not a scroll box: its names are gone and the page scrolls', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: manyRewards }))
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/rewards')
  await showAll(page)
  expect(await page.locator('.tbl-wrap').first().evaluate((el) => getComputedStyle(el).maxHeight)).toBe('none')
})

test('the 設定檔 comparison is not given the scroll box: its names are not pinned, so it must not scroll inside the card', async ({ page }) => {
  await mockAdmin(page)
  const profile = (name: string, active: boolean) => ({ name, active, disabled_modules: [], hotkeys: [], bgm_scene_rules: [] })
  await page.route('**/api/admin/profiles', (r) => r.fulfill({ json: [profile('一般', true), profile('遊戲', false)] }))
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/admin/settings/profiles')
  const wrap = page.locator('.tbl-wrap', { has: page.locator('.pf-table') })
  await expect(wrap).toBeVisible()
  expect(await wrap.evaluate((el) => getComputedStyle(el).maxHeight)).toBe('none')
})

const mixedRewards = [manyRewards[0], { ...manyRewards[1], manageable: false }, { ...manyRewards[2], is_enabled: false }]

test('the 啟用 and 暫停 columns are one width with their names and switches centred; the pencil stays right', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: mixedRewards }))
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/admin/rewards')
  await expect(page.locator('tbody tr[data-reward]')).toHaveCount(3)
  const m = await page.evaluate(() => {
    const box = (el: Element) => el.getBoundingClientRect()
    const mid = (el: Element) => box(el).left + box(el).width / 2
    const ths = [...document.querySelectorAll('thead th')]
    const [on, paused, actions] = ths.slice(4)
    const rows = [...document.querySelectorAll('tbody tr[data-reward]')]
    const switchOf = (tr: Element, i: number) => tr.querySelectorAll('td')[i].querySelector('.p-toggleswitch')!
    const readOnly = rows[1].querySelector('td[colspan="2"]')!
    const note = document.createRange()
    note.selectNodeContents(readOnly)
    const pencil = rows[0].querySelector('td:last-child button')!
    return {
      widths: [box(on).width, box(paused).width],
      onOffset: mid(switchOf(rows[0], 3)) - mid(on),
      pausedOffset: mid(switchOf(rows[2], 4)) - mid(paused),
      headings: [on, paused].map((th) => {
        const r = document.createRange()
        r.selectNodeContents(th)
        return (r.getBoundingClientRect().left + r.getBoundingClientRect().right) / 2 - mid(th)
      }),
      note: (note.getBoundingClientRect().left + note.getBoundingClientRect().right) / 2 - mid(readOnly),
      pencilGap: box(actions).right - parseFloat(getComputedStyle(actions).paddingRight) - box(pencil).right,
    }
  })
  expect(Math.abs(m.widths[0] - m.widths[1])).toBeLessThan(1)
  for (const off of [m.onOffset, m.pausedOffset, ...m.headings, m.note]) expect(Math.abs(off)).toBeLessThan(1.5)
  expect(Math.abs(m.pencilGap)).toBeLessThan(1.5)
})

for (const width of [640, 320]) {
  test(`the rewards table has no sideways scrollbar at ${width}px`, async ({ page }) => {
    await mockAdmin(page)
    await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: mixedRewards }))
    await page.setViewportSize({ width, height: 800 })
    await page.goto('/admin/rewards')
    await expect(page.locator('tbody tr[data-reward]')).toHaveCount(3)
    const wrap = page.locator('.tbl-wrap').first()
    expect(await wrap.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0)
    expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0)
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
