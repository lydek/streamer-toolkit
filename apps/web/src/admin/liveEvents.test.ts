// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { useAppEvents } from './appEvents'
import AppBar from './AppBar.vue'
import ScenesPage from './ScenesPage.vue'
import SettingsView from './SettingsView.vue'
import { testRouter } from './testRouter'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

const ok = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
const responses: Record<string, unknown> = {
  '/api/admin/twitch': { client_id: '', status: { state: 'signed_out' } },
  '/api/admin/modules': [{ id: 'scenes', enabled: true, closed: false }],
}

let sockets: { onmessage?: (e: { data: string }) => void }[]
let seq = 0
const send = (msg: object) => sockets.forEach((s) => s.onmessage?.({ data: JSON.stringify({ id: `m${++seq}`, version: 1, occurredAt: '', source: 'twitch', seq, ...msg }) }))
const topics = ['obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'clip.state', 'leaderboard.update', 'twitch.contest', 'chat.text_size', 'chat.message']
const obsState = { scene: 'Game', scenes: [{ name: 'Game', items: [] }], inputs: [], streaming: false, recording: false }
const snapshot = (extra: Record<string, unknown> = {}) =>
  send({ type: 'snapshot', payload: { ...Object.fromEntries(topics.map((k) => [k, k === 'obs.state' ? [{ payload: obsState }] : []])), ...extra } })
const device = (id: string) => ({ id, name: `Phone ${id}`, createdAt: '2026-11-30T10:00:00Z', lastUsedAt: '2026-11-30T10:00:00Z' })
const devices = (ids: string[]) => ({ type: 'console.devices', payload: { devices: ids.map(device) } })
const rows = () => [...document.querySelectorAll('table.console-devices tbody tr')].map((r) => r.textContent)
const chat = (n: number) => ({
  id: `c${n}`,
  type: 'chat.message',
  payload: { messageId: `c${n}`, userId: '1', userLogin: 'fan', userName: 'Fan', text: `hi ${n}`, fragments: [], badges: [], color: null, firstMessage: false, reply: null },
})

beforeEach(() => {
  sockets = []
  seq = 0
  vi.stubGlobal(
    'WebSocket',
    class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        sockets.push(this)
      }
      close() {}
    },
  )
  vi.stubGlobal('matchMedia', () => ({ matches: true, addEventListener() {}, removeEventListener() {} }))
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
  vi.spyOn(client, 'GET').mockImplementation(((path: string) => ok(responses[path])) as never)
})

// The root: starts the app's events, which the bar reads (App.vue).
const AppWithBar = defineComponent(() => {
  useAppEvents()
  return () => h(AppBar)
})

enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('live events', () => {
  it('re-render neither the app bar nor the scenes page for chat messages and alerts, but do for OBS', async () => {
    let updates = 0
    const router = testRouter()
    await router.push('/scenes')
    mount(
      defineComponent(() => () => [h(AppWithBar), h(ScenesPage)]),
      { global: { plugins: [router, i18n, PrimeVue], mixins: [{ updated: () => updates++ }] }, attachTo: document.body },
    )
    await flushPromises()
    // One socket for the whole window.
    expect(sockets).toHaveLength(1)
    snapshot()
    await flushPromises()

    updates = 0
    for (let n = 0; n < 20; n++) send(chat(n))
    send({ type: 'alert', payload: { kind: 'follow', userId: '7', userLogin: 'fan', userName: 'Fan', durationMs: 6000, sound: { kind: 'built_in', volume: 100 } } })
    send({ type: 'chat.removed', payload: { messageId: 'c19' } })
    await flushPromises()
    expect(updates).toBe(0)

    send({ type: 'obs.status', payload: { state: 'connected' } })
    await flushPromises()
    expect(updates).toBeGreaterThan(0)
  })

  it('keep the paired devices in settings up to date', async () => {
    const router = testRouter([{ path: '/settings/:section?', component: SettingsView }])
    await router.push('/settings/console')
    mount(defineComponent(() => () => [h(AppWithBar), h(SettingsView)]), { global: { plugins: [router, i18n, PrimeVue] }, attachTo: document.body })
    await flushPromises()
    snapshot({ 'console.devices': [{ payload: { devices: [device('a')] } }] })
    await flushPromises()
    expect(rows()).toHaveLength(1)
    send(devices(['a', 'b']))
    await flushPromises()
    expect(rows()).toHaveLength(2)
    expect(rows()[1]).toContain('Phone b')
  })

  it('show the paired devices at once on a settings page opened later', async () => {
    const router = testRouter([{ path: '/settings/:section?', component: SettingsView }])
    await router.push('/settings/console')
    const plugins = [router, i18n, PrimeVue]
    mount(AppWithBar, { global: { plugins }, attachTo: document.body })
    await flushPromises()
    snapshot({ 'console.devices': [{ payload: { devices: [device('a')] } }] })
    send(devices(['a', 'b']))
    mount(SettingsView, { global: { plugins }, attachTo: document.body })
    await flushPromises()
    expect(sockets).toHaveLength(1)
    expect(rows()).toHaveLength(2)
  })
})
