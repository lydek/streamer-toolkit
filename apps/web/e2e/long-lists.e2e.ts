// Rules for the lists that grow with use, on the pages with commands, counters, interactions and audio inputs.
import { type Page, expect, test } from '@playwright/test'
import { mockAdmin, pushAdmin, scrollsSideways, zh } from './fixtures'

const modules = ['chat', 'bot', 'counter', 'mixer', 'scene', 'avatar', 'checkin'].map((id) => ({ id, enabled: true, closed: false }))
const rows = <T>(make: (i: number) => T) => Array.from({ length: 20 }, (_, i) => make(i))

async function open(page: Page, path: string, width: number, textSize = 100) {
  await mockAdmin(page, { modules })
  await page.setViewportSize({ width, height: 768 })
  await page.route('**/api/admin/text-size', (r) => r.fulfill({ json: textSize }))
  await page.route('**/api/admin/bot/commands', (r) =>
    r.fulfill({
      json: rows((i) => ({ id: `c${i}`, name: `指令${i}`, reply: '歡迎加入 Discord，活動與開台通知都會貼在那裡', allowed: 'everyone', cooldown_seconds: 30, viewer_cooldown_seconds: 60, enabled: true })),
    }),
  )
  await page.route('**/api/admin/bot/other-commands', (r) => r.fulfill({ json: [] }))
  await page.route('**/api/admin/counters', (r) =>
    r.fulfill({ json: rows((i) => ({ id: `n${i}`, name: `計數${i}`, value: i, command: `n${i}`, allowed: 'moderator', per_stream: false })) }),
  )
  await page.route('**/api/admin/counters/viewers', (r) => r.fulfill({ json: [] }))
  await page.route('**/api/admin/avatar/interactions', (r) =>
    r.fulfill({ json: rows((i) => ({ id: `a${i}`, name: `互動${i}`, steps: [], triggers: [] })) }),
  )
  await page.goto(`/admin/${path}`)
  if (textSize !== 100) await expect(page.locator('html')).toHaveCSS('font-size', `${(16 * textSize) / 100}px`)
}

const obsState = {
  id: 'obs-state',
  type: 'obs.state',
  version: 1,
  seq: 5,
  occurredAt: '',
  source: 'obs',
  payload: {
    scene: 'Live',
    scenes: [{ name: 'Live', items: [] }],
    inputs: rows((i) => ({ name: `音源${i}`, volumeDb: 0, muted: false, monitor: 'none', scenes: ['Live'] })),
    streaming: false,
    recording: false,
  },
}

test.describe('a phone at large text', () => {
  test('a command reply keeps a readable width', async ({ page }) => {
    await open(page, 'commands', 375, 150)
    const reply = page.locator('tr[data-command="c0"] td.reply')
    await expect(reply).toBeVisible()
    expect((await reply.boundingBox())!.width).toBeGreaterThan(120)
    expect(await scrollsSideways(page)).toBe(false)
  })

  for (const [path, label] of [
    ['counters', zh.counter.search],
    ['avatar', zh.shownList.search.avatar],
  ] as const) {
    test(`/${path} keeps its search box inside the page`, async ({ page }) => {
      await open(page, path, 320, 150)
      await expect(page.getByRole('searchbox', { name: label })).toBeVisible()
      expect(await scrollsSideways(page)).toBe(false)
    })
  }

  test('/mixer keeps its search box inside the page', async ({ page }) => {
    await open(page, 'mixer', 320, 150)
    const search = page.getByRole('searchbox', { name: zh.mixer.search })
    await expect(async () => {
      await pushAdmin(page, obsState)
      await expect(search).toBeVisible({ timeout: 500 })
    }).toPass()
    expect(await scrollsSideways(page)).toBe(false)
  })
})

test.describe('ticked commands', () => {
  const pick = (page: Page, i: number) => page.getByRole('checkbox', { name: zh.bulkRows.pick.replace('{name}', `!指令${i}`), exact: true })
  const search = (page: Page) => page.getByRole('searchbox', { name: zh.shownList.search.commands })

  test('keep their bar when the search hides them', async ({ page }) => {
    await open(page, 'commands', 1280)
    await pick(page, 0).check()
    await pick(page, 1).check()
    await search(page).fill('沒有這個指令')
    await expect(page.getByText(zh.bulkRows.pickedHidden.replace('{n}', '2').replace('{m}', '2'))).toBeVisible()
    await expect(page.locator('[data-bulk-delete]')).toBeDisabled()
    await page.locator('[data-bulk-clear]').click()
    await expect(page.locator('.bulk')).toHaveCount(0)
    await expect(search(page)).toBeFocused()
  })

  test('are deleted with a count and a way to stop, and the focus ends in the search box', async ({ page }) => {
    await open(page, 'commands', 1280)
    const held: (() => Promise<void>)[] = []
    let asked = 0
    await page.route('**/api/admin/bot/commands/*', (r) => {
      asked++
      held.push(() => r.fulfill({ status: 204 }))
    })
    for (const i of [0, 1, 2]) await pick(page, i).check()
    await page.locator('[data-bulk-delete]').click()
    await page.locator('[data-bulk-confirm]').click()
    const progress = page.locator('[data-bulk-progress]')
    await expect(progress).toHaveText('0／3')
    await expect(page.locator('[data-bulk-stop]')).toBeFocused()
    await expect.poll(() => held.length).toBe(1)
    await held.shift()!()
    await expect(progress).toHaveText('1／3')
    await page.locator('[data-bulk-stop]').click()
    await expect.poll(() => held.length).toBe(1)
    await held.shift()!()
    await expect(progress).toHaveCount(0)
    expect(asked).toBe(2)
    await expect(search(page)).toBeFocused()
  })

  test('leave the focus on the add button when the list is too short to search', async ({ page }) => {
    await open(page, 'commands', 1280)
    await page.route('**/api/admin/bot/commands', (r) =>
      r.fulfill({ json: [{ id: 'c0', name: '指令0', reply: '嗨', allowed: 'everyone', cooldown_seconds: 30, viewer_cooldown_seconds: 0, enabled: true }] }),
    )
    await page.reload()
    await pick(page, 0).check()
    await page.locator('[data-bulk-clear]').click()
    await expect(page.getByRole('button', { name: zh.bot.commands.add })).toBeFocused()
  })

  test('take a press on 24×24 on a phone, at the size they are drawn', async ({ page }) => {
    await open(page, 'commands', 375)
    const input = (await pick(page, 0).boundingBox())!
    expect(input.width).toBeGreaterThanOrEqual(24)
    expect(input.height).toBeGreaterThanOrEqual(24)
    const drawn = (await page.locator('tr[data-command="c0"] .p-checkbox-box').boundingBox())!
    expect(Math.round(drawn.width)).toBeLessThan(24)
  })
})

test.describe('a long list is one Tab from being behind you', () => {
  async function skips(page: Page) {
    const link = page.getByRole('link', { name: zh.shownList.skip })
    await link.focus()
    await expect(link).toBeVisible()
    await page.keyboard.press('Enter')
    await expect(page.getByText(zh.shownList.end)).toBeFocused()
  }

  test('/mixer', async ({ page }) => {
    await open(page, 'mixer', 1280)
    await expect(async () => {
      await pushAdmin(page, obsState)
      await expect(page.getByRole('searchbox', { name: zh.mixer.search })).toBeVisible({ timeout: 500 })
    }).toPass()
    await skips(page)
  })

  test('/avatar, once opened past its first rows', async ({ page }) => {
    await open(page, 'avatar', 1280)
    await expect(page.getByRole('link', { name: zh.shownList.skip })).toHaveCount(0)
    await page.getByRole('button', { name: zh.shownList.all.replace('{n}', '20') }).click()
    await skips(page)
  })

  test('/checkin', async ({ page }) => {
    await open(page, 'checkin', 1280)
    await page.route('**/api/admin/checkin/viewers**', (r) =>
      r.fulfill({
        json: {
          total: 20,
          today: 0,
          today_date: '2026-12-17',
          failed_writes: 0,
          items: rows((i) => ({ id: `v${i}`, user_id: `${i}`, user_name: `觀眾${i}`, user_login: `viewer${i}`, total: 3, available: 1, stamps: 3, card_slots: 10, last_check_in: '2026-12-16' })),
        },
      }),
    )
    await page.reload()
    await skips(page)
  })
})

test.describe('a dropdown of more than fifteen choices can be typed into', () => {
  test('the role filter on /viewers, with many custom groups', async ({ page }) => {
    await open(page, 'viewers', 1280)
    const groups = rows((i) => ({ id: `g${i}`, name: `身分組${i}`, color: '#a78bfa', show_in_chat: true, members: 1 }))
    await page.route(/\/api\/admin\/viewers(\?.*)?$/, (r) => r.fulfill({ json: { items: [], total: 0, groups } }))
    await page.reload()
    await page.getByRole('combobox', { name: zh.viewers.role }).click()
    await expect(page.locator('.p-select-overlay input')).toBeVisible()
  })

  test('the action of a new interaction on /avatar, and not its short lists', async ({ page }) => {
    await open(page, 'avatar', 1280)
    await page.getByRole('button', { name: zh.avatar.add }).click()
    const filter = page.locator('.p-select-overlay input')
    await page.getByRole('combobox', { name: zh.avatar.field.mode }).click()
    await expect(page.locator('.p-select-overlay')).toBeVisible()
    await expect(filter).toHaveCount(0)
    await page.keyboard.press('Escape')
    await expect(page.locator('.p-select-overlay')).toHaveCount(0)
    await page.getByRole('combobox', { name: zh.avatar.field.act }).click()
    await expect(filter).toBeVisible()
  })
})
