// WCAG 2.5.8: what takes a press is at least 24 px both ways, also where the control is drawn smaller.
import { type Locator, expect, test } from '@playwright/test'
import { mockAdmin } from './fixtures'

test.use({ viewport: { width: 375, height: 768 } })

const modules = ['sound', 'songs', 'screen_tools'].map((id) => ({ id, enabled: true, closed: false }))

/** How far around the middle of `control` a press still lands on it, across and down. */
const pressable = (control: Locator) =>
  control.evaluate((el) => {
    el.scrollIntoView({ block: 'center' })
    const r = el.getBoundingClientRect()
    const [cx, cy] = [r.left + r.width / 2, r.top + r.height / 2]
    const mine = (x: number, y: number) => el.contains(document.elementFromPoint(x, y))
    return { across: [-11, 11].every((d) => mine(cx + d, cy)), down: [-11, 11].every((d) => mine(cx, cy + d)) }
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
