// 投票與預測 page layout, with the admin API mocked (polls and predictions themselves are tested in the Host).
import { expect, test } from '@playwright/test'
import { mockAdmin, scrollsSideways, zh } from './fixtures'

test('the new poll form fits a 320px window: the option boxes stay inside the card', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/polls', (r) => r.fulfill({ json: { poll: null, prediction: null } }))
  await page.route('**/api/admin/polls/templates', (r) => r.fulfill({ json: [] }))
  await page.setViewportSize({ width: 320, height: 700 })
  await page.goto('/admin/polls')
  const options = page.getByRole('group', { name: zh.polls.options })
  await expect(options).toBeVisible()
  expect(await scrollsSideways(page)).toBe(false)
  const [group, first] = await Promise.all([options.boundingBox(), options.getByRole('textbox').first().boundingBox()])
  expect(first!.x + first!.width).toBeLessThanOrEqual(group!.x + group!.width + 1)
  // Wider windows keep the full 20rem boxes.
  for (const width of [800, 1440]) {
    await page.setViewportSize({ width, height: 900 })
    expect((await options.getByRole('textbox').first().boundingBox())!.width, `${width}px`).toBeCloseTo(320, 0)
  }
})

test('a locked prediction has each win button in its own outcome card', async ({ page }) => {
  await mockAdmin(page)
  const prediction = {
    id: 'd1',
    title: '吃雞？',
    status: 'locked',
    winningOutcomeId: null,
    locksAt: new Date().toISOString(),
    outcomes: [
      { id: 'o1', title: '能', users: 18, points: 12400 },
      { id: 'o2', title: '不能', users: 11, points: 8900 },
    ],
  }
  await page.route('**/api/admin/polls', (r) => r.fulfill({ json: { poll: null, prediction } }))
  await page.route('**/api/admin/polls/templates', (r) => r.fulfill({ json: [] }))
  const contest = [{ id: 'c', type: 'twitch.contest', version: 1, seq: 1, occurredAt: '', source: 'twitch', payload: { poll: null, prediction } }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'leaderboard.update': [], 'twitch.contest': contest, 'chat.text_size': [] } })),
  )
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/polls')
  for (const o of prediction.outcomes) {
    const card = page.locator(`[data-outcome="${o.id}"]`)
    await expect(card.getByRole('button', { name: zh.polls.wins.replace('{name}', o.title) })).toBeVisible()
  }
})
