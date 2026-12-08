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
