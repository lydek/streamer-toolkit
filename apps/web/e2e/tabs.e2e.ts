// The app bar: sticky top, group tabs, categories, page tabs and "More" (docs/decisions.md 管理 UI 版面), with the API mocked.
import { type Page, expect, test } from '@playwright/test'
import { THEME_IDS } from '../src/admin/themes'
import { mockAdmin, openAdmin, scrollsSideways, toLiveHome, zh, twitchStatus } from './fixtures'

const tabs = (page: Page) => page.getByRole('navigation', { name: zh.nav.label })
const tab = (page: Page, group: string) => tabs(page).getByRole('link', { name: zh.nav.groups[group] })
const subTab = (page: Page, name: string) => page.getByRole('navigation', { name: zh.nav.sub }).getByRole('link', { name })
/** The page tabs under the title of a category with several pages. */
const pageTabs = (page: Page, category: string) => page.getByRole('navigation', { name: zh.nav.categories[category], exact: true })
const pageTab = (page: Page, category: string, name: string) => pageTabs(page, category).getByRole('link', { name })
const more = (page: Page) => tabs(page).getByRole('button', { name: zh.nav.more })
/** A group tab with no built page to open: grey, not a link. */
const greyTab = (page: Page, group: string) => tabs(page).locator('[data-group-tab][aria-disabled="true"]', { hasText: zh.nav.groups[group] })
/** 聊天室 and 聊天機器人 turned off: the chat group's only page left is not built yet, so its group tab is grey. */
const chatOff = { modules: [{ id: 'chat', enabled: false, closed: false }, { id: 'bot', enabled: false, closed: false }] }
/** Every page of the design is built by now, so pages are marked unbuilt as the app loads, to show the grey tabs. */
const unbuild = (page: Page, ...paths: string[]) =>
  page.route('**/src/admin/tabs.ts*', async (r) => {
    const res = await r.fetch()
    const mark = `\nfor (const p of GROUPS.flatMap((g) => g.pages)) if (${JSON.stringify(paths)}.includes(p.path)) p.soon = { id: 'goals', icon: 'pi pi-flag' }`
    await r.fulfill({ response: res, body: (await res.text()) + mark })
  })

test('every group, category and page is one click away, and the current one is marked', async ({ page }) => {
  await openAdmin(page)
  // A group without categories lists its pages in the second row: the group tab marks the group, the sub-tab the page.
  await expect(tab(page, 'home')).toHaveAttribute('aria-current', 'true')
  await expect(subTab(page, zh.nav.groups.home)).toHaveAttribute('aria-current', 'page')

  // A group goes to its first built page (tabs.test.ts covers skipping unbuilt ones). Its category marks itself, and
  // when the category has several pages, the page tab under the title marks the page.
  await tab(page, 'chat').click()
  await expect(page).toHaveURL(/\/admin\/chat-log$/)
  await expect(tab(page, 'chat')).toHaveAttribute('aria-current', 'true')
  await expect(subTab(page, zh.nav.categories.chatroom)).toHaveAttribute('aria-current', 'true')
  await expect(pageTab(page, 'chatroom', zh.pages.chatLog.name)).toHaveAttribute('aria-current', 'page')

  await tab(page, 'interact').click()
  await expect(page).toHaveURL(/\/admin\/alerts$/)
  await expect(tab(page, 'interact')).toHaveAttribute('aria-current', 'true')
  await expect(subTab(page, zh.nav.categories.alerts)).toHaveAttribute('aria-current', 'true')
  await expect(pageTab(page, 'alerts', zh.nav.pageTabs.alertTemplates)).toHaveAttribute('aria-current', 'page')

  // A category goes back to the page last seen in it.
  await subTab(page, zh.nav.categories.checkin).click()
  await expect(page).toHaveURL(/\/admin\/checkin$/)
  await pageTab(page, 'checkin', zh.pages.cardStyle.name).click()
  await expect(page).toHaveURL(/\/admin\/card-style$/)
  await subTab(page, zh.nav.categories.points).click()
  await expect(page).toHaveURL(/\/admin\/rewards$/)
  await subTab(page, zh.nav.categories.checkin).click()
  await expect(page).toHaveURL(/\/admin\/card-style$/)

  // A group tab goes back to the page last seen in it.
  await tab(page, 'media').click()
  await expect(page).toHaveURL(/\/admin\/scenes$/)
  await tab(page, 'interact').click()
  await expect(page).toHaveURL(/\/admin\/card-style$/)

  await tab(page, 'home').click()
  await expect(page).toHaveURL(/\/admin\/$/)
})

test('tabs work from the keyboard', async ({ page }) => {
  await openAdmin(page)
  await tab(page, 'chat').focus()
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/\/admin\/chat-log$/)
})

test('the app bar stays in view while the page scrolls', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 360 })
  await openAdmin(page)
  // The feature list is the longest settings section.
  await page.goto('/admin/settings/features')
  // The page loads on first visit, so the list may not be there yet: scroll until it is.
  await expect
    .poll(() => page.evaluate(() => (window.scrollTo(0, document.documentElement.scrollHeight), window.scrollY)))
    .toBeGreaterThan(0)
  await expect(tabs(page)).toBeInViewport()
  await expect(page.getByRole('button', { name: /^OBS：/ })).toBeInViewport()
})

test('"More" shows only when the groups do not fit, and holds the ones that do not', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 640 })
  await unbuild(page, '/chat-filter')
  await openAdmin(page, chatOff)
  // 聊天, turned off so it has no page to open, saved last in the bar, so it is the one that moves to "More".
  await page.route('**/api/admin/tab-bar', (r) =>
    r.fulfill({ json: { groups: ['home', 'song', 'interact', 'media', 'viewers', 'chat'], position: 'top' } }),
  )
  await page.reload()
  await toLiveHome(page)
  await expect(more(page)).toBeHidden()

  // Large text: the groups no longer fit in one row at 640px.
  await page.setViewportSize({ width: 640, height: 640 })
  await page.evaluate(() => (document.documentElement.style.fontSize = '32px'))
  await expect(more(page)).toBeVisible()
  expect(await scrollsSideways(page)).toBe(false)
  const visible = await tabs(page).locator('[data-group-tab]:visible').count()
  await more(page).click()
  // The last item of "More" is always 「編輯分頁」.
  const items = page.locator('#tabs-more').getByRole('menuitem').filter({ hasNotText: zh.nav.edit })
  expect(visible + (await items.count())).toBe(Object.keys(zh.nav.groups).length)
  // A group with no page to open (聊天) is in "More" too, but greyed; a usable one opens.
  await expect(items.filter({ hasText: zh.nav.groups.chat })).toHaveAttribute('aria-disabled', 'true')
  await expect(items.filter({ hasText: zh.nav.groups.chat })).toHaveAttribute('title', zh.home.unbuilt)
  await page.locator('#tabs-more [role="menuitem"]:not([aria-disabled="true"])').filter({ hasNotText: zh.nav.edit }).last().click()
  await expect(more(page)).toHaveClass(/current/)
})

test('away from home, a status light goes to its section of settings', async ({ page }) => {
  await openAdmin(page)
  await tab(page, 'chat').click()
  // Until the chat page has loaded the route is still home, where the light opens the drawer instead.
  await expect(page).toHaveURL(/\/admin\/chat-log$/)
  await page.getByRole('button', { name: /^OBS：/ }).click()
  await expect(page).toHaveURL(/\/admin\/settings\/connections#obs$/)
  await expect(page.getByRole('heading', { name: 'OBS' })).toBeFocused()

  // Already in that section: Twitch, then OBS again, each lands on its own heading.
  await page.getByRole('button', { name: /^Twitch：/ }).click()
  await expect(page).toHaveURL(/#twitch$/)
  await expect(page.getByRole('heading', { name: 'Twitch', exact: true })).toBeFocused()
  await page.getByRole('button', { name: /^OBS：/ }).click()
  await expect(page).toHaveURL(/#obs$/)
  await expect(page.getByRole('heading', { name: 'OBS' })).toBeFocused()
})

test('the app bar says what OBS is sending out, and says nothing while it is idle', async ({ page }) => {
  const banner = page.getByRole('banner')
  await openAdmin(page)
  await expect(banner.getByText(zh.nav.streaming)).toHaveCount(0)
  await expect(banner.getByText(zh.nav.recording)).toHaveCount(0)

  // Before Twitch has answered, the pill holds only OBS's part.
  for (const [streaming, recording, text] of [
    [true, false, zh.nav.streaming],
    [false, true, zh.nav.recording],
    [true, true, `${zh.nav.streaming}·${zh.nav.recording}`],
  ] as const) {
    const state = { scene: 'Live', scenes: [], inputs: [], streaming, recording }
    await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
      ws.send(
        JSON.stringify({
          type: 'snapshot',
          version: 1,
          seq: 1,
          payload: {
            'chat.message': [],
            'obs.status': [],
            'obs.state': [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }],
            'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'chat.text_size': [],
          },
        }),
      ),
    )
    await page.reload()
    await expect(banner.locator('.live-pill')).toHaveText(text)
  }
})

/** Opens home with the live state `stream` in the snapshot. */
async function openWithStream(page: Page, stream: unknown) {
  await mockAdmin(page)
  const status = { id: 'l', type: 'stream.status', version: 1, seq: 1, occurredAt: '', source: 'twitch', payload: stream }
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: { 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [status], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'chat.text_size': [] },
      }),
    ),
  )
  await page.goto('/admin/')
}

test('the app bar says how long the stream has run and for how many viewers', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const startedAt = new Date(Date.now() - (3600 + 2 * 60 + 5) * 1000).toISOString()
  await openWithStream(page, { state: 'live', startedAt, viewers: 42 })
  // The pill itself; the same words are also announced from a hidden live region.
  const pill = page.getByRole('banner').locator('.live-pill')
  await expect(pill).toBeVisible()
  await expect(pill).toContainText(/1:02:0\d · 42 位觀眾/)
})

test('after the stream the app bar says it ended, and before Twitch answers it says nothing', async ({ page }) => {
  await openWithStream(page, { state: 'offline' })
  await expect(page.getByRole('banner').locator('.live-pill.offline')).toContainText(zh.nav.offline)
  await openWithStream(page, { state: 'unknown' })
  await expect(page.getByRole('banner').getByText(zh.nav.live)).toHaveCount(0)
  await expect(page.getByRole('banner').getByText(zh.nav.offline)).toHaveCount(0)
})

const problem = (page: Page) => page.getByRole('button', { name: new RegExp(`^${zh.nav.problem.split('{')[0]}`) })
const light = (page: Page, name: string) => page.getByRole('button', { name: new RegExp(`^${name}：`) })

test('below 600px the tabs are a bottom bar, and a warning replaces the status lights', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 700 })
  await unbuild(page, '/chat-filter')
  await openAdmin(page, chatOff)
  const box = await tabs(page).boundingBox()
  expect(Math.round(box!.y + box!.height)).toBe(700)
  await expect(light(page, 'Twitch')).toBeHidden()
  await expect(light(page, 'OBS')).toBeHidden()
  // Twitch is not set up in the mocks: a problem.
  await expect(problem(page)).toBeVisible()
  await expect(problem(page)).toHaveAccessibleName(zh.nav.problem.replace('{names}', 'Twitch'))

  // The first four groups are in the bar (聊天 grey, turned off); the rest are in "More".
  await expect(greyTab(page, 'chat')).toBeVisible()
  for (const [group, url] of [['song', /\/admin\/songs$/], ['interact', /\/admin\/alerts$/], ['home', /\/admin\/$/]] as const) {
    await tab(page, group).click()
    await expect(page).toHaveURL(url)
    expect(await scrollsSideways(page), group).toBe(false)
  }
  await more(page).click()
  await page.locator('#tabs-more').getByRole('menuitem', { name: zh.nav.groups.media }).click()
  await expect(page).toHaveURL(/\/admin\/scenes$/)
  expect(await scrollsSideways(page), 'media').toBe(false)
  await more(page).click()
  // 觀眾 has a built page now (排行榜), so it opens from "More" too.
  await expect(page.locator('#tabs-more').getByRole('menuitem', { name: zh.nav.groups.viewers })).not.toHaveAttribute('aria-disabled', 'true')
})

test('a narrower bar keeps the lights that have a problem', async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 700 })
  await openAdmin(page)
  // Twitch has a problem, OBS is still loading: both stay.
  await expect(light(page, 'Twitch')).toBeVisible()
  await expect(light(page, 'OBS')).toBeVisible()
  await expect(problem(page)).toBeHidden()
})

test('when every connection is fine, a narrower bar hides the connected lights, a wide one shows them', async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 700 })
  await mockAdmin(page, { overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  const obs = { id: 'o1', type: 'obs.status', version: 1, seq: 1, occurredAt: '2026-11-18T10:00:00.000Z', source: 'obs', payload: { state: 'connected', reason: null } }
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [obs], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'chat.text_size': [], 'twitch.status': [twitchStatus({ client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } })] } })),
  )
  await page.goto('/admin/')
  // Only lights that are not connected show below an 84rem bar (prototype), and nothing is a problem.
  await expect(light(page, 'Twitch')).toBeHidden()
  await expect(light(page, 'OBS')).toBeHidden()
  await expect(problem(page)).toBeHidden()

  // A wide bar (docked chat included) shows each light, and a light still opens the connections.
  await page.setViewportSize({ width: 1920, height: 700 })
  await expect(light(page, 'Twitch')).toBeVisible()
  await expect(light(page, 'OBS')).toBeVisible()
  await light(page, 'Twitch').click()
  await expect(page.locator('#drawer-connections')).toBeVisible()
})

test('sub-tabs stay one row, faded at the edge while more are off to the right', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 700 })
  await openAdmin(page)
  await tab(page, 'interact').click()
  const sub = page.getByRole('navigation', { name: zh.nav.sub })
  await expect(sub).toHaveClass(/at-end/)
  await page.evaluate(() => (document.documentElement.style.fontSize = '64px'))
  await expect(sub).not.toHaveClass(/at-end/)
  const rows = await sub.getByRole('link').evaluateAll((els) => new Set(els.map((e) => Math.round(e.getBoundingClientRect().top))).size)
  expect(rows).toBe(1)
})

test('a group with no page to open has a grey tab that goes nowhere, and an unbuilt URL leads home', async ({ page }) => {
  await unbuild(page, '/chat-filter', '/viewers', '/roles')
  await openAdmin(page, chatOff)
  const chat = greyTab(page, 'chat')
  await expect(chat).toHaveAttribute('title', zh.home.unbuilt)
  await expect(tabs(page).getByRole('link', { name: zh.nav.groups.chat })).toHaveCount(0)
  // A category whose only page is not built yet is grey in the second row too.
  await tab(page, 'viewers').click()
  const sub = page.getByRole('navigation', { name: zh.nav.sub })
  await expect(sub.locator('[aria-disabled="true"]', { hasText: zh.nav.categories.viewers })).toBeVisible()
  await expect(sub.getByRole('link', { name: zh.nav.categories.viewers })).toHaveCount(0)
  await page.goto('/admin/outfits')
  await expect(page).toHaveURL(/\/admin\/$/)
})

test('a grey tile for a feature not built yet is no link or button, and the skip link passes it', async ({ page }) => {
  // Every tile of the design is built by now, so a made-up unbuilt one is added as the app loads its tile list.
  await page.route('**/src/admin/tiles.ts*', async (r) => {
    const res = await r.fetch()
    const tile = "\nTILES.push({ id: 'made-up', icon: 'pi pi-flag', tint: 'muted', unbuilt: { label: 'pages.goals.name' } })"
    await r.fulfill({ response: res, body: (await res.text()) + tile })
  })
  await openAdmin(page, { homeTiles: ['made-up', 'feed'] })
  const grey = page.locator('#tiles .tile.off')
  await expect(grey).toContainText(zh.pages.goals.name)
  await expect(grey).toContainText(zh.home.unbuilt)
  await expect(grey.getByRole('link')).toHaveCount(0)
  await expect(page.locator('#tiles').getByRole('button', { name: new RegExp(zh.pages.goals.name) })).toHaveCount(0)
  await page.keyboard.press('Tab')
  await page.keyboard.press('Enter')
  await expect(page.locator('[data-expand="feed"]')).toBeFocused()
})

/** Opens home with the saved tab bar `saved`; returns the bodies of every save. */
async function openWithTabBar(page: Page, saved: unknown = null, state: Parameters<typeof mockAdmin>[1] = {}) {
  await mockAdmin(page, state)
  const puts: unknown[] = []
  await page.route('**/api/admin/tab-bar', (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: saved })
    saved = r.request().postDataJSON()
    puts.push(saved)
    return r.fulfill({ status: 204 })
  })
  await page.goto('/admin/')
  await toLiveHome(page)
  return puts
}

test('with nothing in "More", 編輯分頁 is in the bar; pinning and order are saved and shown', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await unbuild(page, '/chat-filter')
  const puts = await openWithTabBar(page, null, chatOff)
  await expect(more(page)).toBeHidden()
  await tabs(page).getByRole('button', { name: zh.nav.editDirect, exact: true }).click()
  const editor = page.getByRole('dialog', { name: zh.nav.editor.title })
  await editor.getByRole('checkbox', { name: zh.nav.groups.viewers, exact: true }).uncheck()
  await editor.getByRole('button', { name: `${zh.arrange.earlier}：${zh.nav.groups.media}` }).click()
  await editor.getByRole('button', { name: zh.nav.editor.save }).click()
  await expect(editor).toBeHidden()
  await expect.poll(() => puts).toEqual([{ groups: ['home', 'song', 'chat', 'media', 'interact'], position: 'top' }])

  // 聊天 is turned off: it keeps its place in the bar as a grey tab, not a link.
  const order = await tabs(page).getByRole('link').allTextContents()
  expect(order.map((t) => t.trim())).toEqual(['home', 'song', 'media', 'interact'].map((g) => zh.nav.groups[g]))
  await expect(greyTab(page, 'chat')).toBeVisible()
  await expect(more(page)).toBeVisible()
  await more(page).click()
  const items = page.locator('#tabs-more').getByRole('menuitem')
  await expect(items).toHaveText([zh.nav.groups.viewers, zh.nav.edit])
})

/** How far the last shown item ("More" or 編輯分頁) reaches past the tab bar's content box, in pixels. */
const lastItemOverflow = (page: Page) =>
  tabs(page).evaluate((nav) => {
    const right = nav.getBoundingClientRect().right - parseFloat(getComputedStyle(nav).paddingRight)
    const items = [...nav.children].filter((el) => el.matches('a, button') && (el as HTMLElement).offsetWidth > 0)
    return items.at(-1)!.getBoundingClientRect().right - right
  })

for (const position of ['top', 'bottom']) {
  test(`at any width the ${position} tab bar keeps "More" or 編輯分頁 whole`, async ({ page }) => {
    await page.setViewportSize({ width: 1400, height: 800 })
    await openWithTabBar(page, { groups: ['home', 'song', 'chat', 'interact', 'media', 'viewers'], position })
    for (let width = 1400; width >= 600; width -= 5) {
      await page.setViewportSize({ width, height: 800 })
      await expect.poll(() => lastItemOverflow(page), `${width}px`).toBeLessThanOrEqual(0.5)
    }
  })
}

test('the tab bar can sit at the bottom, also after a restart, and restoring the defaults puts it back', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  const puts = await openWithTabBar(page, { groups: ['home', 'song', 'chat', 'interact', 'media', 'viewers'], position: 'bottom' })
  const box = (await tabs(page).boundingBox())!
  expect(Math.round(box.y + box.height)).toBe(800)
  // The home drawer ends above the bar, so its bottom row stays reachable.
  await page.locator('[data-drawer-tile]').first().click()
  const drawer = page.locator('.drawer-aside:visible')
  const barTop = (await page.locator('#bottom-tabs').boundingBox())!.y
  await expect.poll(async () => { const d = (await drawer.boundingBox())!; return d.y + d.height }).toBeLessThanOrEqual(barTop + 0.5)
  await tab(page, 'chat').click()
  await expect(page).toHaveURL(/\/admin\/chat-log$/)

  await tabs(page).getByRole('button', { name: zh.nav.editDirect, exact: true }).click()
  await page.getByRole('dialog', { name: zh.nav.editor.title }).getByRole('button', { name: zh.nav.editor.restore }).click()
  await expect.poll(() => puts).toEqual([null])
  await expect.poll(async () => Math.round((await tabs(page).boundingBox())!.y)).toBeLessThan(200)
})

test('scrollbars set no width (so WebView2 keeps its overlay ones) and use the theme colours, while the tab rows still hide theirs', async ({ page }) => {
  await openAdmin(page)
  await page.goto('/admin/rewards')
  await expect(page.locator('.page-tabs')).toBeVisible()
  const look = (sel: string) => page.locator(sel).first().evaluate((el) => [getComputedStyle(el).scrollbarWidth, getComputedStyle(el).scrollbarColor])
  const [width, color] = await look('html')
  // No `thin`: a set width may bring back the classic scrollbars instead of WebView2's overlay ones (#930).
  expect(width).toBe('auto')
  // The theme's surface colour on a transparent track, never the system default (`auto`).
  expect(color).not.toBe('auto')
  expect(color).toContain('rgba(0, 0, 0, 0)')
  expect((await look('main'))[0]).toBe('auto')
  expect((await look('.page-tabs'))[0]).toBe('none')
  expect((await look('.sub-tabs'))[0]).toBe('none')
})

for (const [theme, alpha] of [['lavender', 0.5], ['mocha', 0.5], ['daylight', 0.125], ['contrast-light', 0.125]] as const) {
  test(`once the page scrolls, the app bar's shadow is ${alpha === 0.5 ? 'as dark as before' : 'a quarter as dark'} (${theme})`, async ({ page }) => {
    await mockAdmin(page)
    await page.route('**/api/admin/theme', (r) => r.fulfill({ json: theme }))
    await page.goto('/admin/rewards')
    const bar = page.getByRole('banner')
    await expect(bar).toBeVisible()
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme ?? 'lavender')).toBe(theme)
    // Scrolled again on each try: the page may still be settling when the first scroll lands.
    await expect
      .poll(() =>
        page.evaluate(() => {
          document.body.style.minHeight = '300vh'
          window.scrollTo(0, 200)
          window.dispatchEvent(new Event('scroll'))
          return document.querySelector('.app-bar')!.classList.contains('scrolled')
        }),
      )
      .toBe(true)
    // The second layer is the drop shadow (the first is the hairline).
    const shadow = await bar.evaluate((el) => getComputedStyle(el).boxShadow)
    const drop = shadow.split(/,(?![^(]*\))/)[1]
    expect(Number(drop.match(/rgba\(0, 0, 0, ([\d.]+)\)/)?.[1]), shadow).toBeCloseTo(alpha, 3)
  })
}

for (const theme of THEME_IDS) {
  test(`the current sub-tab's text has at least 4.5:1 contrast (${theme})`, async ({ page }) => {
    await mockAdmin(page)
    await page.route('**/api/admin/theme', (r) => r.fulfill({ json: theme }))
    await page.goto('/admin/rewards')
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme ?? 'lavender')).toBe(theme)
    const current = page.locator('.sub-tabs a[aria-current]')
    await expect(current).toBeVisible()
    // WCAG 2 contrast of the text on the tab's own (opaque) fill; a canvas turns any CSS colour into sRGB bytes. Polled:
    // a colour transition may still run from the default theme.
    const ratio = () => current.evaluate((el) => {
      const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!
      const lum = (css: string) => {
        ctx.clearRect(0, 0, 1, 1)
        ctx.fillStyle = css
        ctx.fillRect(0, 0, 1, 1)
        const c = [...ctx.getImageData(0, 0, 1, 1).data.slice(0, 3)].map((v) => v / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))
        return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
      }
      const s = getComputedStyle(el)
      const [a, b] = [lum(s.color), lum(s.backgroundColor)].sort((x, y) => y - x)
      return (a + 0.05) / (b + 0.05)
    })
    await expect.poll(ratio).toBeGreaterThanOrEqual(4.5)
  })
}

test('the page icon is as tall as the title block, the page tabs have room, and the selected tab is bold without moving the row', async ({ page }) => {
  await openAdmin(page)
  await page.setViewportSize({ width: 1280, height: 900 })
  // 頻道點數 always has a status line (its rewards) and page tabs.
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [] }))
  await page.goto('/admin/rewards')
  const tabs = page.locator('.page-tabs')
  await expect(tabs).toBeVisible()
  const m = await page.evaluate(() => {
    const box = (sel: string) => document.querySelector(sel)!.getBoundingClientRect()
    const [badge, heading, row] = [box('.page-header .badge'), box('.page-header .heading'), box('.page-tabs')]
    const top = document.querySelector('main > .page-top')!
    const next = [...top.parentElement!.children].slice([...top.parentElement!.children].indexOf(top) + 1).find((el) => (el as HTMLElement).offsetHeight > 0)!
    const selected = document.querySelector<HTMLElement>('.page-tabs [aria-current]')!
    const status = box('.page-header .status')
    return {
      iconEdges: Math.abs(badge.top - heading.top) <= 2 && Math.abs(badge.bottom - heading.bottom) <= 2,
      square: Math.abs(badge.width - badge.height) <= 1,
      statusToTabs: row.top - status.bottom,
      tabsToContent: next.getBoundingClientRect().top - row.bottom,
      line: getComputedStyle(selected).borderBottomWidth,
      weight: getComputedStyle(selected).fontWeight,
    }
  })
  expect(m.iconEdges).toBe(true)
  expect(m.square).toBe(true)
  expect(m.statusToTabs).toBeGreaterThanOrEqual(12)
  expect(m.tabsToContent).toBeGreaterThanOrEqual(16)
  expect(m.line).toBe('3px')
  expect(m.weight).toBe('600')

  // Picking another tab moves the bold text, but no tab grows or shrinks.
  const widths = () => tabs.locator('a').evaluateAll((as) => as.map((a) => Math.round(a.getBoundingClientRect().width * 2) / 2))
  const before = await widths()
  const other = tabs.locator('a:not([aria-current])').first()
  const name = (await other.textContent())!.trim()
  await other.click()
  await expect(tabs.locator('a[aria-current]')).toHaveText(name)
  expect(await widths()).toEqual(before)
})

test('narrowing the window scrolls the sub-tabs and the settings menu to the current one', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page)
  for (const [path, current] of [['/polls', '.sub-tabs [aria-current]'], ['/settings/about', '.settings-menu [aria-current]']]) {
    await page.setViewportSize({ width: 1280, height: 800 })
    await page.goto(`/admin${path}`)
    await expect(page.locator(current)).toBeVisible()
    // Settled first, so the page's own first scroll to the tab cannot stand in for the one after the resize.
    await page.waitForLoadState('networkidle')
    await page.setViewportSize({ width: 390, height: 800 })
    // Measured, not toBeInViewport, which can still see the frame from before the resize.
    const inRow = () =>
      page.locator(current).evaluate((el) => {
        const row = el.closest('nav')!.getBoundingClientRect()
        const tab = el.getBoundingClientRect()
        return row.width <= 390 && tab.left >= row.left - 0.5 && tab.right <= row.right + 0.5
      })
    await expect.poll(inRow, path).toBe(true)
  }
})
