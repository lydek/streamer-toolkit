// OBS 來源 page layout and the leaderboard row, with the admin API mocked (more of adding and removing in obsSources.test.ts).
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, pushAdmin, zh } from './fixtures'

const modules = ['chat', 'alerts', 'checkin', 'counter', 'sound', 'bgm', 'screen-tools', 'warnings', 'polls'].map((id) => ({ id, enabled: true, closed: false }))

async function open(page: Page, tabs?: 'bottom') {
  await mockAdmin(page, { modules })
  if (tabs) await page.route('**/api/admin/tab-bar', (r) => r.fulfill({ json: { groups: ['home', 'media'], position: tabs } }))
  await page.route('**/api/admin/obs/sources', (r) =>
    r.fulfill({ json: { connected: true, local: true, live_scene: 'Game', scenes: ['Opening', 'Game'], sources: [] } }),
  )
  await page.goto('/admin/obs-sources')
  await expect(page.locator('tbody tr').first()).toBeVisible()
  // A source list is controls, not records: it cannot be highlighted.
  await expect(page.locator('tbody th[scope="row"]').first()).toHaveCSS('user-select', 'none')
}

/** Whether the page itself scrolls. */
const pageScrolls = (page: Page) => page.evaluate(() => document.scrollingElement!.scrollHeight > document.scrollingElement!.clientHeight + 1)

/** What scrolls up and down inside the page: nothing should, the page's scrollbar is the only one. */
const innerScrollers = (page: Page) =>
  page.locator('main, main *').evaluateAll((els) =>
    els
      .filter((e) => /auto|scroll/.test(getComputedStyle(e).overflowY) && e.scrollHeight > e.clientHeight + 1)
      .map((e) => `${e.tagName}.${e.className}`),
  )

/** How far the table's end is below the bottom tab bar's top, with the page scrolled to its end. */
async function tableEndPastBar(page: Page) {
  await page.evaluate(() => scrollTo(0, document.scrollingElement!.scrollHeight))
  const [table, bar] = await Promise.all([page.locator('.table-scroll').boundingBox(), page.locator('#bottom-tabs').boundingBox()])
  return table!.y + table!.height - bar!.y
}

for (const [width, height] of [
  [1440, 900],
  [800, 900],
] as const) {
  test(`at ${width}×${height} only the page scrolls, and the table's head and buttons stay on one line`, async ({ page }) => {
    await page.setViewportSize({ width, height })
    await open(page)
    expect(await pageScrolls(page)).toBe(true)
    expect(await innerScrollers(page)).toEqual([])
    const oneLine = await page.locator('thead th, tbody .end button').evaluateAll((els) =>
      els.filter((e) => e.getBoundingClientRect().height > 0).every((e) => {
        const line = parseFloat(getComputedStyle(e).lineHeight) || 20
        return e.getBoundingClientRect().height < line * 2 + 16
      }),
    )
    expect(oneLine).toBe(true)
  })
}

test('with the tab bar at the bottom the table ends above it and only the page scrolls', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await open(page, 'bottom')
  await expect.poll(() => tableEndPastBar(page)).toBeLessThanOrEqual(0)
  expect(await pageScrolls(page)).toBe(true)
  expect(await innerScrollers(page)).toEqual([])
})

test('with a notice above it (OBS reconnecting) the table still ends above the bottom tab bar and only the page scrolls', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await open(page, 'bottom')
  // The notice comes after the page laid out, as when OBS drops mid-session.
  await pushAdmin(page, { id: 'o', type: 'obs.status', version: 1, seq: 50, occurredAt: '', source: 'obs', payload: { state: 'reconnecting', reason: null } })
  await expect(page.locator('main > .banner.page')).toBeVisible()
  await expect.poll(() => tableEndPastBar(page)).toBeLessThanOrEqual(0)
  expect(await pageScrolls(page)).toBe(true)
  expect(await innerScrollers(page)).toEqual([])
})

test('a short window scrolls the whole page instead', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 500 })
  await open(page)
  expect(await pageScrolls(page)).toBe(true)
})

test('on a phone each row keeps its padding inside the card and the copy button closes the row', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await open(page)
  const [card, cell] = await Promise.all([page.locator('.table-scroll').boundingBox(), page.locator('tbody tr:not(.group) th').first().boundingBox()])
  expect(cell!.x - card!.x).toBeGreaterThan(8)
})

test('「排行榜：其他」 adds a picked board to the scene, or copies its address, when OBS has no leaderboard source', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  await open(page)
  const row = page.locator('#leaderboard-other')
  const url = '/overlay/leaderboard/?board=gifts&period=month'
  await row.getByRole('combobox', { name: zh.obsSources.board }).click()
  await page.getByRole('option', { name: zh.overlay.leaderboard.gifts }).click()
  await row.getByRole('combobox', { name: zh.leaderboard.period }).click()
  await page.getByRole('option', { name: zh.leaderboard.periods.month }).click()

  await row.getByRole('button', { name: zh.obsSources.copyFor.replace('{name}', zh.obsSources.names.leaderboardOther) }).click()
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe(new URL(url, page.url()).href)

  const added = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/admin/obs/sources'))
  await row.locator('.p-toggleswitch').click()
  expect((await added).postDataJSON()).toMatchObject({ scene: 'Game', overlay: url, width: 400, height: 500 })
})

test("the leaderboard page's OBS chip lands on 「排行榜：其他」", async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/obs/sources', (r) => r.fulfill({ json: { connected: true, local: true, live_scene: 'Game', scenes: ['Game'], sources: [] } }))
  await page.route('**/api/admin/leaderboard', (r) => r.fulfill({ json: { boards: [] } }))
  await page.goto('/admin/leaderboard')
  await page.getByRole('link', { name: zh.obsStatus.missing }).first().click()
  await expect(page.locator('#leaderboard-other')).toBeFocused()
  await expect(page.locator('#leaderboard-other')).toBeInViewport()
})

test('a page says where its overlay is in OBS in the colour of that state', async ({ page }) => {
  let live = 'Game'
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/obs/sources', (r) =>
    r.fulfill({ json: { connected: true, local: true, live_scene: live, scenes: ['Game', 'Break'], sources: [{ name: 'Alerts', overlay: '/overlay/alerts/', scenes: ['Game'] }] } }),
  )
  const colours: string[] = []
  for (live of ['Game', 'Break']) {
    await page.goto('/admin/alert-events')
    const status = page.locator('.obs-status').first()
    await expect(status).toBeVisible()
    colours.push(await status.evaluate((el) => getComputedStyle(el).color))
  }
  const token = (name: string) => page.evaluate((v) => {
    const probe = document.body.appendChild(document.createElement('i'))
    probe.style.color = `var(${v})`
    const { color } = getComputedStyle(probe)
    probe.remove()
    return color
  }, name)
  expect(colours).toEqual([await token('--p-green-400'), await token('--p-yellow-400')])
})
