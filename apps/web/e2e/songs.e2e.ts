// 點歌 page layout, with the admin API mocked (the queue's behaviour is tested in crates/modules/songs).
import { expect, test } from '@playwright/test'
import { mockAdmin, scrollsSideways, zh } from './fixtures'

const modules = [{ id: 'songs', enabled: true, closed: false }]

test('adding a song by keyboard: type, tab to its + button, press Enter', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) =>
    r.request().method() === 'POST' ? r.fulfill({ status: 204 }) : r.fulfill({ json: { singing: null, queued: [], sung: [], reviews: [], unsettled: [] } }),
  )
  const songs = [{ id: 's9', title: '倒數', artist: '鄧紫棋', category_id: null, youtube_url: null, last_sung_at: null, request_count: 0 }]
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs, categories: [] } }))
  await page.goto('/admin/songs')
  const add = page.getByRole('region', { name: zh.songs.add })
  const search = add.getByRole('searchbox', { name: zh.songs.search })
  await search.fill('鄧')
  const plus = add.getByRole('button', { name: zh.songs.addLabel.replace('{title}', '倒數') })
  await expect(plus).toBeVisible()
  const sent = page.waitForRequest((r) => r.url().endsWith('/api/admin/song-requests') && r.method() === 'POST')
  await search.press('Tab')
  await expect(plus).toBeFocused()
  await page.keyboard.press('Enter')
  expect((await sent).postDataJSON()).toEqual({ song_id: 's9', viewer: null })
  for (const [width, height] of [
    [1440, 900],
    [390, 844],
  ] as const) {
    await page.setViewportSize({ width, height })
    expect(await scrollsSideways(page), `${width}px`).toBe(false)
  }
})

test('at 320px and the largest text the add button of a match stays inside its card', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 768 })
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: { singing: null, queued: [], sung: [], reviews: [], unsettled: [] } }))
  const songs = [{ id: 's1', title: '如果很多年以後我們在小小便當底下再次遇見', artist: '雨天製作所與深夜合唱團', category_id: null, youtube_url: null, last_sung_at: null, request_count: 0 }]
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs, categories: [] } }))
  await page.goto('/admin/songs')
  const add = page.getByRole('region', { name: zh.songs.add })
  await add.getByRole('searchbox', { name: zh.songs.search }).fill('如果')
  await page.evaluate(() => (document.documentElement.style.fontSize = '150%'))
  const plus = await add.locator('.results button').boundingBox()
  const card = (await add.boundingBox())!
  expect(plus!.x + plus!.width).toBeLessThanOrEqual(card.x + card.width)
})

test('two columns on a wide window, one from 800px down', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: { singing: null, queued: [], sung: [], reviews: [], unsettled: [] } }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.goto('/admin/songs')
  const now = page.getByRole('region', { name: zh.songs.now })
  const add = page.getByRole('region', { name: zh.songs.add })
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
  singing: request('r1', long, { artist: '周杰倫', viewer: '小魚', points: true, cost: 1_000_000, random: true, started_at: '2026-11-28T10:00:00.000000Z' }),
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
  const add = page.getByRole('region', { name: zh.songs.add })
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

test('at 390px long titles, a review, every row button and the 今天 tiles fit without scrolling sideways; 已唱 starts folded', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: fullBoard }))
  const songs = [{ id: 's-r1', title: long, artist: '周杰倫', category_id: null, youtube_url: null, last_sung_at: '2026-01-02T12:00:00Z', request_count: 9 }]
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs, categories: [] } }))
  await page.route('**/api/admin/song-rules', (r) => r.fulfill({ json: { rules: { random_days: 7 }, replies: {} } }))
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/songs')
  await expect(page.locator('[data-review]')).toBeVisible()
  // The stage at its fullest: how long it has been sung, what it cost and when it was last sung.
  const stage = page.getByRole('region', { name: zh.songs.now })
  await expect(stage.locator('[data-elapsed]')).toHaveText(new RegExp(zh.songs.elapsed.replace('{time}', '\\d+:\\d\\d:\\d\\d')))
  await expect(stage).toContainText(zh.songs.pointsCost.replace('{n}', '1,000,000'))
  await expect(stage).toContainText(zh.songs.lastWas.split('{')[0]!)
  await expect(page.locator('[data-today]')).toContainText(zh.songs.days.replace('{n}', '7'))
  expect(await scrollsSideways(page)).toBe(false)
  const sung = page.locator('details[data-sung]')
  await expect(sung.locator('li')).toBeHidden()
  await sung.locator('summary').click()
  await expect(sung.locator('li')).toBeVisible()
  // Song names are not text to copy, as everything but chat, codes, addresses, errors and diagnostics.
  await expect(sung.locator('li b')).toHaveCSS('user-select', 'none')
  expect(await scrollsSideways(page)).toBe(false)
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

const longList = {
  songs: Array.from({ length: 57 }, (_, i) => ({ id: `s${i}`, title: `如果很多年以後我們再次遇見 ${i}`, artist: '雨天製作所', category_id: 'c1', youtube_url: null, last_sung_at: null, request_count: i })),
  categories: [{ id: 'c1', name: '華語', requestable: true, songs: 57 }],
}

test('sorting from a pinned column name shows the new order from its first row', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: longList }))
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/admin/song-list')
  const first = page.locator('main tbody tr').first()
  await expect(first).toBeVisible()
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight))
  await page.getByRole('columnheader', { name: zh.songList.requested }).getByRole('button').click()
  await expect(first).toHaveAttribute('data-song', 's56')
  await expect(async () => {
    const names = (await page.locator('main thead th').first().boundingBox())!
    expect((await first.boundingBox())!.y).toBeGreaterThanOrEqual(names.y + names.height - 1)
  }).toPass({ timeout: 5_000 })
})

test('with no category, turning the page with songs ticked shows the new page from its first row', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: longList.songs.map((s) => ({ ...s, category_id: null })), categories: [] } }))
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/admin/song-list')
  const first = page.locator('main tbody tr').first()
  await first.getByRole('checkbox').check()
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight))
  // Seven rows, so the page is short: tall enough only with the window cut down.
  await page.setViewportSize({ width: 1280, height: 680 })
  await page.getByRole('columnheader', { name: zh.songList.requested }).getByRole('button').click()
  await expect(first).toHaveAttribute('data-song', 's56')
  await expect(async () => {
    const names = (await page.locator('main thead th').first().boundingBox())!
    expect((await first.boundingBox())!.y).toBeGreaterThanOrEqual(names.y + names.height - 1)
  }).toPass({ timeout: 5_000 })
})

test('the page menu of a short last page is not drawn under the next card', async ({ page }) => {
  await mockAdmin(page, { modules })
  const songs = Array.from({ length: 301 }, (_, i) => ({ ...longList.songs[0]!, id: `s${i}`, title: `歌 ${i}` }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs, categories: [] } }))
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/admin/song-list')
  const jump = page.getByRole('combobox', { name: zh.pager.jump })
  await jump.click()
  await page.getByRole('option').last().click()
  await expect(page.locator('main tbody tr')).toHaveCount(1)
  await jump.click()
  const last = page.getByRole('option').last()
  const [option, card] = await Promise.all([last.boundingBox(), page.locator('[data-links]').boundingBox()])
  // A point on the next card that the menu reaches over: past the card's end the menu is on top whatever the order.
  const at = { x: option!.x + option!.width / 2, y: card!.y + 20 }
  expect(option!.y + option!.height).toBeGreaterThan(at.y)
  await expect.poll(() => page.evaluate(({ x, y }) => !!document.elementFromPoint(x, y)?.closest('.p-select'), at)).toBe(true)
})

test('more categories than a page: the dialog’s search and pages stay above them, and a page turn leaves the page behind alone', async ({ page }) => {
  await mockAdmin(page, { modules })
  const categories = Array.from({ length: 24 }, (_, i) => ({ id: `c${i}`, name: `分類${i}`, requestable: true, songs: 1 }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: longList.songs, categories } }))
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('/admin/song-list')
  // The list's own 分類 heading sorts by it.
  await page.locator('.list-head').getByRole('button', { name: zh.songList.manageCategories, exact: true }).click()
  const dialog = page.locator('.category-dialog')
  const rows = dialog.locator('[data-category]')
  await expect(rows).toHaveCount(10)
  const clear = async () => {
    const bar = (await dialog.locator('.shown-head').boundingBox())!
    expect((await rows.first().boundingBox())!.y).toBeGreaterThanOrEqual(bar.y + bar.height)
  }
  await clear()
  const before = await page.evaluate(() => scrollY)
  await dialog.getByRole('button', { name: zh.redemption.next }).click()
  await expect(rows.first()).toHaveAttribute('data-category', 'c10')
  await clear()
  // The scroll back to a pinned bar's first row runs for 600 ms.
  await page.waitForTimeout(700)
  expect(await page.evaluate(() => scrollY)).toBe(before)
})

test('many reviews over a long queue leave the queue’s search in reach', async ({ page }) => {
  await mockAdmin(page, { modules })
  const board = {
    ...fullBoard,
    queued: Array.from({ length: 20 }, (_, i) => request(`q${i}`, `歌 ${i}`)),
    reviews: Array.from({ length: 24 }, (_, i) => ({ ...fullBoard.reviews[0], id: `v${i}`, words: `找不到的歌 ${i}` })),
  }
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: board }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.setViewportSize({ width: 1600, height: 800 })
  await page.goto('/admin/songs')
  await page.locator('[data-review]').nth(6).evaluate((el) => el.scrollIntoView({ block: 'center' }))
  const search = page.getByRole('searchbox', { name: zh.songs.searchQueue })
  await expect(search).toBeInViewport()
  expect(await search.evaluate((el) => {
    const r = el.getBoundingClientRect()
    return el === document.elementFromPoint(r.x + 20, r.y + r.height / 2)
  })).toBe(true)
})

test('the song list fits a phone at 150% text, and a song’s fields fill their dialog', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/text-size', (r) => r.fulfill({ json: 150 }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: longList }))
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/song-list')
  await expect(page.locator('main tbody tr').first()).toBeVisible()
  await expect(page.locator('html')).toHaveCSS('font-size', '24px')
  expect(await scrollsSideways(page)).toBe(false)
  await page.locator('[data-song] td:last-child button').first().click()
  const form = page.locator('.song-dialog form')
  const width = (await form.boundingBox())!.width
  for (const id of ['#song-name', '#song-artist', '#song-link']) expect((await form.locator(id).boundingBox())!.width).toBeCloseTo(width, 0)
})

test('KEY and a row’s 練唱 work from the keyboard, and fit at 390px', async ({ page }) => {
  await mockAdmin(page, { modules: [...modules, { id: 'singing-booth', enabled: true, closed: false }] })
  let key = 0
  const board = () => ({ ...fullBoard, singing: { ...fullBoard.singing, key_shift: key }, reviews: [] })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: board() }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.route('**/api/admin/singing-booth', (r) =>
    r.fulfill({ json: { address: '127.0.0.1:8765', connected: true, requests: [{ id: 'r1', state: 'ready' }, { id: 'r2', state: 'ready' }, { id: 'r3', state: 'missing' }] } }),
  )
  await page.route('**/api/admin/song-requests/r1/key', (r) => {
    key = r.request().postDataJSON().key_shift
    return r.fulfill({ status: 204 })
  })
  await page.route('**/api/admin/singing-booth/open', (r) => r.fulfill({ status: 204 }))
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/admin/songs')
  const keyGroup = page.getByRole('group', { name: zh.songs.keyGroup })
  await expect(keyGroup).toContainText(zh.songs.key.replace('{n}', '0'))

  const up = keyGroup.getByRole('button', { name: zh.songs.keyUp })
  await up.focus()
  await page.keyboard.press('Enter')
  await expect(keyGroup).toContainText(zh.songs.key.replace('{n}', '+1'))

  const mic = page.getByRole('button', { name: zh.songs.practiceLabel.replace('{title}', long) })
  const sent = page.waitForRequest((r) => r.url().endsWith('/api/admin/singing-booth/open'))
  await mic.focus()
  await page.keyboard.press('Space')
  expect((await sent).postDataJSON()).toEqual({ request_id: 'r2', song_id: 's-r2' })
  // 告白氣球 has no accompaniment yet.
  await expect(page.getByRole('button', { name: zh.songs.practiceLabel.replace('{title}', '告白氣球') })).toBeDisabled()
  expect(await scrollsSideways(page)).toBe(false)
})

test('switch rows: a long label stays on one line with the switch at the right end, and the hint runs under both', async ({ page }) => {
  let textSize = 100
  await mockAdmin(page, { modules, overview: { client_id: 'cid', scopes: [], irc_connected: true, status: { state: 'signed_in', user_id: '42', login: 'me' } } })
  await page.route('**/api/admin/text-size', (r) => r.fulfill({ json: textSize }))
  await page.route('**/api/admin/song-rules', (r) => r.fulfill({ json: { rules: { blocked: [], favor_old: true, fuzzy: true, hints: true, per_viewer: 2, random_days: 7, same_song_days: 3, reward_id: null, random_reward_id: null }, replies: {} } }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [] }))
  for (const [width, size] of [[1440, 100], [1440, 150], [390, 100]] as const) {
    textSize = size
    await page.setViewportSize({ width, height: 900 })
    await page.goto('/admin/song-rules')
    // The text size comes from its own request, which may answer after the rules.
    await expect(page.locator('html')).toHaveCSS('font-size', `${(16 * size) / 100}px`)
    for (const id of ['sr-fuzzy', 'sr-hint']) {
      const label = page.locator(`#${id}`)
      const row = label.locator('xpath=..')
      const toggle = row.getByRole('switch')
      await expect(toggle).toBeVisible()
      const [l, r, s, lineHeight] = await Promise.all([
        label.boundingBox(),
        row.boundingBox(),
        toggle.boundingBox(),
        label.evaluate((el) => parseFloat(getComputedStyle(el).lineHeight)),
      ])
      const at = `${id} at ${width}px, ${textSize}%`
      // On a phone a long label may wrap; the switch still sits beside it.
      if (width > 390) expect(l!.height, `${at}: one line`).toBeLessThan(lineHeight * 1.5)
      expect(r!.x + r!.width - (s!.x + s!.width), `${at}: switch at the right end`).toBeLessThan(2)
      expect(s!.y, `${at}: switch beside the label`).toBeLessThan(l!.y + l!.height)
    }
    const row = page.locator('#sr-hint').locator('xpath=..')
    // A screen reader reads the hint with the switch (its input, through `pt`).
    await expect(row.getByRole('switch')).toHaveAccessibleDescription(/\S/)
    const [r, h] = await Promise.all([row.boundingBox(), row.locator('.hint').boundingBox()])
    expect(h!.x - r!.x, `hint at ${width}px, ${textSize}%: starts under the label`).toBeLessThan(2)
    expect(h!.width, `hint at ${width}px, ${textSize}%: spans the row`).toBeGreaterThan(r!.width - 2)
  }
})

const twelve = Array.from({ length: 12 }, (_, i) => ({ id: `c${i}`, name: `分類${i}`, requestable: i % 3 > 0, songs: i * 7 }))

for (const width of [691, 390])
  test(`the category dialog keeps each name, its count and its delete button on one line at ${width}px`, async ({ page }) => {
    await mockAdmin(page, { modules })
    await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: longList.songs, categories: twelve.slice(0, 4) } }))
    await page.setViewportSize({ width, height: 800 })
    await page.goto('/admin/song-list')
    await page.locator('.list-head').getByRole('button', { name: zh.songList.manageCategories, exact: true }).click()
    const lines = page.locator('.category-dialog :is(.add-category, .categories li)')
    await expect(lines).toHaveCount(5)
    const boxes = await lines.evaluateAll((els) => els.map((el) => [...el.children].map((c) => c.getBoundingClientRect()).map((r) => ({ left: r.left, right: r.right, middle: r.top + r.height / 2 }))))
    for (const line of boxes) expect(Math.max(...line.map((b) => b.middle)) - Math.min(...line.map((b) => b.middle)), 'one line').toBeLessThan(2)
    expect(new Set(boxes.map((line) => Math.round(line[0]!.left))).size, 'the names start together').toBe(1)
    expect(new Set(boxes.map((line) => Math.round(line.at(-1)!.right))).size, 'the buttons end together').toBe(1)
  })

test('many categories open to requests wrap beside their label, which stays on one line', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-rules', (r) => r.fulfill({ json: { rules: { blocked: [], favor_old: true, fuzzy: true, hints: true, per_viewer: 2, random_days: 7, same_song_days: 3, reward_id: null, random_reward_id: null }, replies: {} } }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: twelve } }))
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [] }))
  for (const width of [1280, 691]) {
    await page.setViewportSize({ width, height: 900 })
    await page.goto('/admin/song-rules')
    const label = page.locator('#sr-open')
    await expect(label).toBeVisible()
    expect((await label.boundingBox())!.height, `${width}px`).toBeLessThan(40)
    const chips = page.locator('[data-category]')
    await expect(chips).toHaveCount(12)
    expect(new Set(await chips.evaluateAll((els) => els.map((el) => el.getBoundingClientRect().top))).size, `${width}px`).toBeGreaterThan(1)
  }
  // Dozens of them take three lines at most until the rest is asked for, on both pages that list them.
  const dozens = Array.from({ length: 35 }, (_, i) => ({ ...twelve[i % 12]!, id: `d${i}`, name: `分類名稱${i}` }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: longList.songs, categories: dozens } }))
  for (const path of ['song-list', 'song-rules']) {
    await page.goto(`/admin/${path}`)
    const box = page.locator('.chips')
    await expect(box.locator('[data-category]')).toHaveCount(10)
    expect((await box.boundingBox())!.height, path).toBeLessThan(130)
    await box.locator('[data-more-categories]').click()
    await expect(box.locator('[data-category]')).toHaveCount(35)
  }
  // The last reply is far down: the variables to insert stay in view.
  await page.getByRole('tab', { name: zh.songRules.replies }).click()
  await page.locator('#sr-reply-blocked').focus()
  await page.locator('[data-var="user"]').click()
  await expect(page.locator('#sr-reply-blocked')).toHaveValue('{觀眾}')
  await expect(page.locator('.var-bar')).toBeInViewport({ ratio: 1 })
})

test('the queue’s move buttons line up, also on a row that can be drawn again', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: fullBoard }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  await page.setViewportSize({ width: 1280, height: 900 })
  await page.goto('/admin/songs')
  const up = page.locator('[data-act="up"]')
  await expect(up).toHaveCount(2)
  expect(new Set(await up.evaluateAll((els) => els.map((el) => Math.round(el.getBoundingClientRect().left)))).size).toBe(1)
})

test('the viewer suggestions open past the card they are in, over the next one', async ({ page }) => {
  await mockAdmin(page, { modules })
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: fullBoard }))
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
  const items = Array.from({ length: 8 }, (_, n) => ({ login: `viewer_${n}`, display_name: `Viewer ${n}` }))
  await page.route('**/api/admin/viewers?**', (r) => r.fulfill({ json: { items, total: 8 } }))
  for (const width of [1280, 390]) {
    await page.setViewportSize({ width, height: 1600 })
    await page.goto('/admin/songs')
    const add = page.getByRole('region', { name: zh.songs.add })
    await add.getByRole('combobox', { name: zh.songs.for }).click()
    const card = (await add.boundingBox())!
    // Past the card (below it, or above where the page ends there), and neither cut off nor covered.
    const seen = (n: number) =>
      page
        .getByRole('option')
        .nth(n)
        .evaluate((el, card) => {
          const r = el.getBoundingClientRect()
          const past = r.top > card.y + card.height || r.bottom < card.y
          return { past, onTop: el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2)) }
        }, card)
    const outer = width === 1280 ? 3 : 0
    await expect.poll(() => seen(outer), { message: `${width}px` }).toEqual({ past: true, onTop: true })
    const option = page.getByRole('option').nth(3)
    await option.click()
    await expect(add.getByRole('combobox', { name: zh.songs.for }), `${width}px`).toHaveValue('Viewer 3')
  }
})
