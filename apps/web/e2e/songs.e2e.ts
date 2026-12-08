// 點歌 page layout, with the admin API mocked (the queue's behaviour is tested in crates/modules/songs).
import { expect, test } from '@playwright/test'
import { mockAdmin, scrollsSideways, zh } from './fixtures'

const modules = [{ id: 'songs', enabled: true, closed: false }]

test('the add-song form stays one control high instead of stretching the song picker', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: { singing: null, queued: [], sung: [], reviews: [] } }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.goto('/admin/songs')
  const form = page.getByRole('form', { name: zh.songs.add })
  const viewer = form.getByRole('textbox', { name: zh.songs.for })
  const pick = form.locator('.pick')
  await expect(pick).toBeVisible()
  for (const [width, height] of [
    [1440, 900],
    [800, 900],
    [390, 844],
  ] as const) {
    await page.setViewportSize({ width, height })
    const [p, v] = await Promise.all([pick.boundingBox(), viewer.boundingBox()])
    // In a column the picker's 18rem flex basis became its height (about 288px).
    expect(p!.height, `picker at ${width}px`).toBeLessThanOrEqual(v!.height + 8)
    expect(await scrollsSideways(page), `${width}px`).toBe(false)
  }
})

test('two columns on a wide window, one from 800px down', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: { singing: null, queued: [], sung: [], reviews: [] } }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.goto('/admin/songs')
  const now = page.getByRole('region', { name: zh.songs.now })
  const add = page.getByRole('form', { name: zh.songs.add })
  await expect(add).toBeVisible()
  for (const [width, side] of [
    [1440, true],
    [800, false],
  ] as const) {
    await page.setViewportSize({ width, height: 900 })
    const [n, a] = await Promise.all([now.boundingBox(), add.boundingBox()])
    expect(a!.x > n!.x + n!.width - 1, `${width}px`).toBe(side)
  }
})

const request = (id: string, title: string, more: object = {}) => ({
  id,
  song_id: `s-${id}`,
  title,
  artist: '',
  viewer: null,
  by_hand: false,
  points: false,
  random: false,
  requested_at: '2026-11-28T12:00:00.000000Z',
  finished_at: null,
  ...more,
})
const long = '一首名字非常非常長的歌，長到在手機上一定要換行才放得下的那種歌名'
const fullBoard = {
  singing: request('r1', long, { artist: '周杰倫', viewer: '小魚', points: true, random: true }),
  queued: [request('r2', long, { artist: '田馥甄', viewer: '橘子' }), request('r3', '告白氣球', { random: true })],
  sung: [request('r0', '稻香', { finished_at: '2026-11-28T13:18:00.000000Z' })],
  reviews: [{ id: 'v1', words: long, viewer: '路人甲', song: null, score: 0, points: false, requested_at: '2026-11-28T12:00:00.000000Z' }],
}

test('the columns follow the content width: chat docked wide at 1280px stacks them, closed it does not', async ({ page }) => {
  await mockAdmin(page, { modules: [...modules, { id: 'chat', enabled: true, closed: false }] })
  let docked = true
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: docked, width: 640 } }))
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: fullBoard }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.setViewportSize({ width: 1280, height: 900 })
  const now = page.getByRole('region', { name: zh.songs.now })
  const add = page.getByRole('form', { name: zh.songs.add })
  for (const [open, side] of [
    [true, false],
    [false, true],
  ] as const) {
    docked = open
    await page.goto('/admin/songs')
    await expect(add).toBeVisible()
    const [n, a] = await Promise.all([now.boundingBox(), add.boundingBox()])
    expect(a!.x > n!.x + n!.width - 1, `chat ${open ? 'docked' : 'closed'}`).toBe(side)
    expect(await scrollsSideways(page)).toBe(false)
  }
})

test('at 390px long titles, a review and every row button fit without scrolling sideways; 已唱 starts folded', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: fullBoard }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/songs')
  await expect(page.locator('[data-review]')).toBeVisible()
  expect(await scrollsSideways(page)).toBe(false)
  const sung = page.locator('details[data-sung]')
  await expect(sung.locator('li')).toBeHidden()
  await sung.locator('summary').click()
  await expect(sung.locator('li')).toBeVisible()
  expect(await scrollsSideways(page)).toBe(false)
})

test('in the right column the add form is two rows: the song picker, then the viewer and 加入', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: { singing: null, queued: [], sung: [], reviews: [] } }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/admin/songs')
  const form = page.getByRole('form', { name: zh.songs.add })
  const [pick, viewer, add] = await Promise.all([
    form.locator('.pick').boundingBox(),
    form.getByRole('textbox', { name: zh.songs.for }).boundingBox(),
    form.getByRole('button', { name: zh.songs.addButton }).boundingBox(),
  ])
  const mid = (b: { y: number; height: number } | null) => b!.y + b!.height / 2
  expect(mid(viewer)).toBeGreaterThan(pick!.y + pick!.height)
  expect(Math.abs(mid(viewer) - mid(add))).toBeLessThan(8)
})

test('the song list’s search box keeps the card’s padding instead of touching its edge', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.goto('/admin/song-list')
  const search = page.getByRole('searchbox', { name: zh.songList.search })
  await expect(search).toBeVisible()
  const [box, card] = await Promise.all([search.boundingBox(), search.locator('xpath=ancestor::*[contains(@class,"tbl-wrap")][1]').boundingBox()])
  expect(box!.x - card!.x).toBeGreaterThanOrEqual(11)
})
