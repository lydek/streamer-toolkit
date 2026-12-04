// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { useAppEvents } from './appEvents'
import AppBar from './AppBar.vue'
import { useDrawer } from './drawer'
import { testRouter } from './testRouter'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('opens the connection drawer from the live pill on home, and its settings elsewhere', async () => {
  const sockets: { onmessage?: (e: { data: string }) => void }[] = []
  vi.stubGlobal('WebSocket', class {
    onmessage?: (e: { data: string }) => void
    close() {}
    constructor() {
      sockets.push(this)
    }
  })
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation((() => Promise.resolve({ data: undefined, response: new Response(null, { status: 200 }) })) as never)
  const router = testRouter()
  const App = defineComponent({ components: { AppBar }, setup: () => void useAppEvents(), template: '<AppBar />' })
  const wrapper = mount(App, { global: { plugins: [router, i18n, PrimeVue] }, attachTo: document.body })
  await router.isReady().catch(() => {})
  await router.push('/')
  const empty = Object.fromEntries(['chat.removed', 'chat.message', 'obs.status', 'obs.state', 'presentation.queue', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'clip.state', 'leaderboard.update', 'twitch.contest', 'chat.text_size'].map((k) => [k, []]))
  const stream = { id: 's1', type: 'stream.status', version: 1, seq: 1, occurredAt: '', source: 'twitch', payload: { state: 'live' } }
  sockets[0].onmessage!({ data: JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { ...empty, 'stream.status': [stream] } }) })
  await flushPromises()

  const pill = wrapper.get('button.live-pill')
  await pill.trigger('click')
  await flushPromises()
  expect(useDrawer().current.value).toBe('connections')
  await pill.trigger('click')
  await flushPromises()
  expect(useDrawer().current.value).toBeFalsy()

  await router.push('/sounds')
  await pill.trigger('click')
  await flushPromises()
  expect(router.currentRoute.value.fullPath).toBe('/settings/connections#twitch')
  wrapper.unmount()
})

it('removes the listeners it adds when it goes away', async () => {
  const listening = new Set<unknown>()
  vi.stubGlobal('WebSocket', class { close() {} })
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
  vi.stubGlobal('matchMedia', () => ({
    matches: true,
    addEventListener: (_: string, f: unknown) => listening.add(f),
    removeEventListener: (_: string, f: unknown) => listening.delete(f),
  }))
  vi.spyOn(client, 'GET').mockImplementation((() => Promise.resolve({ data: undefined, response: new Response(null, { status: 200 }) })) as never)
  // The bar reads what the app starts (App.vue).
  const App = defineComponent({ components: { AppBar }, setup: () => void useAppEvents(), template: '<AppBar />' })
  const wrapper = mount(App, { global: { plugins: [testRouter(), i18n, PrimeVue] }, attachTo: document.body })
  await flushPromises()
  expect(listening.size).toBeGreaterThan(0)
  wrapper.unmount()
  expect(listening.size).toBe(0)
})
