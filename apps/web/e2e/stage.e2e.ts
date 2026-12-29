// The stream stage card on home: before, live or after, following Twitch (API and `/ws/admin` mocked).
import { type Page, type WebSocketRoute, expect, test } from '@playwright/test'
import type { components } from '../src/api/schema'
import { mockAdmin, overlayConnections, twitchStatus, zh } from './fixtures'

type Schemas = components['schemas']

const summary = (endedAt: string | null, endedSinceLaunch = true): Schemas['StreamSummary'] => ({
  startedAt: '2026-11-18T11:58:00.000Z',
  endedAt,
  endedSinceLaunch,
  peakViewers: 58,
  follows: 3,
  subs: 5,
  bits: 1200,
  raids: 1,
  redemptions: 42,
  chatMessages: 1204,
  firstChats: 8,
  alerts: 6,
  songsSung: 14,
  title: 'Karaoke night',
})

/** Opens home with Twitch's status `stream` in the snapshot; `push` sends a later status. */
async function open(
  page: Page,
  stream: Schemas['StreamStatusPayload'],
  streamSummary: Schemas['StreamSummary'] | null,
  more: Omit<NonNullable<Parameters<typeof mockAdmin>[1]>, 'obs'> & {
    obs?: Schemas['ObsStatusPayload']
    overlays?: Partial<Schemas['OverlayCounts']>
    /** What `GET /api/admin/obs/sources` answers: an overlay row's OBS link waits for it while OBS is connected. */
    sources?: Schemas['ObsSources']
  } = {},
) {
  const { obs, overlays, sources, ...admin } = more
  const state = await mockAdmin(page, { streamSummary, ...admin })
  if (sources) await page.route('**/api/admin/obs/sources', (r) => r.fulfill({ json: sources }))
  let push: (s: Schemas['StreamStatusPayload']) => void = () => {}
  const sockets: WebSocketRoute[] = []
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    sockets.push(ws)
    const event = (seq: number, payload: Schemas['StreamStatusPayload']) => ({
      id: `s${seq}`,
      type: 'stream.status',
      version: 1,
      seq,
      occurredAt: '',
      source: 'twitch',
      payload,
    })
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: {
          'chat.message': [],
          'obs.status': obs ? [{ id: 'o', type: 'obs.status', version: 1, seq: 1, occurredAt: '', source: 'system', payload: obs }] : [],
          'obs.state': [],
          'presentation.queue': [],
          'stream.status': [event(1, stream)],
          'bgm.player': [],
          'counter.values': [],
          'counter.marathon': [],
          'screen.break': [],
          'screen.warnings': [],
          'screen.appearance': [],
          'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
          'twitch.status': [twitchStatus(state.overview)],
          'overlay.connections': overlays ? [overlayConnections(overlays, 1)] : [],
        },
      }),
    )
    let seq = 1
    push = (s) => ws.send(JSON.stringify(event(++seq, s)))
  })
  await page.goto('/admin/')
  return {
    state,
    push: (s: Schemas['StreamStatusPayload']) => push(s),
    /** Sends new overlay counts to every socket, as the Host does when an overlay opens or closes. */
    overlaysNow: (counts: Partial<Schemas['OverlayCounts']>) =>
      sockets.forEach((ws) => ws.send(JSON.stringify(overlayConnections(counts, 90)))),
  }
}

// The stage switch sits above the home grid; each stage's content is a block in the grid.
const stage = (page: Page) => page.getByRole('main')
const pressed = (page: Page, name: string) => stage(page).getByRole('button', { name, exact: true })
// One row of 開播前檢查 by its own label: the innermost list item (the home grid is a list too) whose label says it.
// An overlay row's OBS link can carry the same words as the OBS row (OBS 沒有連上), so the link's text does not count.
const check = (page: Page, text: string) =>
  stage(page)
    .getByRole('listitem')
    .filter({ has: page.locator('span', { hasText: text }), hasNot: page.getByRole('listitem') })

test("while live it shows how long, the peak and this stream's numbers", async ({ page }) => {
  // 本場直播 is not on the default 直播中 home; a home that has it shows it as a small tile with the time.
  await open(page, { state: 'live', startedAt: '2026-11-18T11:58:00.000Z', viewers: 50 }, summary(null), { homeTiles: ['stats'] })
  await expect(pressed(page, zh.stage.live)).toHaveAttribute('aria-pressed', 'true')
  // It opens in place into the numbers.
  const toggle = page.locator('#tiles [data-expand="stats"]')
  await expect(toggle).toHaveAttribute('aria-expanded', 'false')
  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-expanded', 'true')
  await expect(toggle).toBeFocused()
  await expect(stage(page).getByText(/^\d+:\d\d:\d\d · 最高 58 位觀眾$/)).toBeVisible()
  await expect(stage(page).getByText('1,200')).toBeVisible()
  await expect(stage(page).getByText(zh.stage.stats.redemptions)).toBeVisible()
})

test('a stream that ended this run shows its summary, and the next start switches back to live', async ({ page }) => {
  const { state, push } = await open(page, { state: 'offline' }, summary('2026-11-18T14:39:00.000Z'))
  await expect(pressed(page, zh.stage.after)).toHaveAttribute('aria-pressed', 'true')
  // The summary is a small tile with how long it ran and the peak; it opens in place into the numbers.
  const summaryTile = page.locator('#tiles [data-expand="summary"]')
  await expect(summaryTile).toContainText('2:41:00')
  await expect(summaryTile).toContainText('最高 58 位觀眾')
  await summaryTile.click()
  await expect(stage(page).getByText(/–.* · 2:41 · 最高 58 位觀眾$/)).toBeVisible()

  state.streamSummary = { ...summary(null), startedAt: '2026-11-19T11:00:00.000Z', follows: 0 }
  push({ state: 'live', startedAt: '2026-11-19T11:00:00.000Z' })
  await expect(pressed(page, zh.stage.live)).toHaveAttribute('aria-pressed', 'true')
})

test('after a restart it shows before, and the last stream stays one click away', async ({ page }) => {
  await open(page, { state: 'offline' }, summary('2026-11-18T14:39:00.000Z', false))
  await expect(pressed(page, zh.stage.before)).toHaveAttribute('aria-pressed', 'true')
  await expect(check(page, zh.stage.checks.obs.bad)).toBeVisible()
  await pressed(page, zh.stage.after).click()
  await page.locator('#tiles [data-expand="summary"]').click()
  await expect(stage(page).getByText('42', { exact: true })).toBeVisible()
})

test('before the first stream there is nothing to sum up', async ({ page }) => {
  await open(page, { state: 'unknown' }, null)
  await pressed(page, zh.stage.after).click()
  await expect(stage(page).getByText(zh.stage.noStream)).toBeVisible()
})

test('before the stream it checks Twitch, EventSub, OBS and each overlay, with a way to fix what is not ready', async ({ page }) => {
  const overlays = { chat: 0, alerts: 0, checkin: 0, sound: 0, other: 1 }
  const { overlaysNow } = await open(page, { state: 'offline' }, null, {
    overlays,
    overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } },
    obs: { state: 'connected', reason: null },
    // OBS on another PC: overlays cannot be added from here.
    sources: { connected: true, local: false, live_scene: 'Game', scenes: ['Game'], sources: [] },
  })
  // Twitch and EventSub are both fine, which makes one line.
  await expect(check(page, zh.stage.checks.twitchAndEventsub.ok)).toBeVisible()
  await expect(stage(page).getByText('2 / 3 好了')).toBeVisible()
  // A missing overlay links to the OBS sources page, which shows where it is.
  const chat = check(page, zh.stage.checks.overlay.chat.bad)
  await expect(chat.getByRole('link')).toHaveAttribute('href', /\/obs-sources$/)

  // The overlay is added to OBS: the Host pushes the new count.
  overlaysNow({ ...overlays, chat: 1 })
  await expect(stage(page).getByText('3 / 3 好了')).toBeVisible()
  await expect(stage(page).locator('a.fix')).toHaveCount(0)
})

test('with OBS on this PC the missing overlays make one line that adds them to the scene on air', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const modules = ['chat', 'alerts', 'checkin'].map((id) => ({ id, enabled: true, closed: false }))
  await open(page, { state: 'offline' }, null, {
    modules,
    overlays: { chat: 0, alerts: 0, checkin: 0, other: 0 },
    overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } },
    obs: { state: 'connected', reason: null },
    // 打卡 is already in the scene on air, inside a group.
    sources: {
      connected: true, local: true, live_scene: 'Game', scenes: ['Game'],
      sources: [{ name: 'Card', overlay: '/overlay/checkin/', scenes: ['Game'], indirect: [{ scene: 'Game', via: 'group' }] }],
    },
  })
  const added: string[] = []
  await page.route('**/api/admin/obs/sources', (r) => {
    if (r.request().method() !== 'POST') return r.fallback()
    added.push(r.request().postDataJSON().overlay)
    return r.fulfill({ status: 204 })
  })
  const names = ['chat', 'alerts', 'checkin'].map((id) => zh.obsSources.names[id]).join('、')
  const line = check(page, zh.stage.checks.missing.replace('{n}', '3').replace('{names}', names))
  await expect(line).toBeVisible()
  await expect(stage(page).locator('.checks li.warn')).toHaveCount(1)
  // The line keeps its words at least a line wide on a phone, the button dropping below when it has to.
  const [name, button] = await Promise.all([line.locator(':scope > span').boundingBox(), line.getByRole('button').boundingBox()])
  expect(name!.width >= 160 || button!.y >= name!.y + name!.height - 1).toBe(true)
  await line.getByRole('button', { name: zh.stage.checks.addAll }).click()
  await expect(page.getByText(zh.stage.checks.added.replace('{n}', '2').replace('{scene}', 'Game'))).toBeVisible()
  expect(added).toEqual(['/overlay/chat/', '/overlay/alerts/'])
})

test('on a phone each check keeps its name at least a line wide, its OBS tag dropping below when it has to', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const off = ['Starting', 'BRB', 'Ending']
  await open(page, { state: 'offline' }, null, {
    overlays: { chat: 0, alerts: 0, checkin: 0, sound: 0, other: 0 },
    overview: { client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } },
    obs: { state: 'connected', reason: null },
    // OBS on another PC, so each overlay keeps its own line and OBS tag.
    sources: {
      connected: true, local: false, live_scene: 'Game', scenes: ['Game', ...off],
      sources: ['chat', 'alerts', 'checkin', 'sound'].map((o) => ({ name: o, overlay: `/overlay/${o}/`, scenes: off, indirect: [] })),
    },
  })
  const row = check(page, zh.stage.checks.overlay.chat.bad)
  await expect(row.locator('.obs-status')).toBeVisible()
  const squeezed = await stage(page)
    .locator('.checks li')
    .evaluateAll((items) =>
      items.flatMap((li) => {
        const name = li.querySelector(':scope > span')!.getBoundingClientRect()
        const tag = li.querySelector(':scope > .fix')?.getBoundingClientRect()
        const below = !!tag && tag.top >= name.bottom - 1
        return name.width >= 160 || below ? [] : [li.textContent]
      }),
    )
  expect(squeezed).toEqual([])
})

test('on a phone the mode, the songs and a paused song reward keep their button or link on their line', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  const modules = ['scene', 'songs', 'rewards', 'singing-booth'].map((id) => ({ id, enabled: true, closed: false }))
  const title = '點一首歌給台主唱（下播前最後三首，請先看歌單）'
  let paused = true
  const reward = () => ({ id: 'r1', title, cost: 1, prompt: '', background_color: '#000000', is_enabled: true, is_paused: paused, is_user_input_required: true, manageable: true, skip_queue: false })
  const mode = { id: 'a', name: '唱歌', icon: 'microphone', scene: 'Game', sources: [], audio: [], music: null, chat: null, break_card: null, clips: null, rewards: null }
  // Registered after the shared mocks, so these win.
  const answers = () =>
    ({ modes: { modes: [mode], active: 'a' }, 'song-rules': { rules: { reward_id: 'r1' }, replies: {} }, rewards: [reward()], 'song-list': { songs: [{}, {}], categories: [] }, 'singing-booth': { connected: true, address: '', requests: [{ id: '1', state: 'missing' }] } }) as Record<string, unknown>
  await open(page, { state: 'offline' }, null, { modules, obs: { state: 'connected', reason: null } })
  await page.route(/\/api\/admin\/(modes|song-rules|rewards|song-list|singing-booth)$/, (r) => r.fulfill({ json: answers()[r.request().url().split('/').pop()!] }))
  await page.route('**/api/admin/rewards/r1', (r) => ((paused = false), r.fulfill({ json: reward() })))
  await page.reload()

  await expect(check(page, zh.stage.checks.mode.replace('{name}', '唱歌').replace('{scene}', 'Game'))).toBeVisible()
  const row = check(page, zh.stage.checks.songReward.replace('{title}', title))
  const songs = check(page, zh.stage.checks.songBooth.replace('{n}', '2').replace('{ready}', '0').replace('{queued}', '1'))
  await expect(songs.getByRole('link', { name: zh.stage.checks.toBooth })).toHaveAttribute('href', /\/singing-booth$/)
  for (const line of [row, songs]) {
    const [text, fix] = await Promise.all([line.locator(':scope > span').boundingBox(), line.locator('.fix').boundingBox()])
    expect(fix!.x).toBeGreaterThanOrEqual(text!.x + text!.width - 1)
    expect(fix!.y).toBeLessThan(text!.y + text!.height)
  }
  await row.getByRole('button').click()
  await expect(row).toHaveCount(0)
})

test('signed out and OBS away, the checks say so and fixing leads to the connection settings', async ({ page }) => {
  await open(page, { state: 'unknown' }, null)
  await expect(stage(page).getByText(zh.stage.checks.twitch.bad)).toBeVisible()
  await expect(check(page, zh.stage.checks.obs.bad)).toBeVisible()
  await check(page, zh.stage.checks.obs.bad).getByRole('link').click()
  await expect(page).toHaveURL(/\/settings\/connections#obs$/)
})

test('after the stream, 備份 next to 匯出本場紀錄 opens 資料與備份 with its heading focused', async ({ page }) => {
  await open(page, { state: 'offline' }, summary('2026-11-18T14:39:00.000Z'))
  await page.route('**/api/admin/backup/**', (r) => r.fulfill({ json: {} }))
  await page.locator('#tiles [data-expand="summary"]').click()
  const link = page.getByRole('link', { name: zh.record.backup, exact: true })
  await expect(link).toBeVisible()
  await link.click()
  await expect(page).toHaveURL(/\/admin\/settings\/backup#backup$/)
  await expect(page.locator('#backup')).toBeFocused()
})
