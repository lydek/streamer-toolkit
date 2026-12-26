// Phones and narrow windows: the phone layout applies on a phone, and the app bar keeps to two rows, API mocked.
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, scrollsSideways, zh } from './fixtures'

/** Opens home at its fullest: Twitch live, OBS streaming and recording while reconnecting (phones show the warning),
 *  and chat docked (340px) wherever the window is wide enough for it. */
async function openLive(page: Page) {
  await mockAdmin(page)
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
  const startedAt = new Date(Date.now() - 3600_000).toISOString()
  const event = (type: string, source: string, payload: unknown) => [{ id: type, type, version: 1, seq: 1, occurredAt: '', source, payload }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: {
          'chat.message': [], 'presentation.queue': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
          // OBS reconnecting: phones show the connection warning too.
          'obs.status': event('obs.status', 'obs', { state: 'reconnecting' }),
          'obs.state': event('obs.state', 'obs', { scene: 'Live', scenes: [], inputs: [], streaming: true, recording: true }),
          'stream.status': event('stream.status', 'twitch', { state: 'live', startedAt, viewers: 42 }),
        },
      }),
    ),
  )
  await page.goto('/admin/')
  await expect(page.getByRole('banner').locator('.live-pill')).toBeVisible()
}

/** The app bar's top line: its visible items grouped into rows by where they start, each row left to right. */
const barRows = (page: Page) =>
  page.locator('.bar-top').evaluate((top) => {
    const items = [...top.querySelectorAll<HTMLElement>(':scope > .brand, :scope > .bar-status > *, :scope > .bar-tools > *')]
      .filter((e) => e.offsetParent)
      // The live pill opens the connections, but it is the status line, which may have its line to itself.
      .map((e) => ({ box: e.getBoundingClientRect(), button: e.matches('button:not(.live-pill)'), stop: e.matches('.estop') }))
      .sort((a, b) => a.box.top - b.box.top)
    const rows: (typeof items)[] = []
    for (const item of items) {
      const row = rows.at(-1)
      if (row && item.box.top - row.at(-1)!.box.top <= 12) row.push(item)
      else rows.push([item])
    }
    return rows.map((row) => row.sort((a, b) => a.box.left - b.box.left).map(({ button, stop }) => ({ button, stop })))
  })

/** Opens home with every small tile, so every name is checked; returns the names. */
async function openEveryTile(page: Page, textSize = 100) {
  const modules = ['chat', 'alerts', 'redemption', 'checkin', 'sound', 'scene', 'mixer', 'bgm', 'counter', 'screen-tools', 'stream-info', 'rewards', 'polls', 'bot', 'songs', 'clips', 'raids']
  const homeTiles = ['stats', 'queue', 'chat', 'alerts', 'feed', 'redemption', 'checkin', 'sound', 'scene', 'mixer', 'bgm', 'counter', 'screen-tools', 'rehearsal', 'image-sizes', 'stream-info', 'rewards', 'polls', 'commands', 'songs', 'credits', 'shoutouts', 'raids']
  await mockAdmin(page, { modules: modules.map((id) => ({ id, enabled: true, closed: false })), homeTiles })
  await page.route('**/api/admin/text-size', (r) => r.fulfill({ json: textSize }))
  await page.goto('/admin/')
  const names = page.locator('.tiles .tile:not(.number-layer) > .name')
  await expect(names).toHaveCount(homeTiles.length)
  return names
}

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true })

  test('the phone layout applies: the group tabs are a bottom bar', async ({ page }) => {
    await mockAdmin(page)
    await page.goto('/admin/')
    const tabs = page.getByRole('navigation', { name: zh.nav.label })
    await expect(tabs).toBeVisible()
    // Without a viewport meta tag the phone lays the page out 980px wide and the bottom bar never applies.
    expect(await page.evaluate(() => document.documentElement.clientWidth)).toBe(390)
    const box = (await tabs.boundingBox())!
    expect(Math.round(box.y + box.height)).toBe(844)
  })

  test('home tile names up to five characters stay on one line; at 320px they take at most two, with no sideways scroll', async ({ page }) => {
    const names = await openEveryTile(page)
    const wrapped = (max: number) =>
      names.evaluateAll(
        (els, max) =>
          els
            .filter((el) => {
              const range = document.createRange()
              range.selectNodeContents(el)
              return new Set([...range.getClientRects()].map((r) => Math.round(r.top))).size > max
            })
            .map((el) => el.textContent),
        max,
      )
    // Eight characters, wider than half a phone at the text's size: the one name that takes two lines.
    expect(await wrapped(1)).toEqual([zh.features.rewards.name])
    await page.setViewportSize({ width: 320, height: 800 })
    expect(await wrapped(2)).toEqual([])
    expect(await scrollsSideways(page)).toBe(false)
    const tops = await page.locator('.tiles > li').evaluateAll((els) => els.slice(0, 2).map((el) => el.getBoundingClientRect().top))
    expect(tops[0]).toBe(tops[1])
    // Wider than a phone, two a row keeps the full padding.
    await page.setViewportSize({ width: 700, height: 800 })
    await expect(page.locator('.tiles .tile').first()).toHaveCSS('padding-left', '18px')
  })

  test('at 150% text size home tile names keep two characters or more a line, with no sideways scroll', async ({ page }) => {
    const names = await openEveryTile(page, 150)
    await expect(page.locator('html')).toHaveCSS('font-size', '24px')
    /** Each name's characters per line. */
    const lines = await names.evaluateAll((els) =>
      els.map((el) => {
        const text = el.firstChild!
        const rows = new Map<number, number>()
        for (let i = 0; i < text.textContent!.length; i++) {
          const range = document.createRange()
          range.setStart(text, i)
          range.setEnd(text, i + 1)
          const top = Math.round(range.getBoundingClientRect().top)
          rows.set(top, (rows.get(top) ?? 0) + 1)
        }
        return { name: el.textContent!, rows: [...rows.values()] }
      }),
    )
    expect(lines.filter((l) => l.rows.some((n) => n < 2))).toEqual([])
    expect(lines.find((l) => l.name === zh.features.rewards.name)!.rows.length).toBeLessThanOrEqual(3)
    expect(await scrollsSideways(page)).toBe(false)
  })

  test('a pre-stream check keeps its fix link on one line', async ({ page }) => {
    await mockAdmin(page)
    await page.goto('/admin/')
    const fixes = page.locator('.checks .fix')
    await expect(fixes.first()).toBeVisible()
    // The lines its text takes; the icon of a pill is not text.
    const lines = await fixes.evaluateAll((els) =>
      els.map((el) => {
        const tops = [...el.childNodes]
          .filter((n) => n.nodeType === Node.TEXT_NODE && n.textContent!.trim())
          .flatMap((n) => {
            const range = document.createRange()
            range.selectNodeContents(n)
            return [...range.getClientRects()].map((r) => Math.round(r.top))
          })
        return new Set(tops).size
      }),
    )
    expect(lines).toEqual(lines.map(() => 1))
  })

  test("the card style's stamps per row field keeps its controls inside it", async ({ page }) => {
    await mockAdmin(page)
    const style = { preset: 'simple', background_color: '#181624', stamp_color: '#d8b7ff', per_row: 10, title: '', description: '', animation: 'slide', show_repeat: false }
    await page.route('**/api/admin/checkin/card-style', (r) => r.fulfill({ json: style }))
    await page.route('**/api/admin/checkin/packs', (r) => r.fulfill({ json: [] }))
    await page.goto('/admin/card-style')
    const input = page.locator('#cs-per-row')
    await expect(input).toHaveText(zh.cardStyle.perRowOption.replace('{n}', '10').replace('{rows}', '1'))
    // How far below the input each of its buttons reaches.
    const below = await input.evaluate((el) =>
      [...el.parentElement!.querySelectorAll('button, .p-select-dropdown')].map((b) => Math.max(0, Math.round(b.getBoundingClientRect().bottom - el.getBoundingClientRect().bottom))),
    )
    expect(below).toEqual([0])
  })
})

for (const [width, height, lines] of [
  [1440, 900, 1],
  [1366, 768, 1],
  [1280, 720, 1],
  [1100, 768, 2],
  [1024, 768, 1],
  [800, 800, 2],
  [390, 844, 2],
  [360, 800, 2],
  [320, 800, 2],
]) {
  test(`at ${width}px the app bar takes ${lines} row(s), the tools beside the name and the stop last`, async ({ page }) => {
    await page.setViewportSize({ width, height })
    await openLive(page)
    if (width >= 1100) await expect(page.getByRole('complementary', { name: zh.dock.title })).toBeVisible()
    if (width < 600) await expect(page.getByRole('banner').locator('.problem')).toBeVisible()
    const rows = await barRows(page)
    expect(rows).toHaveLength(lines)
    expect(rows[0].at(-1)?.stop).toBe(true)
    // No button ends up alone on a row.
    for (const row of rows) if (row.some((i) => i.button)) expect(row.length).toBeGreaterThan(1)
    const settings = page.getByRole('banner').getByRole('button', { name: zh.settings.title, exact: true })
    const brand = page.getByRole('banner').locator('.brand')
    const [s, b] = await Promise.all([settings.boundingBox(), brand.boundingBox()])
    // Settings shares the first row with the name instead of falling to a row of its own.
    expect(Math.abs(s!.y + s!.height / 2 - (b!.y + b!.height / 2))).toBeLessThan(12)
  })
}

test('the logo is the solid square at every width, the name beside it from phone width up', async ({ page }) => {
  await mockAdmin(page)
  await page.goto('/admin/')
  const logo = page.getByRole('banner').locator('.brand .logo')
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 800 })
    await expect(logo).toBeVisible()
    const box = (await logo.boundingBox())!
    expect(Math.round(box.width)).toBe(Math.round(box.height))
  }
})

test('the update banner keeps its icon, text and buttons in one row when wide and wraps without sideways scroll at 320px', async ({ page }) => {
  await mockAdmin(page, { update: { current: '0.1.0', available: '0.2.0', check: true, can_check: true } })
  await page.goto('/admin/')
  const banner = page.getByRole('region', { name: zh.update.available.replace('{version}', '0.2.0') })
  await expect(banner).toBeVisible()
  await page.setViewportSize({ width: 1440, height: 800 })
  const tops = async () =>
    banner.evaluate((el) => [...el.children].map((c) => Math.round(c.getBoundingClientRect().top + c.getBoundingClientRect().height / 2)))
  const wide = await tops()
  expect(Math.max(...wide) - Math.min(...wide)).toBeLessThan(12)
  await page.setViewportSize({ width: 320, height: 800 })
  expect(await scrollsSideways(page)).toBe(false)
})

test('on a short window the update notice is one line, so the tiles start higher; taller windows keep two', async ({ page }) => {
  await mockAdmin(page, { update: { current: '0.1.0', available: '0.2.0', check: true, can_check: true } })
  await page.goto('/admin/')
  const heading = page.getByRole('heading', { name: zh.update.available.replace('{version}', '0.2.0') })
  const version = page.getByText(zh.update.current.replace('{version}', '0.1.0'))
  const offset = async () => {
    const [h, v] = await Promise.all([heading.boundingBox(), version.boundingBox()])
    return v!.y - h!.y
  }
  await page.setViewportSize({ width: 1366, height: 768 })
  await expect(heading).toBeVisible()
  expect(await offset()).toBeLessThan(12)
  await page.setViewportSize({ width: 1440, height: 900 })
  expect(await offset()).toBeGreaterThan(12)
})

test('on a phone the current sub-tab and page tab scroll into their rows, and the page does not move', async ({ page }) => {
  const modules = ['chat', 'scene', 'bgm', 'sound', 'screen-tools', 'warnings'].map((id) => ({ id, enabled: true, closed: false }))
  await mockAdmin(page, { modules })
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/overlay-look')
  for (const row of [page.locator('.sub-tabs'), page.locator('.page-tabs')]) {
    await expect(row.locator('[aria-current]')).toBeVisible()
    const shows = () =>
      row.evaluate((el) => {
        const r = el.getBoundingClientRect()
        const c = el.querySelector('[aria-current]')!.getBoundingClientRect()
        return { scrolled: el.scrollLeft > 0, inside: c.left >= r.left - 1 && c.right <= r.right + 1 }
      })
    await expect.poll(shows).toEqual({ scrolled: true, inside: true })
  }
  expect(await page.evaluate(() => window.scrollY)).toBe(0)
})

test('at 320px the sub-tab 揪團與推薦頻道 stays one line inside its row, with no sideways scroll', async ({ page }) => {
  await mockAdmin(page, { modules: ['chat', 'clips', 'raids'].map((id) => ({ id, enabled: true, closed: false })) })
  await page.setViewportSize({ width: 320, height: 700 })
  await page.goto('/admin/shoutouts')
  const row = page.locator('.sub-tabs')
  const tab = row.getByRole('link', { name: zh.nav.categories.raids })
  await expect(tab).toHaveAttribute('aria-current', /.+/)
  await expect
    .poll(() =>
      tab.evaluate((a) => {
        const r = a.parentElement!.closest('.sub-tabs')!.getBoundingClientRect()
        const c = a.getBoundingClientRect()
        // Each line of the label's text is its own rect: one row of tops means no wrap.
        const text = document.createRange()
        text.selectNodeContents(a)
        const tops = new Set([...text.getClientRects()].filter((t) => t.width > 0).map((t) => Math.round(t.top + t.height / 2)))
        return { inside: c.left >= r.left - 1 && c.right <= r.right + 1, oneLine: tops.size === 1 }
      }),
    )
    .toEqual({ inside: true, oneLine: true })
  expect(await scrollsSideways(page)).toBe(false)
})

test('on a phone the page tab row follows a tab switch inside one page (music player, playlists, library)', async ({ page }) => {
  await mockAdmin(page, { modules: ['chat', 'bgm'].map((id) => ({ id, enabled: true, closed: false })) })
  await page.setViewportSize({ width: 320, height: 700 })
  await page.goto('/admin/music-library')
  const row = page.locator('.page-tabs')
  const player = row.getByRole('link', { name: zh.nav.pageTabs.musicPlayer })
  const inside = () =>
    row.evaluate((el) => {
      const r = el.getBoundingClientRect()
      const c = el.querySelector('[aria-current]')!.getBoundingClientRect()
      return c.left >= r.left - 1 && c.right <= r.right + 1
    })
  // Scrolled to the far end, the first tab (播放) is out of view on the left.
  await row.evaluate((el) => el.scrollTo({ left: el.scrollWidth }))
  expect(await player.evaluate((a) => a.getBoundingClientRect().left < a.parentElement!.getBoundingClientRect().left)).toBe(true)
  // The same page component stays mounted for the switch; a click without focus keeps the browser from scrolling.
  await player.evaluate((a: HTMLElement) => a.click())
  await expect(page).toHaveURL(/\/admin\/music$/)
  await expect.poll(inside).toBe(true)
})
