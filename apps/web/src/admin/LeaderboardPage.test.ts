// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import LeaderboardPage from './LeaderboardPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t

vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => 'token') }))

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.stubGlobal('WebSocket', class { close() {} })
  vi.stubGlobal('navigator', { clipboard: { writeText: vi.fn(async () => {}) } })
  vi.spyOn(client, 'GET').mockResolvedValue({
    data: { boards: [{ board: 'checkins', period: 'all', entries: [{ name: '小魚', value: 42 }] }] },
    response: new Response(null, { status: 200 }),
  } as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('says it shows the boards on a socket of its own and takes them from a reconnect snapshot', async () => {
  type Fake = { sent: string[]; onopen?: () => void; onmessage?: (e: { data: string }) => void }
  const sockets: Fake[] = []
  vi.stubGlobal(
    'WebSocket',
    class {
      readonly OPEN = 1
      readyState = 1
      sent: string[] = []
      onopen?: () => void
      onmessage?: (e: { data: string }) => void
      constructor() {
        sockets.push(this)
      }
      send(text: string) {
        this.sent.push(text)
      }
      close() {}
    },
  )
  // The read fails late: the boards pushed meanwhile stay.
  let fail!: () => void
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    path === '/api/admin/leaderboard'
      ? new Promise((resolve) => (fail = () => resolve({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })))
      : Promise.resolve({ data: { connected: false, sources: [] }, response: new Response(null, { status: 200 }) })) as never)
  const wrapper = mount(LeaderboardPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  sockets.forEach((s) => s.onopen?.())
  await flushPromises()
  const subscribe = JSON.stringify({ action: 'subscribe', topic: 'leaderboard' })
  const own = sockets.find((s) => s.sent.includes(subscribe))!
  expect(own.sent).toEqual(['token', subscribe])
  await wrapper.findAll('[aria-labelledby="lb-period"] button').find((b) => b.text() === t('leaderboard.periods.all'))!.trigger('click')
  const boards = { boards: [{ board: 'checkins', period: 'all', entries: [{ name: '莓莓', value: 50 }] }] }
  const update = { id: 'u', type: 'leaderboard.update', version: 1, seq: 7, occurredAt: '', source: 'system', payload: boards }
  const kinds = ['chat.removed', 'chat.message', 'obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player']
  const more = ['counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance']
  const payload = { ...Object.fromEntries([...kinds, ...more].map((k) => [k, []])), 'clip.state': [], 'leaderboard.update': [update] }
  own.onmessage!({ data: JSON.stringify({ type: 'snapshot', version: 1, seq: 7, payload }) })
  await flushPromises()
  expect(wrapper.text()).toContain('莓莓')
  own.onmessage!({ data: JSON.stringify({ ...update, seq: 8 }) })
  fail()
  await flushPromises()
  expect(wrapper.text()).toContain('莓莓')
  expect(wrapper.find('.load-failed').exists()).toBe(false)
})

it('never keeps the boards of a snapshot, which may be old, instead of a read', async () => {
  const sockets: { onmessage?: (e: { data: string }) => void }[] = []
  vi.stubGlobal('WebSocket', class { onmessage?: () => void; constructor() { sockets.push(this) } send() {} close() {} })
  const answers: ((v: unknown) => void)[] = []
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    path === '/api/admin/leaderboard'
      ? new Promise((resolve) => answers.push(resolve))
      : Promise.resolve({ data: { connected: false, sources: [] }, response: new Response(null, { status: 200 }) })) as never)
  const board = (name: string) => ({ boards: [{ board: 'chat', period: 'stream', entries: [{ name, value: 5 }] }] })
  const update = { id: 'u', type: 'leaderboard.update', version: 1, seq: 7, occurredAt: '', source: 'system', payload: board('舊的') }
  const kinds = ['chat.removed', 'chat.message', 'obs.status', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'clip.state']
  const more = ['counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance']
  const payload = { ...Object.fromEntries([...kinds, ...more].map((k) => [k, []])), 'leaderboard.update': [update] }
  const snapshot = JSON.stringify({ type: 'snapshot', version: 1, seq: 7, payload })
  const reconnect = () => sockets.forEach((s) => s.onmessage?.({ data: snapshot }))
  const wrapper = mount(LeaderboardPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  reconnect()
  await flushPromises()
  expect(wrapper.text()).toContain('舊的')
  answers.shift()!({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })
  await flushPromises()
  expect(wrapper.find('.load-failed').exists()).toBe(true)
  reconnect()
  await flushPromises()
  answers.shift()!({ data: board('新的'), response: new Response(null, { status: 200 }) })
  await flushPromises()
  expect(wrapper.text()).toContain('新的')
  expect(wrapper.text()).not.toContain('舊的')
})

it('shows the boards the Host sends after they could not be read', async () => {
  const sockets: { onmessage?: (e: { data: string }) => void }[] = []
  vi.stubGlobal('WebSocket', class { onmessage?: () => void; constructor() { sockets.push(this) } send() {} close() {} })
  vi.mocked(client.GET).mockResolvedValue({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) } as never)
  const wrapper = mount(LeaderboardPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  expect(wrapper.find('.load-failed').exists()).toBe(true)
  const boards = { boards: [{ board: 'chat', period: 'stream', entries: [{ name: '莓莓', value: 50 }] }] }
  const update = { id: 'u', type: 'leaderboard.update', version: 1, seq: 7, occurredAt: '', source: 'system', payload: boards }
  sockets.forEach((s) => s.onmessage?.({ data: JSON.stringify(update) }))
  await flushPromises()
  expect(wrapper.find('.load-failed').exists()).toBe(false)
  expect(wrapper.text()).toContain('莓莓')
})

it('shows every board side by side for the chosen period, without copy buttons and with OBS status links', async () => {
  const wrapper = mount(LeaderboardPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  expect(wrapper.findAll('section.board')).toHaveLength(4)
  await wrapper.findAll('[aria-labelledby="lb-period"] button').find((b) => b.text() === t('leaderboard.periods.all'))!.trigger('click')
  const checkins = wrapper.get('section[aria-labelledby="lb-checkins"]')
  expect(checkins.text()).toContain('小魚')
  expect(wrapper.text()).toContain(t('leaderboard.allKept'))
  expect(checkins.findAll('button')).toHaveLength(0)
  expect(checkins.get('a.in-obs').attributes('href')).toBe('/obs-sources#leaderboard-other')
})

it('says which periods of each board are in OBS', async () => {
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    Promise.resolve({
      data:
        path === '/api/admin/obs/sources'
          ? { connected: true, local: true, live_scene: 'Game', scenes: ['Game'], sources: [{ name: 'Bits', overlay: '/overlay/leaderboard/?board=bits&period=stream', scenes: ['Game'] }] }
          : { boards: [] },
      response: new Response(null, { status: 200 }),
    })) as never)
  const wrapper = mount(LeaderboardPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  expect(wrapper.get('section[aria-labelledby="lb-bits"] .in-obs').text()).toBe(t('leaderboard.inObs', { periods: t('leaderboard.periods.stream') }))
  expect(wrapper.get('section[aria-labelledby="lb-chat"] .in-obs').text()).toBe(t('obsStatus.missing'))
  expect(wrapper.findAll('.in-obs.yes')).toHaveLength(1)
})

it('counts chat in messages and check-ins in times, leaves bits and gifts plain, and says what is left out', async () => {
  const boards = (['bits', 'gifts', 'chat', 'checkins'] as const).map((board) => ({ board, period: 'stream', entries: [{ name: board, value: 1200 }] }))
  vi.spyOn(client, 'GET').mockResolvedValue({ data: { boards }, response: new Response(null, { status: 200 }) } as never)
  const wrapper = mount(LeaderboardPage, { global: { plugins: [testRouter(), i18n, OpenVue] } })
  await flushPromises()
  expect(wrapper.findAll('.entries output').map((o) => o.text())).toEqual([
    '1,200',
    '1,200',
    i18n.global.t('leaderboard.values.chat', { n: '1,200' }),
    i18n.global.t('leaderboard.values.checkins', { n: '1,200' }),
  ])
  expect(wrapper.text()).toContain(i18n.global.t('leaderboard.excluded'))
})
