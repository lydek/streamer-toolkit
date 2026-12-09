// The Twitch permission list before a sign-in, with the admin API mocked (the Host's side is tested in crates/host).
import { expect, test } from '@playwright/test'
import { mockAdmin, scrollsSideways, zh } from './fixtures'

test('signing in opens the permission list first, and sends exactly what is ticked', async ({ page }) => {
  await mockAdmin(page, {
    overview: { client_id: 'cid', scopes: [], status: { state: 'signed_out' } },
    modules: [
      { id: 'chat', enabled: true, closed: false },
      { id: 'polls', enabled: true, closed: false },
      { id: 'bot', enabled: false, closed: false },
    ],
  })
  const sent: unknown[] = []
  await page.route('**/api/admin/twitch/login', (r) => {
    sent.push(r.request().postDataJSON())
    return r.fulfill({ json: { user_code: 'ABCD-EFGH', verification_uri: 'https://www.twitch.tv/activate', expires_in_secs: 1800 } })
  })
  await page.goto('/admin/settings/connections')
  await page.getByRole('button', { name: zh.twitch.login }).click()
  const list = page.getByRole('dialog', { name: zh.features.scopes.pickTitle })
  await expect(list).toBeVisible()
  // Polls is on, so it is ticked; the bot is off; features not built yet cannot be ticked.
  await expect(list.getByRole('checkbox', { name: new RegExp(zh.features.polls.name) })).toBeChecked()
  const bot = list.getByRole('checkbox', { name: new RegExp(zh.features.bot.name) })
  await expect(bot).not.toBeChecked()
  await expect(list.getByRole('checkbox', { name: new RegExp(zh.features.viewers.name) })).toBeDisabled()
  expect(sent).toEqual([])

  await bot.check()
  await page.setViewportSize({ width: 390, height: 844 })
  expect(await scrollsSideways(page)).toBe(false)
  await list.getByRole('button', { name: zh.features.scopes.signIn }).click()
  await expect(list).toBeHidden()
  await expect.poll(() => sent).toEqual([{ scopes: ['user:write:chat', 'channel:manage:polls', 'channel:manage:predictions'] }])
})

test('cancelling the permission list signs nothing in', async ({ page }) => {
  await mockAdmin(page, { overview: { client_id: 'cid', scopes: [], status: { state: 'signed_out' } } })
  let sent = 0
  await page.route('**/api/admin/twitch/login', (r) => {
    sent++
    return r.fulfill({ json: {} })
  })
  await page.goto('/admin/settings/connections')
  await page.getByRole('button', { name: zh.twitch.login }).click()
  const list = page.getByRole('dialog', { name: zh.features.scopes.pickTitle })
  await list.getByRole('button', { name: zh.twitch.cancel }).click()
  await expect(list).toBeHidden()
  expect(sent).toBe(0)
})

test('on a phone the Twitch permissions table keeps every cell inside its own box', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await mockAdmin(page, {
    overview: { client_id: 'cid', scopes: ['user:read:chat', 'user:write:chat', 'channel:read:redemptions'], status: { state: 'signed_in', user_id: '1', login: 'me' } },
    modules: [
      { id: 'chat', enabled: true, closed: false },
      { id: 'bot', enabled: true, closed: false },
      { id: 'checkin', enabled: true, closed: false },
      { id: 'rewards', enabled: true, closed: false },
    ],
  })
  await page.goto('/admin/settings/connections')
  const rows = page.locator('.perm-table tbody tr')
  await expect(rows.first()).toBeVisible()
  const problems = await rows.evaluateAll((trs) =>
    trs.flatMap((tr, i) => {
      const cells = [...tr.querySelectorAll<HTMLElement>('td')]
      const boxes = cells.map((c) => c.getBoundingClientRect())
      const out = cells.filter((c) => c.scrollWidth > c.clientWidth + 1).map((c) => `row ${i}: ${c.dataset.label} overflows`)
      for (let a = 0; a < boxes.length; a++)
        for (let b = a + 1; b < boxes.length; b++) {
          const [p, q] = [boxes[a]!, boxes[b]!]
          if (p.left < q.right - 1 && q.left < p.right - 1 && p.top < q.bottom - 1 && q.top < p.bottom - 1) out.push(`row ${i}: cells ${a} and ${b} overlap`)
        }
      return out
    }),
  )
  expect(problems).toEqual([])
  expect(await scrollsSideways(page)).toBe(false)
})

test('the Twitch permissions card says what each feature has, and opens the list', async ({ page }) => {
  await mockAdmin(page, {
    overview: { client_id: 'cid', scopes: ['user:read:chat', 'user:write:chat'], status: { state: 'signed_in', user_id: '1', login: 'me' } },
    modules: [
      { id: 'chat', enabled: true, closed: false },
      { id: 'bot', enabled: true, closed: false },
      { id: 'polls', enabled: true, closed: false },
      { id: 'stream-info', enabled: false, closed: false },
    ],
  })
  await page.goto('/admin/settings/connections')
  const card = page.getByRole('region', { name: zh.settings.permissions.heading })
  await expect(card).toContainText(zh.settings.permissions.waiting.replace('{n}', '1'))
  const state = (feature: string) => card.locator(`[data-feature="${feature}"] td`).last()
  await expect(state('base')).toHaveText(zh.settings.permissions.states.granted)
  await expect(card.locator('[data-feature="base"] td').nth(1)).toHaveText('user:read:chat')
  await expect(state('bot')).toHaveText(zh.settings.permissions.states.granted)
  await expect(state('polls')).toHaveText(zh.settings.permissions.states.waiting)
  await expect(state('streamInfo')).toHaveText(zh.settings.permissions.states.off)
  for (const width of [1280, 390]) {
    await page.setViewportSize({ width, height: 844 })
    expect(await scrollsSideways(page), `${width}px`).toBe(false)
  }
  await card.getByRole('button', { name: zh.settings.permissions.choose }).click()
  await expect(page.getByRole('dialog', { name: zh.features.scopes.pickTitle })).toBeVisible()
})

test('the permission list fades at its bottom as soon as it opens, until scrolled to the end', async ({ page }) => {
  await mockAdmin(page, { overview: { client_id: 'cid', scopes: [], status: { state: 'signed_out' } } })
  for (const [width, height] of [[1280, 720], [390, 844]]) {
    await page.setViewportSize({ width, height })
    await page.goto('/admin/settings/connections')
    await page.getByRole('button', { name: zh.twitch.login }).click()
    const list = page.getByRole('dialog', { name: zh.features.scopes.pickTitle }).getByRole('list')
    const mask = () => list.evaluate((el) => getComputedStyle(el).maskImage)
    await expect.poll(mask, `${width}px`).toContain('gradient')
    await list.evaluate((el) => el.scrollTo({ top: el.scrollHeight }))
    await expect.poll(mask, `${width}px`).toBe('none')
    await page.keyboard.press('Escape')
  }
})
