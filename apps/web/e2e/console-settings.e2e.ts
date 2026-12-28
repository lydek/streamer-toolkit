// Settings › 遙控台: on/off, the URL and port, adding a device with a pairing code, revoking (API and `/ws/admin`
// mocked; a pairing shows up as a pushed `console.devices`, never by asking again).
import { type Page, expect, test } from '@playwright/test'
import type { components } from '../src/api/schema'
import { mockAdmin, pushAdmin, zh, zhError } from './fixtures'

type Schemas = components['schemas']
const c = zh.settings.console

const fill = (s: string, values: Record<string, string | number>) =>
  Object.entries(values).reduce((text, [k, v]) => text.replaceAll(`{${k}}`, String(v)), s)

const device = (i: number, name = `裝置${i}`): Schemas['Device'] => ({
  id: `d${i}`,
  name,
  createdAt: '2026-11-29T12:14:00.000Z',
  lastUsedAt: new Date().toISOString(),
})

let seq = 0
/** The Host's `console.devices` push. */
const devicesEvent = (devices: Schemas['Device'][]): Schemas['ConsoleDevicesEvent'] => ({
  id: `cd-${++seq}`,
  type: 'console.devices',
  version: 1,
  seq: 1000 + seq,
  occurredAt: '2026-11-29T12:00:00.000Z',
  source: 'system',
  payload: { devices },
})

interface Calls {
  puts: unknown[]
  pairing: string[]
  revoked: string[]
}

/** Opens the section with the console as `view` and `devices` paired; records what the page asked for. */
async function open(page: Page, view: Partial<Schemas['ConsoleView']> = {}, devices: Schemas['Device'][] = [], pushed = true) {
  await mockAdmin(page)
  let current: Schemas['ConsoleView'] = { enabled: true, port: 47820, devices_unread: false, revocation_unsaved: false, status: { state: 'listening', port: 47820 }, ...view }
  const calls: Calls = { puts: [], pairing: [], revoked: [] }
  await page.route('**/api/admin/console', (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: current })
    const body = r.request().postDataJSON() as Schemas['ConsoleBody']
    calls.puts.push(body)
    if (body.port < 1024) return r.fulfill({ status: 400, json: { code: 'console.port_invalid' } })
    current = {
      enabled: body.enabled,
      port: body.port,
      devices_unread: false,
      revocation_unsaved: false,
      status: body.enabled ? { state: 'listening', port: body.port } : { state: 'off' },
    }
    return r.fulfill({ json: current })
  })
  await page.route('**/api/admin/console/pairing', (r) => {
    calls.pairing.push(r.request().method())
    if (r.request().method() === 'DELETE') return r.fulfill({ status: 204 })
    const n = calls.pairing.filter((m) => m === 'POST').length
    return r.fulfill({ json: { code: n === 1 ? '48291736' : '11112222', expiresAt: new Date(Date.now() + 5 * 60_000).toISOString() } })
  })
  await page.route('**/api/admin/console/devices**', (r) => {
    calls.revoked.push(new URL(r.request().url()).pathname.split('/').pop()!)
    return r.fulfill({ status: 204 })
  })
  await page.goto('/admin/settings/console')
  await expect(page.getByRole('heading', { name: c.title, level: 2 })).toBeVisible()
  // As the Host's snapshot has it; `pushed: false` leaves the list unknown at first.
  if (pushed) await pushAdmin(page, devicesEvent(devices))
  return calls
}

const addButton = (page: Page) => page.getByRole('button', { name: c.add })

test('on, with no devices: the URL to paste into OBS, and adding is open', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  await open(page)
  await expect(page.getByRole('region', { name: c.title }).getByText(c.state.listening, { exact: true })).toBeVisible()
  await expect(page.getByText('http://127.0.0.1:47820/', { exact: true })).toBeVisible()
  await expect(page.getByText(c.empty)).toBeVisible()
  await expect(page.getByRole('button', { name: c.revokeAll })).toHaveCount(0)
  await expect(addButton(page)).toBeEnabled()
  await page.getByRole('button', { name: fill(zh.copy.label, { name: c.url }) }).click()
  await expect(page.getByText(fill(zh.copy.done, { name: c.url }))).toBeVisible()
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('http://127.0.0.1:47820/')
})

test('adding a device shows the code until the device pairs, then says who paired', async ({ page }) => {
  const calls = await open(page)
  await addButton(page).click()
  const dialog = page.getByRole('dialog', { name: c.pairTitle })
  await expect(dialog).toContainText('4829 1736')
  // The address to open can be copied out of the dialog.
  await expect(dialog.locator('p.copyable')).toHaveCSS('user-select', 'text')
  await expect(dialog.locator('.code-big')).toHaveCSS('user-select', 'text')
  await expect(dialog.locator('.code-big .sr-only')).toHaveCSS('user-select', 'none')
  await expect(dialog.getByText(fill(c.codeLabel, { digits: '4 8 2 9 1 7 3 6' }))).toBeAttached()
  await expect(dialog).toContainText(fill(c.left, { time: '' }).trim())
  // A new code replaces the old one.
  await dialog.getByRole('button', { name: c.newCode }).click()
  await expect(dialog).toContainText('1111 2222')
  await expect(page.getByText(c.newCodeDone)).toBeVisible()

  await pushAdmin(page, devicesEvent([device(1, 'OBS Dock')]))
  await expect(dialog).toBeHidden()
  await expect(page.getByText(fill(c.paired, { name: 'OBS Dock' }))).toBeVisible()
  await expect(page.getByRole('rowheader', { name: 'OBS Dock' })).toBeVisible()
  await expect(page.locator('#console-devices-sub')).toHaveText(fill(c.count, { n: 1 }))
  // Records are interface, not text to copy (only chat, codes, addresses, errors and diagnostics are).
  await expect(page.getByRole('rowheader', { name: 'OBS Dock' })).toHaveCSS('user-select', 'none')
  await expect(page.getByRole('button', { name: fill(c.revokeLabel, { name: 'OBS Dock' }) })).toHaveCSS('user-select', 'none')
  // Paired: the code was used, so nothing is voided.
  expect(calls.pairing).toEqual(['POST', 'POST'])
})

test('closing the code dialog voids the code', async ({ page }) => {
  const calls = await open(page)
  await addButton(page).click()
  const dialog = page.getByRole('dialog', { name: c.pairTitle })
  await dialog.getByRole('button', { name: zh.twitch.cancel }).click()
  await expect(dialog).toBeHidden()
  await expect.poll(() => calls.pairing).toEqual(['POST', 'DELETE'])
})

test('an expired code says so and makes 換一組 the main button', async ({ page }) => {
  await page.clock.install()
  await open(page)
  await addButton(page).click()
  const dialog = page.getByRole('dialog', { name: c.pairTitle })
  await page.clock.fastForward('05:01')
  await expect(dialog.getByRole('alert')).toHaveText(c.expired)
  await expect(dialog.getByRole('button', { name: c.newCode })).not.toHaveClass(/p-button-secondary/)
})

test('revoking one device or all of them asks first', async ({ page }) => {
  const calls = await open(page, {}, [device(1, 'OBS Dock'), device(2, '筆電')])
  await page.getByRole('button', { name: fill(c.revokeLabel, { name: '筆電' }) }).click()
  const one = page.getByRole('dialog', { name: fill(c.revokeTitle, { name: '筆電' }) })
  await one.getByRole('button', { name: zh.twitch.cancel }).click()
  expect(calls.revoked).toEqual([])
  await page.getByRole('button', { name: fill(c.revokeLabel, { name: '筆電' }) }).click()
  await one.getByRole('button', { name: c.revoke, exact: true }).click()
  await expect.poll(() => calls.revoked).toEqual(['d2'])
  await expect(page.getByText(fill(c.revoked, { name: '筆電' }))).toBeVisible()
  await pushAdmin(page, devicesEvent([device(1, 'OBS Dock')]))
  await expect(page.getByRole('rowheader', { name: '筆電' })).toHaveCount(0)

  await page.getByRole('button', { name: c.revokeAll }).click()
  const all = page.getByRole('dialog', { name: fill(c.revokeAllTitle, { n: 1 }) })
  await all.getByRole('button', { name: c.revokeAll }).click()
  await expect.poll(() => calls.revoked).toEqual(['d2', 'devices'])
  await pushAdmin(page, devicesEvent([]))
  await expect(page.getByText(c.empty)).toBeVisible()
})

test('with 10 devices adding is closed and the count says why', async ({ page }) => {
  await open(page, {}, Array.from({ length: 10 }, (_, i) => device(i)))
  await expect(page.locator('#console-devices-sub')).toHaveText(fill(c.fullNote, { n: 10 }))
  await expect(addButton(page)).toBeDisabled()
})

test('switching off hides the URL and closes adding; the devices stay listed', async ({ page }) => {
  const calls = await open(page, {}, [device(1, 'OBS Dock')])
  await page.getByRole('switch', { name: c.toggle }).click()
  await expect.poll(() => calls.puts).toEqual([{ enabled: false, port: 47820 }])
  await expect(page.getByRole('region', { name: c.title }).getByText(c.state.off, { exact: true })).toBeVisible()
  await expect(page.getByText('http://127.0.0.1:47820/', { exact: true })).toHaveCount(0)
  await expect(addButton(page)).toBeDisabled()
  await expect(page.getByRole('rowheader', { name: 'OBS Dock' })).toBeVisible()
})

test('a new port asks first, since every device has to pair again', async ({ page }) => {
  const calls = await open(page)
  const port = page.getByRole('textbox', { name: c.port })
  await port.fill('80x')
  await page.getByRole('button', { name: c.apply }).click()
  await expect(page.getByRole('alert').filter({ hasText: fill(c.portRange, { min: 1024, max: 65535 }) })).toBeVisible()

  await port.fill('47830')
  await page.getByRole('button', { name: c.apply }).click()
  const dialog = page.getByRole('dialog', { name: fill(c.portTitle, { port: 47830 }) })
  await dialog.getByRole('button', { name: zh.twitch.cancel }).click()
  await expect(port).toHaveValue('47820')
  expect(calls.puts).toEqual([])

  await port.fill('47830')
  await port.press('Enter')
  await dialog.getByRole('button', { name: c.portOk }).click()
  await expect.poll(() => calls.puts).toEqual([{ enabled: true, port: 47830 }])
  await expect(page.getByText(fill(c.portDone, { port: 47830 }))).toBeVisible()
  await expect(page.getByText('http://127.0.0.1:47830/', { exact: true })).toBeVisible()
})

test('a port in use is said by the field and in the status', async ({ page }) => {
  await open(page, { status: { state: 'failed', port: 47820, code: 'console.port_in_use' } })
  await expect(page.getByRole('region', { name: c.title }).getByText(c.state.portInUse, { exact: true })).toBeVisible()
  await expect(page.getByRole('alert').filter({ hasText: zhError('console.port_in_use', { port: 47820 }) })).toBeVisible()
  await expect(addButton(page)).toBeDisabled()
})

test('fits 390px without scrolling sideways', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 })
  await open(page, {}, [device(1, '一個名字很長很長很長很長很長很長很長很長的裝置')])
  await expect(page.getByRole('rowheader').first()).toBeVisible()
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true)
})

test('a list that arrives after the code is shown is what was there, not a pairing', async ({ page }) => {
  await open(page, {}, [], false)
  await addButton(page).click()
  const dialog = page.getByRole('dialog', { name: c.pairTitle })
  await expect(dialog).toContainText('4829 1736')
  await pushAdmin(page, devicesEvent([device(1, 'OBS Dock')]))
  await expect(page.getByRole('rowheader', { name: 'OBS Dock' })).toBeVisible()
  await expect(dialog).toBeVisible()
  await pushAdmin(page, devicesEvent([device(1, 'OBS Dock'), device(2, '筆電')]))
  await expect(dialog).toBeHidden()
  await expect(page.getByText(fill(c.paired, { name: '筆電' }))).toBeVisible()
})
