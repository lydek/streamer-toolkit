// State the Host pushes on `/ws/admin` instead of being asked for: the Twitch status and the open overlays (API and
// `/ws/admin` mocked).
import { expect, test } from '@playwright/test'
import { openAdmin, overlayConnections, pushAdmin, twitchStatus, zh } from './fixtures'

test('an idle admin window asks for neither the Twitch status nor the open overlays, and follows what is pushed', async ({ page }) => {
  await page.clock.install()
  const asked: string[] = []
  page.on('request', (r) => {
    const path = new URL(r.url()).pathname
    if (path === '/api/admin/twitch' || path === '/api/admin/overlays') asked.push(path)
  })
  await openAdmin(page, { modules: [{ id: 'chat', enabled: true, closed: false }] })
  await page.clock.fastForward('01:00')
  expect(asked).toEqual([])

  // Signed in on the Host: the app bar's Twitch light follows the pushed status.
  await pushAdmin(page, twitchStatus({ client_id: 'cid', status: { state: 'signed_in', user_id: '42', login: 'me' } }, 50))
  await expect(page.getByRole('banner')).toContainText('me')
  // An overlay added to OBS shows in the simulation dialog at once.
  await page.getByRole('banner').getByRole('button', { name: zh.simulate.dialog.title }).click()
  const chat = page.getByRole('dialog', { name: zh.simulate.dialog.title }).locator('[data-row="chat"]')
  // These mocks' snapshot has no counts yet (the Host's always does): unknown until the first arrives.
  await expect(chat).toContainText(zh.simulate.dialog.unknown)
  await pushAdmin(page, overlayConnections({}, 55))
  await expect(chat).toContainText(zh.simulate.dialog.notInObs)
  await pushAdmin(page, overlayConnections({ chat: 1 }, 60))
  await expect(chat).toContainText(zh.simulate.dialog.connected)
  expect(asked).toEqual([])
})
