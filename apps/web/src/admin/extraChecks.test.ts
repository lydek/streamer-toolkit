// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { type ComputedRef, defineComponent, h, ref, shallowRef } from 'vue'
import { i18n } from '../i18n'
import type { Schemas } from './api'
import { useExtraChecks } from './extraChecks'
import { shareModules } from './features'
import type { LiveState } from './liveState'
import type { Check } from './preStream'

const { client, toastAdd, live } = vi.hoisted(() => ({
  client: { GET: vi.fn(), PATCH: vi.fn() },
  toastAdd: vi.fn(),
  live: { state: undefined as undefined | { value: unknown }, heard: [] as ((msg: unknown) => void)[] },
}))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: (_: number, onMessage: (msg: unknown) => void) => {
    live.heard.push(onMessage)
    return live.state
  },
}))

const t = i18n.global.t
const on = ['scene', 'songs', 'rewards', 'singing-booth', 'screen-tools', 'stream-info']
const modulesOn = (ids = on) => shareModules(on.map((id) => ({ id, enabled: ids.includes(id), closed: false })))
const tell = (msg: unknown) => live.heard.forEach((hear) => hear(msg))
const songsQueue = (singing: unknown) => ({ type: 'songs.queue', payload: { singing, next: [] } })
const breakCard = (over: Partial<Schemas['BreakPayload']> = {}) => ({ mode: 'until', untilTime: '20:00', minutes: 5, shown: false, text: '', endText: '', ...over })

/** What each route answers; a missing one fails. */
let data: Record<string, unknown>
let checks: ComputedRef<Check[]>
const lines = () => checks.value.map((c) => [c.id, c.ok, c.text])
const find = (id: Check['id']) => checks.value.find((c) => c.id === id)

async function open(onOpened?: () => void, lastTitle?: () => string | null) {
  mount(defineComponent({ setup: () => ((checks = useExtraChecks(onOpened, lastTitle)), () => h('div')) }), { global: { plugins: [i18n] } })
  await flushPromises()
}

const reward = (over: Partial<Schemas['ChannelReward']> = {}) => ({ id: 'r1', title: '點歌', manageable: true, is_enabled: true, is_paused: true, ...over })
beforeEach(() => {
  modulesOn()
  toastAdd.mockReset()
  live.heard = []
  live.state = shallowRef({ status: 'open', lastSeq: 1, breakCard: breakCard() } as LiveState)
  data = {
    modes: { modes: [{ id: 'a', name: '唱歌', scene: 'Live' }, { id: 'b', name: '休息', scene: 'Break' }], active: 'a' },
    'song-list': { songs: [{}, {}, {}], categories: [] },
    'song-rules': { rules: { reward_id: 'r1' }, replies: {} },
    rewards: [reward({ id: 'r0' }), reward()],
    'singing-booth': { connected: true, address: '', requests: [{ id: '1', state: 'ready' }, { id: '2', state: 'missing' }] },
  }
  client.GET.mockImplementation(async (path: string) => {
    const answer = data[path.replace('/api/admin/', '')]
    return answer === undefined ? { error: { code: 'internal' }, response: new Response(null, { status: 500 }) } : { data: answer, response: new Response(null, { status: 200 }) }
  })
  client.PATCH.mockReset()
})
enableAutoUnmount(afterEach)

it('warns while the title is still the last stream’s, and stops once it is changed', async () => {
  const last = ref<string | null>(null)
  data['stream-info'] = { title: '歌回', category: null, tags: [], language: 'zh' }
  const read = () => client.GET.mock.calls.filter(([path]) => path === '/api/admin/stream-info').length
  await open(undefined, () => last.value)
  // No last stream to compare with: Twitch is not asked.
  expect([find('title'), read()]).toEqual([undefined, 0])

  last.value = '歌回'
  await flushPromises()
  expect(find('title')).toMatchObject({ ok: false, warn: true, fix: '/stream-info', text: t('stage.checks.title', { title: '歌回' }) })

  // Changed on Twitch's own page, then back here.
  data['stream-info'] = { title: '雜談', category: null, tags: [], language: 'zh' }
  window.dispatchEvent(new Event('focus'))
  await flushPromises()
  expect(find('title')).toBeUndefined()

  // Put back by a mode; then Twitch does not answer.
  data['stream-info'] = { title: '歌回', category: null, tags: [], language: 'zh' }
  tell({ type: 'modes.changed' })
  await flushPromises()
  expect(find('title')).toBeDefined()
  delete data['stream-info']
  window.dispatchEvent(new Event('focus'))
  await flushPromises()
  expect(find('title')).toBeUndefined()
})

it('does not ask for the title while 直播資訊 is switched off', async () => {
  modulesOn(on.filter((id) => id !== 'stream-info'))
  data['stream-info'] = { title: '歌回', category: null, tags: [], language: 'zh' }
  await open(undefined, () => '歌回')
  expect(find('title')).toBeUndefined()
  expect(client.GET.mock.calls.filter(([path]) => path === '/api/admin/stream-info')).toEqual([])
})

it('lists the mode with its scene, the paused song reward, the songs with their accompaniments and the countdown', async () => {
  await open()
  expect(lines()).toEqual([
    ['mode', true, t('stage.checks.mode', { name: '唱歌', scene: 'Live' })],
    ['songReward', false, t('stage.checks.songReward', { title: '點歌' })],
    ['songList', false, t('stage.checks.songBooth', { n: 3, ready: 1, queued: 2 })],
    ['break', true, t('stage.checks.break', { until: '20:00' })],
  ])
  expect(find('songList')).toMatchObject({ warn: true, fix: '/singing-booth' })
})

it('leaves out what is off, not set or not needed', async () => {
  modulesOn([])
  await open()
  expect(checks.value).toEqual([])

  modulesOn()
  data.modes = { modes: [], active: null }
  data['song-rules'] = { rules: { reward_id: null }, replies: {} }
  live.state!.value = { status: 'open', lastSeq: 2, breakCard: breakCard({ mode: 'minutes' }) }
  data['singing-booth'] = { connected: false, address: '', requests: [] }
  await open()
  expect(lines()).toEqual([['songList', true, t('stage.checks.songList', { n: 3 })]])
})

it('does not count a reward that is open, off or not ours to change', async () => {
  for (const over of [{ is_paused: false }, { is_enabled: false }, { manageable: false }]) {
    data.rewards = [reward(over)]
    await open()
    expect(find('songReward'), JSON.stringify(over)).toBeUndefined()
  }
})

it('leaves out only the line that cannot be read', async () => {
  const all = ['mode', 'songReward', 'songList', 'break']
  for (const [route, id] of [['modes', 'mode'], ['rewards', 'songReward'], ['song-rules', 'songReward'], ['song-list', 'songList']]) {
    const { [route!]: gone, ...rest } = data
    data = rest
    await open()
    expect(checks.value.map((c) => c.id), route).toEqual(all.filter((x) => x !== id))
    data = { ...rest, [route!]: gone }
  }
  // A later read that fails leaves the mode out too: the one it knew may not be in use any more.
  await open()
  expect(find('mode')).toBeDefined()
  const { modes, ...rest } = data
  data = rest
  tell({ type: 'modes.changed' })
  await flushPromises()
  expect(find('mode')).toBeUndefined()
  data = { ...rest, modes }
  // Without the booth the songs still count.
  delete data['singing-booth']
  await open()
  expect(find('songList')).toMatchObject({ ok: true, text: t('stage.checks.songList', { n: 3 }) })
})

it('follows the mode, the song queue and the break card', async () => {
  await open()
  // The first of the booth's requests is the one being sung.
  tell(songsQueue({ title: 'A', artist: '' }))
  expect(find('songList')!.text).toBe(t('stage.checks.songBooth', { n: 3, ready: 0, queued: 1 }))
  data['singing-booth'] = { connected: true, address: '', requests: [{ id: '2', state: 'ready' }] }
  tell(songsQueue(null))
  tell({ type: 'songs.changed' })
  await flushPromises()
  expect(find('songList')).toMatchObject({ ok: true, text: t('stage.checks.songBooth', { n: 3, ready: 1, queued: 1 }) })

  data.modes = { ...(data.modes as object), active: 'b' }
  data.rewards = [reward({ is_paused: false })]
  tell({ type: 'modes.changed' })
  await flushPromises()
  expect(find('mode')!.text).toBe(t('stage.checks.mode', { name: '休息', scene: 'Break' }))
  expect(find('songReward')).toBeUndefined()

  live.state!.value = { status: 'open', lastSeq: 3, breakCard: breakCard({ untilTime: '21:30' }) }
  expect(find('break')!.text).toBe(t('stage.checks.break', { until: '21:30' }))
})

it('opens the reward: gone once Twitch did, still there with the reason when it would not', async () => {
  const onOpened = vi.fn()
  await open(onOpened)
  client.PATCH.mockResolvedValueOnce({ error: { code: 'twitch.unavailable' }, response: new Response(null, { status: 502 }) })
  await find('songReward')!.action!.run()
  expect(client.PATCH).toHaveBeenCalledWith('/api/admin/rewards/{id}', { params: { path: { id: 'r1' } }, body: { is_paused: false } })
  expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'error' }))
  expect(find('songReward')).toBeDefined()
  expect(onOpened).not.toHaveBeenCalled()

  client.PATCH.mockImplementationOnce(async () => {
    data.rewards = [reward({ is_paused: false })]
    return { data: undefined, response: new Response(null, { status: 204 }) }
  })
  await find('songReward')!.action!.run()
  expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'success', summary: t('stage.checks.opened', { title: '點歌' }) }))
  expect(onOpened).toHaveBeenCalledOnce()
  expect(find('songReward')).toBeUndefined()
})

it('reads the reward again when the window comes back', async () => {
  await open()
  data.rewards = [reward({ is_paused: false })]
  window.dispatchEvent(new Event('focus'))
  await flushPromises()
  expect(find('songReward')).toBeUndefined()
})
