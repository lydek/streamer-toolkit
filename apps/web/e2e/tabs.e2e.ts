// The app bar: the path of a desktop window, a phone's group tabs, categories and "More", and the page tabs
// (docs/decisions.md 管理 UI 版面), with the API mocked.
import { type Page, expect, test } from '@playwright/test'
import { THEME_IDS } from '../src/admin/themes'
import { chatFilterSettings, mockAdmin, openAdmin, pathList, pathPart, pickPath, scrollsSideways, toLiveHome, zh, twitchStatus } from './fixtures'

/** The path of a desktop window, or a phone's bottom bar. */
const tabs = (page: Page) => page.getByRole('navigation', { name: zh.nav.label })
const tab = (page: Page, group: string) => tabs(page).getByRole('link', { name: zh.nav.groups[group] })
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

test('the path says where you are and reaches every group, category and page', async ({ page }) => {
  await openAdmin(page)
  // A group without categories lists its pages in the second part.
  await expect(pathPart(page, 0)).toHaveText(zh.nav.groups.home)
  await expect(pathPart(page, 1)).toHaveText(zh.nav.groups.home)

  // A group goes to its first built page (tabs.test.ts covers skipping unbuilt ones). The last part and the page tab
  // under the title mark the page.
  await pickPath(page, 0, zh.nav.groups.chat)
  await expect(page).toHaveURL(/\/admin\/chat-log$/)
  await expect(pathPart(page, 0)).toHaveText(zh.nav.groups.chat)
  await expect(pathPart(page, 1)).toHaveText(zh.nav.categories.chatroom)
  await expect(pathPart(page, 2)).toHaveText(zh.pages.chatLog.name)
  await expect(pageTab(page, 'chatroom', zh.pages.chatLog.name)).toHaveAttribute('aria-current', 'page')

  await pickPath(page, 0, zh.nav.groups.interact)
  await expect(page).toHaveURL(/\/admin\/alerts$/)
  await expect(pageTab(page, 'alerts', zh.nav.pageTabs.alertTemplates)).toHaveAttribute('aria-current', 'page')

  // A category goes back to the page last seen in it.
  await pickPath(page, 1, zh.nav.categories.checkin)
  await expect(page).toHaveURL(/\/admin\/checkin$/)
  await pickPath(page, 2, zh.pages.cardStyle.name)
  await expect(page).toHaveURL(/\/admin\/card-style$/)
  await pathPart(page, 2).click()
  await expect(pathList(page).locator('[aria-current="page"]')).toHaveText(zh.pages.cardStyle.name)
  await page.keyboard.press('Escape')
  await pickPath(page, 1, zh.nav.categories.points)
  await expect(page).toHaveURL(/\/admin\/rewards$/)
  await pickPath(page, 1, zh.nav.categories.checkin)
  await expect(page).toHaveURL(/\/admin\/card-style$/)

  // A group goes back to the page last seen in it.
  await pickPath(page, 0, zh.nav.groups.media)
  await expect(page).toHaveURL(/\/admin\/scenes$/)
  await pickPath(page, 0, zh.nav.groups.interact)
  await expect(page).toHaveURL(/\/admin\/card-style$/)

  await pickPath(page, 0, zh.nav.groups.home)
  await expect(page).toHaveURL(/\/admin\/$/)
})

test('the path works from the keyboard: Enter opens a list with the focus in it, Esc goes back, Tab past its end closes it', async ({ page }) => {
  await openAdmin(page)
  await pathPart(page, 0).focus()
  await page.keyboard.press('Enter')
  const links = pathList(page).getByRole('link')
  await expect(links.first()).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(pathList(page)).toHaveCount(0)
  await expect(pathPart(page, 0)).toBeFocused()

  await page.keyboard.press('Enter')
  for (let i = await links.count(); i > 0; i--) await page.keyboard.press('Tab')
  // The next part of the path: still in the bar, so the list stays; past the path it closes.
  await expect(pathPart(page, 1)).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(pathList(page)).toHaveCount(0)

  await pathPart(page, 0).focus()
  await page.keyboard.press('Enter')
  await page.keyboard.press('Tab')
  await page.keyboard.press('Tab')
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/\/admin\/chat-log$/)
  await expect(pathPart(page, 0)).toBeFocused()
})

// The longest path: 觀眾 / 揪團與推薦頻道 / a page of it.
for (const width of [600, 768, 1024, 1280, 1920]) {
  test(`the path and its lists stay inside a ${width}px window, also at 150% text`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 })
    await mockAdmin(page, { modules: ['chat', 'clips', 'raids'].map((id) => ({ id, enabled: true, closed: false })) })
    await page.goto('/admin/shoutouts')
    // The bar shows home's path until the page is found.
    await expect(page.getByRole('heading', { level: 1, name: zh.pages.shoutouts.name })).toBeVisible()
    for (const size of ['16px', '24px']) {
      await page.evaluate((s) => (document.documentElement.style.fontSize = s), size)
      await expect(pathPart(page, 1)).toBeVisible()
      expect(await scrollsSideways(page), size).toBe(false)
      // A bar short of room leaves out the last part: the page tabs under the title have the same pages.
      const last = await pathPart(page, 2).isVisible()
      if (!last) await expect(page.locator('.page-tabs [aria-current="page"]')).toBeVisible()
      if (width >= 1280) expect(last, size).toBe(true)
      for (const i of last ? [0, 1, 2] : [0, 1]) {
        await pathPart(page, i).click()
        const box = (await pathList(page).boundingBox())!
        expect(box.x, `part ${i}, ${size}`).toBeGreaterThanOrEqual(0)
        expect(box.x + box.width, `part ${i}, ${size}`).toBeLessThanOrEqual(width)
        expect(await scrollsSideways(page), `part ${i}, ${size}`).toBe(false)
        await page.keyboard.press('Escape')
      }
    }
  })
}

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

test('on a phone 更多 holds the groups past the first four, also at large text', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 640 })
  await unbuild(page, '/chat-filter', '/chat-filter-log')
  await openAdmin(page, chatOff)
  // 聊天, turned off so it has no page to open, saved last in the bar, so it is one of those in 更多.
  await page.route('**/api/admin/tab-bar', (r) => r.fulfill({ json: { groups: ['home', 'song', 'interact', 'media', 'viewers', 'chat'] } }))
  await page.reload()
  await toLiveHome(page)
  await page.evaluate(() => (document.documentElement.style.fontSize = '32px'))
  await expect(more(page)).toBeVisible()
  expect(await scrollsSideways(page)).toBe(false)
  const visible = await tabs(page).locator('[data-group-tab]:visible').count()
  expect(visible).toBe(4)
  await more(page).click()
  // The last item of 更多 is always 「調整分頁」.
  const items = page.locator('#tabs-more').getByRole('menuitem').filter({ hasNotText: zh.nav.edit })
  expect(visible + (await items.count())).toBe(Object.keys(zh.nav.groups).length)
  // A group with no page to open (聊天) is in 更多 too, but greyed; a usable one opens.
  await expect(items.filter({ hasText: zh.nav.groups.chat })).toHaveAttribute('aria-disabled', 'true')
  await expect(items.filter({ hasText: zh.nav.groups.chat })).toHaveAttribute('title', zh.home.unbuilt)
  await page.locator('#tabs-more [role="menuitem"]:not([aria-disabled="true"])').filter({ hasNotText: zh.nav.edit }).last().click()
  await expect(more(page)).toHaveClass(/current/)
})

test('away from home, a status light goes to its section of settings', async ({ page }) => {
  await openAdmin(page)
  await pickPath(page, 0, zh.nav.groups.chat)
  // Until the chat page has loaded the route is still home, where the light opens the drawer instead.
  await expect(page).toHaveURL(/\/admin\/chat-log$/)
  await page.getByRole('button', { name: /^OBS：/ }).click()
  await expect(page).toHaveURL(/\/admin\/settings\/connections#obs$/)
  await expect(page.getByRole('heading', { name: zh.settings.streamingSoftware })).toBeFocused()

  // Already in that section: Twitch, then OBS again, each lands on its own heading.
  await page.getByRole('button', { name: /^Twitch：/ }).click()
  await expect(page).toHaveURL(/#twitch$/)
  await expect(page.getByRole('heading', { name: 'Twitch', exact: true })).toBeFocused()
  await page.getByRole('button', { name: /^OBS：/ }).click()
  await expect(page).toHaveURL(/#obs$/)
  await expect(page.getByRole('heading', { name: zh.settings.streamingSoftware })).toBeFocused()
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
            'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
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
        payload: { 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [status], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] },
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
  await unbuild(page, '/chat-filter', '/chat-filter-log')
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
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [obs], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'twitch.status': [twitchStatus({ client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } })] } })),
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
  await page.setViewportSize({ width: 590, height: 700 })
  await openAdmin(page)
  await tab(page, 'chat').click()
  const sub = page.getByRole('navigation', { name: zh.nav.sub })
  await expect(sub).toHaveClass(/at-end/)
  await page.evaluate(() => (document.documentElement.style.fontSize = '64px'))
  await expect(sub).not.toHaveClass(/at-end/)
  const rows = await sub.getByRole('link').evaluateAll((els) => new Set(els.map((e) => Math.round(e.getBoundingClientRect().top))).size)
  expect(rows).toBe(1)
})

test('a group or a category with no page to open is grey in the path and goes nowhere, and an unbuilt URL leads home', async ({ page }) => {
  await unbuild(page, '/chat-filter', '/chat-filter-log', '/viewers', '/roles')
  await openAdmin(page, chatOff)
  const grey = (name: string) => pathList(page).locator('[aria-disabled="true"]', { hasText: name })
  await pathPart(page, 0).click()
  await expect(grey(zh.nav.groups.chat)).toHaveAttribute('title', zh.home.unbuilt)
  await expect(pathList(page).getByRole('link', { name: zh.nav.groups.chat })).toHaveCount(0)
  await pathList(page).getByRole('link', { name: zh.nav.groups.viewers }).click()
  await expect(page).toHaveURL(/\/admin\/leaderboard$/)
  // A category whose only pages are not built yet is grey too.
  await pathPart(page, 1).click()
  await expect(grey(zh.nav.categories.viewers)).toBeVisible()
  await expect(pathList(page).getByRole('link', { name: zh.nav.categories.viewers })).toHaveCount(0)
  await page.goto('/admin/outfits')
  await expect(page).toHaveURL(/\/admin\/$/)
})

test('a grey tile for a feature not built yet is no link or button, and the skip link passes it', async ({ page }) => {
  // Every tile of the design is built by now, so a made-up unbuilt one is added as the app loads its tile list.
  await page.route('**/src/admin/tiles.ts*', async (r) => {
    const res = await r.fetch()
    const tile = "\nTILES.push({ id: 'made-up', icon: 'pi pi-flag', unbuilt: { label: 'pages.goals.name' } })"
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

test('調整分頁, in 更多 on a phone, pins groups and sets their order, and gives the defaults back', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 })
  await unbuild(page, '/chat-filter', '/chat-filter-log')
  const puts = await openWithTabBar(page, null, chatOff)
  const edit = async () => {
    await more(page).click()
    await page.locator('#tabs-more').getByRole('menuitem', { name: zh.nav.edit }).click()
  }
  await edit()
  const editor = page.getByRole('dialog', { name: zh.nav.editor.title })
  await expect(editor).toContainText(zh.nav.editor.phone)
  await editor.getByRole('checkbox', { name: zh.nav.groups.viewers, exact: true }).uncheck()
  await editor.getByRole('button', { name: `${zh.arrange.earlier}：${zh.nav.groups.media}` }).click()
  await editor.getByRole('button', { name: `${zh.arrange.earlier}：${zh.nav.groups.media}` }).click()
  await editor.getByRole('button', { name: zh.nav.editor.save }).click()
  await expect(editor).toBeHidden()
  await expect.poll(() => puts).toEqual([{ groups: ['home', 'song', 'media', 'chat', 'interact'] }])

  // 聊天 is turned off: it keeps its place in the bar as a grey tab, not a link.
  const order = await tabs(page).getByRole('link').allTextContents()
  expect(order.map((t) => t.trim())).toEqual(['home', 'song', 'media'].map((g) => zh.nav.groups[g]))
  await expect(greyTab(page, 'chat')).toBeVisible()
  await more(page).click()
  const items = page.locator('#tabs-more').getByRole('menuitem')
  await expect(items).toHaveText([zh.nav.groups.interact, zh.nav.groups.viewers, zh.nav.edit])
  await page.keyboard.press('Escape')

  // The bar as saved, also after a restart.
  await page.reload()
  await expect(tabs(page).getByRole('link')).toHaveText(['home', 'song', 'media'].map((g) => zh.nav.groups[g]))
  await edit()
  await editor.getByRole('button', { name: zh.nav.editor.restore }).click()
  await expect.poll(() => puts.at(-1)).toBe(null)
  await expect(tabs(page).getByRole('link')).toHaveText(['home', 'song', 'interact'].map((g) => zh.nav.groups[g]))
})

test('at any phone width the tab bar keeps 更多 whole', async ({ page }) => {
  await page.setViewportSize({ width: 599, height: 800 })
  await openWithTabBar(page, { groups: ['home', 'song', 'chat', 'interact', 'media', 'viewers'] })
  // How far 更多 reaches past the bar's content box, in pixels.
  const overflow = () =>
    tabs(page).evaluate((nav) => {
      const right = nav.getBoundingClientRect().right - parseFloat(getComputedStyle(nav).paddingRight)
      return nav.querySelector('.more')!.getBoundingClientRect().right - right
    })
  for (let width = 599; width >= 320; width -= 9) {
    await page.setViewportSize({ width, height: 800 })
    await expect.poll(overflow, `${width}px`).toBeLessThanOrEqual(0.5)
  }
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
  await page.setViewportSize({ width: 390, height: 800 })
  await expect(page.locator('.sub-tabs')).toBeVisible()
  expect((await look('.sub-tabs'))[0]).toBe('none')
})

for (const [theme, alpha] of [['quiet', 0.5], ['studio-warm', 0.5], ['daylight', 0.125], ['contrast-light', 0.125]] as const) {
  test(`once the page scrolls, the app bar's shadow is ${alpha === 0.5 ? 'as dark as before' : 'a quarter as dark'} (${theme})`, async ({ page }) => {
    await mockAdmin(page)
    await page.route('**/api/admin/theme', (r) => r.fulfill({ json: theme }))
    await page.goto('/admin/rewards')
    const bar = page.getByRole('banner')
    await expect(bar).toBeVisible()
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe(theme)
    // Scrolled again on each try: the page may still be settling when the first scroll lands, and settling scrolls it
    // back. So the shadow is read in the same step as the class, not after it.
    let shadow = ''
    await expect
      .poll(async () => {
        shadow = await page.evaluate(() => {
          document.body.style.minHeight = '300vh'
          window.scrollTo(0, 200)
          window.dispatchEvent(new Event('scroll'))
          const el = document.querySelector('.app-bar')!
          return el.classList.contains('scrolled') ? getComputedStyle(el).boxShadow : ''
        })
        return shadow
      })
      .not.toBe('')
    // The second layer is the drop shadow (the first is the hairline).
    const drop = shadow.split(/,(?![^(]*\))/)[1]
    expect(Number(drop.match(/rgba\(0, 0, 0, ([\d.]+)\)/)?.[1]), shadow).toBeCloseTo(alpha, 3)
  })
}

for (const theme of THEME_IDS) {
  test(`the current sub-tab's text has at least 4.5:1 contrast (${theme})`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 800 })
    await mockAdmin(page)
    await page.route('**/api/admin/theme', (r) => r.fulfill({ json: theme }))
    await page.goto('/admin/rewards')
    await expect.poll(() => page.evaluate(() => document.documentElement.dataset.theme)).toBe(theme)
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
    // The sub-tabs are a phone's: they come with the narrower window.
    await expect(path === '/polls' ? pathPart(page, 0) : page.locator(current)).toBeVisible()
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

for (const [what, path, width, selector] of [
  ['a page tab', '/admin/song-list', 1280, '.page-tabs > a'],
  ['a settings link on a phone', '/admin/settings/profiles', 390, '.settings-menu a:visible'],
  ['the blocked words’ panel', '/admin/chat-filter', 1280, '.lists .p-tabpanel-active'],
] as const)
  test(`the focus ring of ${what} shows whole`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 })
    await openAdmin(page)
    await page.route('**/api/admin/chat-filter', (r) => r.fulfill({ json: chatFilterSettings }))
    await page.goto(path)
    const target = page.locator(selector).first()
    await expect(target).toBeVisible()
    await page.keyboard.press('Tab')
    await target.focus()
    await expect(target).toHaveCSS('outline-style', 'solid')
    // How far the ring reaches past what the nearest clipping parent shows, on any side.
    const past = await target.evaluate((el) => {
      const { outlineWidth, outlineOffset } = getComputedStyle(el)
      const o = parseFloat(outlineWidth) + parseFloat(outlineOffset)
      let clip = el.parentElement!
      while (getComputedStyle(clip).overflowX === 'visible') clip = clip.parentElement!
      const [r, c] = [el.getBoundingClientRect(), clip.getBoundingClientRect()]
      const [left, top] = [c.left + clip.clientLeft, c.top + clip.clientTop]
      return Math.max(left - (r.left - o), top - (r.top - o), r.right + o - (left + clip.clientWidth), r.bottom + o - (top + clip.clientHeight))
    })
    expect(past).toBeLessThanOrEqual(0.5)
  })

for (const [what, path, selector] of [
  ['categories', '/admin/redemptions', '.sub-tabs'],
  ['page tabs', '/admin/chat', '.page-tabs'],
  ['settings menu', '/admin/settings/profiles', '.settings-menu'],
] as const)
  test(`on a phone each of the ${what} the keyboard reaches comes wholly into view`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 })
    await openAdmin(page)
    await page.goto(path)
    const row = page.locator(selector)
    const links = row.locator('a:visible')
    await expect(links.first()).toBeVisible()
    await expect.poll(() => scrollsSideways(row)).toBe(true)
    const count = await links.count()
    await page.keyboard.press('Tab')
    await links.first().focus()
    const whole = async (i: number) => {
      await expect(links.nth(i)).toBeFocused()
      const [r, l] = await Promise.all([row.boundingBox(), links.nth(i).boundingBox()])
      expect(l!.x, `link ${i}`).toBeGreaterThanOrEqual(r!.x - 0.5)
      expect(l!.x + l!.width, `link ${i}`).toBeLessThanOrEqual(r!.x + r!.width + 0.5)
    }
    // There and back: the last ones hide past the right edge, the first ones then past the left.
    await whole(0)
    for (let i = 1; i < count; i++) {
      await page.keyboard.press('Tab')
      await whole(i)
    }
    for (let i = count - 2; i >= 0; i--) {
      await page.keyboard.press('Shift+Tab')
      await whole(i)
    }
  })
