// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { client } from './api'
import { useAppEvents } from './appEvents'
import { obsConnected, servicesDown, setObsConnected, setServicesDown } from './status'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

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

  const empty = Object.fromEntries(['chat.removed', 'chat.message', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'clip.state', 'leaderboard.update', 'twitch.contest', 'chat.text_size'].map((k) => [k, []]))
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
