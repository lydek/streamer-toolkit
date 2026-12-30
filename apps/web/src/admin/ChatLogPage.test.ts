// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { shallowRef } from 'vue'
import { i18n } from '../i18n'
import type { Incoming } from '../overlay/chat/chat'
import type { FeedAlert } from './alertFeed'
import type { Schemas } from './api'
import ChatLogPage from './ChatLogPage.vue'
import { testRouter } from './testRouter'

type Snapshot = Extract<Incoming, { type: 'snapshot' }>

const calls = vi.hoisted(() => ({
  log: vi.fn(),
  periods: [] as unknown[],
  bots: [] as string[],
  gaps: [] as (() => Promise<unknown>)[],
  listener: undefined as ((msg: Incoming) => void) | undefined,
  connection: undefined as { value: { status: string; lastSeq: number } } | undefined,
}))

// The app keeps this list (alertFeed.test.ts); the page only draws it.
const feed = vi.hoisted(() => ({}) as { alertFeed: { value: FeedAlert[] }; alertHistoryFailed: { value: boolean } })
vi.mock('./alertFeed', async () => {
  const { shallowRef } = await import('vue')
  return Object.assign(feed, { alertFeed: shallowRef([]), alertHistoryFailed: shallowRef(false) })
})
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))
vi.mock('./api', async (original) => ({
  ...(await original<typeof import('./api')>()),
  client: {
    GET: (path: string, init?: { params?: { query?: unknown } }) => {
      if (path === '/api/admin/chat/log') return calls.log(init?.params?.query)
      if (path === '/api/admin/chat/periods') return Promise.resolve(calls.periods)
      if (path === '/api/admin/chat/bots') return Promise.resolve(calls.bots)
      if (path === '/api/admin/chat/gaps') return calls.gaps.shift()?.() ?? Promise.resolve([])
      return Promise.resolve([])
    },
  },
  api: (p: Promise<unknown>) => p,
}))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: (_ms: number, onMessage: (msg: Incoming) => void) => {
    calls.listener = onMessage
    return (calls.connection = shallowRef({ status: 'connected', lastSeq: 0 }))
  },
}))

const PERIOD: Schemas['ChatPeriod'] = { kind: 'stream', from: '2026-11-29T10:00:00Z', to: '2026-11-29T12:00:00Z', firstAt: null, messages: 2 }
const stored = (id: string, at: string): Schemas['StoredChatMessage'] => ({
  id,
  sentAt: at,
  deleted: false,
  payload: { userId: '7', userLogin: 'fan', userName: 'Fan', color: null, text: `text ${id}`, fragments: [], badges: [], highlighted: false },
})
const BODY: Schemas['ChatLogBody'] = {
  messages: [stored('a', '2026-11-29T10:05:00Z'), stored('b', '2026-11-29T10:06:00Z')],
  events: [],
  truncated: false,
}
const snapshot = (removed: Snapshot['payload']['chat.removed'] = []): Snapshot => ({
  type: 'snapshot',
  version: 1,
  seq: 10,
  payload: {
    'chat.removed': removed, 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [],
    'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [],
    'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
  },
})
const removal = (messageId: string, seq: number): Extract<Incoming, { type: 'chat.removed' }> => ({
  id: `r${seq}`, type: 'chat.removed', version: 1, seq, occurredAt: '2026-11-29T12:30:00Z', source: 'twitch', payload: { messageId },
})

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  calls.log.mockReset()
  calls.periods = [PERIOD]
  calls.bots = []
  calls.gaps = []
  feed.alertFeed.value = []
  feed.alertHistoryFailed.value = false
})

async function setup() {
  const wrapper = mount(ChatLogPage, {
    global: {
      plugins: [i18n, OpenVue, testRouter()],
      stubs: { FullPage: { template: '<div><slot /></div>' }, ChatComposer: true, ChatDisplayMenu: { template: '<div><slot name="checks" /></div>' } },
    },
  })
  await flushPromises()
  return wrapper
}
async function openPeriod() {
  const wrapper = await setup()
  calls.listener!(snapshot())
  calls.log.mockResolvedValueOnce(BODY)
  wrapper.findComponent(Select).vm.$emit('update:modelValue', `stream/${PERIOD.from}`)
  await flushPromises()
  return wrapper
}
// The same DOM elements, not equal-looking ones.
const same = (a: Element[], b: Element[]) => a.length === b.length && a.every((el, i) => el === b[i])
const rows = (wrapper: Awaited<ReturnType<typeof setup>>) => wrapper.findAll('ol.lines > li')

const live = (n: number): Extract<Incoming, { type: 'chat.message' }> => ({
  id: `l${n}`,
  type: 'chat.message',
  version: 1,
  seq: n,
  occurredAt: new Date(Date.parse('2026-11-30T10:00:00Z') + n * 1000).toISOString(),
  source: 'twitch',
  payload: stored(`l${n}`, '').payload,
})

describe('ChatLogPage', () => {
  it('reads what is missing again when asked, and an older failure changes nothing after', async () => {
    let failLate!: () => void
    calls.gaps = [() => Promise.reject(new Error('down')), () => new Promise((_, reject) => (failLate = () => reject(new Error('down'))))]
    const wrapper = await setup()
    const notice = () => wrapper.findAll('.load-failed').find((n) => n.text().includes(i18n.global.t('chat.gapsFailed')))
    const retry = notice()!.get('button')
    await retry.trigger('click')
    vi.useFakeTimers()
    calls.listener!(snapshot())
    await vi.advanceTimersByTimeAsync(1000)
    vi.useRealTimers()
    expect(notice()).toBeUndefined()
    failLate()
    await flushPromises()
    expect(notice()).toBeUndefined()
  })

  it('hides bot messages until 隱藏機器人 is unticked', async () => {
    calls.bots = ['fan']
    const wrapper = await openPeriod()
    expect(wrapper.get<HTMLInputElement>('#hide-bots').element.checked).toBe(true)
    expect(rows(wrapper)).toHaveLength(0)
    await wrapper.get('#hide-bots').setValue(false)
    expect(rows(wrapper)).toHaveLength(2)
    wrapper.unmount()
  })

  it('keeps the live alert and redemption lines as new chat pushes the oldest out', async () => {
    feed.alertFeed.value = [
      { id: 'r1', at: '2026-11-30T10:01:40.500Z', kind: 'redemption', userName: 'Berry', reward: '喝水提醒', cost: 1200, title: '', simulated: false },
      { id: 'a1', at: '2026-11-30T10:01:50.500Z', kind: 'raid', userName: 'Raider', viewers: 5, title: '', simulated: true },
    ]
    const wrapper = await setup()
    calls.listener!({ ...snapshot(), payload: { ...snapshot().payload, 'chat.message': Array.from({ length: 200 }, (_, i) => live(i + 1)) } })
    await flushPromises()
    const events = () => wrapper.findAll('ol.lines > li.event').map((r) => r.element)
    const before = events()
    expect(before).toHaveLength(2)
    expect(before.map((li) => !!li.querySelector('[data-simulated]'))).toEqual([false, true])
    expect(before[0]!.textContent).toMatch(/Berry 兌換了「喝水提醒」\s*1,200 點/)
    expect(before.map((li) => li.querySelector('.pi')?.className)).toEqual(['pi pi-gift', 'pi pi-users'])
    expect(before.map((li) => (li as HTMLElement).style.getPropertyValue('--event-color'))).toEqual(['var(--p-red-400)', 'var(--p-blue-400)'])

    // The live log holds 200 messages: the next one trims the oldest, moving every line up one place.
    calls.listener!(live(201))
    await flushPromises()
    expect(rows(wrapper)[0].text()).not.toContain('text l1')
    expect(same(events(), before)).toBe(true)
    wrapper.unmount()
  })

  it('keeps the lines in place under the pointer while new chat pushes the oldest out', async () => {
    const wrapper = await setup()
    calls.listener!({ ...snapshot(), payload: { ...snapshot().payload, 'chat.message': Array.from({ length: 200 }, (_, i) => live(i + 1)) } })
    await flushPromises()
    const first = rows(wrapper)[0].element
    await wrapper.get('ol.lines').trigger('pointermove')
    calls.listener!(live(201))
    await flushPromises()
    expect(rows(wrapper)[0].element).toBe(first)
    document.body.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    await flushPromises()
    expect(rows(wrapper)[0].element).not.toBe(first)
    expect(rows(wrapper).at(-1)!.text()).toContain('text l201')
    wrapper.unmount()
  })

  it('keeps a past period shown across a reconnect and swaps in the fresh read', async () => {
    const wrapper = await openPeriod()
    const before = rows(wrapper).map((r) => r.element)
    expect(before).toHaveLength(2)

    let answer!: (body: Schemas['ChatLogBody']) => void
    calls.log.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)))
    calls.listener!(snapshot())
    await flushPromises()
    // While the period is read again, the same rows stay on screen.
    expect(calls.log).toHaveBeenCalledTimes(2)
    expect(same(rows(wrapper).map((r) => r.element), before)).toBe(true)
    expect(wrapper.text()).not.toContain(i18n.global.t('app.loading'))

    answer({ ...BODY, messages: [...BODY.messages, stored('c', '2026-11-29T10:07:00Z')] })
    await flushPromises()
    const after = rows(wrapper).map((r) => r.element)
    expect(after).toHaveLength(3)
    expect(same(after.slice(0, 2), before)).toBe(true)
    wrapper.unmount()
  })

  it('marks a message removed while disconnected, from the snapshot and from removals heard during the read', async () => {
    const wrapper = await openPeriod()
    let answer!: (body: Schemas['ChatLogBody']) => void
    calls.log.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)))
    calls.listener!(snapshot([removal('a', 5)]))
    await flushPromises()
    const deleted = i18n.global.t('chat.deleted')
    // The snapshot's removal shows at once.
    expect(rows(wrapper)[0].text()).toContain(deleted)

    calls.listener!(removal('b', 6))
    // The fresh read was taken before both removals were stored.
    answer(BODY)
    await flushPromises()
    expect(rows(wrapper).map((r) => r.text().includes(deleted))).toEqual([true, true])
    wrapper.unmount()
  })

  it('filters by the search text once typing pauses', async () => {
    const wrapper = await openPeriod()
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    try {
      await wrapper.get('input[type=search]').setValue('text')
      await vi.advanceTimersByTimeAsync(200)
      await wrapper.get('input[type=search]').setValue('text b')
      await vi.advanceTimersByTimeAsync(249)
      expect(rows(wrapper)).toHaveLength(2)
      await vi.advanceTimersByTimeAsync(1)
      expect(rows(wrapper).map((r) => r.text())).toEqual([expect.stringContaining('text b')])
    } finally {
      vi.useRealTimers()
    }
    wrapper.unmount()
  })

  it('keeps a removal heard during one reconnect read when another reconnect starts over', async () => {
    const wrapper = await openPeriod()
    calls.log.mockReturnValueOnce(new Promise(() => {}))
    calls.listener!(snapshot())
    await flushPromises()
    calls.listener!(removal('a', 5))
    let answer!: (body: Schemas['ChatLogBody']) => void
    calls.log.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)))
    // The second snapshot no longer lists the removal, and the Host has not stored it yet.
    calls.listener!(snapshot())
    answer(BODY)
    await flushPromises()
    expect(rows(wrapper)[0].text()).toContain(i18n.global.t('chat.deleted'))
    wrapper.unmount()
  })

  it('keeps first-chat marks from the snapshot and from those heard during a reconnect read', async () => {
    const wrapper = await openPeriod()
    let answer!: (body: Schemas['ChatLogBody']) => void
    calls.log.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)))
    const first = snapshot()
    const marked = { id: 'a', type: 'chat.message', version: 1, seq: 4, occurredAt: BODY.messages[0].sentAt, source: 'twitch',
      payload: { ...BODY.messages[0].payload, firstChat: true } } as const
    calls.listener!({ ...first, payload: { ...first.payload, 'chat.message': [marked] } })
    calls.listener!({ id: 'f1', type: 'chat.first', version: 1, seq: 6, occurredAt: '2026-11-29T12:30:00Z', source: 'twitch', payload: { messageId: 'b' } })
    answer(BODY)
    await flushPromises()
    const tag = i18n.global.t('chat.firstChat')
    expect(rows(wrapper).map((r) => r.text().includes(tag))).toEqual([true, true])
    wrapper.unmount()
  })

  it('a read that works leaves the other errors shown', async () => {
    const wrapper = await openPeriod()
    feed.alertHistoryFailed.value = true
    let answer!: (body: Schemas['ChatLogBody']) => void
    calls.log.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)))
    calls.listener!(snapshot())
    await flushPromises()
    expect(wrapper.text()).toContain(i18n.global.t('chat.alertHistoryRetry'))
    answer(BODY)
    await flushPromises()
    expect(wrapper.text()).toContain(i18n.global.t('chat.alertHistoryRetry'))
    wrapper.unmount()
  })

  it('clears the error of the events once they are read', async () => {
    feed.alertHistoryFailed.value = true
    const wrapper = await openPeriod()
    expect(wrapper.text()).toContain(i18n.global.t('chat.alertHistoryRetry'))
    feed.alertHistoryFailed.value = false
    await flushPromises()
    expect(wrapper.text()).not.toContain(i18n.global.t('chat.alertHistoryRetry'))
    wrapper.unmount()
  })

  it('clears the error of a failed reconnect read once a later one works', async () => {
    const wrapper = await openPeriod()
    calls.log.mockRejectedValueOnce(new Error('offline'))
    calls.listener!(snapshot())
    await flushPromises()
    expect(wrapper.text()).toContain('offline')
    expect(rows(wrapper)).toHaveLength(2)

    calls.log.mockResolvedValueOnce(BODY)
    calls.listener!(snapshot())
    await flushPromises()
    expect(wrapper.text()).not.toContain('offline')
    wrapper.unmount()
  })

  it('reads the period from scratch when it ends', async () => {
    const wrapper = await openPeriod()
    calls.periods = [{ ...PERIOD, to: '2026-11-29T12:10:00Z' }]
    calls.log.mockResolvedValue(BODY)
    // A reconnect refreshes the periods; the shown one now ends later.
    calls.connection!.value = { status: 'connecting', lastSeq: 0 }
    await flushPromises()
    calls.connection!.value = { status: 'connected', lastSeq: 0 }
    calls.listener!(snapshot())
    await flushPromises()
    expect(calls.log).toHaveBeenLastCalledWith({ from: PERIOD.from, to: '2026-11-29T12:10:00Z' })
    expect(rows(wrapper)).toHaveLength(2)
    wrapper.unmount()
  })
})
