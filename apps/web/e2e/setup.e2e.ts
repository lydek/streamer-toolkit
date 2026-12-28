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

test('adding to OBS fits a narrow window, with the switches and with the addresses alone', async ({ page }) => {
  await page.route('**/api/admin/first-run', (r) => r.fulfill({ json: { done: false } }))
  const state = await mockAdmin(page, { overview: { client_id: 'cid', scopes: ['user:read:chat'], status: { state: 'signed_in', user_id: '1', login: 'me' } } })
  state.obs = { ...state.obs, status: { state: 'connected', reason: null } }
  let connected = true
  const scene = '遊戲畫面（小窗）加上很長的場景名稱'
  await page.route('**/api/admin/obs/sources', (r) =>
    r.fulfill({ json: { connected, local: true, live_scene: connected ? scene : null, scenes: connected ? [scene] : [], sources: [] } }),
  )
  for (const on of [true, false]) {
    connected = on
    for (const width of [1280, 390, 320]) {
      await page.setViewportSize({ width, height: 800 })
      await page.goto('/admin/setup')
      await expect(heading(page, 'overlays')).toBeVisible()
      await expect(page.getByRole('switch')).toHaveCount(on ? 4 : 0)
      await expect(page.getByText(zh.obsSources.audioOnly)).toBeVisible()
      expect(await scrollsSideways(page), `${width}px`).toBe(false)
      await page.screenshot({ path: `test-results/setup-overlays-${on ? 'on' : 'off'}-${width}.png`, fullPage: true })
    }
  }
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
  await page.getByRole('button', { name: zh.setup.later }).click()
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
  await page.getByRole('button', { name: zh.copy.label.replace('{name}', zh.copy.code) }).click()
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe('WDJB-MJHT')
})

test('setup shows the app’s name, five step bars in one row, and each address in a box with its copy button', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/first-run', (r) => r.fulfill({ json: { done: false } }))
  await page.goto('/admin/setup')
  await expect(heading(page, 'register')).toBeVisible()
  await expect(page.locator('.setup .brand')).toContainText(zh.app.name)
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(zh.setup.title)
  const steps = page.getByRole('list', { name: zh.setup.steps }).getByRole('listitem')
  await expect(steps).toHaveCount(5)
  await expect(steps.first()).toHaveAttribute('aria-current', 'step')
  for (const [width, height] of [[1280, 720], [390, 844]] as const) {
    await page.setViewportSize({ width, height })
    // One row: every bar starts at the same height.
    const tops = await steps.evaluateAll((lis) => lis.map((li) => Math.round(li.getBoundingClientRect().top)))
    expect(new Set(tops).size, `${width}px`).toBe(1)
    const inBox = await page.locator('.copy').evaluateAll((boxes) =>
      boxes.map((box) => {
        const b = box.getBoundingClientRect()
        const button = box.querySelector('button')!.getBoundingClientRect()
        const border = getComputedStyle(box).borderTopWidth
        return border !== '0px' && button.left >= b.left && button.right <= b.right && button.top >= b.top && button.bottom <= b.bottom
      }),
    )
    expect(inBox, `${width}px`).toEqual([true, true])
    expect(await scrollsSideways(page), `${width}px`).toBe(false)
  }
})

test('上一步 is hidden on the first step but keeps its place, so 稍後再設定 and 下一步 stay put', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/first-run', (r) => r.fulfill({ json: { done: false } }))
  await page.goto('/admin/setup')
  const back = page.getByRole('button', { name: zh.setup.back, includeHidden: true })
  const later = page.getByRole('button', { name: zh.setup.later })
  const next = page.getByRole('button', { name: zh.setup.next })
  const xs = async () => Promise.all([later, next].map(async (b) => Math.round((await b.boundingBox())!.x)))
  for (const width of [1280, 390]) {
    await page.setViewportSize({ width, height: 800 })
    await page.goto('/admin/setup')
    await expect(heading(page, 'register')).toBeVisible()
    await expect(back).toBeHidden()
    const first = await xs()
    await next.click()
    await expect(heading(page, 'clientId')).toBeVisible()
    await expect(back).toBeVisible()
    expect(await xs(), `${width}px`).toEqual(first)
  }
})
