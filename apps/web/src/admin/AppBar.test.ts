// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { useAppEvents } from './appEvents'
import AppBar from './AppBar.vue'
import { useDrawer } from './drawer'
import { testRouter } from './testRouter'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

afterEach(() => {
  vi.useRealTimers()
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
  const wrapper = mount(App, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
  await router.isReady().catch(() => {})
  await router.push('/')
  const empty = Object.fromEntries(['chat.removed', 'chat.message', 'obs.status', 'obs.state', 'presentation.queue', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'clip.state', 'leaderboard.update', 'twitch.contest'].map((k) => [k, []]))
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
  const wrapper = mount(App, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  expect(listening.size).toBeGreaterThan(0)
  wrapper.unmount()
  expect(listening.size).toBe(0)
})

it('switches modes from the bar: the one in use is lit, and nothing applies without OBS', async () => {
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
  const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
  const modes = [
    { id: 'a', name: '唱歌', icon: 'microphone' },
    { id: 'b', name: '休息', icon: 'moon' },
  ]
  let active = 'a'
  vi.spyOn(client, 'GET').mockImplementation(((path: string) => ok(path === '/api/admin/modes' ? { modes, active } : undefined)) as never)
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok({ failed: [] })) as never)
  const App = defineComponent({ components: { AppBar }, setup: () => void useAppEvents(), template: '<AppBar />' })
  const wrapper = mount(App, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()

  const buttons = () => wrapper.findAll<HTMLButtonElement>('.modes button')
  expect(buttons().map((b) => [b.attributes('aria-label'), b.attributes('aria-pressed')])).toEqual([['唱歌', 'true'], ['休息', 'false']])
  expect(buttons()[1]!.attributes('disabled')).toBeDefined()

  const empty = Object.fromEntries(['chat.removed', 'chat.message', 'obs.status', 'obs.state', 'presentation.queue', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'clip.state', 'leaderboard.update', 'twitch.contest', 'stream.status'].map((k) => [k, []]))
  const scene = { id: 'o1', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'system', payload: { scene: 'Sing', scenes: [], inputs: [] } }
  sockets[0].onmessage!({ data: JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { ...empty, 'obs.state': [scene] } }) })
  await flushPromises()
  await buttons()[1]!.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/modes/{id}/apply', { params: { path: { id: 'b' } } })

  // Another mode in use has the bar measured again, which takes the other buttons away and draws them anew: one with the
  // focus keeps it.
  buttons()[0]!.element.focus()
  active = 'b'
  sockets.forEach((s) => s.onmessage!({ data: JSON.stringify({ type: 'modes.changed', version: 1, seq: 2, payload: {} }) }))
  await flushPromises()
  expect(buttons()[1]!.attributes('aria-pressed')).toBe('true')
  expect(document.activeElement).toBe(buttons()[0]!.element)
  wrapper.unmount()
})


it('ticks the running time by itself: the bar is measured again only when the text gets longer', async () => {
  vi.useFakeTimers({ now: Date.parse('2026-11-14T10:59:50Z') })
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
  const App = defineComponent({ components: { AppBar }, setup: () => void useAppEvents(), template: '<AppBar />' })
  const wrapper = mount(App, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  const empty = Object.fromEntries(['chat.removed', 'chat.message', 'obs.status', 'obs.state', 'presentation.queue', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'clip.state', 'leaderboard.update', 'twitch.contest', 'stream.status'].map((k) => [k, []]))
  const stream = { id: 's1', type: 'stream.status', version: 1, seq: 1, occurredAt: '', source: 'system', payload: { state: 'live', startedAt: '2026-11-14T01:00:00Z', viewers: 42 } }
  sockets[0].onmessage!({ data: JSON.stringify({ type: 'snapshot', version: 1, seq: 1, payload: { ...empty, 'stream.status': [stream] } }) })
  await vi.advanceTimersByTimeAsync(0)
  const text = () => wrapper.get('.live-meta').text()
  expect(text()).toBe('9:59:50 · 42 位觀眾')

  // Each measuring run reads the root font size.
  const measured = vi.spyOn(window, 'getComputedStyle')
  await vi.advanceTimersByTimeAsync(3000)
  expect(text()).toBe('9:59:53 · 42 位觀眾')
  expect(measured).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(8000)
  expect(text()).toBe('10:00:01 · 42 位觀眾')
  expect(measured).toHaveBeenCalled()
  wrapper.unmount()
})

it("shows the path away from a phone; a phone has the first four groups in a bar, 更多 and a second row instead", async () => {
  vi.stubGlobal('WebSocket', class { close() {} })
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
  const changed: (() => void)[] = []
  const phone = { matches: false, addEventListener: (_: string, f: () => void) => changed.push(f), removeEventListener() {} }
  vi.stubGlobal('matchMedia', (query: string) => (query.includes('599.98') ? phone : { matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation((() => Promise.resolve({ data: undefined, response: new Response(null, { status: 200 }) })) as never)
  const App = defineComponent({ components: { AppBar }, setup: () => void useAppEvents(), template: '<AppBar />' })
  const router = testRouter()
  await router.push('/viewers')
  const wrapper = mount(App, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  expect(wrapper.find('nav.crumb').exists()).toBe(true)
  expect(wrapper.find('.tabs').exists() || wrapper.find('.sub-tabs').exists()).toBe(false)

  phone.matches = true
  changed.forEach((f) => f())
  await flushPromises()
  expect(wrapper.find('nav.crumb').exists()).toBe(false)
  const t = i18n.global.t
  expect(wrapper.findAll('.tabs > *').map((e) => e.text())).toEqual([...['home', 'song', 'chat', 'interact'].map((g) => t(`nav.groups.${g}`)), t('nav.more')])
  // 觀眾, the open page's group, is in 更多.
  expect(wrapper.get('.tabs > .more').classes()).toContain('current')
  expect(wrapper.get('.sub-tabs [aria-current]').text()).toBe(t('nav.categories.viewers'))
  wrapper.unmount()
})
