// 場景 page layout, with the admin API and the live socket mocked (OBS commands are tested in ScenesPage.test.ts).
import { expect, test } from '@playwright/test'
import { mockAdmin, zh } from './fixtures'

test('the scene list lines up with its heading at 1440, 1024 and 800px', async ({ page }) => {
  await mockAdmin(page)
  const state = {
    scene: 'Game',
    scenes: [
      { name: 'Opening', items: [] },
      { name: 'Game', items: [{ id: 1, source: 'Chat overlay', kind: 'browser_source', enabled: true, locked: false }] },
    ],
    inputs: [],
    streaming: false,
    recording: false,
  }
  const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(
      JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: { 'chat.message': [], 'obs.status': [], 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] },
      }),
    ),
  )
  await page.goto('/admin/scenes')
  const heading = page.getByRole('heading', { level: 2, name: zh.scene.scenes, exact: true })
  const first = page.getByRole('button', { name: 'Opening' })
  await expect(first).toBeVisible()
  for (const width of [1440, 1024, 800]) {
    await page.setViewportSize({ width, height: 900 })
    const [h, b] = await Promise.all([heading.boundingBox(), first.boundingBox()])
    // A list left with the browser's own indent sat 40px to the right of its heading.
    expect(Math.abs(b!.x - h!.x), `${width}px`).toBeLessThan(2)
  }
})

test('the item table keeps short cells on one line, and the scene list fills its card on narrow windows', async ({ page }) => {
  await mockAdmin(page)
  const items = [
    { id: 1, source: 'Starting Background', kind: 'image_source', enabled: true, locked: false, x: 0, y: 0, width: 300, height: 100 },
    { id: 2, source: 'Chat overlay', kind: 'browser_source', enabled: true, locked: false },
  ]
  const state = { scene: 'Game', scenes: [{ name: 'Opening', items: [] }, { name: 'Game', items }], inputs: [], streaming: false, recording: false }
  const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } })),
  )
  await page.goto('/admin/scenes')
  // The line under the page title is interface, not text to copy; short windows hide it.
  await page.setViewportSize({ width: 1440, height: 900 })
  const status = page.locator('.page-header .status')
  await status.dblclick()
  expect(await page.evaluate(() => getSelection()!.toString())).toBe('')
  const oneLine = (loc: ReturnType<typeof page.locator>) =>
    loc.evaluateAll((els) =>
      els.every((e) => {
        // What the cell holds, not the cell: the icon buttons beside it make the row taller.
        const inside = document.createRange()
        inside.selectNodeContents(e)
        return inside.getBoundingClientRect().height < parseFloat(getComputedStyle(e).lineHeight) * 1.8
      }),
    )
  for (const width of [1440, 800, 390]) {
    await page.setViewportSize({ width, height: 900 })
    await expect(page.locator('.kind-cell').first()).toBeVisible()
    expect(await oneLine(page.locator('.kind-cell, tbody th, caption')), `${width}px`).toBe(true)
    // A source list is controls, not records: it cannot be highlighted.
    await expect(page.locator('.kind-cell').first()).toHaveCSS('user-select', 'none')
    const [card, list] = await Promise.all([page.locator('.pane').first().boundingBox(), page.locator('.scene-list').boundingBox()])
    expect(list!.width, `${width}px`).toBeGreaterThan(card!.width - 48)
  }
})

test('between the phone layout and the full table the items table fits its card without its position column', async ({ page }) => {
  await mockAdmin(page)
  const items = [
    { id: 1, source: 'Starting Background with a long name for the scene', kind: 'image_source', enabled: true, locked: false, x: 0, y: 0, width: 300, height: 100 },
    { id: 2, source: 'Chat overlay', kind: 'browser_source', enabled: true, locked: false },
  ]
  const state = { scene: 'Game', scenes: [{ name: 'Opening', items: [] }, { name: 'Game', items }], inputs: [], streaming: false, recording: false }
  const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } })),
  )
  await page.goto('/admin/scenes')
  for (const width of [760, 800, 860]) {
    await page.setViewportSize({ width, height: 900 })
    await expect(page.locator('.kind-cell').first()).toBeVisible()
    const fits = await page.locator('.items-scroll').evaluate((el) => el.scrollWidth <= el.clientWidth)
    expect(fits, `${width}px`).toBe(true)
  }
})

test('on a phone each item is two lines, its switches and more beside the name; wider, it stays a table', async ({ page }) => {
  await mockAdmin(page)
  const items = [
    { id: 1, source: 'Starting Background', kind: 'image_source', enabled: true, locked: false, x: 1920, y: 1080, width: 1920, height: 1080 },
    { id: 2, source: 'Chat overlay', kind: 'browser_source', enabled: true, locked: true },
  ]
  const state = { scene: 'Game', scenes: [{ name: 'Game', items }], inputs: [], streaming: false, recording: false }
  const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } })),
  )
  await page.goto('/admin/scenes')
  const rows = page.locator('tbody tr[data-item]')
  await expect(rows).toHaveCount(2)
  // Each row's visible parts by line, top to bottom; each line names what is on it.
  const lines = () =>
    rows.evaluateAll((trs) =>
      trs.map((tr) => {
        const parts = [
          ['grip', tr.querySelector('.grip')],
          ['name', tr.querySelector('.item-name')],
          ['kind', tr.querySelector('.kind-cell')],
          ['geo', tr.querySelector('.geo')],
          ['show', tr.querySelector('.p-toggleswitch')],
          ...[...tr.querySelectorAll('.p-button')].map((b) => [b.getAttribute('aria-label')!.split(/[：:「]/)[0], b] as const),
        ] as [string, Element][]
        // A part the layout drops (the position, between the phone layout and the full table) is not on any line.
        const placed = parts
          .filter(([, el]) => getComputedStyle(el).display !== 'none')
          .map(([name, el]) => ({ name, box: el.getBoundingClientRect() }))
          .sort((a, b) => a.box.top - b.box.top)
        const out: { names: string[]; mid: number }[] = []
        for (const p of placed) {
          const mid = p.box.top + p.box.height / 2
          const line = out.find((l) => Math.abs(l.mid - mid) < 12)
          if (line) line.names.push(p.name)
          else out.push({ names: [p.name], mid })
        }
        return { lines: out.map((l) => l.names), right: Math.max(...placed.map((p) => p.box.right)) }
      }),
    )
  for (const width of [390, 360]) {
    await page.setViewportSize({ width, height: 844 })
    for (const row of await lines()) {
      expect(row.lines, `${width}px`).toHaveLength(2)
      expect(row.lines[0], `${width}px`).toEqual(expect.arrayContaining(['grip', 'name', 'show']))
      expect(row.lines[0]).toHaveLength(5)
      expect(row.lines[1], `${width}px`).toEqual(expect.arrayContaining(['kind', 'geo']))
      expect(row.right, `${width}px`).toBeLessThanOrEqual(width)
    }
    await expect(page.locator('tbody .num').first()).toBeHidden()
  }
  for (const width of [800, 1280, 1600]) {
    await page.setViewportSize({ width, height: 900 })
    for (const row of await lines()) expect(row.lines, `${width}px`).toHaveLength(1)
    // The number and position columns are there only when the card is wide enough for every column.
    await expect(page.locator('tbody .num').first()).toBeVisible({ visible: width > 800 })
    if (width === 800) await expect(page.locator('tbody .geo').first()).toBeHidden()
    if (width === 1600) await expect(page.locator('tbody .geo').first()).toBeVisible()
  }
})

test('the editor row keeps each label beside its fields when wide, and over them on a phone', async ({ page }) => {
  await mockAdmin(page)
  let placed = false
  await page.route('**/api/admin/obs/placements**', (r) =>
    placed
      ? r.fulfill({ json: { canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 1500, y: 100, width: 400, height: 600, align: 'top_left' }] } })
      : r.fulfill({ status: 404, json: { code: 'e2e.unmocked' } }),
  )
  const items = [
    { id: 1, source: 'Starting Background', kind: 'image_source', enabled: true, locked: false },
    { id: 2, source: 'Chat overlay', kind: 'browser_source', enabled: true, locked: true },
  ]
  const state = { scene: 'Game', scenes: [{ name: 'Game', items }], inputs: [], streaming: false, recording: false }
  const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } })),
  )
  const openEditor = async () => {
    await page.goto('/admin/scenes')
    await page.getByRole('button', { name: 'Chat overlay', exact: true }).click()
    await expect(page.locator('tr.editor .locked-note')).toBeVisible()
  }
  /** Each label shown in the layout tab and the box of the cell after it. */
  const pairs = () =>
    page.locator('tr.editor .editor-grid').first().evaluate((grid) =>
      [...grid.querySelectorAll(':scope > .part > span:not([class]):not(:empty)')].filter((label) => label.checkVisibility()).map((label) => {
        const [l, f] = [label, label.nextElementSibling!].map((e) => e.getBoundingClientRect())
        return { text: label.textContent, label: { top: l.top, bottom: l.bottom, mid: l.top + l.height / 2, right: l.right }, field: { top: f.top, mid: f.top + f.height / 2, left: f.left, right: f.right } }
      }),
    )

  // Position not read: the message takes its own row, and the order label stays beside its fields.
  await page.setViewportSize({ width: 1280, height: 900 })
  await openEditor()
  await expect(page.locator('tr.editor').getByText(zh.scene.noPlacement)).toBeVisible()
  const beside = await pairs()
  expect(beside.length).toBeGreaterThan(0)
  for (const p of beside) {
    expect(Math.abs(p.field.mid - p.label.mid), p.text!).toBeLessThan(24)
    expect(p.field.left, p.text!).toBeGreaterThan(p.label.right)
  }

  placed = true
  for (const width of [390, 360]) {
    await page.setViewportSize({ width, height: 844 })
    await openEditor()
    const [editor, note] = await Promise.all([page.locator('tr.editor > td').boundingBox(), page.locator('tr.editor .locked-note').first().boundingBox()])
    expect(note!.width, `${width}px`).toBeGreaterThan(editor!.width / 2)
    // One part at a time on a phone.
    const all: Awaited<ReturnType<typeof pairs>> = []
    for (const part of [zh.scene.parts.align, zh.scene.parts.place, zh.scene.parts.order]) {
      await page.locator('tr.editor .parts').getByRole('button', { name: part, exact: true }).click()
      if (part === zh.scene.parts.place) await expect(page.locator('tr.editor .coord').first()).toBeVisible()
      const shown = await pairs()
      expect(shown.length, `${width}px ${part}`).toBeGreaterThan(0)
      all.push(...shown)
    }
    expect(all.length, `${width}px`).toBeGreaterThan(2)
    for (const p of all) {
      expect(p.field.top, `${width}px ${p.text}`).toBeGreaterThanOrEqual(p.label.bottom - 1)
      expect(p.field.right, `${width}px ${p.text}`).toBeLessThanOrEqual(width)
    }
  }
})

test('stacked, the scenes go in a grid and the items table fills its card; on a phone a short item name shows whole', async ({ page }) => {
  await mockAdmin(page)
  await page.route('**/api/admin/chat-dock', (r) => r.fulfill({ json: { open: true, width: 340 } }))
  const items = [
    { id: 1, source: '特效 Overlay', kind: 'browser_source', enabled: true, locked: false, x: 0, y: 0, width: 1920, height: 1080 },
    { id: 2, source: '點歌清單', kind: 'browser_source', enabled: true, locked: true },
  ]
  const names = ['開場', 'Game', '遊戲畫面（小窗）', '聊天', '唱歌', '唱歌（無鏡頭）', '畫畫', '合作連線', '比賽畫面']
  const state = { scene: 'Game', scenes: names.map((name) => ({ name, items: name === 'Game' ? items : [] })), inputs: [], streaming: false, recording: false }
  const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } })),
  )
  const measure = () =>
    page.evaluate(() => {
      const list = document.querySelector('.scene-list')!
      const pane = document.querySelectorAll<HTMLElement>('.pane')[1]
      const name = document.querySelector<HTMLElement>('tbody tr[data-item] .item-name .source')!
      return {
        columns: getComputedStyle(list).gridTemplateColumns.split(' ').length,
        tableFills: Math.abs(pane.querySelector('.items-scroll')!.getBoundingClientRect().width - (pane.clientWidth - parseFloat(getComputedStyle(pane).paddingLeft) * 2)) <= 2,
        nameWhole: name.scrollWidth <= name.clientWidth,
        noSideScroll: document.documentElement.scrollWidth <= document.documentElement.clientWidth,
      }
    })
  await page.setViewportSize({ width: 1280, height: 720 })
  await page.goto('/admin/scenes')
  await expect(page.locator('#chat-dock')).toBeVisible()
  await expect(page.locator('tbody tr[data-item]')).toHaveCount(2)
  // Beside the chat panel at 1280px the two panes still hold.
  const [left, right] = await Promise.all([page.locator('.pane').first().boundingBox(), page.locator('.pane').nth(1).boundingBox()])
  expect(right!.x).toBeGreaterThan(left!.x + left!.width)
  // Narrower, they stack.
  await page.setViewportSize({ width: 1100, height: 720 })
  const wide = await measure()
  expect(wide.columns).toBeGreaterThanOrEqual(2)
  expect(wide.tableFills).toBe(true)
  await page.setViewportSize({ width: 390, height: 844 })
  await expect.poll(measure).toEqual({ columns: 1, tableFills: true, nameWhole: true, noSideScroll: true })
})

// Stacked when narrow (800 × 900, a phone) and when wide but too short for two panes (1440 × 500, more across, so more scenes).
for (const [count, fades, width, height] of [[24, true, 800, 900], [3, false, 800, 900], [24, true, 390, 844], [30, true, 1440, 500]] as const) {
  test(`stacked at ${width} × ${height}, ${count} scenes: the list ${fades ? 'is exactly five rows high, its last row fading until scrolled to the end' : 'stays within five rows and does not fade'}`, async ({ page }) => {
    await mockAdmin(page)
    const names = Array.from({ length: count }, (_, i) => `Scene ${i + 1}`)
    const state = { scene: names[0], scenes: names.map((name) => ({ name, items: [] })), inputs: [], streaming: false, recording: false }
    const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
    await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
      ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } })),
    )
    await page.setViewportSize({ width, height })
    await page.goto('/admin/scenes')
    const list = page.locator('.scene-list')
    await expect(list.getByRole('button')).toHaveCount(count)
    const box = () =>
      list.evaluate((el) => {
        const row = el.querySelector('li')!.getBoundingClientRect().height
        return { height: el.clientHeight, five: 5 * row + 4 * parseFloat(getComputedStyle(el).rowGap), rows: new Set([...el.children].map((li) => Math.round(li.getBoundingClientRect().top))).size }
      })
    const b = await box()
    if (fades) {
      // More rows than fit: the box is five rows and four gaps, no half row showing.
      expect(b.rows).toBeGreaterThan(5)
      expect(Math.abs(b.height - b.five)).toBeLessThanOrEqual(1)
      await expect(list).toHaveClass(/\bmore\b/)
      await list.evaluate((el) => el.scrollTo({ top: el.scrollHeight }))
      await expect(list).not.toHaveClass(/\bmore\b/)
      await list.evaluate((el) => el.scrollTo({ top: 0 }))
      await expect(list).toHaveClass(/\bmore\b/)
    } else {
      expect(b.height).toBeLessThanOrEqual(b.five + 1)
      await expect(list).not.toHaveClass(/\bmore\b/)
    }
  })
}

test("both panes end inside the window, near its foot", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page)
  // Enough items that the right pane is as tall as the window lets it be.
  const items = Array.from({ length: 30 }, (_, i) => ({ id: i + 1, source: `Source ${i + 1}`, kind: 'image_source', enabled: true, locked: false }))
  const state = { scene: 'Game', scenes: [{ name: 'Game', items }], inputs: [], streaming: false, recording: false }
  const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } })),
  )
  const panes = page.locator('.scene-panes > .pane')
  const bottoms = () => panes.evaluateAll((els) => els.map((e) => e.getBoundingClientRect().bottom))

  await page.goto('/admin/scenes')
  await expect(panes).toHaveCount(2)
  await expect.poll(async () => Math.max(...(await bottoms()))).toBeGreaterThan(800 - 60)
  expect(Math.max(...(await bottoms()))).toBeLessThanOrEqual(800)
})

// 700px: the panes get less than 24rem, which used to be their minimum height and made the page scroll.
for (const height of [800, 700]) test(`with a notice above them (OBS reconnecting) both panes still end inside the window, and the page does not scroll (${height}px)`, async ({ page }) => {
  await page.setViewportSize({ width: 1280, height })
  await mockAdmin(page)
  const items = Array.from({ length: 30 }, (_, i) => ({ id: i + 1, source: `Source ${i + 1}`, kind: 'image_source', enabled: true, locked: false }))
  const state = { scene: 'Game', scenes: [{ name: 'Game', items }], inputs: [], streaming: false, recording: false }
  const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
  // The last scenes are still known while OBS reconnects: the panes stay, under the page's OBS notice.
  const status = [{ id: 'o', type: 'obs.status', version: 1, seq: 2, occurredAt: '', source: 'obs', payload: { state: 'reconnecting', reason: null } }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 2, payload: { 'chat.message': [], 'obs.status': status, 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } })),
  )
  const panes = page.locator('.scene-panes > .pane')

  await page.goto('/admin/scenes')
  await expect(panes).toHaveCount(2)
  await expect(page.locator('main > .banner.page')).toBeVisible()
  await expect.poll(async () => Math.max(...(await panes.evaluateAll((els) => els.map((e) => e.getBoundingClientRect().bottom))))).toBeLessThanOrEqual(height)
  expect(await page.evaluate(() => document.scrollingElement!.scrollHeight)).toBeLessThanOrEqual(height)
})

test('side by side, only the scene list and the items table scroll: both headings stay', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 })
  await mockAdmin(page)
  const items = Array.from({ length: 30 }, (_, i) => ({ id: i + 1, source: `Source ${i + 1}`, kind: 'image_source', enabled: true, locked: false }))
  const scenes = Array.from({ length: 30 }, (_, i) => ({ name: `Scene ${i + 1}`, items }))
  const state = { scene: 'Scene 1', scenes, inputs: [], streaming: false, recording: false }
  const obs = [{ id: 's', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: state }]
  await page.routeWebSocket(/\/ws\/admin$/, (ws) =>
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [], 'obs.status': [], 'obs.state': obs, 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] } })),
  )
  await page.goto('/admin/scenes')
  for (const [heading, scroller] of [
    ['#scene-list', '.scene-list'],
    ['#scene-items', '.items-scroll'],
  ]) {
    const before = (await page.locator(heading).boundingBox())!.y
    expect(await page.locator(scroller).evaluate((el) => ((el.scrollTop = el.scrollHeight), el.scrollTop)), scroller).toBeGreaterThan(0)
    expect((await page.locator(heading).boundingBox())!.y, heading).toBe(before)
  }
  // Nothing else scrolls: neither pane, nor the page.
  expect(
    await page.locator('.scene-panes > .pane').evaluateAll((els) => [...els, document.scrollingElement!].map((e) => e.scrollHeight - e.clientHeight)),
  ).toEqual([0, 0, 0])
})
