// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { useAppEvents } from './appEvents'
import AppBar from './AppBar.vue'
import { testRouter } from './testRouter'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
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
