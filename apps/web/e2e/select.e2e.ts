// What can be highlighted, as in a desktop app: only chat, typed text, codes, addresses, errors and diagnostics.
import { type Locator, expect, test } from '@playwright/test'
import type { components } from '../src/api/schema'
import { mockAdmin } from './fixtures'

type Schemas = components['schemas']

const none = (l: Locator) => expect(l).toHaveCSS('user-select', 'none')
const text = (l: Locator) => expect(l).toHaveCSS('user-select', 'text')

/** What a double click highlights. */
async function picked(l: Locator, position?: { x: number; y: number }) {
  await l.evaluate(() => getSelection()!.removeAllRanges())
  await l.dblclick({ position })
  return l.evaluate(() => getSelection()!.toString().trim())
}

test('a dialog, modal by the browser, cannot be highlighted', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
  await page.goto('/admin/')
  await page.getByRole('button', { name: /^Twitch：/ }).click()
  const title = page.locator('#drawer-connections').getByRole('heading').first()
  await none(title)
  expect(await picked(title)).toBe('')
  await text(page.locator('#chat-dock [role="log"]'))
})

test('records and statuses cannot be highlighted, diagnostics can', async ({ page }) => {
  await mockAdmin(page, { overview: { client_id: 'cid', scopes: [], status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/diagnostics/connections', (r) =>
    r.fulfill({ json: { twitch_signed_in: false, twitch_latency_ms: null, eventsub_connected: false, eventsub_subscriptions: null, eventsub_missing: [], obs_connected: false } satisfies Schemas['Connections'] }),
  )

  await page.goto('/admin/settings/connections')
  const cell = page.locator('.perm-table tbody td').first()
  await none(cell)
  expect(await picked(cell)).toBe('')
  await none(page.locator('#obs-status'))

  await page.goto('/admin/settings/debug')
  const facts = page.locator('.facts')
  await none(facts.locator('dt').first())
  const fact = facts.locator('dd').first()
  await text(fact)
  // On its words: the rest of the wide cell is empty.
  expect(await picked(fact, { x: 36, y: 18 })).not.toBe('')
})

test('the new version notice cannot be highlighted', async ({ page }) => {
  await mockAdmin(page, { update: { current: '0.1.0', available: '0.2.0', check: true, can_check: true } })
  await page.goto('/admin/')
  const heading = page.locator('#update-heading')
  await none(heading)
  expect(await picked(heading, { x: 8, y: 8 })).toBe('')
})

test('the version can be highlighted', async ({ page }) => {
  await mockAdmin(page)
  await page.goto('/admin/settings/about')
  const version = page.locator('span.copyable', { hasText: 'Streamer Toolkit' })
  await text(version)
  expect(await picked(version)).not.toBe('')
})

test('in the pinned chat window the chat can be highlighted, its own text cannot', async ({ page }) => {
  const payload = { userId: 'u', userName: '小魚', text: '晚安', broadcasterId: 'b', firstChat: true }
  const message = { id: 'c1', type: 'chat.message', seq: 1, occurredAt: '2026-11-30T10:00:00.000Z', payload }
  let close = () => {}
  await page.routeWebSocket(/\/ws\/overlay/, (ws) => {
    close = () => void ws.close()
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [message] } }))
  })
  await page.goto('/overlay/chat-window/')
  await none(page.locator('.tag'))
  await expect(page.locator('.lines .text')).not.toHaveCSS('user-select', 'none')
  close()
  await none(page.locator('.status span'))
})
