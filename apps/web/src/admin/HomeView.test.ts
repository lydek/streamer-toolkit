// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi, onTestFinished } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import { setAfterNumbers } from './afterNumbers'
import { setDocked } from './dock'
import { shareModules } from './features'
import { onDrawerSubmit, useDrawer } from './drawer'
import { waitingMasked } from './pendingCounts'
import { switchProfile } from './profiles'
import { type Stage } from './preStream'
import { TILES, type Tile } from './tiles'
import HomeView from './HomeView.vue'
import { focusReturnTarget, rememberOpener } from './page'
import { testRouter } from './testRouter'

// Loaded up front, so a drawer’s first open resolves within `flushPromises`.
import.meta.glob('./*Drawer.vue', { eager: true })

const t = i18n.global.t

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
const responses: Record<string, unknown> = {
  '/api/admin/twitch': { client_id: '', status: { state: 'signed_out' } },
  '/api/admin/home-tiles': null,
  '/api/admin/modules': [{ id: 'chat', enabled: true, closed: false }],
  '/api/admin/templates/chat': { error: null },
  '/api/admin/feed': [],
}
let put: ReturnType<typeof vi.fn>
const drawer = useDrawer()

async function home() {
  const wrapper = mount(HomeView, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return wrapper
}
const pencil = () => [...document.querySelectorAll<HTMLButtonElement>('header button')].find((b) => b.textContent?.includes(t('home.arrange')))
const done = () => document.querySelector<HTMLButtonElement>('[data-arrange-done]') ?? undefined
const pickStage = async (stage: Stage) => {
  ;[...document.querySelectorAll<HTMLButtonElement>('header button')].find((b) => b.textContent?.trim() === t(`stage.${stage}`))!.click()
  await flushPromises()
}
const esc = async () => {
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
  await flushPromises()
}

beforeEach(() => {
  vi.stubGlobal('WebSocket', class {
    close() {}
  })
  // Wider than 900px: the drawer is a non-modal aside.
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation(((path: string) => ok(responses[path])) as never)
  put = vi.fn(() => ok(undefined))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  toastAdd.mockReset()
})

enableAutoUnmount(afterEach)
afterEach(async () => {
  await drawer.close()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('HomeView 還沒處理的兌換', () => {
  afterEach(() => setAfterNumbers({ mode: 'show', revealed: [] }))

  /** Home after the stream with 7 waiting redemptions, one of them listed. */
  async function afterStream() {
    let socket!: { onmessage?: (e: { data: string }) => void }
    vi.stubGlobal('WebSocket', class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    })
    const waiting = { id: 'r1', twitch_id: 'rd-1', reward_id: 'w', user_login: 'a', user_name: '小魚', reward_title: '點歌', reward_cost: 500, user_input: '', status: 'unfulfilled', redeemed_at: '2026-11-16T10:00:00.000Z', updated_at: '2026-11-16T10:00:00.000Z', played: [], settle_error: null }
    let items = [waiting]
    vi.mocked(client.GET).mockImplementation(((path: string, init?: { params?: { query?: { status?: string; managed?: boolean } } }) => {
      if (path === '/api/admin/redemptions') {
        // Only the toolkit's rewards count here.
        const query = init?.params?.query
        return ok(query?.status === 'unfulfilled' && query.managed ? { items, total: items.length ? 7 : 0 } : { items: [], total: 0 })
      }
      const own: Record<string, unknown> = { '/api/admin/modules': [{ id: 'redemption', enabled: true, closed: false }], '/api/admin/rewards': [], '/api/admin/checkin/today': { count: 0, recent: [] } }
      return ok(own[path] ?? responses[path])
    }) as never)
    const wrapper = await home()
    await pickStage('after')
    const topics = ['obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'leaderboard.update', 'chat.message', 'clip.state', 'songs.queue']
    socket.onmessage!({ data: JSON.stringify({ seq: 1, type: 'snapshot', payload: Object.fromEntries(topics.map((k) => [k, []])) }) })
    await flushPromises()
    const block = () => document.getElementById('fulfill-heading')!.closest('section')!
    /** The last of them is done. */
    const finish = async () => {
      items = []
      socket.onmessage!({ data: JSON.stringify({ seq: 2, type: 'redemption.changed', payload: {} }) })
      await flushPromises()
    }
    return { wrapper, block, finish }
  }

  it('lists the waiting redemptions with their count after the stream, and reloads when they change', async () => {
    const { block, finish } = await afterStream()
    expect(block().querySelector('h2')!.textContent).toBe(t('home.blocks.fulfill'))
    expect(block().textContent).toContain(t('home.unfulfilledCount', { n: 7 }))
    expect(block().textContent).toContain(t('redemption.line', { name: '小魚', reward: '點歌' }))
    block().querySelector('a')!.focus()
    await finish()
    expect(block().textContent).toContain(t('home.noUnfulfilled'))
    // The link that had the focus went with the last redemption: on to the block's 收合.
    expect(document.activeElement).toBe(document.querySelector('#block-fulfill [data-expand]'))
  })

  it('starts open and folds into a small tile with their count, in its own place, and back on top', async () => {
    const { block } = await afterStream()
    const ids = () => [...document.querySelectorAll('.tiles > li')].map((li) => li.querySelector('[data-expand], [data-drawer-tile]')!).map((el) => el.getAttribute('data-expand') ?? el.getAttribute('data-drawer-tile'))
    const small = (id: string) => document.querySelector<HTMLButtonElement>(`[data-expand="${id}"][aria-expanded="false"]`)
    expect(ids().slice(0, 2)).toEqual(['fulfill', 'summary'])
    // 本場摘要 starts small; opened last, it goes on top.
    small('summary')!.click()
    await flushPromises()
    expect(ids().slice(0, 2)).toEqual(['summary', 'fulfill'])
    expect(document.activeElement).toBe(document.querySelector('#block-summary [data-expand]'))

    block().querySelector<HTMLButtonElement>('[data-expand]')!.click()
    await flushPromises()
    expect(document.getElementById('block-fulfill')).toBeNull()
    expect(document.activeElement).toBe(small('fulfill'))
    expect(small('fulfill')!.closest('.tile-wrap')!.textContent).toContain(`7${t('home.units.fulfill')}`)
    small('fulfill')!.click()
    await flushPromises()
    expect(ids().slice(0, 2)).toEqual(['fulfill', 'summary'])
  })

  it('masks their count and list with the other numbers, on the path and the tabs too, until home is left', async () => {
    setAfterNumbers({ mode: 'mask', revealed: [] })
    const { wrapper, block, finish } = await afterStream()
    const line = t('redemption.line', { name: '小魚', reward: '點歌' })
    const toggle = () => block().querySelector<HTMLButtonElement>('.count-toggle')!
    const label = (key: string) => t(`home.numbers.${key}`)
    const masked = () => {
      expect(block().textContent).toContain(t('home.unfulfilledCount', { n: '––' }))
      expect(block().innerHTML).not.toMatch(/7 筆/)
      expect(block().textContent).not.toContain(line)
      expect(toggle().getAttribute('aria-label')).toContain(label('reveal'))
      expect(waitingMasked.value).toBe(true)
    }
    masked()
    toggle().focus()
    toggle().click()
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/after-numbers', { body: { mode: 'mask', revealed: ['fulfill'] } })
    expect(toggle().textContent).toContain(t('home.unfulfilledCount', { n: 7 }))
    expect(toggle().getAttribute('aria-label')).toContain(label('mask'))
    expect(block().textContent).toContain(line)
    expect(waitingMasked.value).toBe(false)
    expect(document.activeElement).toBe(toggle())

    toggle().click()
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/after-numbers', { body: { mode: 'mask', revealed: [] } })
    masked()
    // The redemption tile has the same count: masked with it, and shown from either.
    const tile = () => document.querySelector('[data-drawer-tile="redemption"]')!.closest('.tile-wrap')!
    expect(tile().textContent).toContain('––')
    expect(tile().textContent).not.toContain('7')
    tile().querySelector<HTMLButtonElement>(`[aria-label^="${label('reveal')}："]`)!.click()
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/after-numbers', { body: { mode: 'mask', revealed: ['fulfill'] } })
    expect(tile().textContent).toContain(`7${t('home.units.fulfill')}`)
    expect(block().textContent).toContain(t('home.unfulfilledCount', { n: 7 }))
    toggle().focus()
    toggle().click()
    await flushPromises()
    masked()
    expect(tile().textContent).toContain('––')
    // The button that had the focus goes with the last redemption.
    await finish()
    expect(document.activeElement).toBe(document.querySelector('#block-fulfill [data-expand]'))

    setAfterNumbers({ mode: 'hide' })
    await flushPromises()
    expect(waitingMasked.value).toBe(true)
    wrapper.unmount()
    expect(waitingMasked.value).toBe(false)
  })
})

describe('HomeView mixer tile', () => {
  it('mutes only the chosen mic, shows OBS state once confirmed, and says why it cannot', async () => {
    let socket!: { onmessage?: (e: { data: string }) => void }
    vi.stubGlobal('WebSocket', class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    })
    let seq = 0
    const obsState = (inputs: object[]) =>
      socket.onmessage!({ data: JSON.stringify({ seq: ++seq, type: 'obs.state', payload: { scene: 'Game', scenes: [{ name: 'Game', items: [] }], inputs, streaming: false, recording: false } }) })
    const mic = (muted: boolean) => ({ name: 'Mic', muted, global: true })
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(
        path === '/api/admin/modules'
          ? [{ id: 'mixer', enabled: true, closed: false }]
          : path === '/api/admin/mixer/mic'
            ? { input: 'Mic' }
            : path === '/api/admin/checkin/today'
              ? { count: 0, recent: [] }
              : responses[path],
      )) as never)
    await home()
    const topics = ['obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'leaderboard.update', 'chat.message', 'clip.state', 'songs.queue']
    socket.onmessage!({ data: JSON.stringify({ seq: ++seq, type: 'snapshot', payload: Object.fromEntries(topics.map((k) => [k, []])) }) })
    obsState([mic(false), { name: 'Desktop', muted: false, global: true }])
    await flushPromises()
    const tile = () => document.querySelector('[data-drawer-tile="mixer"]')!.closest('.tile-wrap')!
    const button = () => tile().querySelector<HTMLButtonElement>('.tile-actions button')!
    expect(tile().textContent).toContain(t('mixer.tile.on'))
    expect(button().textContent).toContain(t('mixer.tile.mute'))
    button().click()
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/obs/input', { body: { input: 'Mic', muted: true } })
    // Not muted until OBS says so.
    expect(tile().textContent).toContain(t('mixer.tile.on'))
    obsState([mic(true), { name: 'Desktop', muted: false, global: true }])
    await flushPromises()
    expect(tile().textContent).toContain(t('mixer.tile.muted'))
    expect(button().textContent).toContain(t('mixer.tile.unmute'))
    expect(tile().querySelector('.dot')).not.toBeNull()
    // Red while muted, back to normal once OBS says it is on again.
    expect(tile().classList).toContain('alarm')
    expect(button().classList).toContain('p-button-danger')
    obsState([mic(false), { name: 'Desktop', muted: false, global: true }])
    await flushPromises()
    expect(tile().classList).not.toContain('alarm')
    expect(button().classList).not.toContain('p-button-danger')

    // The chosen mic is gone: no other input is touched.
    obsState([{ name: 'Desktop', muted: false, global: true }])
    await flushPromises()
    expect(button().disabled).toBe(true)
    expect(tile().textContent).toContain(t('mixer.micMissing', { input: 'Mic' }))
    // The short state is the tile's value; the longer reason is read out for the button, not shown as a line.
    expect(tile().querySelector('.num')!.textContent).toBe(t('mixer.tile.micMissingShort'))
    expect(button().getAttribute('aria-describedby')).toBe('mic-reason')
    expect(document.getElementById('mic-reason')!.classList.contains('sr-only')).toBe(true)
    expect(put).toHaveBeenCalledTimes(1)
  })
})

describe('HomeView scene tile', () => {
  it('shows each scene switch at once, even right after the previous one', async () => {
    let socket!: { onmessage?: (e: { data: string }) => void }
    vi.stubGlobal('WebSocket', class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    })
    let seq = 0
    const scenes = [{ name: 'Game', items: [] }, { name: 'BRB', items: [] }, { name: 'Ending', items: [] }]
    const onAir = (scene: string) =>
      socket.onmessage!({ data: JSON.stringify({ seq: ++seq, type: 'obs.state', payload: { scene, scenes, inputs: [], streaming: false, recording: false } }) })
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(path === '/api/admin/modules' ? [{ id: 'scene', enabled: true, closed: false }] : path === '/api/admin/checkin/today' ? { count: 0, recent: [] } : responses[path])) as never)
    await home()
    const topics = ['obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'leaderboard.update', 'chat.message', 'clip.state', 'songs.queue']
    socket.onmessage!({ data: JSON.stringify({ seq: ++seq, type: 'snapshot', payload: Object.fromEntries(topics.map((k) => [k, []])) }) })
    const num = () => document.querySelector('[data-drawer-tile="scene"]')!.closest('.tile-wrap')!.querySelector('.num')?.textContent
    onAir('Game')
    await flushPromises()
    expect(num()).toBe('Game')
    // Within the 3 s other tiles wait between updates.
    onAir('BRB')
    await flushPromises()
    expect(num()).toBe('BRB')
    onAir('Ending')
    await flushPromises()
    expect(num()).toBe('Ending')
  })
})

describe('HomeView chat tile', () => {
  it('steps aside while the chat panel is docked beside the page', async () => {
    setDocked(true)
    await home()
    expect(document.querySelector('[data-drawer-tile="chat"]')).toBeNull()
    setDocked(false)
    await flushPromises()
    expect(document.querySelector('[data-drawer-tile="chat"]')).not.toBeNull()
  })

  it('shows at once when the feature is turned on elsewhere, as by the sign-in permission list', async () => {
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(path === '/api/admin/modules' ? [{ id: 'chat', enabled: false, closed: false }] : responses[path])) as never)
    await home()
    try {
      expect(document.querySelector('[data-drawer-tile="chat"]')).toBeNull()
      shareModules([{ id: 'chat', enabled: true, closed: false }])
      await flushPromises()
      expect(document.querySelector('[data-drawer-tile="chat"]')).not.toBeNull()
    } finally {
      shareModules(responses['/api/admin/modules'] as never)
    }
  })

  it('reads the saved tile order again after it failed, though the modules came from elsewhere first', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
    const both = ['chat', 'alerts'].map((id) => ({ id, enabled: true, closed: false }))
    let tilesFail = true
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      path === '/api/admin/home-tiles' && tilesFail
        ? Promise.resolve({ error: { code: 'x' }, response: new Response(null, { status: 500 }) })
        : ok(path === '/api/admin/home-tiles' ? ['alerts'] : path === '/api/admin/modules' ? both : responses[path])) as never)
    try {
      await home()
      shareModules(both)
      await flushPromises()
      tilesFail = false
      await vi.advanceTimersByTimeAsync(2000)
      await flushPromises()
      expect(document.querySelector('[data-drawer-tile="alerts"]')).not.toBeNull()
      expect(document.querySelector('[data-drawer-tile="chat"]'), 'the saved order leaves chat out').toBeNull()
    } finally {
      vi.useRealTimers()
      shareModules(responses['/api/admin/modules'] as never)
    }
  })

  it('follows new alerts and clears when the last chat message is removed', async () => {
    const sockets: { onmessage?: (e: { data: string }) => void }[] = []
    vi.stubGlobal('WebSocket', class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        sockets.push(this)
      }
      close() {}
    })
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(path === '/api/admin/home-tiles' ? ['chat', 'alerts'] : path === '/api/admin/modules' ? ['chat', 'alerts'].map((id) => ({ id, enabled: true, closed: false })) : path === '/api/admin/checkin/today' ? { count: 0, recent: [] } : responses[path])) as never)
    await home()
    // A tile's line waits a few seconds between changes.
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
    let seq = 0
    const send = (msg: object) => sockets.forEach((s) => s.onmessage?.({ data: JSON.stringify({ version: 1, occurredAt: '', source: 'twitch', seq: ++seq, ...msg }) }))
    const message = { id: 'c1', type: 'chat.message', version: 1, seq: 1, occurredAt: '', source: 'twitch', payload: { messageId: 'c1', userId: '1', userLogin: 'fan', userName: 'Fan', text: 'hi', fragments: [], badges: [] } }
    const topics = ['obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'leaderboard.update', 'clip.state', 'songs.queue']
    send({ id: 's', type: 'snapshot', payload: { ...Object.fromEntries(topics.map((k) => [k, []])), 'chat.message': [message] } })
    seq = 1
    await flushPromises()
    vi.advanceTimersByTime(3000)
    await flushPromises()
    const tile = (id: string) => document.querySelector(`[data-drawer-tile="${id}"]`)!.closest('.tile-wrap')!
    expect(tile('chat').textContent).toContain('Fan：hi')
    expect(tile('alerts').textContent).toContain(t('alerts.empty'))

    send({ id: 'a', type: 'alert', payload: { kind: 'follow', userId: '7', userLogin: 'fan2', userName: 'Fan2', durationMs: 6000, sound: { kind: 'built_in', volume: 100 } } })
    send({ id: 'r', type: 'chat.removed', payload: { messageId: 'c1' } })
    await flushPromises()
    vi.advanceTimersByTime(3000)
    vi.useRealTimers()
    await flushPromises()
    expect(tile('alerts').textContent).not.toContain(t('alerts.empty'))
    expect(tile('alerts').textContent).toContain('Fan2')
    expect(tile('chat').textContent).toContain(t('home.chatEmpty'))
  })
})

describe('HomeView 待處理', () => {
  it('lists the song requests waiting for review, linking to the songs page, and drops the line once none wait', async () => {
    const modules = [{ id: 'songs', enabled: true, closed: false }]
    let reviews = [{ id: 'q1' }, { id: 'q2' }]
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      ok(path === '/api/admin/modules' ? modules : path === '/api/admin/song-requests' ? { singing: null, queued: [], sung: [], reviews } : responses[path])) as never)
    shareModules(modules)
    let socket!: { onmessage?: (e: { data: string }) => void }
    vi.stubGlobal('WebSocket', class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    })
    try {
      await home()
      await pickStage('live')
      const link = () => document.querySelector<HTMLAnchorElement>('#tiles a.pending-item[href$="/songs"]')
      expect(link()?.textContent).toContain(t('home.pendingSongs', { n: 2 }))
      reviews = []
      socket.onmessage?.({ data: JSON.stringify({ type: 'songs.changed', version: 1, seq: 2, payload: {} }) })
      await flushPromises()
      expect(link()).toBeNull()
    } finally {
      shareModules([{ id: 'chat', enabled: true, closed: false }])
    }
  })
})

describe('HomeView stage blocks', () => {
  it('reads the playlists once, also when 背景音樂 is turned on later', async () => {
    onTestFinished(() => shareModules([{ id: 'chat', enabled: true, closed: false }]))
    const reads = () => vi.mocked(client.GET).mock.calls.filter((call) => (call as unknown[])[0] === '/api/admin/music').length
    await home()
    expect(reads()).toBe(0)
    shareModules([{ id: 'bgm', enabled: true, closed: false }])
    await flushPromises()
    expect(reads()).toBe(1)
  })

  it('come from the home of each stage, and 待處理 only with items', async () => {
    await home()
    const headings = () => [...document.querySelectorAll('#tiles h2')].map((h) => h.textContent)
    // No stream yet: 開播前, whose home leads with the checklist.
    expect(headings()).toContain(t('home.blocks.checklist'))
    expect(document.querySelector('#tiles li.size-w h2')?.textContent).toBe(t('home.blocks.checklist'))
    expect(document.querySelector('[data-drawer-tile="queue"]')).toBeNull()
    // 直播中 has its own home: the queue as a small tile, no checklist; 待處理 has no items yet.
    await pickStage('live')
    expect(headings()).not.toContain(t('home.blocks.checklist'))
    expect(headings()).not.toContain(t('home.blocks.pending'))
    expect(document.querySelector('[data-drawer-tile="queue"]')?.getAttribute('aria-expanded')).toBe('false')
    await pickStage('after')
    // 本場摘要 is a small tile that opens into its block.
    expect(headings()).not.toContain(t('home.blocks.summary'))
    document.querySelector<HTMLButtonElement>('[data-expand="summary"]')!.click()
    await flushPromises()
    expect(headings()).toContain(t('home.blocks.summary'))
  })
})

describe('HomeView stage homes', () => {
  it('edits the stage picked in edit mode and saves only that one', async () => {
    // Each stage answers its own order: 開播前 arranged, 直播中 never (its defaults), 下播後 emptied.
    const orders: Record<string, string[] | null> = { before: ['chat'], live: null, after: [] }
    vi.mocked(client.GET).mockImplementation(((path: string, init?: { params?: { query?: { stage?: string } } }) =>
      ok(path === '/api/admin/home-tiles' ? orders[init!.params!.query!.stage!] : responses[path])) as never)
    await home()
    const tileIds = () => [...document.querySelectorAll('#tiles [data-drawer-tile], #tiles [data-tile]')].map(
      (el) => el.getAttribute('data-drawer-tile') ?? el.getAttribute('data-tile'),
    )
    expect(tileIds()).toEqual(['chat'])
    pencil()!.click()
    await flushPromises()
    await pickStage('live')
    document.querySelector<HTMLButtonElement>('[data-tile="chat"] [data-action="remove"]')!.click()
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    expect(put).toHaveBeenCalledWith('/api/admin/home-tiles', {
      params: { query: { stage: 'live' } },
      body: ['pending', 'alerts', 'songs', 'scene', 'mixer', 'bgm', 'counter', 'sound', 'screen-tools', 'queue', 'redemption', 'checkin', 'shoutouts', 'avatar', 'polls'],
    })
    // The other stages keep their own orders: 開播前 still has its chat tile, 下播後 stays empty.
    await pickStage('before')
    expect(tileIds()).toEqual(['chat'])
    await pickStage('after')
    expect(tileIds()).toEqual([])
  })
})

describe('HomeView blocks that open in place', () => {
  it('opens a small tile into its block and back, with focus kept on the same place, and saves nothing', async () => {
    // 本場直播 and 事件流 are not on the live home by default; this home was arranged with them.
    vi.mocked(client.GET).mockImplementation(((path: string, init?: { params?: { query?: { stage?: string } } }) =>
      ok(path === '/api/admin/home-tiles' ? (init!.params!.query!.stage === 'live' ? ['feed', 'stats', 'queue'] : null) : responses[path])) as never)
    await home()
    await pickStage('live')
    const toggle = () => document.querySelector<HTMLButtonElement>('#tiles [data-expand="feed"]')!
    toggle().click()
    await flushPromises()
    expect(document.getElementById('block-feed')?.closest('li')?.classList).toContain('size-l')
    expect(toggle().getAttribute('aria-expanded')).toBe('true')
    expect(document.activeElement).toBe(toggle())
    // The feed loads with the live messages, which this test does not send.
    expect(document.getElementById('block-feed')?.textContent).toContain(t('app.loading'))
    toggle().click()
    await flushPromises()
    expect(document.getElementById('block-feed')).toBeNull()
    expect(toggle().getAttribute('aria-expanded')).toBe('false')
    expect(document.activeElement).toBe(toggle())

    document.querySelector<HTMLButtonElement>('#tiles [data-expand="stats"]')!.click()
    await flushPromises()
    expect(document.getElementById('block-stats')?.closest('li')?.classList).toContain('size-w')
    expect(put).not.toHaveBeenCalled()
  })

  it('links a song request to its review while it waits, and replays an alert that did not play', async () => {
    const sockets: { onmessage?: (e: { data: string }) => void }[] = []
    vi.stubGlobal('WebSocket', class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        sockets.push(this)
      }
      close() {}
    })
    const redemption = (id: string) => ({ id, at: '2026-11-21T10:00:00Z', viewer: '小魚', simulated: false, event: { kind: 'redemption', reward: '點歌' }, result: null })
    const alert = (outcome: string) => ({
      id: 'a1', at: '2026-11-21T10:01:00Z', viewer: '阿凱', simulated: false, event: { kind: 'alert', alert: 'follow' },
      result: { triggered: 'alert', sound: null, media: null, outcome, reason: null },
    })
    const features = (alerts: boolean) => [{ id: 'songs', enabled: true, closed: false }, { id: 'alerts', enabled: alerts, closed: false }]
    onTestFinished(() => shareModules([{ id: 'chat', enabled: true, closed: false }]))
    const data: Record<string, unknown> = {
      ...responses,
      '/api/admin/home-tiles': ['feed'],
      '/api/admin/checkin/today': { count: 0, full_today: 0, recent: [] },
      '/api/admin/modules': features(true),
      '/api/admin/song-requests': { singing: null, queued: [], sung: [], unsettled: [], reviews: [{ id: 'v1', redemption_id: 'r2' }] },
      '/api/admin/feed': [alert('off_air'), redemption('r1'), redemption('r2')],
    }
    vi.mocked(client.GET).mockImplementation(((path: string) => ok(data[path])) as never)
    const post = vi.fn(() => {
      data['/api/admin/feed'] = [alert('queued'), redemption('r1'), redemption('r2')]
      return ok(undefined)
    })
    vi.spyOn(client, 'POST').mockImplementation(post as never)
    // The feed is read a second after a live message.
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    onTestFinished(() => void vi.useRealTimers())
    await home()
    await pickStage('live')
    const topics = ['chat.message', 'obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'leaderboard.update', 'clip.state', 'songs.queue']
    const snapshot = { id: 's', type: 'snapshot', version: 1, occurredAt: '', source: 'twitch', seq: 1, payload: Object.fromEntries(topics.map((k) => [k, []])) }
    sockets.forEach((s) => s.onmessage?.({ data: JSON.stringify(snapshot) }))
    vi.advanceTimersByTime(1000)
    await flushPromises()
    document.querySelector<HTMLButtonElement>('#tiles [data-expand="feed"]')!.click()
    await flushPromises()
    const rows = () => [...document.querySelectorAll('#block-feed .feed-list > li')]
    expect(rows().map((row) => !!row.querySelector('a[href="/songs"]'))).toEqual([false, false, true])
    expect(rows().map((row) => !!row.querySelector('button'))).toEqual([true, false, false])
    // With 特效 off a replay would not be shown either.
    shareModules(features(false))
    await flushPromises()
    expect(rows()[0]!.querySelector('button')).toBeNull()
    shareModules(features(true))
    await flushPromises()

    const replay = rows()[0]!.querySelector('button')!
    expect(replay.getAttribute('aria-label')).toBe('重播：阿凱 追隨了！')
    replay.focus()
    replay.click()
    replay.click()
    await flushPromises()
    expect(post).toHaveBeenCalledTimes(1)
    expect(post).toHaveBeenCalledWith('/api/admin/alerts/recent/{id}/replay', { params: { path: { id: 'a1' } } })
    // Queued again: its button is gone, and the focus stays in the block.
    expect(rows()[0]!.querySelector('button')).toBeNull()
    expect(document.activeElement).toBe(document.querySelector('#block-feed .block-head button'))
  })

  it('opens the presentation queue in a drawer like other tiles, not in place', async () => {
    await home()
    await pickStage('live')
    expect(document.querySelector('#tiles [data-expand="queue"]')).toBeNull()
    document.querySelector<HTMLButtonElement>('#tiles [data-drawer-tile="queue"]')!.click()
    await flushPromises()
    expect(drawer.current.value).toBe('queue')
    expect(document.getElementById('block-queue')).toBeNull()
    expect([...document.querySelectorAll('.drawer-content .queue h3')].map((h) => h.textContent)).toEqual(['特效', '打卡', '音效'])
  })
})

describe('HomeView numbers after the stream', () => {
  afterEach(() => setAfterNumbers({ mode: 'show', revealed: [] }))

  it("masks today's new viewers in the viewers tile's line with its number", async () => {
    const data: Record<string, unknown> = {
      ...responses,
      '/api/admin/home-tiles': ['viewers'],
      '/api/admin/modules': [{ id: 'viewers', enabled: true, closed: false }],
      '/api/admin/viewers': { items: [], matching: 12, total: 340 },
    }
    vi.mocked(client.GET).mockImplementation(((path: string) => ok(data[path])) as never)
    vi.spyOn(client, 'POST').mockImplementation((() => ok(undefined)) as never)
    await home()
    setAfterNumbers({ mode: 'mask', revealed: [] })
    await pickStage('after')
    const text = () => document.querySelector('[data-drawer-tile="viewers"]')!.textContent
    expect(text()).toContain(t('viewers.newCount', { n: '––' }))
    setAfterNumbers({ mode: 'mask', revealed: ['viewers'] })
    await flushPromises()
    expect(text()).toContain(t('viewers.newCount', { n: '12' }))
  })

  it('masks a tile number with a button that shows only that one, and folds the tiles away for 整頁不顯示', async () => {
    const data: Record<string, unknown> = {
      ...responses,
      '/api/admin/home-tiles': ['sound'],
      '/api/admin/modules': [{ id: 'sound', enabled: true, closed: false }],
      '/api/admin/sounds': { sounds: [{ id: 'a', label: '叮咚' }], slots: {}, volume: 100 },
    }
    vi.mocked(client.GET).mockImplementation(((path: string) => ok(data[path])) as never)
    vi.spyOn(client, 'POST').mockImplementation((() => ok(undefined)) as never)
    await home()
    setAfterNumbers({ mode: 'mask', revealed: [] })
    await pickStage('after')
    const tile = () => document.querySelector('[data-drawer-tile="sound"]')!
    expect(tile().querySelector('.num')!.textContent).toContain('––')
    const arranged = async () => {
      pencil()!.click()
      await flushPromises()
      const num = document.querySelector('[data-tile="sound"] .num')!.textContent
      done()!.click()
      await flushPromises()
      return num
    }
    expect(await arranged()).toContain('––')
    // The 「––」 is a button of its own beside the tile button, never inside it.
    const show = tile().parentElement!.querySelector<HTMLButtonElement>(`[aria-label^="${t('home.numbers.reveal')}："]`)!
    expect(show.textContent).toBe('––')
    expect(show.parentElement!.closest('button')).toBeNull()
    show.focus()
    show.click()
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/after-numbers', { body: { mode: 'mask', revealed: ['sound'] } })
    expect(tile().querySelector('.num')!.textContent).toContain('1')
    expect(drawer.current.value).toBeNull()
    // The same button masks it again, so the focus stays on it.
    expect(show.getAttribute('aria-label')).toContain(t('home.numbers.mask'))
    expect(document.activeElement).toBe(show)
    show.click()
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/after-numbers', { body: { mode: 'mask', revealed: [] } })
    expect(show.textContent).toBe('––')
    expect(show.getAttribute('aria-label')).not.toContain('1')
    show.click()
    await flushPromises()
    expect(await arranged()).toContain('1')

    setAfterNumbers({ mode: 'hide' })
    await flushPromises()
    expect(document.querySelector('[data-drawer-tile="sound"]')).toBeNull()
    expect(await arranged()).toContain('––')
    ;[...document.querySelectorAll<HTMLButtonElement>('#tiles button')].find((b) => b.textContent?.trim() === t('home.numbers.peek'))!.click()
    await flushPromises()
    expect(document.querySelector('[data-drawer-tile="sound"]')).not.toBeNull()
    // Only for this visit: back on another stage and again, the tiles are folded.
    await pickStage('live')
    await pickStage('after')
    expect(document.querySelector('[data-drawer-tile="sound"]')).toBeNull()
  })
})

describe('HomeView masked numbers and word values', () => {
  afterEach(() => setAfterNumbers({ mode: 'show', revealed: [] }))

  it('leaves a state like 開著 on the mic tile, and its button, alone', async () => {
    let socket!: { onmessage?: (e: { data: string }) => void }
    vi.stubGlobal('WebSocket', class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    })
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(
        path === '/api/admin/modules'
          ? [{ id: 'mixer', enabled: true, closed: false }]
          : path === '/api/admin/mixer/mic'
            ? { input: 'Mic' }
            : path === '/api/admin/home-tiles'
              ? ['mixer']
              : path === '/api/admin/checkin/today'
                ? { count: 0, recent: [] }
                : responses[path],
      )) as never)
    setAfterNumbers({ mode: 'mask', revealed: [] })
    await home()
    const topics = ['obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'leaderboard.update', 'chat.message', 'clip.state', 'songs.queue']
    socket.onmessage!({ data: JSON.stringify({ seq: 1, type: 'snapshot', payload: Object.fromEntries(topics.map((k) => [k, []])) }) })
    socket.onmessage!({ data: JSON.stringify({ seq: 2, type: 'obs.state', payload: { scene: 'Game', scenes: [{ name: 'Game', items: [] }], inputs: [{ name: 'Mic', muted: false, global: true }], streaming: false, recording: false } }) })
    await pickStage('after')
    await flushPromises()
    const tile = document.querySelector('[data-drawer-tile="mixer"]')!.closest('.tile-wrap')!
    expect(tile.textContent).toContain(t('mixer.tile.on'))
    expect(tile.textContent).toContain(t('mixer.tile.mute'))
  })
})

describe('HomeView stats tile after the stream', () => {
  afterEach(() => setAfterNumbers({ mode: 'show', revealed: [] }))

  it('shows on the small 本場摘要 how long the stream ran and its peak, which is masked with the other numbers', async () => {
    const data: Record<string, unknown> = {
      ...responses,
      '/api/admin/home-tiles': ['summary'],
      '/api/admin/stream/summary': {
        startedAt: '2026-11-21T10:00:00.000Z', endedAt: '2026-11-21T12:41:05.000Z', endedSinceLaunch: true, peakViewers: 58,
        follows: 3, subs: 47, bits: 150, raids: 1, redemptions: 42, chatMessages: 10, firstChats: 2, alerts: 6,
      },
    }
    vi.mocked(client.GET).mockImplementation(((path: string) => ok(data[path])) as never)
    await home()
    await pickStage('after')
    const tile = () => document.querySelector('[data-expand="summary"]')!.closest('.tile-wrap')!.textContent!
    expect(tile()).toContain('2:41:05')
    expect(tile()).toContain(t('stage.peak', { n: 58 }))
    setAfterNumbers({ mode: 'mask', revealed: [] })
    await flushPromises()
    // How long it ran is no number to mask.
    expect(tile()).toContain('2:41:05')
    expect(tile()).toContain(t('stage.peak', { n: '––' }))
  })

  it('masks its counts, folded and opened, when the numbers are masked', async () => {
    const data: Record<string, unknown> = {
      ...responses,
      '/api/admin/home-tiles': ['stats'],
      '/api/admin/stream/summary': {
        startedAt: '2026-11-21T10:00:00.000Z', endedAt: '2026-11-21T12:00:00.000Z', endedSinceLaunch: true, peakViewers: 42,
        follows: 3, subs: 47, bits: 150, raids: 1, redemptions: 58, chatMessages: 10, firstChats: 2, alerts: 6,
      },
    }
    vi.mocked(client.GET).mockImplementation(((path: string) => ok(data[path])) as never)
    setAfterNumbers({ mode: 'mask', revealed: [] })
    await home()
    // At once, not after the few seconds a tile's line usually waits.
    await pickStage('after')
    const tile = () => document.querySelector('[data-expand="stats"]')!
    expect(tile().textContent).not.toMatch(/58|47/)
    ;(tile() as HTMLButtonElement).click()
    await flushPromises()
    const block = document.getElementById('block-stats')!
    expect(block.textContent).not.toMatch(/58|47|42/)
    expect(block.querySelectorAll('button.masked').length).toBeGreaterThan(0)

    // Arranging the tiles that 整頁不顯示 folds away shows no count either.
    setAfterNumbers({ mode: 'hide', revealed: [] })
    pencil()!.click()
    await flushPromises()
    expect(document.querySelector('[data-tile="stats"]')!.textContent).not.toMatch(/58|47/)
  })

  it("masks the session's alert and chat counts with the other numbers, and shows them otherwise", async () => {
    const sockets: { onmessage?: (e: { data: string }) => void }[] = []
    vi.stubGlobal('WebSocket', class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        sockets.push(this)
      }
      close() {}
    })
    const data: Record<string, unknown> = {
      ...responses,
      '/api/admin/home-tiles': ['summary', 'alerts', 'chat'],
      '/api/admin/checkin/today': { count: 0, recent: [] },
      '/api/admin/modules': ['alerts', 'chat'].map((id) => ({ id, enabled: true, closed: false })),
      '/api/admin/stream/summary': {
        startedAt: '2026-11-21T10:00:00.000Z', endedAt: '2026-11-21T12:00:00.000Z', endedSinceLaunch: true, peakViewers: 42,
        follows: 3, subs: 2, bits: 0, raids: 1, redemptions: 0, chatMessages: 128, firstChats: 2, alerts: 6,
      },
    }
    vi.mocked(client.GET).mockImplementation(((path: string) => ok(data[path])) as never)
    setAfterNumbers({ mode: 'mask', revealed: [] })
    await home()
    // A tile's line waits a few seconds between changes.
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
    const topics = ['chat.message', 'obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'leaderboard.update', 'clip.state', 'songs.queue']
    const snapshot = { id: 's', type: 'snapshot', version: 1, occurredAt: '', source: 'twitch', seq: 1, payload: Object.fromEntries(topics.map((k) => [k, []])) }
    sockets.forEach((s) => s.onmessage?.({ data: JSON.stringify(snapshot) }))
    await flushPromises()
    vi.advanceTimersByTime(3000)
    await flushPromises()
    // Each stage switch changes the lines, which wait again.
    const pick = async (stage: 'before' | 'after') => {
      await pickStage(stage)
      await flushPromises()
      vi.advanceTimersByTime(3000)
      await flushPromises()
    }
    await pick('after')
    document.querySelector<HTMLButtonElement>('[data-expand="summary"]')!.click()
    await flushPromises()
    const tile = (id: string) => document.querySelector(`[data-drawer-tile="${id}"]`)!.closest('.tile-wrap')!.textContent!
    expect(tile('alerts')).toContain('––')
    expect(tile('alerts')).not.toContain(t('home.units.alerts'))
    expect(tile('chat')).toContain('––')
    expect(tile('chat')).not.toContain('128')
    // 本場摘要 has the same count of messages: shown or masked in one place, it is in the other too.
    const inSummary = () => [...document.querySelectorAll<HTMLButtonElement>('.stats button')].find((b) => b.getAttribute('aria-label')?.includes(t('stage.stats.chatMessages')))!
    const onTile = () => document.querySelector('[data-drawer-tile="chat"]')!.parentElement!.querySelector<HTMLButtonElement>('.number-layer button')!
    for (const [press, shown] of [[inSummary, true], [inSummary, false], [onTile, true]] as const) {
      press().click()
      await flushPromises()
      expect(inSummary().textContent!.includes('128')).toBe(shown)
      expect(tile('chat').includes('128')).toBe(shown)
    }
    setAfterNumbers({ mode: 'show' })
    await flushPromises()
    vi.advanceTimersByTime(3000)
    await flushPromises()
    expect(tile('alerts')).toContain(`6${t('home.units.alerts')}`)
    expect(tile('chat')).toContain(`128${t('home.units.chat')}`)
    // 開播前 (after a restart, the last stream ended): no counts of the stream before.
    await pick('before')
    expect(tile('alerts')).not.toContain(t('home.units.alerts'))
    expect(tile('chat')).not.toContain(t('home.units.chat'))
    vi.useRealTimers()
  })
})

describe('HomeView tiles that act in place', () => {
  it('count, play and show the break card from the tile without opening its drawer, and report a failure', async () => {
    let socket: { onmessage?: (e: { data: string }) => void } = {}
    vi.stubGlobal(
      'WebSocket',
      class {
        onmessage?: (e: { data: string }) => void
        constructor() {
          // eslint-disable-next-line @typescript-eslint/no-this-alias
          socket = this
        }
        close() {}
      },
    )
    const data: Record<string, unknown> = {
      ...responses,
      '/api/admin/home-tiles': ['counter', 'sound', 'screen-tools'],
      '/api/admin/checkin/today': { count: 0, recent: [] },
      '/api/admin/modules': ['counter', 'sound', 'screen-tools'].map((id) => ({ id, enabled: true, closed: false })),
      '/api/admin/sounds': { sounds: ['叮咚', '歡呼', '喝水', '拍手'].map((label, i) => ({ id: `s${i}`, label })), slots: {}, volume: 100 },
    }
    vi.mocked(client.GET).mockImplementation(((path: string) => ok(data[path])) as never)
    const post = vi.fn(() => ok(undefined))
    vi.spyOn(client, 'POST').mockImplementation(post as never)
    await home()
    await pickStage('live')
    const event = (type: string, payload: unknown) => [{ id: type, type, version: 1, seq: 1, occurredAt: '', source: 'system', payload }]
    socket.onmessage!({
      data: JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: {
          ...Object.fromEntries(
            ['chat.message', 'chat.removed', 'obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.marathon', 'screen.warnings', 'screen.appearance', 'leaderboard.update', 'clip.state', 'songs.queue'].map((k) => [k, []]),
          ),
          'counter.values': event('counter.values', { counters: [{ id: 'c1', name: '死亡次數', value: 12 }] }),
          'screen.break': event('screen.break', { shown: false, mode: 'minutes', minutes: 10, untilTime: '21:00', text: '', endText: '' }),
        },
      }),
    })
    await flushPromises()
    const actions = (tile: string) => document.querySelector(`[data-drawer-tile="${tile}"]`)!.parentElement!.querySelector('.tile-actions')!
    const button = (tile: string, label: string) =>
      [...actions(tile).querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim() === label)!

    // A counter's number is on stream: only its drawer, which names every counter, changes one.
    expect(actions('counter')).toBeNull()
    // The first three sounds only.
    expect([...actions('sound').querySelectorAll('button')].map((b) => b.textContent?.trim())).toEqual(['叮咚', '歡呼', '喝水'])
    button('sound', '歡呼').click()
    expect(post).toHaveBeenLastCalledWith('/api/admin/sounds/{id}/play', { params: { path: { id: 's1' } } })
    actions('screen-tools').querySelector<HTMLInputElement>('input')!.click()
    await flushPromises()
    expect(post).toHaveBeenLastCalledWith('/api/admin/screen-tools/break/show', { body: { minutes: 10 } })
    expect(drawer.current.value).toBeNull()

    post.mockImplementationOnce(() => Promise.reject(new Error('down')))
    button('sound', '叮咚').click()
    await flushPromises()
    expect(toastAdd).toHaveBeenCalledTimes(1)

    // A refused switch shows again what the card does.
    const card = { shown: true, mode: 'minutes', minutes: 10, untilTime: '21:00', text: '', endText: '' }
    socket.onmessage!({ data: JSON.stringify({ ...event('screen.break', card)[0], seq: 2 }) })
    await flushPromises()
    const cover = () => actions('screen-tools').querySelector<HTMLInputElement>('input')!
    expect(cover().checked).toBe(true)
    post.mockImplementationOnce(() => Promise.reject(new Error('down')))
    cover().click()
    await flushPromises()
    expect(post).toHaveBeenLastCalledWith('/api/admin/screen-tools/break/hide')
    expect(cover().checked).toBe(true)
    expect(toastAdd).toHaveBeenCalledTimes(2)
  })
})

describe('HomeView tiles', () => {
  it('show a big count with its unit and the latest on the line', async () => {
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(
        {
          ...responses,
          '/api/admin/modules': ['sound'].map((id) => ({ id, enabled: true, closed: false })),
          '/api/admin/sounds': { sounds: [{ id: 'a', label: '叮咚' }, { id: 'b', label: '歡呼' }], slots: {}, volume: 100 },
        }[path],
      )) as never)
    await home()
    const text = (id: string) => document.querySelector(`[data-drawer-tile="${id}"]`)?.textContent?.replace(/\s+/g, '')
    expect(text('sound')).toContain(`2${t('home.units.sound')}叮咚、歡呼`.replace(/\s+/g, ''))
  })

  it('name a tile that is no module after its page', async () => {
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok({ ...responses, '/api/admin/home-tiles': ['rehearsal'] }[path])) as never)
    await home()
    expect(document.querySelector('[data-drawer-tile="rehearsal"]')?.textContent).toContain(t('pages.rehearsal.name'))
  })
})

describe('HomeView credits', () => {
  const names = (...list: string[]) => list.map((name) => ({ name, value: null }))
  const credits = {
    startedAt: '2026-11-30T12:00:00Z',
    endedAt: null,
    total: 4,
    raids: names('揪團王'),
    subs: names('小明', '小華'),
    bits: [],
    follows: names('新朋友'),
    redemptions: [],
    songs: [],
    chatters: names('小明'),
  }
  const withCredits = (list: unknown) =>
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok({ ...responses, '/api/admin/home-tiles': ['credits'], '/api/admin/credits': list }[path])) as never)
  const tile = () => document.querySelector<HTMLButtonElement>('[data-drawer-tile="credits"]')!
  const button = (label: string) =>
    [...document.querySelectorAll<HTMLButtonElement>('.drawer-content button')].find((b) => b.textContent?.trim() === label)!

  it('shows how many to thank on the tile, the counts by kind in the drawer, and plays either list', async () => {
    withCredits(credits)
    const post = vi.fn(() => ok(undefined))
    vi.spyOn(client, 'POST').mockImplementation(post as never)
    await home()
    expect(tile().textContent?.replace(/\s+/g, '')).toContain(`${t('pages.credits.name')}4${t('home.units.credits')}${t('credits.thisStream')}`)

    tile().click()
    await flushPromises()
    expect(drawer.current.value).toBe('credits')
    const kinds = [...document.querySelectorAll('.drawer-content dl > div')].map((d) => [d.querySelector('dt')!.textContent, d.querySelector('dd')!.textContent])
    expect(kinds).toEqual(
      [['raids', 1], ['subs', 2], ['bits', 0], ['follows', 1], ['redemptions', 0], ['songs', 0], ['chatters', 1]].map(([k, n]) => [t(`credits.kinds.${k}`), String(n)]),
    )
    expect(document.querySelector('.drawer-content a[href="/credits"]')).not.toBeNull()

    button(t('credits.playEnd')).click()
    await flushPromises()
    expect(post).toHaveBeenLastCalledWith('/api/admin/credits/play', { body: { mode: 'end' } })
    button(t('credits.playThanks')).click()
    await flushPromises()
    expect(post).toHaveBeenLastCalledWith('/api/admin/credits/play', { body: { mode: 'rolling' } })
  })

  it("counts the same stream's shoutouts in the drawer while that feature is on", async () => {
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok({ ...responses, '/api/admin/home-tiles': ['credits'], '/api/admin/credits': credits, '/api/admin/modules': [{ id: 'clips', enabled: true, closed: false }], '/api/admin/shoutouts': [{ id: 's1' }, { id: 's2' }] }[path])) as never)
    await home()
    tile().click()
    await flushPromises()
    const last = [...document.querySelectorAll('.drawer-content dl > div')].at(-1)!
    expect(last.textContent).toBe(`${t('credits.shoutouts')}2`)
  })

  it('says so before the first stream, with nothing to play', async () => {
    withCredits(null)
    await home()
    expect(tile().textContent).toContain(t('credits.noStream'))
    tile().click()
    await flushPromises()
    expect(document.querySelector('.drawer-content')?.textContent).toContain(t('credits.noStream'))
    expect(button(t('credits.playEnd')).disabled).toBe(true)
    expect(button(t('credits.playThanks')).disabled).toBe(true)
  })

  it('tells the last stream from this one', async () => {
    withCredits({ ...credits, endedAt: '2026-11-30T14:00:00Z' })
    await home()
    expect(tile().textContent).toContain(t('credits.lastStream'))
    tile().click()
    await flushPromises()
    expect(document.querySelector('.drawer-content')?.textContent).toContain(t('credits.totalLast', { n: 4 }))
  })
})

describe('HomeView skip link', () => {
  const skip = () => document.querySelector<HTMLAnchorElement>('a.skip-link')!

  it('focuses the first tile', async () => {
    await home()
    skip().click()
    expect(document.activeElement).toBe(document.querySelector('[data-drawer-tile="chat"]'))
  })

  it('leaves the open drawer alone when a grey tile is clicked', async () => {
    // Every tile page is built at present, so a grey one is added for this test.
    const grey: Tile = { id: 'grey-example', icon: 'pi pi-flag', unbuilt: { label: 'pages.goals.name' } }
    TILES.push(grey)
    onTestFinished(() => void TILES.splice(TILES.indexOf(grey), 1))
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(path === '/api/admin/home-tiles' ? ['chat', grey.id] : responses[path])) as never)
    await home()
    await drawer.open('chat')
    ;(document.querySelector('.tile.off') as HTMLElement).click()
    await flushPromises()
    expect(drawer.current.value).toBe('chat')
  })

  it('focuses "Arrange tiles" on an emptied home', async () => {
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(path === '/api/admin/home-tiles' ? [] : responses[path])) as never)
    await home()
    skip().click()
    expect(document.activeElement).toBe(document.querySelector('[data-drawer-arrange]'))
  })

  it('focuses the tiles section while there is no tile yet: loading, then load failed', async () => {
    let fail!: () => void
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      path === '/api/admin/modules'
        ? new Promise((resolve) => {
            fail = () => resolve({ error: { code: 'x' }, response: new Response(null, { status: 500 }) })
          })
        : ok(responses[path])) as never)
    await home()
    skip().click()
    expect(document.activeElement).toBe(document.getElementById('tiles'))

    ;(document.activeElement as HTMLElement).blur()
    fail()
    await flushPromises()
    expect(document.getElementById('tiles')!.textContent).toContain(t('home.loadFailed'))
    skip().click()
    expect(document.activeElement).toBe(document.getElementById('tiles'))
  })
})

describe('HomeView update notice', () => {
  it('moves focus to the first tile once dismissed, since its button is gone', async () => {
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(path === '/api/admin/update' ? { current: '0.1.0', available: '0.2.0', check: true } : responses[path])) as never)
    await home()
    const dismiss = [...document.querySelectorAll<HTMLButtonElement>('.update button')].find(
      (b) => b.textContent === i18n.global.t('update.dismiss'),
    )!
    dismiss.focus()
    dismiss.click()
    await flushPromises()
    expect(document.querySelector('.update')).toBeNull()
    expect(document.activeElement).toBe(document.querySelector('[data-drawer-tile="chat"]'))
  })
})

describe('HomeView arrange mode', () => {
  it('enters only after the open drawer submitted and closed, and moves focus between ✎ and Done', async () => {
    await home()
    await drawer.open('chat')
    const removeFailing = onDrawerSubmit(async () => false)
    pencil()!.click()
    await flushPromises()
    expect(done()).toBeUndefined()
    expect(drawer.current.value).toBe('chat')

    removeFailing()
    pencil()!.click()
    await flushPromises()
    expect(drawer.current.value).toBeNull()
    expect(document.activeElement).toBe(done())
    expect(document.querySelector('[data-tile="chat"]')).not.toBeNull()

    ;(done() as HTMLButtonElement).click()
    await flushPromises()
    expect(document.activeElement).toBe(pencil())
    expect(document.querySelector('[data-drawer-tile="chat"]')).not.toBeNull()
  })

  it('Esc closes a drawer first, is left to an open dialog, then leaves arrange mode', async () => {
    await home()
    pencil()!.click()
    await flushPromises()
    await drawer.open('connections')
    await flushPromises()
    await esc()
    expect(drawer.current.value).toBeNull()
    expect(done()).toBeDefined()

    const dialog = document.body.appendChild(document.createElement('dialog'))
    dialog.setAttribute('open', '')
    await esc()
    expect(done()).toBeDefined()
    dialog.remove()

    await esc()
    expect(done()).toBeUndefined()
    expect(document.activeElement).toBe(pencil())
  })

  it('a save that fails after leaving arrange mode still restores the tiles and reports the error', async () => {
    let fail!: () => void
    put.mockImplementation(
      () =>
        new Promise((resolve) => {
          fail = () =>
            resolve({ error: { code: 'settings.save_failed' }, response: new Response(null, { status: 500 }) })
        }),
    )
    await home()
    pencil()!.click()
    await flushPromises()
    document.querySelector<HTMLButtonElement>('[data-tile="chat"] [data-action="remove"]')!.click()
    await flushPromises()
    // The tiles other than chat stay in the order, hidden while their modules are off.
    // 開播前's home, without the chat tile; the other stages are not sent.
    expect(put).toHaveBeenCalledWith('/api/admin/home-tiles', {
      params: { query: { stage: 'before' } },
      body: ['checklist', 'scene', 'mixer', 'songs', 'rewards', 'commands', 'screen-tools', 'bgm', 'sound', 'alerts'],
    })
    ;(done() as HTMLButtonElement).click()
    await flushPromises()
    expect(document.querySelector('[data-drawer-tile="chat"]')).toBeNull()

    fail()
    await flushPromises()
    expect(document.querySelector('[data-drawer-tile="chat"]')).not.toBeNull()
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: t('errors.settings.save_failed') }))
  })
})

describe('HomeView and a profile switch', () => {
  const switched = () => ok({ previous: '預設', held: [], unlinked: [], profiles: [] })

  it('reads the playlists and scene rules of the new profile', async () => {
    onTestFinished(() => shareModules([{ id: 'chat', enabled: true, closed: false }]))
    vi.spyOn(client, 'POST').mockImplementation((() => switched()) as never)
    const reads = () => vi.mocked(client.GET).mock.calls.filter((call) => (call as unknown[])[0] === '/api/admin/music').length
    await home()
    shareModules([{ id: 'bgm', enabled: true, closed: false }])
    await flushPromises()
    expect(reads()).toBe(1)
    await switchProfile('唱歌台')
    await flushPromises()
    expect(reads()).toBe(2)
  })

  const removeChat = async () => {
    pencil()!.click()
    await flushPromises()
    document.querySelector<HTMLButtonElement>('[data-tile="chat"] [data-action="remove"]')!.click()
    await flushPromises()
  }

  it('sends the switch only after the tile order being saved is answered', async () => {
    let release!: () => void
    put.mockImplementation(() => new Promise((done) => (release = () => done(ok(undefined)))))
    const post = vi.spyOn(client, 'POST').mockImplementation((() => switched()) as never)
    await home()
    await removeChat()
    const switching = switchProfile('唱歌台')
    await flushPromises()
    expect(post).not.toHaveBeenCalled()
    release()
    await switching
    expect(post).toHaveBeenCalled()
  })

  it('saves no tile order while the switch is under way', async () => {
    let release!: () => void
    vi.spyOn(client, 'POST').mockImplementation((() => new Promise((done) => (release = () => done(switched())))) as never)
    await home()
    const switching = switchProfile('唱歌台')
    await flushPromises()
    await removeChat()
    expect(put).not.toHaveBeenCalled()
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.profiles.switching') }))
    release()
    await switching
  })

  it('saves no tile order before the tiles of the new profile are read', async () => {
    let held = false
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      held && path === '/api/admin/home-tiles' ? new Promise(() => {}) : ok(responses[path])) as never)
    vi.spyOn(client, 'POST').mockImplementation((() => switched()) as never)
    await home()
    held = true
    await switchProfile('唱歌台')
    await removeChat()
    expect(put).not.toHaveBeenCalled()
  })

  it('drops the tiles of the profile left that answer after those of the new one', async () => {
    const late: (() => void)[] = []
    let order = ['chat']
    vi.mocked(client.GET).mockImplementation(((path: string) => {
      if (path !== '/api/admin/home-tiles') return ok(responses[path])
      const sent = [...order]
      // The first profile's three stages stay unanswered until the second's are shown.
      return order[0] === 'chat' ? new Promise((done) => late.push(() => done(ok(sent)))) : ok(sent)
    }) as never)
    vi.spyOn(client, 'POST').mockImplementation((() => switched()) as never)
    await home()
    order = ['songs']
    await switchProfile('唱歌台')
    await flushPromises()
    late.forEach((answer) => answer())
    await flushPromises()
    pencil()!.click()
    await flushPromises()
    expect([...document.querySelectorAll('#tiles [data-tile]')].map((el) => el.getAttribute('data-tile'))).toEqual(['songs'])
  })
})

it('left before its first load ended, home neither moves the focus nor forgets the way back', async () => {
  // One read of the tiles per stage.
  const answers: (() => void)[] = []
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    path === '/api/admin/home-tiles' ? new Promise((done) => answers.push(() => done({ data: null, response: new Response(null, { status: 200 }) }))) : ok(responses[path])) as never)
  document.body.insertAdjacentHTML('beforeend', '<button data-page-opener="/opener">opener</button><button id="elsewhere">elsewhere</button>')
  const opener = document.querySelector<HTMLElement>('[data-page-opener="/opener"]')!
  const elsewhere = document.getElementById('elsewhere')!
  onTestFinished(() => [opener, elsewhere].forEach((el) => el.remove()))
  rememberOpener({ path: '/opener' } as never, { path: '/', matched: [{}] } as never, opener)
  const wrapper = await home()
  elsewhere.focus()
  wrapper.unmount()
  answers.forEach((answer) => answer())
  await flushPromises()
  expect(document.activeElement).toBe(elsewhere)
  await focusReturnTarget()
  expect(document.activeElement).toBe(opener)
})
