// WCAG 2.5.8: what takes a press is at least 24 px both ways, also where the control is drawn smaller; 44 px on a touch
// screen.
import { type Locator, expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

test.use({ viewport: { width: 375, height: 768 } })

const modules = ['sound', 'songs', 'screen_tools'].map((id) => ({ id, enabled: true, closed: false }))

/** Whether a press `reach` px from the middle of `control` still lands on it, across and down. */
const pressable = (control: Locator, reach = 11) =>
  control.evaluate((el, reach) => {
    el.scrollIntoView({ block: 'center' })
    const r = el.getBoundingClientRect()
    const [cx, cy] = [r.left + r.width / 2, r.top + r.height / 2]
    const mine = (x: number, y: number) => el.contains(document.elementFromPoint(x, y))
    return { across: [-reach, reach].every((d) => mine(cx + d, cy)), down: [-reach, reach].every((d) => mine(cx, cy + d)) }
  }, reach)

/** How many px across and down a press lands on `control`, walking out from its middle. */
const pressArea = (control: Locator) =>
  control.evaluate((el) => {
    el.scrollIntoView({ block: 'center' })
    const r = el.getBoundingClientRect()
    const [cx, cy] = [r.left + r.width / 2, r.top + r.height / 2]
    const walk = (dx: number, dy: number) => {
      let n = 0
      while (n < 40 && el.contains(document.elementFromPoint(cx + dx * (n + 1), cy + dy * (n + 1)))) n++
      return n
    }
    return { across: walk(-1, 0) + walk(1, 0) + 1, down: walk(0, -1) + walk(0, 1) + 1 }
  })

test('a sound\'s volume sliders are 24 px tall', async ({ page }) => {
  await mockAdmin(page, { modules })
  const sound = { id: 's1', kind: 'file', label: '叮咚', volume: 80, duration_ms: 1000, steps: [], used_by: [], used_by_combos: [] }
  await page.route('**/api/admin/sounds', (r) => r.fulfill({ json: { sounds: [sound], slots: {}, volume: 100 } }))
  await page.goto('/admin/sounds')
  for (const slider of [page.locator('#sound-master'), page.locator('#sound-volume-s1')]) {
    expect((await slider.boundingBox())!.height).toBeGreaterThanOrEqual(24)
  }
})

test('a song\'s checkbox takes a press 24 px both ways', async ({ page }) => {
  await mockAdmin(page, { modules })
  const song = { id: 'a', title: '晴天', artist: '', category_id: null, youtube_url: null, last_sung_at: null, request_count: 0 }
  await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [song], categories: [] } }))
  await page.goto('/admin/song-list')
  expect(await pressable(page.locator('[data-song="a"] .pick .p-checkbox'))).toEqual({ across: true, down: true })
})

test('a media file\'s checkbox takes a press 24 px both ways', async ({ page }) => {
  await mockAdmin(page, { modules })
  const file = { id: 'v1', title: '驚嚇', format: 'mp4', duration_ms: 3000, missing: false }
  await page.route('**/api/admin/screen-tools/media', (r) => r.fulfill({ json: [file] }))
  await page.goto('/admin/media')
  expect(await pressable(page.locator('[data-media="v1"] .pick .p-checkbox'))).toEqual({ across: true, down: true })
})

test.describe('on a touch screen every control takes a press 44 px tall', () => {
  test.use({ viewport: { width: 1000, height: 768 }, isMobile: true, hasTouch: true })
  const all = [...modules, { id: 'singing-booth', enabled: true, closed: false }]
  const profile = (name: string, active: boolean) => ({ name, active, disabled_modules: [], hotkeys: [], bgm_scene_rules: [] })
  const song = { id: 'a', title: '晴天', artist: '周杰倫', category_id: null, youtube_url: null, last_sung_at: null, request_count: 0 }

  test('a column\'s sort button, the profile button and the logo', async ({ page }) => {
    await mockAdmin(page, { modules: all })
    await page.route('**/api/admin/profiles', (r) => r.fulfill({ json: [profile('唱歌台', true), profile('遊戲台', false)] }))
    await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [song], categories: [] } }))
    await page.goto('/admin/song-list')
    for (const control of [page.locator('.sort-th').first(), page.locator('.app-bar .profile'), page.locator('.app-bar .logo')]) {
      expect(await pressable(control, 21), String(control)).toEqual({ across: true, down: true })
    }
  })

  test('the button that prepares a song\'s backing track', async ({ page }) => {
    await mockAdmin(page, { modules: all })
    const queued = [{ id: 'q1', title: '晴天', artist: '周杰倫', viewer: null, key_shift: 0 }]
    await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: { singing: null, queued, sung: [], reviews: [], unsettled: [] } }))
    await page.route('**/api/admin/song-list', (r) => r.fulfill({ json: { songs: [], categories: [] } }))
    const booth = { address: '127.0.0.1:8765', connected: true, requests: [{ id: 'q1', state: 'missing' }] }
    await page.route('**/api/admin/singing-booth', (r) => r.fulfill({ json: booth }))
    await page.goto('/admin/singing-booth')
    expect(await pressable(page.locator('button.bt'), 21)).toEqual({ across: true, down: true })
  })

  test('a slider', async ({ page }) => {
    await mockAdmin(page, { modules: all })
    await page.route('**/api/admin/sounds', (r) => r.fulfill({ json: { sounds: [], slots: {}, volume: 100 } }))
    await page.goto('/admin/sounds')
    expect((await page.locator('#sound-master').boundingBox())!.height).toBeGreaterThanOrEqual(44)
  })
  test('in a drawer, each switch of a list and the links at the bottom', async ({ page }) => {
    await mockAdmin(page, { modules: [{ id: 'bot', enabled: true, closed: false }] })
    const greet = { enabled: true, message: '' }
    const greetings = { follow: greet, first_chat: greet, returning: { ...greet, days: 7, post: false }, sub: greet, raid: greet, bits: { enabled: true, small: '', medium: '', large: '' } }
    await page.route('**/api/admin/bot/greetings', (r) => r.fulfill({ json: greetings }))
    await page.route('**/api/admin/bot/timers', (r) => r.fulfill({ json: [] }))
    await page.goto('/admin/')
    await page.locator('[data-drawer-tile="commands"]').click()
    const drawer = page.locator('#drawer-commands')
    const switches = drawer.locator('.rows .p-toggleswitch')
    // The switches in the middle of the list: a neighbour above and below that must not take their presses.
    for (const i of [1, 2]) expect((await pressArea(switches.nth(i))).down).toBeGreaterThanOrEqual(43)
    expect((await drawer.locator('.drawer-foot a').last().boundingBox())!.height).toBeGreaterThanOrEqual(44)
  })

  test('the small × that takes a picture off a set, without covering the picture', async ({ page }) => {
    await mockAdmin(page, { modules: [{ id: 'avatar', enabled: true, closed: false }] })
    const picture = { name: 'a.png', url: '/logo.png' }
    await page.route('**/api/admin/mic-avatar/sets', (r) => r.fulfill({ json: { sets: [{ id: 's1', name: '平常', idle: picture, talk: picture, afk: null }], active: 's1' } }))
    await page.goto('/admin/mic-avatar')
    await page.getByRole('button', { name: zh.avatar.mic.editLabel.replace('{name}', '平常') }).click()
    const remove = page.locator('dialog[open] .thumb button')
    const area = await pressArea(remove)
    expect(area.across).toBeGreaterThanOrEqual(43)
    expect(area.down).toBeGreaterThanOrEqual(43)
    const middle = await page.locator('dialog[open] .thumb', { has: page.locator('button') }).evaluate((el) => {
      const r = el.getBoundingClientRect()
      return document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === el
    })
    expect(middle).toBe(true)
  })
})
