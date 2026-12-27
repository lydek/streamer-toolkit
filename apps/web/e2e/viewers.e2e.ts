// 觀眾清單 and 觀眾詳細 with the admin API mocked (the Host's side is tested in crates/host).
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

const viewer = (id: string, more: Record<string, unknown> = {}) => ({
  twitch_user_id: id,
  login: `login_${id}`,
  display_name: `名字 ${id}`,
  avatar_url: null,
  broadcaster: false,
  moderator: false,
  vip: false,
  subscriber: false,
  test: false,
  group_ids: [],
  checkins: 0,
  count: 0,
  last_seen_at: '2026-11-16T12:00:00.000Z',
  ...more,
})

const details = (more: Record<string, unknown> = {}) => ({
  ...viewer('1'),
  first_seen_at: '2025-03-02T12:00:00.000Z',
  groups: [],
  checkin: { viewer_id: 'c1', total: 47, available: 12, stamps: 7, card_slots: 10, business_day: '2026-11-15' },
  counters: [{ name: '猜中', count: 3 }],
  history: [],
  ...more,
})

/** Serves the list, remembering the `role` of each read, and the details of viewer 1. */
async function mockViewers(page: Page, items: unknown[], more: Record<string, unknown> = {}) {
  await mockAdmin(page)
  await page.route('**/api/admin/viewers/1', (r) => r.fulfill({ json: details(more) }))
  const roles: (string | null)[] = []
  await page.route('**/api/admin/viewers?*', (r) => {
    roles.push(new URL(r.request().url()).searchParams.get('role'))
    return r.fulfill({ json: { items, matching: items.length, total: items.length, groups: null, show_checkins: false } })
  })
  return roles
}

test('the role filter says 全部 at first, and 實況主 narrows the list', async ({ page }) => {
  const roles = await mockViewers(page, [viewer('1', { broadcaster: true }), viewer('2')])
  await page.goto('/admin/viewers')
  const filter = page.getByRole('combobox', { name: zh.viewers.role })
  await expect(filter).toContainText(zh.viewers.roles.all)
  await expect(page.locator('tbody tr').first().locator('.role')).toHaveText(zh.viewers.roles.broadcaster)

  await filter.click()
  await page.getByRole('option', { name: zh.viewers.roles.broadcaster }).click()
  await page.getByRole('button', { name: zh.viewers.searchButton, exact: true }).click()
  await expect.poll(() => roles.at(-1)).toBe('broadcaster')
  await expect(filter).toContainText(zh.viewers.roles.broadcaster)
})

for (const theme of ['quiet', 'daylight']) {
  test(`a custom role keeps its colour on a solid ring and dot, black, white, grey and magenta alike (${theme})`, async ({ page }) => {
    await mockAdmin(page)
    await page.route('**/api/admin/theme', (r) => r.fulfill({ json: theme }))
    const colors: Record<string, string> = { 黑: '#000000', 白: '#ffffff', 灰: '#808080', 洋紅: '#ff00ff' }
    await page.route('**/api/admin/viewers/groups', (r) =>
      r.fulfill({ json: Object.entries(colors).map(([name, color], i) => ({ id: `g${i}`, name, color, show_in_chat: true, members: 0 })) }),
    )
    await page.goto('/admin/roles')
    const chips = page.locator('tbody td .role')
    await expect(chips).toHaveCount(4)
    for (const [name, color] of Object.entries(colors)) {
      const chip = chips.filter({ hasText: name })
      const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16))
      const solid = `rgb(${r}, ${g}, ${b})`
      const look = await chip.evaluate((el) => ({
        ring: getComputedStyle(el).boxShadow,
        dot: getComputedStyle(el, '::before').backgroundColor,
        dotEdge: getComputedStyle(el, '::before').boxShadow,
        text: getComputedStyle(el).color,
        page: getComputedStyle(document.body).backgroundColor,
      }))
      // A 2px ring in the colour itself, never the see-through mix it was.
      expect(look.ring, name).toContain(`${solid} 0px 0px 0px 2px inset`)
      expect(look.dot, name).toBe(solid)
      // Beside it a line in the text colour at 30%, so a colour near the page's own still shows.
      for (const shadow of [look.ring, look.dotEdge]) expect(shadow, name).toMatch(/ \/ 0\.3\) 0px 0px 0px 1px/)
      expect(look.text, name).not.toBe(look.page)
    }
  })
}

for (const theme of ['quiet', 'warm-paper']) {
  test(`the viewer dialog's number tiles and its two forms are one step off the dialog's own colour (${theme})`, async ({ page }) => {
    await mockViewers(page, [viewer('1')])
    await page.route('**/api/admin/theme', (r) => r.fulfill({ json: theme }))
    await page.goto('/admin/viewers')
    await page.getByRole('button', { name: zh.viewers.detailsLabel.replace('{name}', '名字 1') }).click()
    const dialog = page.locator('dialog.viewer-dialog[open]')
    await expect(dialog).toBeVisible()
    const look = await dialog.evaluate((d) => {
      const bg = (el: Element) => getComputedStyle(el).backgroundColor
      // color-mix() comes back as `color(srgb …)`: a canvas turns any CSS colour into 0–255 channels.
      const paint = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!
      const channels = (c: string) => {
        paint.clearRect(0, 0, 1, 1)
        paint.fillStyle = c
        paint.fillRect(0, 0, 1, 1)
        return [...paint.getImageData(0, 0, 1, 1).data.slice(0, 3)]
      }
      const away = (a: string, b: string) => Math.max(...channels(a).map((v, i) => Math.abs(v - channels(b)[i])))
      const tiles = [d.querySelector('.stats div')!, ...d.querySelectorAll('form.adjust')].map(bg)
      return { dialog: bg(d), page: bg(document.body), tiles, step: tiles.map((t) => away(t, bg(d))), pageStep: tiles.map((t) => away(t, bg(document.body))) }
    })
    // All three the same colour, close to the dialog's and not the page's.
    expect(new Set(look.tiles).size).toBe(1)
    expect(look.step.length).toBe(3)
    for (const step of look.step) expect(step).toBeGreaterThan(4)
    for (const step of look.step) expect(step).toBeLessThan(40)
    expect(look.tiles[0]).not.toBe(look.page)
    // The two primary buttons are as tall as each other.
    const heights = await dialog.locator('form.adjust button[type=submit]').evaluateAll((bs) => bs.map((b) => b.getBoundingClientRect().height))
    expect(heights).toHaveLength(2)
    expect(heights[0]).toBe(heights[1])
  })
}

test('the role picker stays inside the dialog with 20 roles of 20 characters, scrolls, searches and works by keyboard', async ({ page }) => {
  // The Host allows at most 20 groups, each name 1 to 20 characters.
  const groups = Array.from({ length: 20 }, (_, i) => ({
    id: `g${i}`,
    name: (i % 2 ? 'WWWWWWWWWWWWWWWWWWWW' : '超長名字超長名字超長名字超長名字超長').slice(0, 20 - String(i).length) + i,
    color: '#f472b6',
    show_in_chat: true,
    members: 0,
    member: i === 0,
  }))
  await mockViewers(page, [viewer('1')], { groups })
  const joined: string[] = []
  await page.route('**/api/admin/viewers/1/groups/*', (r) => {
    joined.push(`${r.request().method()} ${r.request().url().split('/').at(-1)}`)
    return r.fulfill({ status: 204 })
  })
  await page.goto('/admin/viewers')
  await page.getByRole('button', { name: zh.viewers.detailsLabel.replace('{name}', '名字 1') }).click()
  const dialog = page.locator('dialog.viewer-dialog[open]')
  const width = (await dialog.boundingBox())!.width
  const toggle = dialog.getByRole('button', { name: zh.viewers.addRole, exact: true })
  await expect(toggle).toHaveAttribute('aria-expanded', 'false')

  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-expanded', 'true')
  const pick = dialog.locator('#vd-pick')
  await expect(pick).toBeVisible()
  expect((await dialog.boundingBox())!.width).toBe(width)
  // Nothing wider than the dialog, and the list is capped and scrolls.
  const fit = await dialog.evaluate((d) => ({ across: d.scrollWidth - d.clientWidth, chips: [...d.querySelectorAll('.pick .role')].map((c) => c.getBoundingClientRect().right - d.getBoundingClientRect().right) }))
  expect(fit.across).toBeLessThanOrEqual(0)
  for (const over of fit.chips) expect(over).toBeLessThanOrEqual(0)
  const options = pick.locator('.options')
  const box = await options.evaluate((o) => ({ h: o.clientHeight, scrolls: o.scrollHeight > o.clientHeight, rem: parseFloat(getComputedStyle(document.documentElement).fontSize) }))
  expect(box.scrolls).toBe(true)
  expect(box.h).toBeLessThanOrEqual(8 * box.rem + 1)

  // 19 are left to pick, so there is a search; it narrows the list, and Esc closes the picker only.
  const search = pick.getByRole('textbox', { name: zh.viewers.pickSearch })
  await expect(search).toBeFocused()
  await search.fill('1')
  await expect(pick.locator('.option')).toHaveCount(11)
  await search.fill('不存在')
  await expect(pick.getByText(zh.viewers.pickNone)).toBeVisible()
  await search.fill('')
  await page.keyboard.press('Escape')
  await expect(pick).toBeHidden()
  await expect(dialog).toBeVisible()
  await expect(toggle).toBeFocused()

  // Enter on an option joins it; the picker closes and the focus goes back to the button.
  await page.keyboard.press('Enter')
  await expect(pick).toBeVisible()
  await page.keyboard.press('Tab')
  await page.keyboard.press('Tab')
  await page.keyboard.press('Enter')
  await expect.poll(() => joined).toEqual(['PUT g2'])
})

test('Enter held down in a box of the deduction sends it once', async ({ page }) => {
  await mockViewers(page, [viewer('1')])
  let sent = 0
  await page.route('**/api/admin/checkin/viewers/*/deductions', (r) => {
    sent++
    return r.fulfill({ json: { available: 12 - sent } })
  })
  await page.goto('/admin/viewers')
  await page.getByRole('button', { name: zh.viewers.detailsLabel.replace('{name}', '名字 1') }).click()
  await page.locator('dialog.viewer-dialog[open]').getByLabel(zh.checkin.deduct.reason).focus()
  // Each `down` after the first is one repeat of the key held, slow enough for the one before to be answered.
  for (let i = 0; i < 6; i++) {
    await page.keyboard.down('Enter')
    await page.waitForTimeout(100)
  }
  await page.keyboard.up('Enter')
  expect(sent).toBe(1)
  // A new press sends again.
  await page.keyboard.press('Enter')
  await expect.poll(() => sent).toBe(2)
})

test('the change history opened from the list header scrolls inside its dialog, with the close button in view', async ({ page }) => {
  const history = Array.from({ length: 100 }, (_, i) => ({
    kind: 'deduction',
    at: new Date(Date.UTC(2026, 10, 15, 12, 0) - i * 60000).toISOString(),
    twitch_user_id: '1',
    user_name: '名字 1',
    amount: 1,
    reason: `原因 ${i}`,
  }))
  await mockViewers(page, [viewer('1')])
  await page.route('**/api/admin/viewers/history', (r) => r.fulfill({ json: history }))
  await page.setViewportSize({ width: 1280, height: 720 })
  await page.goto('/admin/viewers')
  await page.getByRole('button', { name: zh.viewers.history }).click()
  const dialog = page.locator('dialog.history[open]')
  const list = dialog.locator('ol')
  await expect(list.locator('li')).toHaveCount(100)
  expect(await list.evaluate((ol) => ol.scrollHeight > ol.clientHeight)).toBe(true)
  await expect(dialog.getByRole('button', { name: zh.viewers.close })).toBeInViewport()
  expect(await dialog.evaluate((d) => d.scrollHeight <= d.clientHeight)).toBe(true)
})

test('a long change history keeps a fixed height inside the dialog and scrolls', async ({ page }) => {
  const history = Array.from({ length: 100 }, (_, i) => ({
    kind: 'deduction',
    at: new Date(Date.UTC(2026, 10, 15, 12, 0) - i * 60000).toISOString(),
    twitch_user_id: '1',
    user_name: '名字 1',
    amount: 1,
    reason: `原因 ${i}`,
  }))
  await mockViewers(page, [viewer('1')], { history })
  await page.goto('/admin/viewers')
  await page.getByRole('button', { name: zh.viewers.detailsLabel.replace('{name}', '名字 1') }).click()
  const dialog = page.locator('dialog.viewer-dialog[open]')
  const list = dialog.locator('ol')
  await expect(list.locator('li')).toHaveCount(100)
  const look = await list.evaluate((ol) => ({ shown: ol.clientHeight, whole: ol.scrollHeight, rem: parseFloat(getComputedStyle(document.documentElement).fontSize) }))
  expect(look.shown).toBeLessThanOrEqual(11 * look.rem + 1)
  expect(look.whole).toBeGreaterThan(look.shown)
  // Scrolling the list moves the list, not the dialog.
  await list.evaluate((ol) => ol.scrollTo(0, ol.scrollHeight))
  expect(await list.evaluate((ol) => ol.scrollTop)).toBeGreaterThan(0)
  expect(await dialog.evaluate((d) => d.scrollTop)).toBe(0)
})

test.describe('on a touch screen', () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true })

  test('the × that takes a role off a viewer is 44 px both ways', async ({ page }) => {
    const group = { id: 'g1', name: '常客', color: '#f472b6', show_in_chat: true, members: 1, member: true }
    await mockViewers(page, [viewer('1')], { groups: [group] })
    await page.goto('/admin/viewers')
    await page.getByRole('button', { name: zh.viewers.detailsLabel.replace('{name}', '名字 1') }).click()
    const box = (await page.getByRole('button', { name: zh.viewers.removeRole.replace('{name}', '常客') }).boundingBox())!
    expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(44)
  })
})
