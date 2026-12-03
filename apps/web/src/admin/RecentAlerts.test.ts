// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import type { Incoming } from '../overlay/chat/chat'
import type { Schemas } from './api'
import RecentAlerts from './RecentAlerts.vue'

vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))
const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), POST: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
// The admin socket: the test pushes events by hand.
const live = vi.hoisted(() => ({ push: undefined as undefined | ((msg: Incoming) => void) }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: (_: number, onMessage: (msg: Incoming) => void) => {
    live.push = onMessage
    return { value: { status: 'open', lastSeq: 0 } }
  },
}))

const t = i18n.global.t
const follow = (name: string) => ({ kind: 'follow', userId: name, userLogin: name.toLowerCase(), userName: name, durationMs: 6000 })
const row = (id: string, name: string, outcome: Schemas['Outcome'] | null = null) =>
  ({ id, occurredAt: '2026-11-29T10:00:00.000Z', source: 'twitch', outcome, payload: follow(name) }) as unknown as Schemas['RecentAlertBody']
const push = (type: string, id: string, payload: unknown) =>
  live.push!({ id, type, payload, version: 1, seq: 1, occurredAt: '2026-11-29T10:00:00.000Z', source: 'twitch' } as unknown as Incoming)

/** Each `GET` waits until the test answers it: with rows, or with `null` for a failure. */
function heldReads() {
  const answers: ((rows: Schemas['RecentAlertBody'][] | null) => Promise<void>)[] = []
  client.GET.mockImplementation(
    () =>
      new Promise((resolve) => {
        answers.push(async (data) => {
          resolve(
            data
              ? { data, response: new Response(null, { status: 200 }) }
              : { error: { code: 'internal' }, response: new Response(null, { status: 500 }) },
          )
          await flushPromises()
        })
      }),
  )
  return answers
}

const page = () => mount(RecentAlerts, { global: { plugins: [i18n, PrimeVue] } })
const rows = (wrapper: ReturnType<typeof page>) => wrapper.findAll('tbody tr').map((tr) => tr.text())

afterEach(() => vi.clearAllMocks())

describe('RecentAlerts', () => {
  it('keeps an alert and its result pushed while the first read is under way', async () => {
    const answers = heldReads()
    const wrapper = page()
    push('alert.received', 'a9', follow('Kai'))
    push('alert.outcome', 'a9.0.ended', { id: 'a9', outcome: 'played' })
    await answers[0]([row('a1', 'Older', 'played')])
    expect(rows(wrapper)).toHaveLength(2)
    expect(rows(wrapper)[0]).toContain('Kai')
    expect(rows(wrapper)[0]).toContain(t('alerts.recent.outcome.played'))
  })

  it('takes the latest read when an older one answers last', async () => {
    const answers = heldReads()
    const wrapper = page()
    push('snapshot', 's', {})
    push('alert.received', 'a9', follow('Kai'))
    await answers[1]([])
    await answers[0]([])
    expect(rows(wrapper)).toHaveLength(1)
    expect(rows(wrapper)[0]).toContain('Kai')
  })

  it('keeps recording for the latest read after an older one answers first', async () => {
    const answers = heldReads()
    const wrapper = page()
    push('snapshot', 's', {})
    await answers[0]([])
    push('alert.received', 'a9', follow('Kai'))
    await answers[1]([])
    expect(rows(wrapper)).toHaveLength(1)
    expect(rows(wrapper)[0]).toContain('Kai')
  })

  it('ignores an older read that fails after the latest one answered', async () => {
    const answers = heldReads()
    const wrapper = page()
    push('snapshot', 's', {})
    await answers[1]([row('a1', 'Older', 'played')])
    await answers[0](null)
    expect(wrapper.find('[role="alert"]').exists()).toBe(false)
    expect(rows(wrapper)).toHaveLength(1)
  })
})
