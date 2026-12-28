// Sounds: the home tile and drawer, the full page's import, rename, volume and delete, and choosing sounds for
// alerts and check-ins, with the admin API mocked (file checks and storage are tested on the real Host in
// crates/modules/sound); then the overlays of a real Host playing the chosen sounds.
import { randomUUID } from 'node:crypto'
import { type Locator, type Page, expect, test } from '@playwright/test'
import type { components } from '../src/api/schema'
import { mockAdmin, pickPath, scrollsSideways, zh, zhError } from './fixtures'
import { HOST_PORT } from './ports'

type Schemas = components['schemas']

const HOST = `http://127.0.0.1:${HOST_PORT}`
const admin = {
  Authorization: `Bearer ${process.env.E2E_ADMIN_TOKEN}`,
  Origin: HOST,
}
const HTML = '<img src=x onerror="window.__xss=1">'
const modules = [{ id: 'sound', enabled: true, closed: false }]
const fill = (text: string, values: Record<string, string | number>) =>
  Object.entries(values).reduce((s, [k, v]) => s.replace(`{${k}}`, String(v)), text)
const sound = (id: string, label: string, volume = 80): Schemas['Sound'] => ({
  id,
  kind: 'file',
  label,
  volume,
  duration_ms: 1000,
  steps: [],
  used_by: [],
  used_by_combos: [],
})

/** A valid 0.1 s silent WAV (8 kHz, 8-bit mono), so the browser loads it without an error. */
function wav() {
  const data = Buffer.alloc(800, 128)
  const header = Buffer.alloc(44)
  header.write('RIFF', 0)
  header.writeUInt32LE(36 + data.length, 4)
  header.write('WAVEfmt ', 8)
  header.writeUInt32LE(16, 16)
  header.writeUInt16LE(1, 20) // PCM
  header.writeUInt16LE(1, 22) // mono
  header.writeUInt32LE(8000, 24)
  header.writeUInt32LE(8000, 28)
  header.writeUInt16LE(1, 32)
  header.writeUInt16LE(8, 34)
  header.write('data', 36)
  header.writeUInt32LE(data.length, 40)
  return Buffer.concat([header, data])
}

/** A mocked sound library; PUT and DELETE change it, POST adds an uploaded `.wav`. */
async function library(page: Page, sounds: Schemas['Sound'][], slots: Record<string, string | string[]> = {}) {
  const s = {
    sounds: [...sounds],
    slots: { ...slots },
    puts: [] as unknown[],
    uploads: [] as { name: string | null; bytes: number }[],
    combos: [] as { id?: string; body: unknown }[],
  }
  // The files the combos play.
  await page.route('**/sounds/s*', (r) => (new URL(r.request().url()).pathname.startsWith('/sounds/') ? r.fulfill({ body: wav(), contentType: 'audio/wav' }) : r.fallback()))
  await page.route('**/api/admin/sounds**', (r) => {
    const req = r.request()
    const url = new URL(req.url())
    const [, , , , id, slot] = url.pathname.split('/')
    if (req.method() === 'GET') return r.fulfill({ json: { sounds: s.sounds, slots: s.slots } })
    if (id === 'combos') {
      const body = req.postDataJSON() as { label: string; volume: number; steps: Schemas['ComboStep'][] }
      const saved: Schemas['Sound'] = { ...sound(slot ?? `c${s.sounds.length + 1}`, body.label, body.volume), kind: 'combo', steps: body.steps, duration_ms: 1500 }
      s.combos.push({ id: slot, body })
      s.sounds = slot ? s.sounds.map((x) => (x.id === slot ? saved : x)) : [...s.sounds, saved]
      return r.fulfill({ json: saved })
    }
    if (id === 'slots') {
      const body = req.postDataJSON()
      const chosen = body.sounds ?? body.sound
      if (chosen === null) delete s.slots[decodeURIComponent(slot)]
      else s.slots[decodeURIComponent(slot)] = chosen
      return r.fulfill({ status: 204 })
    }
    if (req.method() === 'POST') {
      const name = url.searchParams.get('name')
      s.uploads.push({ name, bytes: req.postDataBuffer()?.length ?? 0 })
      if (!name?.endsWith('.wav'))
        return r.fulfill({
          status: 400,
          json: { code: 'sound.unsupported_type' },
        })
      const added = sound(`s${s.sounds.length + 1}`, name.replace(/\.wav$/, ''), 100)
      s.sounds.push(added)
      return r.fulfill({ json: added })
    }
    if (req.method() === 'PUT') {
      s.puts.push(req.postDataJSON())
      s.sounds = s.sounds.map((x) => (x.id === id ? { ...x, ...req.postDataJSON() } : x))
      return r.fulfill({ json: s.sounds.find((x) => x.id === id) })
    }
    s.sounds = s.sounds.filter((x) => x.id !== id)
    return r.fulfill({ status: 204 })
  })
  return s
}

test('the tile counts sounds; its drawer plays each one in OBS (names as text)', async ({ page }) => {
  await mockAdmin(page, { modules })
  await library(page, [sound('s1', HTML)])
  const played: string[] = []
  await page.route('**/api/admin/sounds/*/play', (r) => {
    played.push(new URL(r.request().url()).pathname)
    return r.fulfill({ status: 204 })
  })
  await page.goto('/admin/')
  const tile = page.locator('[data-drawer-tile="sound"]')
  await expect(page.getByRole('region', { name: zh.home.tiles }).locator(tile)).toContainText(`1${zh.home.units.sound}`)
  await tile.click()
  const drawer = page.locator('#drawer-sound')
  await expect(drawer.getByText(HTML)).toBeVisible()
  await expect(drawer.locator('img')).toHaveCount(0)
  await drawer.getByRole('button', { name: HTML }).click()
  await expect.poll(() => played).toEqual(['/api/admin/sounds/s1/play'])
  await drawer.getByRole('link', { name: zh.drawer.fullPage }).click()
  await expect(page).toHaveURL(/\/admin\/sounds$/)
  await expect(page.getByRole('heading', { name: zh.modules.names.sound, exact: true })).toBeVisible()
  expect(await page.evaluate(() => '__xss' in window)).toBe(false)
})

test('the page imports, renames, changes the volume and deletes sounds', async ({ page }) => {
  await mockAdmin(page, { modules })
  const s = await library(page, [sound('s1', HTML)])
  await page.goto('/admin/sounds')
  await expect(page.getByLabel(zh.sound.label).first()).toHaveValue(HTML)
  expect(await page.evaluate(() => '__xss' in window)).toBe(false)

  const file = page.locator('#sound-file')
  await file.setInputFiles({
    name: 'page.html',
    mimeType: 'text/html',
    buffer: Buffer.from('<b>'),
  })
  await expect(page.getByRole('alert')).toHaveText(zh.errors.sound.unsupported_type)
  // Too large is refused before anything is sent.
  await file.setInputFiles({
    name: 'big.wav',
    mimeType: 'audio/wav',
    buffer: Buffer.alloc(10 * 1024 * 1024 + 1),
  })
  await expect(page.getByRole('alert')).toHaveText(zhError('sound.too_large'))
  expect(s.uploads.map((u) => u.name)).toEqual(['page.html'])
  await file.setInputFiles({
    name: 'bell.wav',
    mimeType: 'audio/wav',
    buffer: Buffer.from('RIFF....WAVE'),
  })
  await expect(page.getByLabel(zh.sound.label).nth(1)).toHaveValue('bell')
  expect(s.uploads.at(-1)).toEqual({ name: 'bell.wav', bytes: 12 })

  const name = page.getByLabel(zh.sound.label).nth(1)
  await name.fill('Ding')
  await page.getByLabel(zh.sound.volume, { exact: true }).nth(1).fill('40')
  await name.focus()
  // Leaving the page saves what was typed without Enter.
  await pickPath(page, 0, zh.nav.groups.home)
  await expect(page).toHaveURL(/\/admin\/$/)
  expect(s.puts).toEqual([
    { label: 'Ding', volume: 100 },
    { label: 'Ding', volume: 40 },
  ])

  await page.goto('/admin/sounds')
  const row = page.locator('li.sound').nth(1)
  await expect(row.getByLabel(zh.sound.label)).toHaveValue('Ding')
  await row.getByRole('button', { name: zh.sound.delete }).click()
  await expect(row.getByText(zh.sound.notUsed)).toBeVisible()
  // Enter pressed twice, or Escape, deletes nothing.
  for (const back of ['Enter', 'Escape']) {
    await expect(row.getByRole('button', { name: zh.sound.cancel })).toBeFocused()
    await page.keyboard.press(back)
    await expect(row.getByRole('button', { name: zh.sound.delete })).toBeFocused()
    await expect(row.getByRole('button', { name: zh.sound.confirmDelete })).toHaveCount(0)
    if (back === 'Enter') await page.keyboard.press('Enter')
  }
  await row.getByRole('button', { name: zh.sound.delete }).click()
  await row.getByRole('button', { name: zh.sound.confirmDelete }).click()
  await expect(page.getByLabel(zh.sound.label)).toHaveCount(1)
  // The row took the focused button with it: focus goes to the import field.
  await expect(page.getByRole('button', { name: zh.sound.file })).toBeFocused()
  // The "deleted" toast never takes that focus.
  await expect(page.locator('.p-toast-close-button').last()).not.toHaveAttribute('autofocus')
  expect(s.sounds.map((x) => x.id)).toEqual(['s1'])
})

test('the page has no sideways scroll at 1280, 640 and 320 px', async ({ page }) => {
  await mockAdmin(page, { modules })
  await library(page, [
    {
      ...sound('s1', 'x'.repeat(100)),
      used_by: ['alert.follow', 'checkin.full'],
    },
  ])
  await page.goto('/admin/sounds')
  await page.getByRole('button', { name: zh.sound.delete }).click()
  for (const width of [1280, 640, 320]) {
    await page.setViewportSize({ width, height: 800 })
    expect(await scrollsSideways(page), `${width}px`).toBe(false)
  }
})

test('alerts and check-ins each choose a sound, and deleting a used sound lists where it plays', async ({ page }) => {
  await mockAdmin(page, {
    modules: [{ id: 'alerts', enabled: true, closed: false }, ...modules],
  })
  const s = await library(page, [sound('s1', 'Ding')], {
    'alert.raid': 'silent',
  })
  await page.goto('/admin/alert-events')
  const follow = page.getByRole('combobox', { name: zh.alerts.kinds.follow, exact: true })
  const raid = page.getByRole('combobox', { name: zh.alerts.kinds.raid, exact: true })
  await expect(follow).toHaveText(zh.sound.builtIn)
  await expect(raid).toHaveText(zh.sound.silent)
  await follow.click()
  await page.getByRole('option', { name: 'Ding' }).click()
  await expect.poll(() => s.slots['alert.follow']).toBe('s1')
  await expect(page.getByRole('listbox')).toHaveCount(0)
  await raid.click()
  await page.getByRole('option', { name: zh.sound.builtIn }).click()
  await expect.poll(() => 'alert.raid' in s.slots).toBe(false)

  // Check-in's sounds are on its rules page.
  await page.goto('/admin/checkin-rules')
  await expect(page.getByRole('combobox', { name: zh.sound.checkinNormal })).toHaveText(zh.sound.silent)
  await page.getByRole('combobox', { name: zh.sound.checkinFull }).click()
  await page.getByRole('option', { name: 'Ding' }).click()
  await expect.poll(() => s.slots['checkin.full']).toBe('s1')

  s.sounds[0].used_by = ['alert.follow', 'checkin.full']
  await page.goto('/admin/sounds')
  await page.getByRole('button', { name: zh.sound.delete }).click()
  await expect(page.locator('li.sound .confirm')).toContainText(
    fill(zh.sound.usedBy, { uses: [fill(zh.sound.where.alert, { kind: zh.alerts.kinds.follow }), zh.sound.where.checkinFull].join('、') }),
  )
})

test('the page makes, previews, changes and deletes a combo, and holds back a file a combo plays', async ({ page }) => {
  await mockAdmin(page, { modules })
  const s = await library(page, [sound('s1', 'Ding'), sound('s2', 'Clap')])
  await page.goto('/admin/sounds')

  // New: one sound step to start from; a wait and a second step are added.
  await page.getByRole('button', { name: zh.sound.combo.new }).click()
  const editor = page.locator('form.editor')
  await editor.getByLabel(zh.sound.label).fill('Two claps')
  await editor.getByRole('button', { name: zh.sound.combo.addWait }).click()
  await editor.getByRole('button', { name: zh.sound.combo.addSound }).click()
  await editor.getByRole('combobox', { name: fill(zh.sound.combo.pick, { n: 3 }) }).click()
  await page.getByRole('option', { name: 'Clap' }).click()
  await editor.getByRole('button', { name: zh.sound.combo.save }).click()
  await expect(page.locator('form.editor')).toHaveCount(0)
  expect(s.combos).toEqual([
    {
      body: {
        label: 'Two claps',
        volume: 100,
        steps: [
          { type: 'sound', sound_id: 's1', volume: 100, repeat: 1, gap_ms: 100 },
          { type: 'wait', ms: 500 },
          { type: 'sound', sound_id: 's2', volume: 100, repeat: 1, gap_ms: 100 },
        ],
      },
    },
  ])
  const row = page.locator('li.combo')
  await expect(row).toContainText('Two claps')
  await expect(row).toContainText(fill(zh.sound.combo.summary, { n: 3, s: '1.5' }))

  // A file a combo plays is not offered for deletion, and says which combo it is.
  s.sounds[0].used_by_combos = [{ id: 'c3', label: 'Two claps' }]
  await page.reload()
  const ding = page.locator('li.sound').first()
  await ding.getByRole('button', { name: zh.sound.delete }).click()
  await expect(ding.locator('.confirm')).toContainText(fill(zh.sound.combo.inUse, { combos: 'Two claps' }))
  await expect(ding.getByRole('button', { name: zh.sound.confirmDelete })).toBeDisabled()

  // Change it: the same ID is saved over.
  await page.locator('li.combo').getByRole('button', { name: `${zh.sound.combo.edit} Two claps` }).click()
  await page.locator('form.editor').getByRole('button', { name: fill(zh.sound.combo.remove, { n: 2 }) }).click()
  await page.locator('form.editor').getByRole('button', { name: zh.sound.combo.save }).click()
  await expect(page.locator('form.editor')).toHaveCount(0)
  expect(s.combos.at(-1)?.id).toBe('c3')
  expect((s.combos.at(-1)?.body as { steps: unknown[] }).steps).toHaveLength(2)

  await page.locator('li.combo').getByRole('button', { name: `${zh.sound.delete} Two claps` }).click()
  await page.locator('li.combo .confirm').getByRole('button', { name: zh.sound.confirmDelete }).click()
  await expect(page.locator('li.combo')).toHaveCount(0)
  expect(s.sounds.map((x) => x.id)).toEqual(['s1', 's2'])
})

test('a combo’s preview stops on a second press, on another preview and on leaving the page', async ({ page }) => {
  await mockAdmin(page, { modules })
  const combo = (id: string): Schemas['Sound'] => ({
    ...sound(id, id),
    kind: 'combo',
    steps: [{ type: 'sound', sound_id: 's1', volume: 100, repeat: 5, gap_ms: 5000 }],
  })
  await library(page, [sound('s1', 'Ding'), combo('c1'), combo('c2')])
  await page.goto('/admin/sounds')
  const play = (id: string) => page.locator('li.combo').filter({ hasText: id }).locator('button.play')
  await expect(play('c1')).toHaveAttribute('aria-pressed', 'false')
  await play('c1').click()
  // Five plays 5 s apart: still running well after the file itself has ended.
  await expect(play('c1')).toHaveAttribute('aria-pressed', 'true')
  await page.waitForTimeout(500)
  await expect(play('c1')).toHaveAttribute('aria-pressed', 'true')
  await play('c1').click()
  await expect(play('c1')).toHaveAttribute('aria-pressed', 'false')

  await play('c1').click()
  await expect(play('c1')).toHaveAttribute('aria-pressed', 'true')
  await play('c2').click()
  await expect(play('c2')).toHaveAttribute('aria-pressed', 'true')
  await expect(play('c1')).toHaveAttribute('aria-pressed', 'false')

  await pickPath(page, 0, zh.nav.groups.home)
  await expect(page).toHaveURL(/\/admin\/$/)
  await page.evaluate(() => history.back())
  await expect(page).toHaveURL(/\/admin\/sounds$/)
  await expect(play('c2')).toHaveAttribute('aria-pressed', 'false')
})

test('with combos and the editor open, the page has no sideways scroll at 1280, 640 and 320 px', async ({ page }) => {
  await mockAdmin(page, { modules })
  await library(page, [
    sound('s1', 'x'.repeat(100)),
    {
      ...sound('c1', 'y'.repeat(100)),
      kind: 'combo',
      steps: [
        { type: 'sound', sound_id: 's1', volume: 100, repeat: 20, gap_ms: 5000 },
        { type: 'wait', ms: 10_000 },
      ],
      used_by: ['alert.follow', 'checkin.full'],
    },
  ])
  await page.goto('/admin/sounds')
  await page.getByRole('button', { name: zh.sound.combo.new }).click()
  await page.locator('li.combo').getByRole('button', { name: zh.sound.delete }).click()
  for (const width of [1280, 640, 320]) {
    await page.setViewportSize({ width, height: 800 })
    expect(await scrollsSideways(page), `${width}px`).toBe(false)
  }
})

test('simulated alerts and check-ins on a real Host play the chosen sound at its volume', { tag: '@host' }, async ({ page, request }) => {
  test.setTimeout(60_000)
  const res = await request.post(`${HOST}/api/admin/sounds?name=e2e.wav`, {
    headers: { ...admin, 'Content-Type': 'application/octet-stream' },
    data: wav(),
  })
  expect(res.status()).toBe(200)
  const { id } = await res.json()
  const put = (path: string, data: unknown) => request.put(`${HOST}${path}`, { headers: admin, data })
  expect((await put(`/api/admin/sounds/${id}`, { label: 'e2e', volume: 40 })).status()).toBe(200)
  for (const slot of ['alert.raid', 'checkin.full']) {
    expect((await put(`/api/admin/sounds/slots/${slot}`, { sound: id })).status()).toBe(204)
  }
  const file = await request.get(`${HOST}/sounds/${id}`)
  expect(file.headers()['content-type']).toBe('audio/wav')
  expect(file.headers()['x-content-type-options']).toBe('nosniff')

  await page.addInitScript(() => {
    const w = window as unknown as { played: [string, number][] }
    w.played = []
    // Headless Chromium refuses autoplay; record the attempts instead.
    HTMLMediaElement.prototype.play = function () {
      w.played.push([new URL(this.src).pathname, this.volume])
      return Promise.resolve()
    }
  })
  const played = () => page.evaluate(() => (window as unknown as { played: [string, number][] }).played)
  try {
    await page.goto(`${HOST}/overlay/checkin/`)
    await expect(page.locator('#app')).toBeAttached()
    const simulate = (stamps: number) =>
      request.post(`${HOST}/api/admin/simulate/checkin`, {
        headers: admin,
        data: { userName: 'e2e', stamps },
      })
    // A normal check-in stays silent; a full card plays the chosen sound.
    expect((await simulate(3)).status()).toBe(204)
    expect((await simulate(10)).status()).toBe(204)
    await expect.poll(played, { timeout: 15_000 }).toEqual([[`/sounds/${id}`, 0.4]])

    // Alerts other tests queued on the shared Host may play first; only this raid counts.
    const name = `e2e-${randomUUID().slice(0, 8)}`
    await page.goto(`${HOST}/overlay/alerts/`)
    await expect(page.locator('[data-alert-stage]')).toBeAttached()
    const raid = await request.post(`${HOST}/api/admin/simulate/alert`, {
      headers: admin,
      data: { kind: 'raid', amount: 3, userName: name },
    })
    expect(raid.status()).toBe(204)
    await expect(page.getByText(name)).toBeVisible({ timeout: 40_000 })
    expect((await played()).at(-1)).toEqual([`/sounds/${id}`, 0.4])
  } finally {
    // The Host is shared: deleting the sound puts its slots back to their defaults.
    expect(
      (
        await request.delete(`${HOST}/api/admin/sounds/${id}`, {
          headers: admin,
        })
      ).status(),
    ).toBe(204)
  }
})

test('channel point rewards each choose a sound and test it in OBS', async ({ page }) => {
  await mockAdmin(page, { modules })
  // `gone` has a sound but Twitch no longer lists it: it stays, by its ID.
  const s = await library(page, [sound('s1', 'Ding')], { 'reward.gone': 's1' })
  await page.route('**/api/admin/checkin/rewards', (r) => r.fulfill({ json: [{ id: 'r1', title: HTML }] }))
  await page.route('**/api/admin/screen-tools/media', (r) => r.fulfill({ json: [] }))
  await page.route('**/api/admin/screen-tools/media-rules', (r) => r.fulfill({ json: [] }))
  const played: string[] = []
  await page.route('**/api/admin/sounds/*/play', (r) => {
    played.push(new URL(r.request().url()).pathname)
    return r.fulfill({ status: 204 })
  })
  // What a reward plays is set on 兌換時播放.
  await page.goto('/admin/reward-playback')
  // The sound picker (a multi-select: its combobox is a hidden input, so the box itself is clicked and read).
  const picker = (id: string) => page.locator(`[data-reward="${id}"] .p-multiselect`)
  const reward = picker('r1')
  await expect(page.getByRole('combobox', { name: zh.rewardPlayback.soundFor.replace('{reward}', HTML), exact: true })).toBeAttached()
  await expect(reward).toHaveText(zh.sound.silent)
  await expect(picker('gone')).toContainText('Ding')
  expect(await page.evaluate(() => '__xss' in window)).toBe(false)
  const test = page.getByRole('button', { name: zh.rewardPlayback.test })
  await expect(test.first()).toBeDisabled()
  await reward.click()
  await page.getByRole('option', { name: 'Ding' }).click()
  await expect.poll(() => s.slots['reward.r1']).toBe('s1')
  await page.keyboard.press('Escape')
  await test.first().click()
  await expect(page.getByText(zh.rewardPlayback.tested)).toBeVisible()
  expect(played).toEqual(['/api/admin/sounds/s1/play'])
  // The button, now 停止播放, stays inside the table.
  const right = (at: Locator) => at.evaluate((el) => el.getBoundingClientRect().right)
  expect(await right(page.getByRole('button', { name: zh.sound.stopInObs }))).toBeLessThanOrEqual(await right(page.locator('.playback-table')))

  // Deleting it, on the sound library page, lists both rewards that use it.
  s.sounds[0].used_by = ['reward.gone', 'reward.r1']
  await page.goto('/admin/sounds')
  await page.getByRole('button', { name: zh.sound.delete }).click()
  await expect(page.locator('li.sound .confirm')).toContainText(
    fill(zh.sound.usedBy, { uses: [fill(zh.sound.where.reward, { title: 'gone' }), fill(zh.sound.where.reward, { title: HTML })].join('、') }),
  )
})

test('a reward can pick from several sounds: the list is saved, and a test plays one of them', async ({ page }) => {
  await mockAdmin(page, { modules })
  const s = await library(page, [sound('s1', 'Ding'), sound('s2', 'Dong'), sound('s3', 'Bell')], { 'reward.r1': 's1' })
  await page.route('**/api/admin/checkin/rewards', (r) => r.fulfill({ json: [{ id: 'r1', title: 'Hydrate' }] }))
  await page.route('**/api/admin/screen-tools/media', (r) => r.fulfill({ json: [] }))
  await page.route('**/api/admin/screen-tools/media-rules', (r) => r.fulfill({ json: [] }))
  const played: string[] = []
  await page.route('**/api/admin/sounds/*/play', (r) => {
    played.push(new URL(r.request().url()).pathname)
    return r.fulfill({ status: 204 })
  })
  await page.goto('/admin/reward-playback')
  // Opened by its arrow: the box shows the chosen sounds as chips, whose remove buttons sit in the middle.
  await page.locator('[data-reward="r1"] .p-multiselect-dropdown').click()
  await page.getByRole('option', { name: 'Dong' }).click()
  await expect.poll(() => s.slots['reward.r1']).toEqual(['s1', 's2'])
  await page.getByRole('option', { name: 'Ding' }).click()
  await expect.poll(() => s.slots['reward.r1']).toBe('s2')
  await page.getByRole('option', { name: 'Ding' }).click()
  await expect.poll(() => s.slots['reward.r1']).toEqual(['s2', 's1'])
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: zh.rewardPlayback.test }).click()
  await expect.poll(() => played.length).toBe(1)
  expect(['/api/admin/sounds/s1/play', '/api/admin/sounds/s2/play']).toContain(played[0])
})

test('settling redemptions by what played can be turned off; rewards it cannot settle say why', async ({ page }) => {
  const s = await mockAdmin(page, { modules })
  await library(page, [sound('s1', 'Ding')], { 'reward.own': 's1', 'reward.dash': 's1', 'reward.skip': 's1', 'reward.none': 'silent' })
  const titles: Record<string, string> = { own: 'Hydrate', dash: 'Dashboard', skip: 'Instant', none: 'Nothing' }
  await page.route('**/api/admin/checkin/rewards', (r) =>
    r.fulfill({ json: Object.entries(titles).map(([id, title]) => ({ id, title })) }),
  )
  const reward = (id: string, manageable: boolean, skip_queue = false) => ({ id, title: titles[id], manageable, skip_queue })
  await page.route('**/api/admin/rewards', (r) =>
    r.fulfill({ json: [reward('own', true), reward('dash', false), reward('skip', true, true), reward('none', false)] }),
  )
  await page.route('**/api/admin/screen-tools/media', (r) => r.fulfill({ json: [] }))
  await page.route('**/api/admin/screen-tools/media-rules', (r) => r.fulfill({ json: [] }))
  await page.goto('/admin/reward-playback')
  const note = (id: string) => page.locator(`[data-reward="${id}"] th .checkin-note`)
  await expect(note('dash')).toHaveText(zh.rewardPlayback.needsTakeover)
  await expect(note('skip')).toHaveText(zh.rewardPlayback.skipsQueue)
  // Its own reward needs nothing; one that plays nothing is never settled.
  await expect(note('own')).toHaveCount(0)
  await expect(note('none')).toHaveCount(0)

  const toggle = page.getByLabel(zh.rewardPlayback.autoSettle)
  await expect(toggle).toBeChecked()
  await toggle.click()
  await expect.poll(() => s.autoSettle).toBe(false)
  await expect(note('dash')).toHaveCount(0)
  await expect(note('skip')).toHaveCount(0)
})

test('the sound overlay of a real Host plays test sounds one at a time, in order, and records nothing', { tag: '@host' }, async ({
  page,
  request,
}) => {
  const upload = async (name: string) => {
    const res = await request.post(`${HOST}/api/admin/sounds?name=${name}`, {
      headers: { ...admin, 'Content-Type': 'application/octet-stream' },
      data: wav(),
    })
    expect(res.status()).toBe(200)
    return (await res.json()).id as string
  }
  const ids = [await upload('one.wav'), await upload('two.wav')]
  const redemptions = async () =>
    (await (await request.get(`${HOST}/api/admin/redemptions`, { headers: admin })).json()).total
  const before = await redemptions()
  await page.addInitScript(() => {
    const w = window as unknown as {
      started: string[]
      most: number
      now: number
    }
    Object.assign(w, { started: [], most: 0, now: 0 })
    // Headless Chromium refuses autoplay: each "plays" for 300 ms instead.
    HTMLMediaElement.prototype.play = function () {
      w.started.push(new URL(this.src).pathname)
      w.most = Math.max(w.most, ++w.now)
      setTimeout(() => {
        w.now--
        this.dispatchEvent(new Event('ended'))
      }, 300)
      return Promise.resolve()
    }
  })
  try {
    await page.goto(`${HOST}/overlay/sound/`)
    await expect.poll(() => page.evaluate(() => document.readyState)).toBe('complete')
    // The overlay connects after load; give it its snapshot before sending.
    await page.waitForTimeout(500)
    for (const id of [ids[0], ids[1], ids[0]]) {
      expect(
        (
          await request.post(`${HOST}/api/admin/sounds/${id}/play`, {
            headers: admin,
          })
        ).status(),
      ).toBe(204)
    }
    const seen = () =>
      page.evaluate(() => {
        const { started, most } = window as unknown as {
          started: string[]
          most: number
        }
        return { started, most }
      })
    await expect
      .poll(async () => (await seen()).started, { timeout: 10_000 })
      .toEqual([`/sounds/${ids[0]}`, `/sounds/${ids[1]}`, `/sounds/${ids[0]}`])
    expect((await seen()).most, 'one at a time').toBe(1)
    expect(await redemptions()).toBe(before)
  } finally {
    for (const id of ids)
      await request.delete(`${HOST}/api/admin/sounds/${id}`, {
        headers: admin,
      })
  }
})
