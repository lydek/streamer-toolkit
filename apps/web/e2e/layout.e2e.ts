// Every built page across desktop, tablet, phone and narrow viewports: no horizontal overflow, no collapsed layout
// container (<40px), and no interactive control clipped off-screen. A child of a `.stack` column (style.css,
// `align-items: flex-start`) has only its content's width, so one that is (or holds) a size container has none and
// collapses to 0 (the Mixer rows and the scene items table did).
import { type Locator, type Page, expect, test } from '@playwright/test'
import { FEATURES } from '../src/admin/features'
import { mockAdmin, toLiveHome, zh } from './fixtures'
import { E2E_VIEWPORTS, collectLayoutIssues } from './layoutChecks'

const PAGES = [
  '/', '/setup', '/chat-log', '/chat', '/chat-window', '/chat-filter', '/chat-filter-log', '/alerts', '/alert-events', '/alert-log',
  '/redemptions', '/reward-playback', '/checkin', '/card-style', '/checkin-rules', '/sounds', '/scenes', '/modes',
  '/mixer', '/obs-sources', '/music', '/music-playlists', '/music-library', '/counters', '/marathon', '/rehearsal',
  '/leaderboard', '/viewers', '/roles', '/shoutouts', '/raids', '/credits', '/image-sizes', '/screen-tools',
  '/warnings', '/overlay-look', '/media', '/stream-info', '/rewards', '/polls', '/songs', '/song-list', '/song-rules',
  '/singing-booth', '/avatar', '/mic-avatar', '/commands', '/commands-other', '/timers', '/greetings',
  '/settings/general', '/settings/connections', '/settings/console', '/settings/features', '/settings/profiles',
  '/settings/hotkeys', '/settings/debug', '/settings/backup', '/settings/about',
]

const ALL_MODULES = [...new Set(FEATURES.flatMap((f) => (f.module ? [f.module] : [])))].map((id) => ({
  id,
  enabled: true,
  closed: false,
}))

const items = [
  { id: 1, source: '特效 Overlay', kind: 'browser_source', enabled: true, locked: false, x: 0, y: 0, width: 1920, height: 1080 },
  { id: 2, source: 'Mic', kind: 'wasapi_input_capture', enabled: true, locked: false },
]
const obs = {
  scene: 'Game',
  scenes: [{ name: 'Game', items }, { name: 'Opening', items: [] }],
  inputs: [{ name: 'Mic', global: true, scenes: [], volumeDb: -3, muted: false, monitor: 'off' }, { name: 'Game audio', global: false, scenes: ['Game'], volumeDb: -6, muted: false, monitor: 'off' }],
  streaming: true,
  recording: false,
}

// Once per test: routes and init scripts stack when registered again on the same page.
async function mock(page: Page, events: Record<string, unknown[]> = {}) {
  await mockAdmin(page, { modules: ALL_MODULES })
  const payload: Record<string, unknown[]> = { 'chat.message': [], 'obs.status': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] }
  payload['obs.state'] = [{ id: 'o', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: obs }]
  Object.assign(payload, events)
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload })))
}

/** How many lines the title's buttons, or those moved under the page tabs, take; 0 without any. */
const headerLines = (page: Page) =>
  page.evaluate(() => {
    const mids = [...document.querySelectorAll<HTMLElement>('.page-top .actions > button, .page-top .actions > a')]
      .filter((e) => e.offsetParent)
      .map((e) => e.getBoundingClientRect())
      .map((r) => r.top + r.height / 2)
      .sort((a, b) => a - b)
    return mids.filter((m, i) => !i || m - mids[i - 1]! > 12).length
  })

for (const path of PAGES) {
  test(`${path}: responsive layout stays intact across viewports`, async ({ page }) => {
    await mock(page)
    for (const [width, height] of E2E_VIEWPORTS) {
      // Load at each size: some layout reads the window width only at mount (pinTop.ts, ChatDock.vue).
      await page.setViewportSize({ width, height })
      await page.goto(`/admin${path}`)
      await page.locator('main').first().waitFor()
      // Let late data and the chat panel settle.
      await page.waitForTimeout(400)
      const issues = await collectLayoutIssues(page)
      expect(issues.overflow, `${path} at ${width}x${height} horizontal overflow (${issues.overflowPx}px)`).toBe(false)
      expect(issues.collapsed, `${path} at ${width}x${height} collapsed`).toEqual([])
      expect(issues.clipped, `${path} at ${width}x${height} clipped`).toEqual([])
      expect(await headerLines(page), `${path} at ${width}x${height} lines of header buttons`).toBeLessThanOrEqual(1)
    }
  })
}

test('a size container squeezed to 0px counts as collapsed', async ({ page }) => {
  await page.setContent('<main><div style="display: flex"><div class="squeezed" style="container-type: inline-size"><p>x</p></div></div></main>')
  expect((await collectLayoutIssues(page)).collapsed).toEqual(['div.squeezed("x") 0px'])
})

test('a button past the right edge counts as clipped, and a too-wide block as overflow', async ({ page }) => {
  await page.setViewportSize({ width: 400, height: 300 })
  await page.setContent(
    '<main><button style="position: relative; left: 420px">Far</button><div style="width: 600px; height: 1px"></div></main>',
  )
  const issues = await collectLayoutIssues(page)
  expect(issues.clipped).toEqual([expect.stringMatching(/^button\("Far"\) right=\d+>\d+$/)])
  expect(issues.overflow).toBe(true)
})

/** The widths of a choice's options, line by line, and the room its last line leaves empty at the end. */
const choiceLines = (choice: Locator) =>
  choice.evaluate((box) => {
    const lines = new Map<number, number[]>()
    for (const o of box.querySelectorAll<HTMLElement>('.p-togglebutton')) lines.set(o.offsetTop, [...(lines.get(o.offsetTop) ?? []), o.offsetWidth])
    const widths = [...lines.values()]
    return { widths, empty: box.clientWidth - widths.at(-1)!.reduce((a, b) => a + b, 0) }
  })

type Reading = Window & { reading: number }
/** Counts what the page is still reading, for `read`; before the page opens. */
const countReads = (page: Page) =>
  page.addInitScript(() => {
    const w = window as unknown as Reading
    const ask = window.fetch
    w.reading = 0
    window.fetch = async (...request) => {
      w.reading++
      try {
        const answer = await ask(...request)
        await answer.clone().arrayBuffer()
        return answer
      } finally {
        w.reading--
      }
    }
  })
/** Waits for everything asked for so far, and for it to be drawn. */
async function read(page: Page) {
  await page.waitForFunction(() => (window as unknown as Reading).reading === 0)
  await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))))
}

for (const [width, height] of [[1280, 900], [390, 844]] as const)
  test(`every home drawer holds its content at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height })
    await mock(page)
    await countReads(page)
    await page.goto('/admin/')
    await toLiveHome(page)
    const ids = await page.locator('[data-drawer-tile]').evaluateAll((tiles) => tiles.map((el) => (el as HTMLElement).dataset.drawerTile!))
    expect(ids).toEqual(expect.arrayContaining(['bgm', 'alerts']))
    const wide: string[] = []
    for (const id of ids) {
      await page.locator(`[data-drawer-tile="${id}"]`).click()
      const content = page.locator('.drawer-content')
      await expect(content).toBeVisible()
      await read(page)
      if (await content.evaluate((el) => el.scrollWidth > el.clientWidth)) wide.push(id)
      if (id === 'alerts') {
        // Two lines of three, all as wide as each other.
        const { widths } = await choiceLines(content.locator('.p-selectbutton'))
        expect.soft(widths.map((w) => w.length)).toEqual([3, 3])
        expect.soft(Math.max(...widths.flat()) - Math.min(...widths.flat())).toBeLessThanOrEqual(1)
      }
      await page.locator('[data-drawer-close]').click()
      await expect(content).toBeHidden()
    }
    expect(wide).toEqual([])
  })

test('a choice that wraps on a phone fills its lines', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await mock(page)
  // The sizes in the options' names make them too long for one line.
  await page.route('**/api/admin/backup/sizes', (r) => r.fulfill({ json: { data: 90_000_000, media: 1_400_000_000 } }))
  await page.goto('/admin/settings/backup')
  const choice = page.getByRole('group', { name: zh.backup.choice })
  await expect.poll(async () => (await choiceLines(choice)).widths.length).toBeGreaterThan(1)
  expect((await choiceLines(choice)).empty).toBeLessThanOrEqual(1)
})

test('the overlay themes share one line on a wide page', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await mock(page)
  await page.goto('/admin/overlay-look')
  const themes = page.locator('.themes > *')
  await expect(themes).toHaveCount(3)
  const tops = await themes.evaluateAll((els) => els.map((el) => el.getBoundingClientRect().top))
  expect(new Set(tops).size).toBe(1)
})

test('an empty song list shows its icon clear of the search bar', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await mock(page)
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.goto('/admin/song-list')
  const [bar, icon] = await Promise.all([page.locator('.list-bar').boundingBox(), page.locator('.tbl-wrap .empty > .pi').boundingBox()])
  expect(icon!.y).toBeGreaterThanOrEqual(bar!.y + bar!.height)
})

test('the break card is in the middle of OBS’s picture, as large a part of it as in the preview', async ({ page }) => {
  const endsAt = new Date(Date.now() + 600_000).toISOString()
  const payload = { shown: true, text: '休息一下，馬上回來', endText: '', endsAt, mode: 'minutes', minutes: 10, untilTime: '20:00' }
  const shown = { 'screen.break': [{ id: 'b1', type: 'screen.break', version: 1, seq: 1, occurredAt: endsAt, source: 'system', payload }] }
  await page.routeWebSocket(/\/ws\/overlay/, (ws) => ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: shown })))
  await page.setViewportSize({ width: 1920, height: 1080 })
  await page.goto('/overlay/break/')
  const card = (await page.locator('[data-break]').boundingBox())!
  expect(card.x + card.width / 2).toBeCloseTo(960, 0)
  expect(card.y + card.height / 2).toBeCloseTo(540, 0)

  await mock(page, shown)
  await page.goto('/admin/screen-tools')
  await expect(page.locator('.preview .face')).toContainText(payload.text)
  // The rest of the page still comes in around the preview, which changes its size.
  await expect(async () => {
    const [frame, face] = await Promise.all([page.locator('.preview').boundingBox(), page.locator('.preview .face').boundingBox()])
    // Within a hundredth of the picture: small text is laid out in whole pixels.
    expect(Math.abs(face!.width / frame!.width - card.width / 1920)).toBeLessThan(0.01)
    expect(Math.abs(face!.height / frame!.height - card.height / 1080)).toBeLessThan(0.01)
  }).toPass({ timeout: 5_000 })
})
