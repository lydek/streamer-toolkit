// Dialogs over the rest of the admin (the browser's top layer), with the admin API mocked.
import { type Page, expect, test } from '@playwright/test'
import { openAdmin, pushAdmin, twitchStatus, zh } from './fixtures'

const signedOut = { client_id: 'cid', scopes: [], status: { state: 'signed_out' as const } }

/** The home's connections drawer, and the permission list its Twitch sign-in opens. */
async function openPermissionList(page: Page) {
  await page.getByRole('button', { name: /^Twitch：/ }).click()
  await page.locator('#drawer-connections').getByRole('button', { name: zh.twitch.login }).click()
  const list = page.getByRole('dialog', { name: zh.features.scopes.pickTitle })
  await expect(list).toBeVisible()
  return list
}

test('a feature ticked while signing in from the home drawer turns on after the sign-in', async ({ page }) => {
  await openAdmin(page, { overview: signedOut, modules: [{ id: 'bot', enabled: false, closed: false }] })
  await page.route('**/api/admin/twitch/login', (r) =>
    r.fulfill({ json: { user_code: 'ABCD-EFGH', verification_uri: 'https://www.twitch.tv/activate', expires_in_secs: 1800 } }),
  )
  const puts: unknown[] = []
  await page.route('**/api/admin/modules/*', (r) => {
    puts.push([new URL(r.request().url()).pathname, r.request().postDataJSON()])
    return r.fulfill({ status: 204 })
  })
  const list = await openPermissionList(page)
  await list.getByRole('checkbox', { name: new RegExp(zh.features.bot.name) }).check()
  const login = page.waitForResponse('**/api/admin/twitch/login')
  await list.getByRole('button', { name: zh.features.scopes.signIn }).click()
  await login
  // The user closes the drawer to authorize in the browser.
  await page.getByRole('button', { name: zh.drawer.close }).click()
  const pending = { state: 'pending' as const, user_code: 'ABCD-EFGH', verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: Date.now() + 60_000 }
  await pushAdmin(page, twitchStatus({ ...signedOut, status: pending }, 100))
  await pushAdmin(page, twitchStatus({ client_id: 'cid', scopes: ['user:write:chat'], status: { state: 'signed_in', user_id: '1', login: 'me' } }, 101))
  await expect.poll(() => puts).toEqual([['/api/admin/modules/bot', { enabled: true, close: false }]])
})

/** The element the browser draws above all the others: the last one of its top layer. */
async function topmost(page: Page) {
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('DOM.getDocument')
  const { nodeIds } = await cdp.send('DOM.getTopLayerElements')
  const classes = []
  for (const nodeId of nodeIds) {
    const { node } = await cdp.send('DOM.describeNode', { nodeId })
    if (node.nodeName.startsWith('::')) continue // a ::backdrop
    const at = node.attributes?.indexOf('class') ?? -1
    classes.push(at < 0 ? '' : node.attributes![at + 1])
  }
  await cdp.detach()
  return classes.at(-1)
}

const reward = {
  id: 'own', title: 'Hydrate', prompt: '', cost: 100, background_color: '#9146FF', is_enabled: true, is_paused: false,
  is_user_input_required: false, skip_queue: false, cooldown_seconds: null, max_per_stream: null,
  max_per_user_per_stream: null, manageable: true,
}

test('toasts stay above an open dialog, whether they come before or after it', async ({ page }) => {
  await openAdmin(page, { modules: [{ id: 'rewards', enabled: true, closed: false }] })
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [reward] }))
  let fail = () => {}
  await page.route('**/api/admin/rewards/*', async (r) => {
    await new Promise<void>((done) => (fail = done))
    await r.fulfill({ status: 500, json: { code: 'e2e.failed' } })
  })
  await page.goto('/admin/rewards')
  const toast = page.locator('.p-toast-message')
  const add = page.getByRole('button', { name: zh.rewards.add })
  const dialog = page.locator('dialog.reward-dialog')
  const flip = async () => {
    const sent = page.waitForRequest('**/api/admin/rewards/*')
    await page.getByRole('combobox', { name: zh.rewards.state.label.replace('{name}', reward.title) }).click()
    await page.getByRole('option', { name: zh.rewards.state.off, exact: true }).click()
    await sent
  }

  // The answer arrives after the dialog opened.
  await flip()
  await add.click()
  await expect(dialog).toBeVisible()
  fail()
  await expect(toast).toBeVisible()
  // An error can be copied.
  await expect(toast.locator('.p-toast-detail')).toHaveCSS('user-select', 'text')
  await expect.poll(() => topmost(page)).toContain('p-toast')
  // Bottom right, where OpenVue put it before it was a popover (polled: the toast slides in).
  const gap = async () => {
    const box = (await toast.boundingBox())!
    const view = page.viewportSize()!
    return Math.max(view.width - box.x - box.width, view.height - box.y - box.height)
  }
  await expect.poll(gap).toBeLessThan(60)

  // It outlives the dialog, and a dialog opened over it goes under it too.
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  await expect(toast).toBeVisible()
  await add.click()
  await expect(dialog).toBeVisible()
  await expect.poll(() => topmost(page)).toContain('p-toast')
})

test('on a phone only the newest notification shows, but a failure stays', async ({ page }) => {
  await page.addInitScript(() => {
    let calls = 0
    // The first copy is refused.
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: async () => { if (!calls++) throw new Error('refused') } } })
  })
  await openAdmin(page, {
    overview: {
      client_id: 'cid', scopes: [], irc_connected: true, status: { state: 'signed_in', user_id: '42', login: 'me' },
      bot_account: { state: 'pending', user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: Date.now() + 600_000 },
    },
  })
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/settings/connections')
  const copyUrl = page.getByRole('button', { name: zh.settings.bot.copyUrl })
  await copyUrl.click()
  await copyUrl.click()
  await page.getByRole('button', { name: zh.settings.bot.copyCode }).click()
  const shown = page.locator('.p-toast-message:visible')
  await expect(shown).toHaveText([new RegExp(`${zh.toast.error}\\s*${zh.chat.copyFailed}`), new RegExp(`${zh.toast.success}\\s*${zh.settings.bot.codeCopied}`)])
  // One line each: the kind beside the words.
  for (const box of await shown.all()) expect((await box.boundingBox())!.height).toBeLessThan(60)

  await page.setViewportSize({ width: 1280, height: 800 })
  await expect(shown).toHaveCount(3)
})

test('Esc in a dialog opened from a drawer closes only the dialog, the next one the drawer', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 }) // wide: the drawer is not modal
  await openAdmin(page, { overview: signedOut })
  const list = await openPermissionList(page)
  await page.keyboard.press('Escape')
  await expect(list).toBeHidden()
  await expect(page.locator('#drawer-connections')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.locator('#drawer-connections')).toHaveCount(0)
})

test('deleting a mode asks in the same dialog with the focus on 取消, so Enter deletes nothing', async ({ page }) => {
  const mode = { id: 'm1', name: '唱歌', icon: 'microphone', scene: null, sources: [], audio: [], music: null, break_card: null, chat: null, clips: null, rewards: null }
  await openAdmin(page, { modules: [] })
  const puts: unknown[] = []
  await page.route('**/api/admin/modes', (r) => {
    if (r.request().method() === 'PUT') puts.push(r.request().postDataJSON())
    return r.fulfill({ json: { modes: [mode], active: null } })
  })
  await page.goto('/admin/modes')
  await page.getByRole('button', { name: zh.modes.editOf.replace('{name}', '唱歌') }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('button', { name: zh.modes.delete }).focus()
  await page.keyboard.press('Enter')
  await expect(dialog).toContainText(zh.modes.deleteTitle.replace('{name}', '唱歌'))
  await expect(dialog.getByRole('button', { name: zh.features.cancel })).toBeFocused()
  await page.keyboard.press('Enter')
  // Back on the form, the dialog still holds the focus.
  await expect(dialog.getByRole('button', { name: zh.modes.save })).toBeVisible()
  expect(await dialog.evaluate((el) => el.contains(document.activeElement))).toBe(true)
  expect(puts).toEqual([])
})
