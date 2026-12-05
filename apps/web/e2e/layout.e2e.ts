// Every built page at a wide and a phone window: no layout container collapses to a sliver. A child of a `.stack`
// column (style.css, `align-items: flex-start`) has only its content's width, so one that is (or holds) a size
// container has none and collapses to 0 (the Mixer rows and the scene items table did).
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin } from './fixtures'

const PAGES = [
  '/', '/chat-log', '/chat', '/alerts', '/alert-events', '/alert-log', '/redemptions', '/reward-playback', '/checkin',
  '/card-style', '/checkin-rules', '/sounds', '/scenes', '/mixer', '/obs-sources', '/music', '/music-playlists',
  '/music-library', '/counters', '/marathon', '/rehearsal', '/leaderboard', '/image-sizes', '/screen-tools', '/warnings',
  '/overlay-look', '/media', '/stream-info', '/rewards', '/polls', '/songs', '/song-list', '/commands', '/timers',
  '/greetings', '/settings/general', '/settings/connections', '/settings/features', '/settings/debug', '/settings/backup',
  '/settings/about',
]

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

async function open(page: Page, path: string) {
  await mockAdmin(page)
  const payload: Record<string, unknown[]> = { 'chat.message': [], 'obs.status': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'chat.text_size': [] }
  payload['obs.state'] = [{ id: 'o', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: obs }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload })))
  await page.goto(`/admin${path}`)
  await page.locator('main').first().waitFor()
}

/** Size containers, and `.stack` children that hold a block of content, narrower than 40px while shown. */
const collapsed = (page: Page) =>
  page.evaluate(() => {
    const BLOCKS = ['TABLE', 'UL', 'OL', 'DETAILS', 'SECTION', 'DIV', 'FORM', 'FIELDSET']
    const bad: string[] = []
    for (const el of document.querySelectorAll<HTMLElement>('main *')) {
      if (el.closest('.sr-only, [hidden], dialog:not([open]), .p-component')) continue
      const style = getComputedStyle(el)
      if (style.display === 'none' || style.visibility === 'hidden' || (!el.offsetParent && style.position !== 'fixed')) continue
      const sizeContainer = style.containerType !== 'normal'
      const stackBlock = !!el.parentElement?.classList.contains('stack') && BLOCKS.includes(el.tagName) && el.children.length > 0 && !style.display.startsWith('inline')
      if (!sizeContainer && !stackBlock) continue
      const width = el.getBoundingClientRect().width
      if (width < 40) bad.push(`${el.tagName.toLowerCase()}${[...el.classList].map((c) => `.${c}`).join('')} ${Math.round(width)}px`)
    }
    return bad
  })

for (const path of PAGES) {
  test(`${path}: no layout container collapses, wide or on a phone`, async ({ page }) => {
    for (const [width, height] of [[1280, 720], [390, 844]] as const) {
      await page.setViewportSize({ width, height })
      await open(page, path)
      // Let late data and the chat panel settle.
      await page.waitForTimeout(400)
      expect(await collapsed(page), `${path} at ${width}px`).toEqual([])
    }
  })
}
