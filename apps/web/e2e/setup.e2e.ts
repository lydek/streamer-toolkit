// The first-run setup, with the admin API and the desktop IPC mocked (the Host's checks are tested in crates/host).
import { expect, test } from '@playwright/test'
import { invokes, mockAdmin, scrollsSideways, zh } from './fixtures'

const heading = (page: import('@playwright/test').Page, step: keyof typeof zh.setup.heading) =>
  page.getByRole('heading', { name: zh.setup.heading[step], level: 2 })

test('a new data folder starts at registering the Twitch app, with every field explained', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/first-run', (r) => r.fulfill({ json: { done: false } }))
  await page.goto('/admin/setup')
  await expect(heading(page, 'register')).toBeVisible()
  const guide = page.locator('ol.guide > li')
  await expect(guide).toHaveCount(6)
  await expect(guide.first()).toContainText(zh.setup.register.twoFactor)
  await expect(page.getByText(zh.setup.register.type)).toBeVisible()
  // The two Twitch pages open through the desktop app by name, never by URL.
  await page.getByRole('button', { name: zh.setup.register.openSecurity }).click()
  await page.getByRole('button', { name: zh.setup.register.openConsole }).click()
  await expect.poll(() => invokes(page, 'open_twitch_page')).toEqual([
    { cmd: 'open_twitch_page', args: { page: 'security' } },
    { cmd: 'open_twitch_page', args: { page: 'console' } },
  ])
  for (const width of [1280, 320]) {
    await page.setViewportSize({ width, height: 800 })
    expect(await scrollsSideways(page), `${width}px`).toBe(false)
  }
})

test('left halfway, it starts where it was left: signing in, then OBS, then adding to OBS', async ({ page }) => {
  await page.route('**/api/admin/first-run', (r) => r.fulfill({ json: { done: false } }))
  const state = await mockAdmin(page, { overview: { client_id: 'cid', scopes: [], status: { state: 'signed_out' } } })
  await page.goto('/admin/setup')
  await expect(heading(page, 'signIn')).toBeVisible()

  state.overview = { client_id: 'cid', scopes: ['user:read:chat'], status: { state: 'signed_in', user_id: '1', login: 'me' } }
  await page.reload()
  await expect(heading(page, 'obs')).toBeVisible()

  state.obs = { ...state.obs, status: { state: 'connected', reason: null } }
  await page.reload()
  await expect(heading(page, 'overlays')).toBeVisible()
})
