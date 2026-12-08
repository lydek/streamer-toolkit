// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { client } from './api'
import { useAppEvents } from './appEvents'
import { waitThen, waiting } from './raidAfterCredits'
import { obsConnected, servicesDown, setObsConnected, setServicesDown } from './status'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const SNAPSHOT_TYPES = ['chat.removed', 'chat.message', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'clip.state', 'leaderboard.update', 'twitch.contest', 'chat.text_size']

afterEach(() => {
  setServicesDown({ twitch: false, obs: false })
  setObsConnected(undefined)
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('handles live events without an app bar: feeds servicesDown and stops its socket with the app', async () => {
  const sockets: { onmessage?: (e: { data: string }) => void; close: () => void }[] = []
  vi.stubGlobal('WebSocket', class {
    onmessage?: (e: { data: string }) => void
    close = vi.fn()
    constructor() {
      sockets.push(this)
    }
  })
  vi.spyOn(client, 'GET').mockImplementation((() => Promise.resolve({ data: undefined, response: new Response(null, { status: 200 }) })) as never)
  const wrapper = mount(defineComponent({ setup: () => void useAppEvents(), template: '<div />' }))
  await flushPromises()

  const empty = Object.fromEntries(SNAPSHOT_TYPES.map((k) => [k, []]))
  const obs = { id: 'o1', type: 'obs.status', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: { state: 'error', reason: null } }
  sockets[0].onmessage!({ data: JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { ...empty, 'obs.status': [obs] } }) })
  await flushPromises()
  expect(servicesDown.obs).toBe(true)
  expect(obsConnected.value).toBe(false)
  const up = { ...obs, id: 'o2', seq: 2, payload: { state: 'connected', reason: null } }
  sockets[0].onmessage!({ data: JSON.stringify(up) })
  await flushPromises()
  expect(servicesDown.obs).toBe(false)
  expect(obsConnected.value).toBe(true)

  wrapper.unmount()
  expect(sockets[0].close).toHaveBeenCalled()
  expect(obsConnected.value).toBeUndefined()
})

it('drops a raid waiting for the credits on an emergency stop, and when the connection is lost', async () => {
  const sockets: { onmessage?: (e: { data: string }) => void; onclose?: () => void }[] = []
  vi.stubGlobal('WebSocket', class {
    onmessage?: (e: { data: string }) => void
    onclose?: () => void
    close = vi.fn()
    constructor() {
      sockets.push(this)
    }
  })
  vi.spyOn(client, 'GET').mockImplementation((() => Promise.resolve({ data: undefined, response: new Response(null, { status: 200 }) })) as never)
  const wrapper = mount(defineComponent({ setup: () => void useAppEvents(), template: '<div />' }))
  await flushPromises()
  const say = (msg: object) => sockets[0].onmessage!({ data: JSON.stringify(msg) })
  say({ type: 'snapshot', version: 1, seq: 1, payload: Object.fromEntries([...SNAPSHOT_TYPES, 'obs.status'].map((k) => [k, []])) })
  await flushPromises()

  const go = vi.fn(() => Promise.resolve())
  const stopped = vi.fn()
  expect(waitThen('pianocat', 60_000, go, stopped)).toBe(true)
  await flushPromises()
  expect(waiting.value, 'waits while connected').toBeDefined()
  say({ id: 's1', type: 'presentation.stopped', version: 1, seq: 2, occurredAt: '', source: 'system', payload: { stopped: false, cancelled: 0 } })
  expect(waiting.value).toBeUndefined()
  expect(stopped).toHaveBeenCalledTimes(1)

  waitThen('pianocat', 60_000, go, stopped)
  sockets[0].onclose!()
  await flushPromises()
  expect(waiting.value).toBeUndefined()
  expect(stopped).toHaveBeenCalledTimes(2)
  expect(waitThen('pianocat', 60_000, go, stopped)).toBe(false)
  expect(waiting.value, 'none starts while disconnected').toBeUndefined()
  expect(stopped).toHaveBeenCalledTimes(3)
  expect(go).not.toHaveBeenCalled()
  wrapper.unmount()
})
