// Settings › features: every feature by group; a built one switches its module, and its tabs follow (API mocked).
import { type Page, expect, test } from '@playwright/test'
import { openAdmin, zh } from './fixtures'

const ALL_ON = ['chat', 'alerts', 'checkin', 'redemption', 'sound'].map((id) => ({ id, enabled: true, closed: false }))

/** Opens the admin with the module switches answering like the Host: a PUT changes what GET returns. */
async function openSwitching(page: Page, modules = structuredClone(ALL_ON)) {
  const s = await openAdmin(page, { modules })
  await page.route('**/api/admin/modules/*', (r) => {
    const id = new URL(r.request().url()).pathname.split('/').pop()!
    const { enabled } = r.request().postDataJSON()
    s.modules = s.modules.map((m) => (m.id === id ? { ...m, enabled } : m))
    return r.fulfill({ status: 204 })
  })
}

/** Opens settings › features, the switches answering like the Host. */
async function openFeatures(page: Page) {
  await openSwitching(page)
  await page.getByRole('button', { name: zh.settings.title, exact: true }).click()
  await page.getByRole('navigation', { name: zh.settings.sections }).getByRole('link', { name: zh.settings.menu.features }).click()
  await expect(page.getByRole('heading', { level: 3, name: zh.nav.groups.media })).toBeVisible()
}

const sw = (page: Page, feature: string) => page.getByRole('switch', { name: zh.features[feature].name, exact: true })
const subTab = (page: Page, name: string) => page.getByRole('navigation', { name: zh.nav.sub }).getByRole('link', { name })
const tabs = (page: Page) => page.getByRole('navigation', { name: zh.nav.label })

test('turning a built feature off hides its tabs, also after a reload, and on brings them back', async ({ page }) => {
  await openFeatures(page)
  // 37 listed features (features.ts, without what opens with another): the 7 always-on ones and the 5 modules on.
  await expect(page.getByRole('status').filter({ hasText: '已開啟' })).toHaveText(
    zh.features.count.replace('{on}', '12').replace('{all}', '37'),
  )
  // 首頁: home and rehearsal always on, stream info off.
  await expect(page.getByRole('heading', { level: 3, name: zh.nav.groups.home }).locator('.group-count')).toHaveText(
    zh.features.groupCount.replace('{on}', '2').replace('{all}', '3'),
  )

  await sw(page, 'sound').click()
  await expect(sw(page, 'sound')).not.toBeChecked()
  await tabs(page).getByRole('link', { name: zh.nav.groups.media }).click()
  await expect(page).toHaveURL(/\/admin\/scenes$/)
  await expect(subTab(page, zh.nav.categories.sound)).toHaveCount(0)

  await page.reload()
  await tabs(page).getByRole('link', { name: zh.nav.groups.media }).click()
  await expect(subTab(page, zh.nav.categories.obs)).toBeVisible()
  await expect(subTab(page, zh.nav.categories.sound)).toHaveCount(0)

  await page.goto('/admin/settings/features')
  await sw(page, 'sound').click()
  await expect(sw(page, 'sound')).toBeChecked()
  await tabs(page).getByRole('link', { name: zh.nav.groups.media }).click()
  await expect(subTab(page, zh.nav.categories.sound)).toBeVisible()
})

test("a turned-off feature's page turns it on in place and focuses the page's title", async ({ page }) => {
  await openSwitching(page, ALL_ON.map((m) => (m.id === 'alerts' ? { ...m, enabled: false } : m)))
  await page.goto('/admin/alerts')
  const off = zh.features.offPage.replace('{name}', zh.features.alerts.name)
  await expect(page.getByRole('heading', { level: 1, name: off })).toBeFocused()
  await page.getByRole('button', { name: zh.features.turnOn, exact: true }).click()
  const title = page.getByRole('heading', { level: 1 })
  await expect(title).not.toHaveText(off)
  await expect(title).toBeFocused()
  await expect(page).toHaveURL(/\/admin\/alerts$/)
})

test("a feature's page link opens its first built page", async ({ page }) => {
  await openFeatures(page)
  await page.getByRole('link', { name: `：${zh.features.chat.name}` }).click()
  await expect(page).toHaveURL(/\/admin\/chat-log$/)
})

test('features not built yet say so and cannot be switched; home is always on', async ({ page }) => {
  await openFeatures(page)
  await expect(sw(page, 'chatFilter')).toBeDisabled()
  const home = page.getByRole('listitem').filter({ has: page.getByText(zh.features.home.name, { exact: true }) })
  await expect(home.getByText(zh.features.alwaysOn)).toBeVisible()
  await expect(sw(page, 'home')).toHaveCount(0)
})

test('check-in holding nothing leaves no empty space under its row', async ({ page }) => {
  await openAdmin(page, { modules: structuredClone(ALL_ON) })
  await page.route('**/api/admin/checkin/outbox', (r) => r.fulfill({ json: { pending: 0, oldest_pending_at: null, dead_letters: [] } }))
  await page.goto('/admin/settings/features')
  await expect(sw(page, 'checkin')).toBeChecked()
  await expect(page.locator('li.feat .feat-settings')).toBeHidden()
})

for (const size of [{ width: 390, height: 844 }, { width: 1280, height: 500 }]) {
  test(`a link to a feature row at ${size.width}×${size.height} shows the row and its group heading below the header`, async ({ page }) => {
    await page.setViewportSize(size)
    await openAdmin(page, { modules: structuredClone(ALL_ON) })
    await page.goto('/admin/settings/features#feat-rewards')
    const row = page.locator('#feat-rewards')
    // Landed: the row or its switch has the focus.
    await expect.poll(() => row.evaluate((li) => li.contains(document.activeElement))).toBe(true)
    const boxes = await row.evaluate((li) => {
      const top = Math.max(...[...document.querySelectorAll<HTMLElement>('header, .page-top')].map((e) => e.getBoundingClientRect().bottom))
      const head = li.closest('.feat-group')!.querySelector('.group-head')!.getBoundingClientRect()
      const r = li.getBoundingClientRect()
      return { top, head: head.top, rowTop: r.top, rowBottom: r.bottom, view: window.innerHeight }
    })
    expect(boxes.head).toBeGreaterThanOrEqual(boxes.top - 1)
    expect(boxes.rowTop).toBeGreaterThanOrEqual(boxes.top - 1)
    expect(boxes.rowBottom).toBeLessThanOrEqual(boxes.view + 1)
  })
}

test('on a phone a link to a row far down its group keeps the row above the bottom tab bar', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await openAdmin(page, { modules: structuredClone(ALL_ON) })
  await page.goto('/admin/settings/features#feat-sound')
  const row = page.locator('#feat-sound')
  await expect.poll(() => row.evaluate((li) => li.contains(document.activeElement))).toBe(true)
  const { rowBottom, tabsTop } = await row.evaluate((li) => ({
    rowBottom: li.getBoundingClientRect().bottom,
    tabsTop: document.querySelector('nav.tabs')?.getBoundingClientRect().top ?? window.innerHeight,
  }))
  expect(rowBottom).toBeLessThanOrEqual(tabsTop + 1)
})

test('search finds features by name or description', async ({ page }) => {
  await openFeatures(page)
  const search = page.getByRole('searchbox', { name: zh.features.search })
  // Found by its description only.
  await search.fill('VSeeFace')
  await expect(page.getByText(zh.features.avatar.name, { exact: true })).toBeVisible()
  await expect(sw(page, 'chat')).toHaveCount(0)
  await search.fill('沒有這個功能')
  await expect(page.getByText(zh.features.empty)).toBeVisible()
})

test("on a phone each feature's switch stays on its name's line, at the row's right", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await openAdmin(page, { modules: structuredClone(ALL_ON) })
  await page.goto('/admin/settings/features')
  const rows = page.locator('li.feat').filter({ has: page.getByRole('switch') })
  await expect(rows.first()).toBeVisible()
  const off = await rows.evaluateAll((lis) =>
    lis
      .map((li) => {
        const row = li.getBoundingClientRect()
        const name = li.querySelector('.name')!.getBoundingClientRect()
        const sw = li.querySelector('[role="switch"]')!.closest('.p-toggleswitch')!.getBoundingClientRect()
        const sameLine = sw.top < name.bottom && sw.bottom > name.top
        return sameLine && row.right - sw.right < 2 ? null : li.querySelector('.name')!.textContent
      })
      .filter(Boolean),
  )
  expect(off).toEqual([])
})

test('at 320px each group keeps its title and on-count on one line', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 800 })
  await openAdmin(page, { modules: structuredClone(ALL_ON) })
  await page.goto('/admin/settings/features')
  const counts = page.locator('.group-count')
  await expect(counts.first()).toBeVisible()
  const wrapped = await counts.evaluateAll((spans) =>
    spans
      .flatMap((span) => [span, span.closest('h3')!])
      .filter((el) => el.getBoundingClientRect().height >= 2 * parseFloat(getComputedStyle(el).fontSize))
      .map((el) => el.textContent),
  )
  expect(wrapped).toEqual([])
})
