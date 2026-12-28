// Home drawers' quick controls, with the admin API and the live socket mocked.
import { type Page, type WebSocketRoute, expect, test } from '@playwright/test'
import { mockAdmin, toLiveHome, zh } from './fixtures'

/** Home with `extra` in the live snapshot (each a list of one event of that type); `send` pushes a later live message. */
async function openHome(page: Page, modules: string[], extra: Record<string, unknown>, homeTiles: string[] | null = null) {
  await mockAdmin(page, { modules: modules.map((id) => ({ id, enabled: true, closed: false })), homeTiles })
  const payload: Record<string, unknown[]> = { 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] }
  for (const [type, p] of Object.entries(extra)) payload[type] = [{ id: type, type, version: 1, seq: 1, occurredAt: '', source: 'e2e', payload: p }]
  let socket: WebSocketRoute | undefined
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => {
    socket = ws
    ws.send(JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload }))
  })
  await page.goto('/admin/')
  await toLiveHome(page)
  return { send: (msg: object) => socket!.send(JSON.stringify(msg)) }
}

test('the counter drawer counts down and up, as the counter page does', async ({ page }) => {
  await openHome(page, ['counter'], { 'counter.values': { counters: [{ id: 'c1', name: 'Deaths', value: 3 }] } })
  const steps: unknown[] = []
  await page.route('**/api/admin/counters/*/add', (r) => {
    steps.push([new URL(r.request().url()).pathname, r.request().postDataJSON()])
    return r.fulfill({ json: { id: 'c1', name: 'Deaths', value: 2 } })
  })
  await page.locator('[data-drawer-tile="counter"]').click()
  const drawer = page.locator('#drawer-counter')
  await drawer.getByRole('button', { name: zh.counter.minusOneFor.replace('{name}', 'Deaths') }).click()
  await drawer.getByRole('button', { name: `${zh.counter.plusOne}：Deaths` }).click()
  await expect.poll(() => steps).toEqual([
    ['/api/admin/counters/c1/add', { delta: -1 }],
    ['/api/admin/counters/c1/add', { delta: 1 }],
  ])
})

test('Enter held down on a button presses it once', async ({ page }) => {
  await openHome(page, ['counter'], { 'counter.values': { counters: [{ id: 'c1', name: 'Deaths', value: 3 }] } })
  let steps = 0
  await page.route('**/api/admin/counters/*/add', (r) => {
    steps++
    return r.fulfill({ json: { id: 'c1', name: 'Deaths', value: 4 } })
  })
  await page.locator('[data-drawer-tile="counter"]').click()
  const plus = page.locator('#drawer-counter').getByRole('button', { name: `${zh.counter.plusOne}：Deaths` })
  await plus.focus()
  // Each `down` after the first is one repeat of the key held.
  for (let i = 0; i < 5; i++) await page.keyboard.down('Enter')
  await page.keyboard.up('Enter')
  await expect.poll(() => steps).toBe(1)
  // Let go and pressed again, it counts again.
  await plus.press('Enter')
  await expect.poll(() => steps).toBe(2)
})

test('the viewers tile counts today’s new viewers, and its drawer lists and searches them', async ({ page }) => {
  const viewer = (id: string, display_name: string, first_chat: boolean) => ({
    twitch_user_id: id, display_name, login: `login_${id}`, avatar_url: null, broadcaster: false, moderator: false, subscriber: false, vip: false,
    test: false, group_ids: [], checkins: 0, first_chat, first_seen_at: new Date().toISOString(), last_seen_at: new Date().toISOString(),
  })
  await openHome(page, ['viewers'], {}, ['viewers'])
  // Long enough for the list to have its search box.
  const list = [viewer('1', '新朋友', true), viewer('2', '橘子', false), ...Array.from({ length: 28 }, (_, i) => viewer(`${i + 3}`, `Guest ${i}`, false))]
  const asked: URLSearchParams[] = []
  await page.route('**/api/admin/viewers?*', (r) => {
    asked.push(new URL(r.request().url()).searchParams)
    return r.fulfill({ json: { items: list, matching: list.length, total: 312, show_checkins: false } })
  })
  // Opening the drawer reads again, for the tile too.
  const tile = page.locator('[data-drawer-tile="viewers"]')
  await tile.click()
  await expect(tile).toContainText('312')
  await expect(tile).toContainText(zh.viewers.newCount.replace('{n}', '30'))
  // Asked from this computer's midnight on, the latest first.
  expect(new Date(asked[0]!.get('new_since')!).getTime()).toBe(await page.evaluate(() => new Date().setHours(0, 0, 0, 0)))
  expect(asked[0]!.get('sort')).toBe('first_seen')
  const rows = page.locator('#drawer-viewers').getByRole('listitem')
  await expect(rows.filter({ hasText: '新朋友' })).toContainText(zh.chat.firstChat)
  await expect(rows.filter({ hasText: '橘子' })).not.toContainText(zh.chat.firstChat)
  await page.locator('#drawer-viewers').getByRole('searchbox').fill('橘')
  await expect(rows).toHaveCount(1)
})

test('the scene drawer shows or hides the scene on air’s items, as the scene page does', async ({ page }) => {
  const state = {
    scene: 'Game',
    scenes: [
      { name: 'Opening', items: [] },
      { name: 'Game', items: [{ id: 4, source: 'Chat overlay', kind: 'browser_source', enabled: false, locked: false }] },
    ],
    inputs: [],
    streaming: false,
    recording: false,
  }
  await openHome(page, ['scene'], { 'obs.state': state })
  const puts: unknown[] = []
  await page.route('**/api/admin/obs/item', (r) => {
    puts.push(r.request().postDataJSON())
    return r.fulfill({ status: 204 })
  })
  await page.locator('[data-drawer-tile="scene"]').click()
  const drawer = page.locator('#drawer-scene')
  await drawer.getByRole('switch', { name: zh.scene.showItem.replace('{item}', 'Chat overlay') }).click()
  await expect.poll(() => puts).toEqual([{ scene: 'Game', item: 4, enabled: true }])
})

test('a scene picked in the drawer shows on the scene tile within a second, even right after the last change', async ({ page }) => {
  const state = (scene: string) => ({ scene, scenes: ['Game', 'BRB', 'Ending'].map((name) => ({ name, items: [] })), inputs: [], streaming: false, recording: false })
  let seq = 1
  const { send } = await openHome(page, ['scene'], { 'obs.state': state('Game') })
  const onAir = (scene: string) => send({ type: 'obs.state', version: 1, seq: ++seq, payload: state(scene) })
  const value = page.locator('[data-drawer-tile="scene"]').locator('xpath=ancestor::*[contains(@class,"tile-wrap")][1]').locator('.num')
  await expect(value).toHaveText('Game')
  await page.route('**/api/admin/obs/scene', async (r) => {
    await r.fulfill({ status: 204 })
    onAir(r.request().postDataJSON().scene)
  })
  await page.locator('[data-drawer-tile="scene"]').click()
  const ending = page.locator('#drawer-scene').getByRole('button', { name: 'Ending', exact: true })
  await expect(ending).toBeVisible()
  // OBS changes scene on its own with the drawer already open, so the pick below lands well inside the wait busy
  // tiles keep between updates (3 s), however slow the run.
  onAir('BRB')
  await expect(value).toHaveText('BRB')
  await ending.click()
  await expect(value).toHaveText('Ending', { timeout: 1000 })
})

const reward = (id: string, title: string, manageable: boolean, more: object = {}) => ({
  id, title, prompt: '', cost: 100, background_color: '#9146FF', is_enabled: true, is_paused: false, is_user_input_required: false,
  skip_queue: false, cooldown_seconds: null, max_per_stream: null, max_per_user_per_stream: null, manageable, ...more,
})

test('the rewards drawer pauses the toolkit’s own rewards only, and 新增獎勵 opens the add dialog on the page', async ({ page }) => {
  await openHome(page, ['rewards'], {}, ['rewards'])
  const list = [reward('own', 'Hydrate', true), reward('off', 'Old', true, { is_enabled: false }), reward('dash', 'Dashboard one', false)]
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: list }))
  const patches: unknown[] = []
  await page.route('**/api/admin/rewards/*', (r) => {
    patches.push([new URL(r.request().url()).pathname, r.request().postDataJSON()])
    return r.fulfill({ json: list[0] })
  })
  await page.locator('[data-drawer-tile="rewards"]').click()
  const drawer = page.locator('#drawer-rewards')
  const open = (name: string) => drawer.getByRole('switch', { name: zh.rewards.openLabel.replace('{name}', name) })
  await expect(open('Old')).toBeDisabled()
  await expect(open('Old')).not.toBeChecked()
  await expect(open('Dashboard one')).toHaveCount(0)
  await expect(drawer.locator('[data-reward="dash"]')).toContainText(zh.rewards.dashboardOnly)
  await expect(open('Hydrate')).toBeChecked()
  await open('Hydrate').click()
  await expect.poll(() => patches).toEqual([['/api/admin/rewards/own', { is_paused: true }]])

  await drawer.getByRole('link', { name: zh.rewards.add }).click()
  await expect(page).toHaveURL(/\/admin\/rewards$/)
  const dialog = page.locator('dialog.reward-dialog')
  await expect(dialog).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  await expect(page.getByRole('button', { name: zh.rewards.add, exact: true })).toBeFocused()
})

test('a refused pause in the rewards drawer puts the switch back', async ({ page }) => {
  await openHome(page, ['rewards'], {}, ['rewards'])
  await page.route('**/api/admin/rewards', (r) => r.fulfill({ json: [reward('own', 'Hydrate', true)] }))
  await page.route('**/api/admin/rewards/*', (r) => r.fulfill({ status: 500, json: { code: 'internal' } }))
  await page.locator('[data-drawer-tile="rewards"]').click()
  const open = page.locator('#drawer-rewards').getByRole('switch', { name: zh.rewards.openLabel.replace('{name}', 'Hydrate') })
  await open.click()
  await expect(page.locator('#drawer-rewards').getByRole('alert')).toBeVisible()
  await expect(open).toBeChecked()
})

test('the chat bot drawer switches timers and greetings as their pages do', async ({ page }) => {
  await openHome(page, ['bot'], {}, ['commands'])
  const greet = (enabled: boolean) => ({ enabled, message: 'hi' })
  let greetings = {
    follow: greet(true), first_chat: greet(false), returning: { ...greet(true), days: 7, post: false }, sub: greet(true), raid: greet(true),
    bits: { enabled: true, small: 'a', medium: 'b', large: 'c' },
  }
  const timers = [{ id: 't1', name: 'Discord', message: 'join', every_minutes: 15, min_chat_lines: 5, enabled: false }]
  const puts: unknown[] = []
  await page.route('**/api/admin/bot/timers', (r) => r.fulfill({ json: timers }))
  await page.route('**/api/admin/bot/timers/*', (r) => {
    puts.push([new URL(r.request().url()).pathname, r.request().postDataJSON().enabled])
    return r.fulfill({ json: timers[0] })
  })
  await page.route('**/api/admin/bot/greetings', (r) => {
    if (r.request().method() === 'PUT') {
      greetings = r.request().postDataJSON()
      puts.push(['greetings', greetings.follow.enabled])
    }
    return r.fulfill({ json: greetings })
  })
  await page.locator('[data-drawer-tile="commands"]').click()
  const drawer = page.locator('#drawer-commands')
  await drawer.getByRole('switch', { name: zh.bot.timers.enableLabel.replace('{name}', 'Discord') }).click()
  await expect.poll(() => puts).toEqual([['/api/admin/bot/timers/t1', true]])
  await drawer.getByRole('switch', { name: zh.bot.greetings.enabled.replace('{name}', zh.bot.greetings.follow.name) }).click()
  await expect.poll(() => puts.at(-1)).toEqual(['greetings', false])
})

test('a refused switch in the chat bot drawer goes back', async ({ page }) => {
  await openHome(page, ['bot'], {}, ['commands'])
  const timers = [{ id: 't1', name: 'Discord', message: 'join', every_minutes: 15, min_chat_lines: 5, enabled: false }]
  await page.route('**/api/admin/bot/timers', (r) => r.fulfill({ json: timers }))
  await page.route('**/api/admin/bot/timers/*', (r) => r.fulfill({ status: 500, json: { code: 'internal' } }))
  await page.route('**/api/admin/bot/greetings', (r) => r.fulfill({ json: Object.fromEntries(['follow', 'first_chat', 'returning', 'sub', 'bits', 'raid'].map((k) => [k, { enabled: true, message: 'hi' }])) }))
  await page.locator('[data-drawer-tile="commands"]').click()
  const drawer = page.locator('#drawer-commands')
  const timer = drawer.getByRole('switch', { name: zh.bot.timers.enableLabel.replace('{name}', 'Discord') })
  await timer.click()
  await expect(drawer.getByRole('alert')).toBeVisible()
  await expect(timer).not.toBeChecked()
})

test('the chat bot drawer says why it cannot read the bot, as the pages do', async ({ page }) => {
  await openHome(page, ['bot'], {}, ['commands'])
  await page.route('**/api/admin/bot/timers', (r) => r.fulfill({ status: 403, json: { code: 'twitch.scope_required' } }))
  await page.route('**/api/admin/bot/greetings', (r) => r.fulfill({ json: {} }))
  await page.locator('[data-drawer-tile="commands"]').click()
  await expect(page.locator('#drawer-commands').getByRole('alert').locator('> span')).toHaveText(zh.errors.twitch.scope_required)
})

test('the song drawer shows the song being sung and the next three, and 唱完了 works as on the page', async ({ page }) => {
  await openHome(page, ['songs'], {}, ['songs'])
  const req = (id: string, title: string) => ({ id, song_id: `s-${id}`, title, artist: '', viewer: null, by_hand: false, requested_at: '2026-11-28T12:00:00.000Z', finished_at: null })
  let board = { singing: req('r1', '晴天'), queued: [req('r2', '小幸運'), req('r3', '告白氣球'), req('r4', '突然好想你'), req('r5', '倒數')], reviews: [], sung: [] as unknown[] }
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: board }))
  const finished: string[] = []
  await page.route('**/api/admin/song-requests/finish', (r) => {
    finished.push('finish')
    board = { singing: null as never, queued: board.queued, reviews: [], sung: [] }
    return r.fulfill({ status: 204 })
  })
  await page.locator('[data-drawer-tile="songs"]').click()
  const drawer = page.locator('#drawer-songs')
  await expect(drawer.locator('[data-singing]')).toContainText('晴天')
  await expect(drawer.locator('.next li')).toHaveText(['小幸運', '告白氣球', '突然好想你'])
  await drawer.getByRole('button', { name: zh.songs.finish }).click()
  await expect.poll(() => finished).toEqual(['finish'])
  await expect(drawer.getByText(zh.songs.nothingNow)).toBeVisible()
})

test('the open song drawer follows a request changed elsewhere', async ({ page }) => {
  const home = await openHome(page, ['songs'], {}, ['songs'])
  const req = (id: string, title: string) => ({ id, song_id: `s-${id}`, title, artist: '', viewer: null, by_hand: false, requested_at: '2026-11-28T12:00:00.000Z', finished_at: null })
  let board = { singing: req('r1', 'Song A'), queued: [] as unknown[], reviews: [], sung: [] as unknown[] }
  await page.route('**/api/admin/song-requests', (r) => r.fulfill({ json: board }))
  await page.locator('[data-drawer-tile="songs"]').click()
  const drawer = page.locator('#drawer-songs')
  await expect(drawer.locator('[data-singing]')).toContainText('Song A')
  board = { ...board, singing: req('r2', 'Song B') }
  home.send({ id: 'c1', type: 'songs.changed', version: 1, seq: 2, occurredAt: '', source: 'e2e', payload: {} })
  await expect(drawer.locator('[data-singing]')).toContainText('Song B')
})

test('tiles in one row share one height, so their edges line up', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  const state = { scene: 'Game', scenes: [{ name: 'Game', items: [] }], inputs: [{ name: 'Mic', global: true, scenes: [], volumeDb: 0, muted: false, monitor: 'off' }], streaming: true, recording: false }
  await openHome(page, ['mixer', 'screen-tools', 'counter', 'sound', 'alerts', 'bgm'], { 'obs.state': state }, ['alerts', 'scene', 'mixer', 'bgm', 'counter', 'sound', 'screen-tools'])
  const rows = await page.locator('#tiles .tiles > li').evaluateAll((lis) => {
    const byTop = new Map<number, number[]>()
    for (const li of lis) {
      const r = li.querySelector('.tile-wrap, .tile')!.getBoundingClientRect()
      const top = Math.round(li.getBoundingClientRect().top)
      byTop.set(top, [...(byTop.get(top) ?? []), Math.round(r.height)])
    }
    return [...byTop.values()].filter((h) => h.length > 1)
  })
  expect(rows.length).toBeGreaterThan(0)
  for (const heights of rows) expect(Math.max(...heights) - Math.min(...heights), JSON.stringify(heights)).toBeLessThanOrEqual(1)
})

test('the 音訊混音 tile is the button and its state, as the prototype: no extra line under the button', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  const state = { scene: 'Game', scenes: [{ name: 'Game', items: [] }], inputs: [{ name: 'Mic', global: true, scenes: [], volumeDb: 0, muted: false, monitor: 'off' }], streaming: true, recording: false }
  await openHome(page, ['mixer', 'sound'], { 'obs.state': state }, ['mixer', 'sound', 'scene'])
  // After mockAdmin's routes, so this one answers: no mic picked yet.
  await page.route('**/api/admin/mixer/mic', (r) => r.fulfill({ json: { input: null } }))
  await page.reload()
  const tile = page.locator('[data-drawer-tile="mixer"]').locator('xpath=..')
  await expect(tile.locator('.num')).toHaveText(zh.mixer.tile.noMicShort)
  const button = tile.getByRole('button', { name: zh.mixer.tile.mute })
  await expect(button).toBeDisabled()
  await expect(button).toHaveAccessibleDescription(zh.mixer.tile.noMic)
  // The actions row holds the button alone: the reason no longer wraps onto a line of its own.
  const extra = await tile.locator('.tile-actions').evaluate((row) => row.getBoundingClientRect().height - row.querySelector('button')!.getBoundingClientRect().height)
  expect(extra).toBeLessThanOrEqual(13)
})

test('the polls drawer ends the running poll and starts a saved one, and says so when only the first half worked', async ({ page }) => {
  const poll = (id: string, title: string, status: string) => ({ id, title, status, endsAt: new Date(Date.now() + 60_000).toISOString(), choices: [] })
  let on = poll('p1', '下一首？', 'active')
  const contest = () => ({ poll: on, prediction: null })
  await openHome(page, ['polls'], { 'twitch.contest': contest() }, ['polls'])
  await page.route('**/api/admin/polls/templates', (r) => r.fulfill({ json: [{ title: '晚餐？', choices: ['拉麵', '咖哩'], seconds: 60 }] }))
  let refuse = false
  const sent: string[] = []
  await page.route('**/api/admin/polls', (r) => {
    if (r.request().method() === 'GET') return r.fulfill({ json: contest() })
    sent.push('start')
    if (refuse) return r.fulfill({ status: 400, json: { code: 'polls.refused' } })
    on = poll('p2', '晚餐？', 'active')
    return r.fulfill({ json: contest() })
  })
  await page.route('**/api/admin/polls/*/end', (r) => {
    sent.push(`end ${on.id}`)
    on = { ...on, status: 'terminated' }
    return r.fulfill({ json: contest() })
  })
  await page.locator('[data-drawer-tile="polls"]').click()
  const drawer = page.locator('#drawer-polls')
  const now = drawer.locator('[data-poll]')
  await expect(now).toContainText('下一首？')
  await expect(drawer.getByRole('button', { name: zh.polls.replace, exact: true })).toBeVisible()
  const saved = drawer.locator('li').getByRole('button')
  await saved.focus()
  await page.keyboard.press('Enter')
  await expect(now).toContainText('晚餐？')
  expect(sent).toEqual(['end p1', 'start'])
  // Off the button, which would now end the poll just started.
  await expect(now).toBeFocused()

  refuse = true
  await saved.click()
  await expect(page.getByText(zh.polls.replaceFailed.split('{reason}')[0].replace('{title}', '晚餐？'))).toBeVisible()
  await expect(now).toContainText(zh.polls.status.terminated)
  await expect(saved).toHaveText(zh.polls.start)
})

test('the shoutout drawer says what Twitch refused, and the avatar drawer sends a face and stops what runs', async ({ page }) => {
  const avatar = { address: '127.0.0.1:4430', connected: true, expression: 'neutral' }
  const home = await openHome(page, ['clips', 'avatar'], { 'clip.state': { state: 'idle', clip: null, sessionId: null }, 'avatar.status': avatar }, ['shoutouts', 'avatar'])
  await page.route('**/api/admin/shoutouts', (r) =>
    r.request().method() === 'GET'
      ? r.fulfill({ json: [] })
      : r.fulfill({ json: { shoutout: { shoutoutError: 'shoutout.cooldown', clip: { id: 'c' } }, clipError: null, notRecorded: false } }),
  )
  await page.locator('[data-drawer-tile="shoutouts"]').click()
  await page.locator('#drawer-shoutouts').getByRole('textbox').fill('nightowl')
  await page.keyboard.press('Enter')
  await expect(page.getByText(zh.shoutouts.clipQueued)).toBeVisible()
  await expect(page.getByText(zh.shoutouts.sentClip)).toHaveCount(0)

  const sent: unknown[] = []
  await page.route('**/api/admin/avatar/interactions', (r) => r.fulfill({ json: [{ id: 'i1', name: '餅乾雨', steps: [{ act: 'throw', item: 'cookie', amount: { mode: 'for_seconds', seconds: 5, per_second: 2 } }], triggers: [] }] }))
  await page.route('**/api/admin/vtuber-plus/expression', (r) => (sent.push(r.request().postDataJSON()), r.fulfill({ status: 204 })))
  await page.route('**/api/admin/avatar/interactions/stop', (r) => (sent.push(r.request().postDataJSON()), r.fulfill({ status: 204 })))
  await page.locator('[data-drawer-tile="avatar"]').click()
  const drawer = page.locator('#drawer-avatar')
  await drawer.getByRole('button', { name: zh.avatar.face.joy }).click()
  const status = (seq: number, over: object) => home.send({ id: `a${seq}`, type: 'avatar.status', version: 1, seq, occurredAt: '', source: 'system', payload: { ...avatar, expression: 'joy', ...over } })
  status(2, { running: 'i1' })
  await expect(drawer.getByRole('button', { name: zh.avatar.face.joy })).toHaveAttribute('aria-pressed', 'true')
  const stop = drawer.getByRole('button', { name: zh.avatar.stopLabel.replace('{name}', '餅乾雨') })
  await stop.click()
  await expect.poll(() => sent).toEqual([{ expression: 'joy' }, { key: 'i1' }])
  status(3, {})
  await expect(stop).toHaveCount(0)
  await expect(drawer.getByRole('heading', { name: zh.avatar.interactions })).toBeFocused()
})
