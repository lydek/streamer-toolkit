// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { defineComponent, h, shallowRef } from 'vue'
import { shareModules } from './features'
import { useHomeLists } from './homeLists'
import type { LiveState } from './liveState'

const { client, live } = vi.hoisted(() => ({
  client: { GET: vi.fn() },
  live: { state: undefined as undefined | { value: unknown }, hear: undefined as undefined | ((msg: unknown) => void) },
}))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: (_: number, onMessage: (msg: unknown) => void) => {
    live.hear = onMessage
    return live.state
  },
}))

const MODULES = ['songs', 'bot', 'rewards', 'clips']
const modulesOn = (ids = MODULES) => shareModules(MODULES.map((id) => ({ id, enabled: ids.includes(id), closed: false })))

/** What each route answers; a missing one fails. */
let data: Record<string, unknown>
// Which modules are on is read as well, by `useModules`.
const asked = () => client.GET.mock.calls.map(([path]) => (path as string).replace('/api/admin/', '')).filter((path) => path !== 'modules' && path !== 'services')
async function told(type: string) {
  client.GET.mockClear()
  live.hear!({ type })
  await flushPromises()
  return asked()
}

async function open() {
  let home!: ReturnType<typeof useHomeLists>
  mount(defineComponent({ setup: () => ((home = useHomeLists()), () => h('div')) }))
  await flushPromises()
  return home
}

beforeEach(() => {
  modulesOn()
  live.state = shallowRef({ status: 'open', lastSeq: 1 } as LiveState)
  data = {
    'song-requests': { singing: null, queued: [{ id: 'q1' }], sung: [], reviews: [{ id: 'v1' }, { id: 'v2' }], unsettled: [] },
    'bot/commands': [{ id: 'c1' }],
    'bot/timers': [{ id: 't1' }],
    rewards: [{ id: 'r1' }],
    shoutouts: [{ id: 's1' }],
  }
  client.GET.mockReset().mockImplementation(async (path: string) => {
    const answer = data[path.replace('/api/admin/', '')]
    return answer === undefined ? { error: { code: 'internal' }, response: new Response(null, { status: 500 }) } : { data: answer, response: new Response(null, { status: 200 }) }
  })
})
enableAutoUnmount(afterEach)
afterEach(() => vi.useRealTimers())

it('reads the lists of the modules that are on, and one more once its module is turned on', async () => {
  modulesOn(['bot'])
  const { lists, songReviews } = await open()
  expect(asked()).toEqual(['bot/commands', 'bot/timers'])
  expect(lists).toMatchObject({ commands: data['bot/commands'], timers: data['bot/timers'] })
  modulesOn()
  await flushPromises()
  expect(lists).toEqual({ songs: data['song-requests'], commands: data['bot/commands'], timers: data['bot/timers'], rewards: data.rewards, shoutouts: data.shoutouts })
  expect(songReviews.value).toBe(2)
  modulesOn(['bot'])
  await flushPromises()
  expect([lists.songs, lists.rewards, lists.shoutouts, songReviews.value]).toEqual([undefined, undefined, undefined, 0])
})

it('drops a list that cannot be read, but not the song requests to review', async () => {
  const { lists, songReviews } = await open()
  data = {}
  await told('songs.changed')
  expect(lists.songs).toBeUndefined()
  expect(songReviews.value).toBe(2)
  expect(lists.rewards).toEqual([{ id: 'r1' }])
})

it('reads a list again when a message may have changed it', async () => {
  await open()
  expect(await told('songs.changed')).toEqual(['song-requests'])
  expect(await told('clips.shoutouts')).toEqual(['shoutouts'])
  expect(await told('stream.status')).toEqual(['shoutouts', 'bot/timers'])
  expect(await told('modes.changed')).toEqual(['rewards'])
  expect(await told('snapshot')).toEqual(['song-requests', 'shoutouts', 'bot/timers'])
  expect(await told('chat.message')).toEqual([])
  client.GET.mockClear()
  window.dispatchEvent(new Event('focus'))
  expect(asked()).toEqual(['rewards'])
})

it('keeps the timed messages current only while live, and stops with home', async () => {
  vi.useFakeTimers()
  await open()
  client.GET.mockClear()
  await vi.advanceTimersByTimeAsync(60_000)
  expect(asked()).toEqual([])
  live.state!.value = { status: 'open', lastSeq: 1, stream: { state: 'live' } }
  await vi.advanceTimersByTimeAsync(60_000)
  expect(asked()).toEqual(['bot/timers', 'bot/timers'])
})
