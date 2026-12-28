// Rules for the lists that grow with use, on the pages with commands, counters, interactions and audio inputs.
import { type Page, expect, test } from '@playwright/test'
import type { components } from '../src/api/schema'
import { mockAdmin, pushAdmin, scrollsSideways, zh } from './fixtures'

type Schemas = components['schemas']

const modules = ['chat', 'alerts', 'bot', 'counter', 'mixer', 'scene', 'avatar', 'checkin', 'redemption', 'sound', 'screen-tools'].map((id) => ({ id, enabled: true, closed: false }))
const rows = <T>(make: (i: number) => T) => Array.from({ length: 20 }, (_, i) => make(i))

async function open(page: Page, path: string, width: number, textSize = 100, more?: () => Promise<unknown>) {
  await mockAdmin(page, { modules })
  await page.setViewportSize({ width, height: 768 })
  await page.route('**/api/admin/text-size', (r) => r.fulfill({ json: textSize }))
  await page.route('**/api/admin/bot/commands', (r) =>
    r.fulfill({
      json: rows((i) => ({ id: `c${i}`, name: `指令${i}`, reply: '歡迎加入 Discord，活動與開台通知都會貼在那裡', more: [], allowed: 'everyone', cooldown_seconds: 30, viewer_cooldown_seconds: 60, enabled: true }) satisfies Schemas['BotCommandView']),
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
  await more?.()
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

/** 25 rows a page, from the menu in the list's heading. */
async function twentyFive(page: Page) {
  await page.getByRole('combobox', { name: zh.pager.size }).click()
  await page.getByRole('option', { name: zh.pager.rows.replace('{n}', '25') }).click()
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
    await expect(page.locator('.bulk-float')).toHaveCount(0)
    await expect(search(page)).toBeFocused()
  })

  for (const [name, width, dock] of [
    ['a wide window', 2400, { open: false, width: 340 }],
    ['chat docked on the right', 1400, { open: true, width: 340, side: 'right' }],
    ['chat docked on the left', 1400, { open: true, width: 340, side: 'left' }],
  ] as const) {
    test(`have their bar at the middle of the page: ${name}`, async ({ page }) => {
      await open(page, 'commands', width, 100, () => page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: dock })))
      const row = pick(page, 0)
      await row.scrollIntoViewIfNeeded()
      const before = await row.boundingBox()
      await row.check()
      const bar = (await page.locator('.bulk-float').boundingBox())!
      const main = (await page.locator('main').boundingBox())!
      expect(Math.abs(bar.x + bar.width / 2 - (main.x + main.width / 2))).toBeLessThan(2)
      expect(bar.y + bar.height).toBeLessThan(768)
      // Ticking moves nothing.
      expect(await row.boundingBox()).toEqual(before)
    })
  }

  test('on a phone have their bar over the tab bar, the last row scrolling clear of it and notifications above it', async ({ page }) => {
    await open(page, 'commands', 375)
    await pick(page, 0).check()
    // A search leaves the ticked row off screen: the longest text the bar has.
    await page.getByRole('button', { name: zh.redemption.next }).click()
    await expect(page.locator('.bulk-float')).toContainText(zh.bulkRows.pickedHidden.replace('{n}', '1').replace('{m}', '1'))
    await pick(page, 19).check()
    const bar = async () => (await page.locator('.bulk-float').boundingBox())!
    expect((await bar()).x).toBeGreaterThanOrEqual(0)
    expect((await bar()).x + (await bar()).width).toBeLessThanOrEqual(375)
    expect((await bar()).y + (await bar()).height).toBeLessThanOrEqual((await page.locator('.tabs').last().boundingBox())!.y)
    await page.evaluate(() => scrollTo(0, document.body.scrollHeight))
    const last = (await page.locator('main tbody tr').last().boundingBox())!
    expect(last.y + last.height).toBeLessThanOrEqual((await bar()).y)
    // A delete that is refused says so, and the row stays ticked.
    await page.route('**/api/admin/bot/commands/*', (r) => r.fulfill({ status: 500, json: { code: 'internal' } }))
    await page.locator('[data-bulk-delete]').click()
    await page.locator('[data-bulk-confirm]').click()
    const toast = page.locator('.p-toast-message')
    await expect(toast).toBeVisible()
    await expect(async () => {
      const at = (await toast.boundingBox())!
      expect(at.y + at.height).toBeLessThanOrEqual((await bar()).y)
    }).toPass({ timeout: 5_000 })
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
      r.fulfill({ json: [{ id: 'c0', name: '指令0', reply: '嗨', more: [], allowed: 'everyone', cooldown_seconds: 30, viewer_cooldown_seconds: 0, enabled: true }] satisfies Schemas['BotCommandView'][] }),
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

test.describe('twenty rows are two pages of ten', () => {
  const reward = (i: number) => ({
    id: `w${i}`, title: `獎勵${i}`, cost: 100, prompt: '', background_color: '#9147ff', cooldown_seconds: 0, max_per_stream: 0, max_per_user_per_stream: 0,
    is_enabled: true, is_paused: false, is_user_input_required: false, skips_queue: false, is_in_stock: true, manageable: true,
  })
  const alert = (i: number) => ({
    id: `e${i}`, occurredAt: '2026-12-17T12:00:00Z', source: 'twitch', outcome: 'played',
    payload: { kind: 'follow', userId: `${i}`, userLogin: `viewer${i}`, userName: `觀眾${i}`, durationMs: 6000, sound: { kind: 'built_in', volume: 100 } },
  })
  const timer = (i: number) => ({ id: `t${i}`, name: `定時${i}`, message: '嗨', every_minutes: 15, min_chat_lines: 10, enabled: true, next_at: null })

  for (const path of ['commands', 'timers', 'rewards', 'reward-playback', 'alert-log', 'avatar']) {
    test(`/${path}`, async ({ page }) => {
      await open(page, path, 1280, 100, async () => {
        await page.route('**/api/admin/bot/timers', (r) => r.fulfill({ json: rows(timer) }))
        await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: rows(reward) }))
        await page.route('**/api/admin/checkin/rewards', (r) => r.fulfill({ json: rows(reward) }))
        await page.route('**/api/admin/alerts/recent', (r) => r.fulfill({ json: rows(alert) }))
      })
      const drawn = page.locator('main tbody tr')
      await expect(drawn).toHaveCount(10)
      const first = await drawn.allInnerTexts()
      await page.getByRole('button', { name: zh.redemption.next }).click()
      await expect(drawn).toHaveCount(10)
      expect((await drawn.allInnerTexts()).filter((row) => first.includes(row))).toEqual([])
      await expect(page.getByRole('button', { name: zh.redemption.next })).toBeDisabled()
      await expect(page.getByRole('button', { name: zh.redemption.previous })).toBeFocused()
    })
  }
})

test('twenty sounds are two pages of ten', async ({ page }) => {
  const sounds = rows((i) => ({ id: `s${i}`, kind: 'file', label: `音效${i}`, volume: 80, duration_ms: 1000, steps: [], used_by: [], used_by_combos: [] }))
  await open(page, 'sounds', 1280, 100, async () => {
    await page.route('**/api/admin/sounds', (r) => r.fulfill({ json: { sounds, slots: {}, defaults: {} } }))
  })
  const drawn = page.locator('main [data-sound]')
  const ids = () => drawn.evaluateAll((els) => els.map((el) => (el as HTMLElement).dataset.sound))
  await expect(drawn).toHaveCount(10)
  expect(await ids()).toEqual(sounds.slice(0, 10).map((s) => s.id))
  await page.getByRole('button', { name: zh.redemption.next }).click()
  await expect.poll(ids).toEqual(sounds.slice(10).map((s) => s.id))
})

test.describe('the search and the pages of a long list stay in reach', () => {
  const box = async (page: Page, selector: string) => (await page.locator(selector).first().boundingBox())!
  const bar = '.tbl-top.bar-pin'

  test('/commands pins them under the app bar, the title scrolled away, with the column names under them', async ({ page }) => {
    await open(page, 'commands', 1280)
    await twentyFive(page)
    await page.evaluate(() => scrollTo(0, document.body.scrollHeight))
    const appBar = await box(page, '.app-bar')
    const pinned = await box(page, bar)
    expect(Math.abs(pinned.y - (appBar.y + appBar.height))).toBeLessThan(2)
    await expect(page.getByRole('heading', { level: 1 })).not.toBeInViewport()
    expect(Math.abs((await box(page, 'main thead th')).y - (pinned.y + pinned.height))).toBeLessThan(2)
  })

  test('/commands shows the new page from its first row', async ({ page }) => {
    await open(page, 'commands', 1280)
    // Low enough that the ten rows scroll.
    await page.setViewportSize({ width: 1280, height: 680 })
    await page.evaluate(() => scrollTo(0, document.body.scrollHeight))
    await page.getByRole('button', { name: zh.redemption.next }).click()
    await expect(page.locator('main tbody tr').first()).toHaveAttribute('data-command', 'c10')
    await expect(async () => {
      const names = await box(page, 'main thead th')
      expect((await box(page, 'main tbody tr')).y).toBeGreaterThanOrEqual(names.y + names.height - 1)
    }).toPass({ timeout: 5_000 })
  })

  test('/commands never hides the control Shift+Tab stops at', async ({ page }) => {
    await open(page, 'commands', 1280)
    await twentyFive(page)
    await page.locator('main tbody tr').last().getByRole('button').last().focus()
    const rowsSeen = new Set<string>()
    for (let i = 0; i < 120; i++) {
      await page.keyboard.press('Shift+Tab')
      const at = await page.evaluate(() => {
        const el = document.activeElement!
        const r = el.getBoundingClientRect()
        const covered = r.top < document.querySelector('main thead th')!.getBoundingClientRect().bottom - 1
        return { row: el.closest<HTMLElement>('tbody tr')?.dataset.command, covered: covered ? el.outerHTML.slice(0, 120) : '', head: !!el.closest('main thead, main .bar-pin') }
      })
      if (at.row === undefined) {
        // Out of the rows at their top, not lost to the page on the way.
        expect(at.head).toBe(true)
        expect(rowsSeen.size).toBe(20)
        return
      }
      rowsSeen.add(at.row)
      expect(at.covered).toBe('')
    }
    throw new Error('Shift+Tab never left the rows')
  })

  test('/redemptions lets them go while its filters are open', async ({ page }) => {
    const record = (i: number) => ({
      id: `r${i}`, twitch_id: `rd-${i}`, reward_id: 'w', user_login: 'a', user_name: '小魚', reward_title: '點歌', reward_cost: 500, user_input: '', status: 'fulfilled',
      redeemed_at: '2026-11-16T10:00:00.000Z', updated_at: '2026-11-16T10:00:00.000Z', settle_error: null,
    })
    await open(page, 'redemptions', 1280, 100, async () => {
      await page.route('**/api/admin/redemptions?*', (r) => r.fulfill({ json: { items: rows(record), total: 60, failed_writes: 0 } }))
    })
    const list = page.locator('.list-bar')
    await expect(list).toHaveCSS('position', 'sticky')
    await expect(list.getByRole('button', { name: zh.redemption.next })).toBeVisible()
    await page.getByRole('button', { name: zh.redemption.filtersToggle }).click()
    await expect(list).toHaveCSS('position', 'static')
  })

  for (const path of ['viewers', 'checkin']) {
    test(`/${path} pins them again once the window is wide again`, async ({ page }) => {
      const viewer = (i: number) => ({
        twitch_user_id: `${i}`, login: `v${i}`, display_name: `觀眾${i}`, avatar_url: null, broadcaster: false, moderator: false, vip: false, subscriber: false,
        test: false, group_ids: [], checkins: 0, count: 0, last_seen_at: '2026-11-16T12:00:00.000Z',
      })
      const card = (i: number) => ({ id: `v${i}`, user_login: `v${i}`, user_name: `觀眾${i}`, total: 13, stamps: 3, card_slots: 10, last_check_in: '2026-11-15' })
      await open(page, path, 1280, 100, async () => {
        await page.route('**/api/admin/viewers?*', (r) => r.fulfill({ json: { items: rows(viewer), matching: 120, total: 120, groups: null, show_checkins: false } }))
        await page.route('**/api/admin/checkin/viewers?*', (r) => r.fulfill({ json: { items: rows(card), total: 120 } }))
      })
      const list = page.locator('.list-bar')
      await expect(list).toHaveCSS('position', 'sticky')
      await page.setViewportSize({ width: 700, height: 768 })
      await expect(list).toHaveCSS('position', 'static')
      await page.setViewportSize({ width: 1280, height: 768 })
      await expect(list).toHaveCSS('position', 'sticky')
    })
  }

  for (const [name, width, height] of [
    ['a phone', 375, 768],
    ['a short window', 1280, 600],
  ] as const) {
    test(`${name} gives them no part of the screen`, async ({ page }) => {
      await open(page, 'commands', width)
      await page.setViewportSize({ width, height })
      // It is `sticky` at every size, by `left`: in a table that scrolls sideways it stays in view.
      await expect(page.locator('.shown-head').first()).toHaveCSS('top', 'auto')
    })
  }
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
    await twentyFive(page)
    await skips(page)
  })

  test('/avatar, once its pages are long', async ({ page }) => {
    await open(page, 'avatar', 1280)
    await expect(page.getByRole('link', { name: zh.shownList.skip })).toHaveCount(0)
    await twentyFive(page)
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
