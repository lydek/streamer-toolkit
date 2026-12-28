// Names as long as the Host takes them (src/api/limits.json), and the longest default texts, API mocked.
import { type Locator, expect, test } from '@playwright/test'
import limits from '../src/api/limits.json' with { type: 'json' }
import { mockAdmin, scrollsSideways, zh } from './fixtures'

const module = (id: string) => ({ id, enabled: true, closed: false })
const box = async (target: Locator) => (await target.boundingBox())!
const long = (max: number) => '週末晚上的歌回限定'.repeat(12).slice(0, max)

test('the longest reward name neither widens the song rules on a phone nor leaves its picker off the right end', async ({ page }) => {
  await mockAdmin(page, { modules: [module('songs')] })
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [{ id: 'long', title: long(limits.rewards.titleMax) }] }))
  const rules = { blocked: [], favor_old: true, fuzzy: true, hints: true, per_viewer: 2, random_days: 7, same_song_days: 3, reward_id: 'long', random_reward_id: null }
  await page.route('**/api/admin/song-rules', (r) => r.fulfill({ json: { rules, replies: {} } }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.setViewportSize({ width: 1280, height: 900 })
  await page.goto('/admin/song-rules')
  const pickers = page.locator('main .form-row .p-select')
  await expect(pickers.first()).toContainText(long(5))
  const [first, second] = await Promise.all([box(pickers.nth(0)), box(pickers.nth(1))])
  expect(first.x + first.width).toBeCloseTo(second.x + second.width, 0)

  await page.setViewportSize({ width: 390, height: 844 })
  await expect.poll(() => scrollsSideways(page)).toBe(false)
})

test('the mode in use keeps its mark on one line beside the longest name', async ({ page }) => {
  await mockAdmin(page)
  const mode = { id: 'a', name: long(limits.modes.nameMax), icon: 'microphone', scene: 'Live', sources: [], audio: [], music: null, chat: null, rest: null, warnings: null }
  await page.route('**/api/admin/modes', (r) => r.fulfill({ json: { modes: [mode, { ...mode, id: 'b', name: 'B' }], active: 'a' } }))
  for (const width of [1280, 390]) {
    await page.setViewportSize({ width, height: 900 })
    await page.goto('/admin/modes')
    const mark = page.locator('main .grid').getByText(zh.modes.inUse, { exact: true })
    await expect(mark).toBeVisible()
    const lines = await mark.evaluate((el) => {
      const text = document.createRange()
      text.selectNodeContents(el)
      return text.getClientRects().length
    })
    expect(lines, `${width}px`).toBe(1)
  }
})

test('on a phone the KEY goes under a long title and stays beside a short one', async ({ page }) => {
  await mockAdmin(page, { modules: [module('songs'), module('singing-booth')] })
  let title = '晴天'
  const singing = () => ({ id: 'r1', title, artist: 'YOASOBI', viewer: null, key_shift: 0 })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: { singing: singing(), queued: [], sung: [], reviews: [], unsettled: [] } }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.route('**/api/admin/singing-booth', (r) => r.fulfill({ json: { address: '127.0.0.1:8765', connected: true, requests: [] } }))
  await page.setViewportSize({ width: 390, height: 844 })
  const places = async () => {
    await page.goto('/admin/songs')
    const name = page.locator('[data-singing] b', { hasText: title })
    await expect(name).toBeVisible()
    return Promise.all([box(name), box(page.locator('[data-key]')), box(page.locator('[data-singing]'))])
  }
  const [short, beside] = await places()
  expect(beside.y).toBeLessThan(short.y + short.height)
  title = '夜に駆ける（Racing Into the Night）'
  const [name, under, card] = await places()
  expect(under.y).toBeGreaterThanOrEqual(name.y + name.height)
  expect(name.width).toBeGreaterThan(card.width * 0.9)
})

test('on a phone a thank-you’s switch sits beside its name, and its default text fits the field', async ({ page }) => {
  await mockAdmin(page, { modules: [module('bot')] })
  // The braces are escaped in the locale file.
  const message = zh.bot.greetings.follow.example.replace(/\{'(.)'\}/g, '$1')
  const greet = { enabled: true, message }
  const greetings = { follow: greet, first_chat: greet, returning: { ...greet, days: 7, post: false }, sub: greet, raid: greet, bits: { enabled: true, small: message, medium: message, large: message } }
  await page.route('**/api/admin/bot/greetings', (r) => r.fulfill({ json: greetings }))
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/greetings')
  const row = page.locator('main .form-row', { has: page.locator('#greet-follow') })
  const input = row.locator('#greet-follow')
  await expect(input).toHaveValue(message)
  const [name, toggle, field] = await Promise.all([box(row.locator('.label')), box(row.locator('.p-toggleswitch')), box(input)])
  expect(toggle.y + toggle.height / 2).toBeCloseTo(name.y + name.height / 2, -1)
  expect(toggle.y + toggle.height).toBeLessThanOrEqual(field.y)
  expect(await input.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
})
