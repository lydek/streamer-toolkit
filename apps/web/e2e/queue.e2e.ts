// The presentation queue on home and the emergency stop in the app bar (API and `/ws/admin` mocked).
import { type Page, type Route, expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

/**
 * Opens home with each overlay's queue status in `queues` in the snapshot; returns the requests to clear, skip and stop.
 * A function is called when the page connects, so times in it start then rather than before the page loaded.
 */
async function openWithQueues(page: Page, queues: unknown[] | (() => unknown[])) {
  // A saved home with the queue tile, served for every stage: no stage to pick, which keeps the timing checks tight.
  await mockAdmin(page, { homeTiles: ['queue'] })
  const calls: string[] = []
  const log = (name: string) => (r: Route) => (calls.push(`${name}${new URL(r.request().url()).search}`), r.fulfill({ json: name === 'clear' ? { cancelled: 2 } : name === 'skip' ? { skipped: true } : { stopped: true, cancelled: 2 } }))
  await page.route('**/api/admin/queue/clear*', log('clear'))
  await page.route('**/api/admin/queue/stop*', log('stop'))
  await page.route('**/api/admin/queue/skip*', log('skip'))
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 10,
        payload: {
          'chat.message': [],
          'obs.status': [],
          'obs.state': [],
          'presentation.queue': (typeof queues === 'function' ? queues() : queues).map((payload, i) => ({ id: `q${i}`, type: 'presentation.queue', version: 1, seq: i + 1, occurredAt: '', source: 'system', payload })),
          'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
        },
      }),
    ),
  )
  await page.goto('/admin/')
  // The queue is a tile; it opens its drawer.
  await page.locator('[data-drawer-tile="queue"]').click()
  return calls
}

const queues = (startedAt: string, problem: string | null = null, soundOnAir = true) => [
  {
    stage: 'alerts',
    current: { stage: 'alerts', subject: { kind: 'alert', alert: 'subscribe', viewer: '阿凱' }, showMs: 6000, startedAt, problem: null },
    waiting: [{ stage: 'alerts', subject: { kind: 'alert', alert: 'follow', viewer: '小白' }, showMs: 6000, onAir: true }],
    gapMs: 1000,
  },
  {
    stage: 'checkin',
    current: null,
    waiting: [{ stage: 'checkin', subject: { kind: 'card', viewer: '小魚', stamps: 7, slots: 10 }, showMs: 5000, onAir: true }],
    gapMs: 1000,
  },
  {
    stage: 'sound',
    current: { stage: 'sound', subject: { kind: 'sound', sound: '喝水', viewer: '橘子' }, showMs: 1500, startedAt, problem },
    waiting: [{ stage: 'sound', subject: { kind: 'sound', sound: '拍手', viewer: '阿花' }, showMs: 1500, onAir: soundOnAir }],
    gapMs: 1000,
  },
]
const idle = ['alerts', 'checkin', 'sound'].map((stage) => ({ stage, current: null, waiting: [], gapMs: 1000 }))
const region = (page: Page, stage: 'alerts' | 'checkin' | 'sound') => page.getByRole('region', { name: zh.queue.stage[stage], exact: true })

test('home shows each overlay\'s queue: what plays, what waits and about how long', async ({ page }) => {
  await openWithQueues(page, () => queues(new Date().toISOString()))
  await expect(region(page, 'alerts').getByRole('listitem')).toHaveText([
    `${zh.queue.playing}特效：阿凱 訂閱了${zh.queue.skip}`,
    '2特效：小白 追隨了',
  ])
  // About 7 s left of the alert, then 7 s for the next one.
  await expect(region(page, 'alerts').getByText(/排隊 1 個 · 約 1[34] 秒/)).toBeVisible()
  await expect(region(page, 'checkin').getByRole('listitem')).toHaveText(['1打卡卡片：小魚 7/10'])
  await expect(region(page, 'checkin').getByText(/排隊 1 個 · 約 [56] 秒/)).toBeVisible()
  await expect(region(page, 'sound').getByRole('listitem')).toHaveText([
    `${zh.queue.playing}音效：喝水（橘子兌換）${zh.queue.skip}`,
    '2音效：拍手（阿花兌換）',
  ])
})

test('清空排隊 clears only its own overlay', async ({ page }) => {
  const calls = await openWithQueues(page, () => queues(new Date().toISOString()))
  await region(page, 'checkin').getByRole('button', { name: zh.queue.clear }).click()
  await expect(page.getByText(zh.queue.cleared.replace('{cancelled}', '2'))).toBeVisible()
  expect(calls).toEqual(['clear?stage=checkin'])
})

test('an empty queue says so', async ({ page }) => {
  await openWithQueues(page, idle)
  for (const stage of ['alerts', 'checkin', 'sound'] as const) {
    await expect(region(page, stage).getByText(zh.queue.summaryIdle.replace('{waiting}', '0'))).toBeVisible()
    await expect(region(page, stage).getByRole('listitem')).toHaveCount(0)
  }
})

test('the emergency stop in the app bar stops everything and says what it stopped', async ({ page }) => {
  const calls = await openWithQueues(page, () => queues(new Date().toISOString()))
  await page.getByRole('banner').getByRole('button', { name: zh.queue.stop }).click()
  await expect(page.getByText(zh.queue.stopped.replace('{stopped}', '1').replace('{cancelled}', '2'))).toBeVisible()
  expect(calls).toEqual(['stop'])
})

test('跳過 ends only the one playing on its overlay', async ({ page }) => {
  const calls = await openWithQueues(page, () => queues(new Date().toISOString()))
  await region(page, 'sound').getByRole('button', { name: zh.queue.skip }).click()
  await expect.poll(() => calls).toEqual(['skip?stage=sound'])
})

test('what the Host can see went wrong shows on the item', async ({ page }) => {
  await openWithQueues(page, () => queues(new Date().toISOString(), 'sound_missing', false))
  const items = region(page, 'sound').getByRole('listitem')
  await expect(items.nth(0)).toContainText(zh.queue.problem.sound_missing)
  await expect(items.nth(1)).toContainText(zh.queue.offAir)
  await expect(region(page, 'alerts').getByRole('listitem').nth(1)).not.toContainText(zh.queue.offAir)
})
