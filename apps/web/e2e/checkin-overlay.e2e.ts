// The stamp card overlay of a real Host, driven by the check-in simulator (no records are written), and the
// simulator form in the admin UI (API mocked).
import { randomUUID } from 'node:crypto'
import { expect, test } from '@playwright/test'
import { openAdmin, zh } from './fixtures'
import { HOST_PORT } from './ports'

const HOST = `http://127.0.0.1:${HOST_PORT}`
const admin = { Authorization: `Bearer ${process.env.E2E_ADMIN_TOKEN}`, Origin: HOST }

test('the simulator in the check-in drawer sends the name and stamps', async ({ page }) => {
  await openAdmin(page, { modules: [{ id: 'checkin', enabled: true, closed: false }] })
  const bodies: unknown[] = []
  await page.route('**/api/admin/simulate/checkin', (r) => {
    bodies.push(r.request().postDataJSON())
    return r.fulfill({ status: 204 })
  })
  await page.locator('[data-drawer-tile="checkin"]').click()
  const drawer = page.locator('#drawer-checkin')
  await drawer.getByLabel(zh.simulate.userName).fill('Viewer')
  await drawer.getByLabel(zh.simulate.stamps).fill('10')
  await drawer.getByRole('button', { name: zh.simulate.sendCheckin }).click()
  await expect(page.getByText(zh.simulate.checkinSent)).toBeVisible()
  expect(bodies).toEqual([{ userName: 'Viewer', stamps: 10 }])
})

test('a card too big for the 800 × 400 source shrinks until all of it shows', async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 400 })
  await page.goto('/overlay/checkin/?preview')
  // Every row width with the default 10 slots, then the tallest cards the settings allow (100 slots at most).
  const cards = [...Array.from({ length: 20 }, (_, i) => [10, i + 1]), [30, 1], [100, 1]]
  for (const [i, [slots, perRow]] of cards.entries()) {
    await page.evaluate(([slots, perRow, seq]) => {
      const style = { preset: 'simple', backgroundColor: '#181624', backgroundUrl: null, stampColor: '#d8b7ff', stampUrl: null, perRow, animation: 'none' }
      const payload = { userName: 'Viewer', avatarUrl: null, stamps: slots, slots, total: slots, full: true, durationMs: 5000, sound: null, title: 'Viewer', description: null, style }
      window.postMessage({ id: `p-${seq}`, type: 'checkin.stamped', version: 1, seq, payload }, '*')
    }, [slots, perRow, i + 1])
    await expect
      .poll(
        () =>
          page.evaluate(([slots, perRow]) => {
            const card = document.querySelector<HTMLElement>('[data-checkin-card]')
            if (card?.style.getPropertyValue('--per-row') !== String(perRow) || card.querySelectorAll('li').length !== slots)
              return 'no card yet'
            return [card, ...card.querySelectorAll('*')].filter((el) => {
              const r = el.getBoundingClientRect()
              return r.left < 0 || r.top < 0 || r.right > 800.5 || r.bottom > 400.5
            }).length
          }, [slots, perRow]),
        { message: `${slots} slots, ${perRow} per row: elements outside the source` },
      )
      .toBe(0)
  }
})

test('沒有動畫 leaves a full card, its stamp and its glow still until it fades out', async ({ page }) => {
  await page.goto('/overlay/checkin/?preview')
  await page.evaluate(() => {
    const style = { preset: 'simple', backgroundColor: '#181624', backgroundUrl: null, stampColor: '#d8b7ff', stampUrl: null, perRow: 10, animation: 'none' }
    const payload = { userName: 'Viewer', avatarUrl: null, stamps: 10, slots: 10, total: 10, full: true, durationMs: 5000, sound: null, style }
    window.postMessage({ id: 'p', type: 'checkin.stamped', version: 1, seq: 1, payload }, '*')
  })
  await expect(page.locator('[data-checkin-card].full')).toBeVisible()
  expect(await page.evaluate(() => document.getAnimations().map((a) => (a as CSSAnimation).animationName.replace(/-[0-9a-f]{8}$/, '')))).toEqual(['leave'])
})

test('the downloaded sample pack uploads unchanged and shows its card', { tag: '@host' }, async ({ page, request }) => {
  const sample = await request.get(`${HOST}/api/admin/checkin/packs/sample?preset=journal`, { headers: admin })
  expect(sample.status()).toBe(200)
  const upload = await request.post(`${HOST}/api/admin/checkin/packs`, {
    headers: { ...admin, 'Content-Type': 'application/zip' },
    data: await sample.body(),
  })
  expect(upload.status()).toBe(200)
  const { id } = await upload.json()
  try {
    await page.goto(`${HOST}/overlay/checkin/?preview`)
    await page.evaluate((id) => {
      const style = { preset: `pack:${id}`, backgroundColor: '#fbf6ee', backgroundUrl: null, stampColor: '#c0392b', stampUrl: null, perRow: 5, animation: 'slide' }
      const payload = { userName: 'Viewer', avatarUrl: null, stamps: 3, slots: 10, total: 13, full: false, durationMs: 5000, sound: null, title: 'Sample title', description: null, style }
      window.postMessage({ id: 'p', type: 'checkin.stamped', version: 1, seq: 1, payload }, '*')
    }, id)
    const card = page.locator('.sample-card')
    await expect(card.locator('[data-field="title"]')).toHaveText('Sample title')
    await expect(card.locator('li.stamped')).toHaveCount(3)
    // The pack's stylesheet is in, with the journal style's dashed edge.
    await expect(card).toHaveCSS('border-top-style', 'dashed')
  } finally {
    await request.delete(`${HOST}/api/admin/checkin/packs/${id}`, { headers: admin })
  }
})

test('simulated check-ins show one card at a time, in order, with the full-card effect', { tag: '@host' }, async ({ page, request }) => {
  const name = `E2E-${randomUUID().slice(0, 8)}`
  await page.addInitScript(() => {
    const w = window as unknown as { shown: string[]; most: number; full: string[] }
    Object.assign(w, { shown: [], most: 0, full: [] })
    new MutationObserver(() => {
      const cards = [...document.querySelectorAll('[data-checkin-card]')]
      w.most = Math.max(w.most, cards.length)
      for (const c of cards) {
        const text = `${c.querySelector('.name')?.textContent}:${c.querySelectorAll('.slots .stamped').length}`
        if (w.shown.at(-1) !== text) {
          w.shown.push(text)
          if (c.classList.contains('full')) w.full.push(text)
        }
      }
    }).observe(document, { childList: true, subtree: true, attributes: true })
  })
  await page.goto(`${HOST}/overlay/checkin/`)
  await expect.poll(() => page.evaluate(() => document.readyState)).toBe('complete')

  for (const [n, stamps] of [
    [1, 3],
    [2, 10],
    [3, 1],
  ]) {
    const res = await request.post(`${HOST}/api/admin/simulate/checkin`, {
      headers: admin,
      data: { userName: `${name}-${n}`, stamps },
    })
    expect(res.status()).toBe(204)
  }
  const seen = () =>
    page.evaluate(() => {
      const { shown, most, full } = window as unknown as { shown: string[]; most: number; full: string[] }
      return { shown, most, full }
    })
  await expect
    .poll(async () => (await seen()).shown.filter((t) => t.startsWith(name)), { timeout: 20_000 })
    .toEqual([`${name}-1:3`, `${name}-2:10`, `${name}-3:1`])
  const { most, full } = await seen()
  expect(most, 'one card at a time').toBe(1)
  expect(full).toEqual([`${name}-2:10`])
  await expect(page.locator('[data-checkin-card]')).toHaveCount(0, { timeout: 5_000 })

  // Simulations never reach the records.
  const viewers = await request.get(`${HOST}/api/admin/checkin/viewers?search=${name}`, { headers: admin })
  expect((await viewers.json()).total).toBe(0)
})
