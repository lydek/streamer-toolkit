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

test('setup is a page of its own: no app bar or chat panel until it is done', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
  let done = false
  await page.route('**/api/admin/first-run', (r) => {
    if (r.request().method() === 'PUT') done = true
    return r.fulfill(r.request().method() === 'PUT' ? { status: 204 } : { json: { done } })
  })
  for (const [width, height] of [[1280, 720], [390, 844]]) {
    await page.setViewportSize({ width, height })
    await page.goto('/admin/setup')
    await expect(heading(page, 'register')).toBeVisible()
    await expect(page.locator('header.app-bar')).toHaveCount(0)
    await expect(page.locator('#chat-dock')).toHaveCount(0)
    expect(await scrollsSideways(page), `${width}px`).toBe(false)
  }
  await page.getByRole('button', { name: zh.setup.skip }).click()
  await expect(page).toHaveURL(/\/admin\/$/)
  await expect(page.locator('header.app-bar')).toBeVisible()
})

test('the Client ID step saves with 下一步: a refused one shows why under the field and stays', async ({ page }) => {
  await page.route('**/api/admin/first-run', (r) => r.fulfill({ json: { done: false } }))
  const state = await mockAdmin(page)
  await page.route('**/api/admin/twitch/client-id', (r) => {
    const { client_id } = r.request().postDataJSON()
    if (client_id !== 'good') return r.fulfill({ status: 400, json: { code: 'twitch.unknown_client_id' } })
    state.overview = { ...state.overview, client_id }
    return r.fulfill({ status: 204 })
  })
  await page.goto('/admin/setup')
  await page.getByRole('button', { name: zh.setup.next }).click()
  await expect(heading(page, 'clientId')).toBeVisible()
  await expect(page.getByRole('button', { name: zh.twitch.save })).toHaveCount(0)

  const field = page.getByLabel(zh.twitch.clientId, { exact: true })
  await field.fill('wrong')
  await field.press('Enter')
  await expect(page.locator('#setup-client-id-error')).toHaveText(zh.errors.twitch.unknown_client_id)
  await expect(heading(page, 'clientId')).toBeVisible()
  await expect(page.locator('.p-toast-message')).toHaveCount(0)

  await field.fill('good')
  await page.getByRole('button', { name: zh.setup.next }).click()
  await expect(heading(page, 'signIn')).toBeVisible()
})

test('signing in from setup: the code can be copied, and the Client ID is changed on its own step', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  await page.route('**/api/admin/first-run', (r) => r.fulfill({ json: { done: false } }))
  const expires = Date.now() + 600_000
  await mockAdmin(page, {
    overview: { client_id: 'cid', scopes: [], status: { state: 'pending', user_code: 'WDJB-MJHT', verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: expires } },
  })
  await page.goto('/admin/setup')
  await expect(heading(page, 'signIn')).toBeVisible()
  await expect(page.getByRole('button', { name: zh.twitch.changeClientId })).toHaveCount(0)
  await page.getByRole('button', { name: zh.twitch.copyCode }).click()
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe('WDJB-MJHT')
})
