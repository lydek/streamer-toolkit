// The settings page, a full page (page.ts, FullPage.vue), with the admin API and IPC mocked.
import { type Page, expect, test } from '@playwright/test'
import type { components } from '../src/api/schema'
import { mockAdmin, openAdmin, pickPath, scrollsSideways, zh } from './fixtures'

type Schemas = components['schemas']

const gear = (page: Page) => page.getByRole('button', { name: zh.settings.title, exact: true })
const title = (page: Page) => page.getByRole('heading', { level: 1, name: zh.settings.title })
const host = (page: Page) => page.getByLabel(zh.settings.obs.host, { exact: true })
const editObs = (page: Page) => page.getByRole('main').getByRole('button', { name: zh.settings.obs.edit, exact: true })
const section = (page: Page, name: string) => page.getByRole('navigation', { name: zh.settings.sections }).getByRole('link', { name })
/** vue-router's previous entry: null when home is the first entry, so Back (Alt+←) on home goes nowhere. */
const previousEntry = (page: Page) => page.evaluate(() => (history.state as { back: string | null }).back)

/** Leaves the settings page with 首頁 in the path or the browser's Back (what Alt+← does in the admin window). */
const leave = (page: Page, how: string) => (how === 'tab' ? pickPath(page, 0, zh.nav.groups.home) : page.goBack())

for (const how of ['tab', 'back']) {
  test(`⚙ beside an open drawer opens settings; ${how} returns there with focus on ⚙`, async ({ page }) => {
    await openAdmin(page)
    await page.locator('[data-drawer-tile="chat"]').click()
    await expect(page.locator('#drawer-chat')).toBeVisible()
    await gear(page).click()
    await expect(page).toHaveURL(/\/admin\/settings\/general$/)
    await expect(title(page)).toBeFocused()

    await leave(page, how)
    await expect(page).toHaveURL(/\/admin\/$/)
    await expect(gear(page)).toBeFocused()
    await expect(page.locator('#drawer-chat')).toHaveCount(0)
    // Back returns to the entry before, so history does not grow.
    if (how === 'back') expect(await previousEntry(page)).toBeNull()
  })

  test(`a field typed into without Enter is saved when leaving with ${how}`, async ({ page }) => {
    await openAdmin(page)
    const puts: unknown[] = []
    await page.route('**/api/admin/obs', (r) => {
      if (r.request().method() !== 'PUT') return r.fallback()
      puts.push(r.request().postDataJSON())
      return r.fulfill({ status: 204 })
    })
    await gear(page).click()
    await section(page, zh.settings.menu.connections).click()
    await editObs(page).click()
    await host(page).fill('obs.local')
    await leave(page, how)
    await expect(page).toHaveURL(/\/admin\/$/)
    expect(puts).toEqual([{ host: 'obs.local', port: 4455 }])
  })
}

test('a save that fails on leaving keeps the settings page with its error', async ({ page }) => {
  await openAdmin(page)
  await page.route('**/api/admin/obs', (r) =>
    r.request().method() === 'PUT' ? r.fulfill({ status: 400, json: { code: 'obs.invalid_address' } }) : r.fallback(),
  )
  await gear(page).click()
  await section(page, zh.settings.menu.connections).click()
  await editObs(page).click()
  await host(page).fill('bad host')
  // No blur: the router guard's submit is the save that fails, and the router puts the settings entry back.
  await page.goBack()
  await expect(page).toHaveURL(/\/admin\/settings\/connections$/)
  await expect(page.getByRole('alert')).toHaveText(zh.errors.obs.invalid_address)
  await expect(title(page)).toBeVisible()
})

test('the settings page reads "Ask before closing" again when the window gets focus back', async ({ page }) => {
  const state = await openAdmin(page)
  await gear(page).click()
  const ask = page.getByLabel(zh.settings.askBeforeClose)
  await expect(ask).toBeChecked()
  // What the close hint's "Don't show again" does to the setting while the window is hidden.
  state.general = { ask_before_close: false }
  await page.evaluate(() => window.dispatchEvent(new Event('focus')))
  await expect(ask).not.toBeChecked()
})

test('turning check-ins off asks to pause or close; Esc keeps them on', async ({ page }) => {
  await openAdmin(page, { modules: [{ id: 'checkin', enabled: true, closed: false }] })
  const puts: unknown[] = []
  await page.route('**/api/admin/modules/checkin', (r) => {
    puts.push(r.request().postDataJSON())
    return r.fulfill({ status: 204 })
  })
  await gear(page).click()
  await section(page, zh.settings.menu.features).click()
  const dialog = page.getByRole('dialog', { name: zh.checkin.disable.title })
  const toggle = page.locator('#module-checkin')

  await toggle.click()
  await expect(dialog).toBeVisible()
  await expect(dialog.getByRole('button', { name: zh.checkin.disable.pauseButton })).toBeFocused()
  await expect(dialog.getByText(zh.checkin.disable.closeWarning)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  expect(puts).toEqual([])

  await toggle.click()
  await dialog.getByRole('button', { name: zh.checkin.disable.pauseButton }).click()
  await expect(dialog).toBeHidden()
  await expect.poll(() => puts).toEqual([{ enabled: false, close: false }])

  await page.setViewportSize({ width: 320, height: 640 })
  await toggle.click()
  await expect(dialog.getByRole('button', { name: zh.checkin.disable.closeButton })).toBeInViewport()
  expect(await scrollsSideways(dialog)).toBe(false)
  await dialog.getByRole('button', { name: zh.checkin.disable.closeButton }).click()
  await expect.poll(() => puts.length).toBe(2)
  expect(puts[1]).toEqual({ enabled: false, close: true })
})

test('every settings section is in the menu and has its own URL, and none is a placeholder', async ({ page }) => {
  await openAdmin(page)
  await gear(page).click()
  for (const s of Object.keys(zh.settings.menu)) {
    await section(page, zh.settings.menu[s]).click()
    await expect(page).toHaveURL(new RegExp(`/admin/settings/${s}$`))
    await expect(section(page, zh.settings.menu[s])).toHaveAttribute('aria-current', 'page')
  }
  await page.goto('/admin/settings/hotkeys')
  await expect(page.getByRole('heading', { level: 2, name: zh.settings.menu.hotkeys })).toBeVisible()
  // Every section is built: none says it is not available yet.
  await expect(page.getByText(zh.pages.soon).filter({ visible: true })).toHaveCount(0)
  await page.goto('/admin/settings/connections')
  await expect(editObs(page)).toBeVisible()
  await expect(page.getByLabel(zh.settings.askBeforeClose)).toBeHidden()
})

test("a hotkey's delete question takes the place of its change button", async ({ page }) => {
  await mockAdmin(page)
  const bindings = [{ id: 'a', combo: 'Ctrl+Alt+Digit1', action: { kind: 'scene', scene: 'BRB' }, taken: false }]
  await page.route('**/api/admin/hotkeys', (r) => r.fulfill({ json: { enabled: true, bindings, unlock: { combo: 'Ctrl+Shift+KeyL', taken: false } } }))
  await page.goto('/admin/settings/hotkeys')
  const change = page.locator('[data-hk-edit="a"]')
  await expect(change).toBeVisible()
  const row = page.getByRole('listitem').filter({ has: change })
  await row.getByRole('button').last().click()
  await expect(change).toBeHidden()
  await page.getByRole('button', { name: zh.deleteButton.cancel, exact: true }).click()
  await expect(change).toBeVisible()
})

test('switching sections saves a field still being edited, and a failed save keeps the section', async ({ page }) => {
  await openAdmin(page)
  await page.route('**/api/admin/obs', (r) =>
    r.request().method() === 'PUT' ? r.fulfill({ status: 400, json: { code: 'obs.invalid_address' } }) : r.fallback(),
  )
  await page.goto('/admin/settings/connections')
  await editObs(page).click()
  await host(page).fill('bad host')
  await section(page, zh.settings.menu.general).click()
  await expect(page).toHaveURL(/\/admin\/settings\/connections$/)
  await expect(page.getByRole('alert')).toHaveText(zh.errors.obs.invalid_address)
})

test("check-in's row in features links to its rules page, which holds its settings", async ({ page }) => {
  await openAdmin(page, { modules: [{ id: 'checkin', enabled: true, closed: false }] })
  await page.goto('/admin/settings/features')
  // The template's line break puts a space before the hidden 「：打卡」.
  await page.getByRole('link', { name: new RegExp(`^${zh.features.rules}\\s*：${zh.features.checkin.name}$`) }).click()
  await expect(page).toHaveURL(/\/admin\/checkin-rules$/)
  await expect(page.getByRole('combobox', { name: zh.sound.checkinNormal })).toBeVisible()
})

// One test per width: each opens every section afresh, and 27 page loads in one test did not fit its time limit.
for (const width of [1280, 820, 390]) {
  test(`the settings sections never scroll sideways at ${width}px`, async ({ page }) => {
    await mockAdmin(page)
    await page.setViewportSize({ width, height: 800 })
    for (const s of Object.keys(zh.settings.menu)) {
      await page.goto(`/admin/settings/${s}`)
      expect(await scrollsSideways(page), `${s} at ${width}px`).toBe(false)
    }
  })
}

test('the settings menu lists the feature groups only under 功能, and never in the narrow row', async ({ page }) => {
  await openAdmin(page)
  const menu = page.getByRole('navigation', { name: zh.settings.sections })
  const groups = menu.locator('a.sub')
  await page.goto('/admin/settings/connections')
  await expect(menu.getByRole('link', { name: zh.settings.menu.connections })).toHaveAttribute('aria-current', 'page')
  await expect(groups).toHaveCount(0)
  await page.goto('/admin/settings/features')
  await expect(groups.first()).toBeVisible()
  await page.setViewportSize({ width: 390, height: 800 })
  await expect(groups.first()).toBeHidden()
})

test('on a narrow window the settings menu fades at its right edge until scrolled to the end', async ({ page }) => {
  await openAdmin(page)
  await page.setViewportSize({ width: 390, height: 800 })
  await page.goto('/admin/settings/general')
  const menu = page.getByRole('navigation', { name: zh.settings.sections })
  const mask = () => menu.evaluate((el) => getComputedStyle(el).maskImage)
  await expect.poll(mask).toContain('gradient')
  await menu.evaluate((el) => el.scrollTo({ left: el.scrollWidth }))
  await expect.poll(mask).toBe('none')
})

test('on a narrow window the settings menu scrolls to the open section, and its fade follows', async ({ page }) => {
  await openAdmin(page)
  await page.setViewportSize({ width: 390, height: 844 })
  const menu = page.getByRole('navigation', { name: zh.settings.sections })
  /** The link shows whole, clear of the row's 2rem edge fade. */
  const shown = (name: string) =>
    section(page, name).evaluate((a) => {
      const row = a.parentElement!.getBoundingClientRect()
      const tab = a.getBoundingClientRect()
      return tab.left >= row.left - 1 && tab.right <= row.right - 31
    })
  await page.goto('/admin/settings/debug')
  await expect.poll(() => shown(zh.settings.menu.debug)).toBe(true)

  await page.goto('/admin/settings/about')
  await expect.poll(() => menu.evaluate((el) => el.scrollLeft + el.clientWidth >= el.scrollWidth - 1)).toBe(true)
  await expect.poll(() => menu.evaluate((el) => getComputedStyle(el).maskImage)).toBe('none')

  const scrollY = await page.evaluate(() => window.scrollY)
  await section(page, zh.settings.menu.general).click()
  await expect.poll(() => menu.evaluate((el) => el.scrollLeft)).toBe(0)
  expect(await page.evaluate(() => window.scrollY)).toBe(scrollY)
})

// 1180 with chat docked is the narrowest table before the rows turn into cards; it split 需要重新登入 in two.
for (const width of [1280, 1180]) {
  test(`at ${width}px with chat docked each permission state stays on one line`, async ({ page }) => {
    await mockAdmin(page, { overview: { client_id: 'cid', scopes: [], irc_connected: true, status: { state: 'signed_in', user_id: '42', login: 'me' } } })
    await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
    await page.setViewportSize({ width, height: 720 })
    await page.goto('/admin/settings/connections')
    await expect(page.locator('#chat-dock')).toBeVisible()
    const labels = page.locator('.perm-table td:last-child .p-tag-label')
    await expect(labels.first()).toBeVisible()
    // One line: the label is no taller than its own line height.
    const lines = () => labels.evaluateAll((ls) => ls.map((l) => Math.round(l.getBoundingClientRect().height / parseFloat(getComputedStyle(l).lineHeight))))
    await expect.poll(async () => (await lines()).length).toBeGreaterThan(1)
    expect((await lines()).every((n) => n === 1)).toBe(true)
  })
}

test('the Twitch card names the account once, signs out from its head, and folds the Client ID away', async ({ page }) => {
  const signedIn = { client_id: 'cid', scopes: [], irc_connected: true, status: { state: 'signed_in' as const, user_id: '42', login: 'streamer_demo' } }
  const state = await mockAdmin(page, { overview: signedIn })
  await page.route('**/api/admin/twitch/logout', (r) => {
    state.overview = { client_id: 'cid', scopes: [], status: { state: 'signed_out' } }
    return r.fulfill({ status: 204 })
  })
  await page.setViewportSize({ width: 1280, height: 720 })
  await page.goto('/admin/settings/connections')
  const card = page.locator('section.conn-card', { has: page.locator('h2#twitch') })
  await expect(card.getByText('streamer_demo')).toHaveCount(1)
  // Before: about 350px tall, so the permissions card below showed little.
  expect((await card.boundingBox())!.height).toBeLessThan(250)
  await expect(card.locator('details > summary')).toHaveText(zh.twitch.clientId)
  await expect(card.getByLabel(zh.twitch.clientId, { exact: true })).toBeHidden()

  // The question before signing out sits after the cards, so it takes no gap between them.
  const bot = (await page.locator('section.conn-card', { has: page.locator('h2#bot-account') }).boundingBox())!
  const box = (await card.boundingBox())!
  expect(bot.y - (box.y + box.height)).toBeGreaterThanOrEqual(12)

  const logout = card.locator('.card-head').getByRole('button', { name: zh.twitch.logout })
  await logout.click()
  const ask = page.getByRole('dialog', { name: zh.twitch.logoutTitle })
  await expect(ask.getByRole('button', { name: zh.features.cancel })).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(ask).toBeHidden()
  await expect(logout).toBeFocused()
  expect(state.overview!.status.state).toBe('signed_in')

  await logout.click()
  await ask.getByRole('button', { name: zh.twitch.logout }).click()
  await expect(card.getByRole('button', { name: zh.twitch.login })).toBeFocused()
})

test('without a Client ID the Twitch card shows 登入 Twitch with the Client ID open; 登入 goes to the field until one is saved', async ({ page }) => {
  const state = await mockAdmin(page, { overview: { client_id: '', scopes: [], status: { state: 'signed_out' } } })
  const saved: string[] = []
  await page.route('**/api/admin/twitch/client-id', (r) => {
    const { client_id } = r.request().postDataJSON()
    saved.push(client_id)
    state.overview = { client_id, scopes: [], status: { state: 'signed_out' } }
    return r.fulfill({ status: 204 })
  })
  await page.goto('/admin/settings/connections')
  const card = page.locator('section.conn-card', { has: page.locator('h2#twitch') })
  const field = card.getByLabel(zh.twitch.clientId, { exact: true })
  const login = card.getByRole('button', { name: zh.twitch.login })
  await expect(login).toBeVisible()
  await expect(field).toBeVisible()

  // Folded by hand, 登入 opens it again and goes to the field.
  await card.locator('details > summary').click()
  await expect(field).toBeHidden()
  await login.click()
  await expect(field).toBeFocused()
  await expect(page.getByRole('dialog')).toHaveCount(0)

  await field.fill('newcid')
  await field.press('Enter')
  await expect(card.locator('details > summary')).toBeFocused()
  await expect(field).toBeHidden()
  expect(saved).toEqual(['newcid'])
  // With a Client ID, 登入 starts signing in: the permission list comes first.
  await login.click()
  await expect(page.getByRole('dialog')).toBeVisible()
})

test("troubleshooting says how a first-time chatter is told, only while signed in", async ({ page }) => {
  const conn = (signedIn: boolean): Schemas['Connections'] => ({ twitch_signed_in: signedIn, twitch_latency_ms: signedIn ? 80 : null, eventsub_connected: signedIn, eventsub_subscriptions: null, eventsub_missing: [], obs_connected: false })
  let signedIn = true
  await mockAdmin(page, { overview: { client_id: 'cid', scopes: [], irc_connected: true, status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/diagnostics/connections', (r) => r.fulfill({ json: conn(signedIn) }))
  await page.goto('/admin/settings/debug')
  await expect(page.getByRole('term').filter({ hasText: zh.troubleshoot.firstChat })).toBeVisible()
  await expect(page.getByText(zh.troubleshoot.firstChatIrc, { exact: true })).toBeVisible()

  signedIn = false
  await page.getByRole('button', { name: zh.troubleshoot.check }).click()
  await expect(page.getByRole('term').filter({ hasText: zh.troubleshoot.firstChat })).toHaveCount(0)
})

test('troubleshooting is three cards: connections, performance, then the log', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/diagnostics/connections', (r) => r.fulfill({ json: { twitch_signed_in: false, twitch_latency_ms: null, eventsub_connected: false, eventsub_subscriptions: null, eventsub_missing: [], obs_connected: false } satisfies Schemas['Connections'] }))
  await page.goto('/admin/settings/debug')
  const cards = page.locator('.cards > .card')
  await expect(cards).toHaveCount(3)
  await expect(cards.locator('h3')).toHaveText([zh.troubleshoot.connections, zh.performance.heading, zh.troubleshoot.log])
  const looks = await cards.evaluateAll((els) => els.map((el) => getComputedStyle(el).backgroundColor !== 'rgba(0, 0, 0, 0)' && el.getBoundingClientRect().width > 300))
  expect(looks).toEqual([true, true, true])
})

test('the performance figures fill their card, the memory on one line', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/performance', (r) => r.fulfill({ json: { cpu_percent: 12.3, memory_used_mb: 27216, memory_total_mb: 31848, app_cpu_percent: 5.5, app_memory_mb: 42, warning: false, obs: null } }))
  await page.setViewportSize({ width: 1024, height: 800 })
  await page.goto('/admin/settings/debug')
  const metrics = page.locator('.metrics')
  const memory = metrics.locator('dd').nth(1)
  await expect(memory).toBeVisible()
  const spare = () =>
    metrics.evaluate((dl) => {
      const card = dl.closest('.card')!
      const { paddingLeft, paddingRight } = getComputedStyle(card)
      return Math.round(card.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight) - dl.getBoundingClientRect().width)
    })
  const lines = () => memory.evaluate((dd) => Math.round(dd.getBoundingClientRect().height / parseFloat(getComputedStyle(dd).lineHeight)))
  for (const width of [1024, 1280]) {
    await page.setViewportSize({ width, height: 800 })
    expect(await spare()).toBe(0)
    expect(await lines()).toBe(1)
  }
  for (const width of [390, 320]) {
    await page.setViewportSize({ width, height: 800 })
    expect(await scrollsSideways(page)).toBe(false)
  }
})
