// 音訊混音 with the admin API and the live socket mocked: the rows' layout and the scene picker.
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

const input = (name: string, scenes: string[], more: object = {}) => ({ name, global: false, scenes, volumeDb: -3.2, muted: false, monitor: 'off', ...more })
const state = {
  scene: 'Game',
  scenes: [{ name: 'Game', items: [] }, { name: 'Opening', items: [] }],
  inputs: [input('麥克風', [], { global: true }), input('遊戲音效', ['Game']), input('開場音樂', ['Opening'])],
  streaming: false,
  recording: false,
}

async function openMixer(page: Page) {
  await mockAdmin(page, { modules: [{ id: 'mixer', enabled: true, closed: false }] })
  const payload: Record<string, unknown[]> = { 'chat.message': [], 'obs.status': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'chat.text_size': [] }
  payload['obs.state'] = [{ id: 'obs.state', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'e2e', payload: state }]
  await page.route('**/api/admin/mixer/**', (r) => r.fulfill({ json: r.request().url().endsWith('/mic') ? { input: '麥克風' } : [] }))
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload })))
  await page.goto('/admin/mixer')
  await expect(page.locator('.mix-row')).toHaveCount(3)
}

/** Each listed row: as wide as its list, its name whole, its where-line clear of the dB; and whether it is one line. */
const rows = (page: Page) =>
  page.locator('.mix-list').evaluateAll((lists) =>
    lists.flatMap((list) =>
      [...list.querySelectorAll<HTMLElement>('.mix-row')].filter((r) => r.offsetParent).map((row) => {
        const box = (sel: string) => row.querySelector(sel)!.getBoundingClientRect()
        const name = row.querySelector<HTMLElement>('.mix-name b')!
        const [where, db, fader] = [box('.mix-name small'), box('.mix-db'), box('.mix-fader')]
        return {
          full: list.clientWidth > 200 && Math.abs(row.offsetWidth - list.clientWidth) <= 1,
          nameWhole: name.scrollWidth <= name.clientWidth,
          clear: where.right <= db.left || where.bottom <= db.top || where.top >= db.bottom,
          oneLine: fader.top < box('.mix-name').bottom,
        }
      }),
    ),
  )
const noSideScroll = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)

for (const [width, height, oneLine] of [[1280, 720, true], [390, 844, false]] as const) {
  test(`at ${width}px each source row fills the list, also the ones not in the scene`, async ({ page }) => {
    await page.setViewportSize({ width, height })
    await openMixer(page)
    await page.locator('.mix-off summary').click()
    await expect.poll(() => rows(page)).toEqual(Array(3).fill({ full: true, nameWhole: true, clear: true, oneLine }))
    expect(await noSideScroll(page)).toBe(true)
  })
}

test('the scene picker says it follows the live scene, also after picking another scene and back', async ({ page }) => {
  await openMixer(page)
  const picker = page.locator('.mix-head .p-select').first()
  const following = zh.mixer.followLive.replace('{scene}', 'Game')
  await expect(picker).toHaveText(following)
  await picker.click()
  await page.getByRole('option', { name: 'Opening', exact: true }).click()
  await expect(picker).toHaveText('Opening')
  await expect(page.getByRole('heading', { level: 2 })).toHaveText(zh.mixer.inScene.replace('{scene}', 'Opening'))
  await picker.click()
  await page.getByRole('option', { name: following }).click()
  await expect(picker).toHaveText(following)
})
