// @vitest-environment jsdom
import { flushPromises } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const { client } = vi.hoisted(() => ({ client: { GET: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const ok = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
const status = (state: string, startedAt: string | null = null) => ({ id: 's', type: 'stream.status', version: 1, seq: 3, occurredAt: '', source: 'twitch', payload: { state, startedAt } })
const snapshotWith = (state: string, startedAt: string | null = null) => ({
  type: 'snapshot',
  version: 1,
  seq: 1,
  payload: { 'stream.status': [status(state, startedAt)] },
})
const snapshot = snapshotWith('live', '2026-11-29T10:00:00.000Z')
const received = (id: string, occurredAt: string, userName: string) => ({
  id,
  type: 'alert.received',
  version: 1,
  seq: 2,
  occurredAt,
  source: 'twitch',
  payload: { kind: 'follow', userId: '7', userLogin: userName.toLowerCase(), userName, durationMs: 6000, sound: { kind: 'silent' } },
})

// The list is shared module state: each test starts with a fresh module.
let mod: typeof import('./alertFeed')
let answers: Record<string, () => Promise<unknown>>
beforeEach(async () => {
  vi.resetModules()
  answers = {
    '/api/admin/chat/log': () =>
      ok({
        messages: [],
        truncated: false,
        events: [
          { id: 'a1', at: '2026-11-29T10:05:00.000Z', kind: 'follow', userName: 'Fish' },
          { at: '2026-11-29T10:06:00.000Z', kind: 'redemption', userName: 'Kai', reward: '喝水' },
          { id: 'a2', at: '2026-11-29T10:07:00.000Z', kind: 'cheer', userName: 'Berry', bits: 100 },
        ],
      }),
  }
  client.GET.mockReset()
  client.GET.mockImplementation((path: string) => answers[path]!())
  mod = await import('./alertFeed')
})

describe('alertFeed', () => {
  it("brings back this stream's stored alerts once, in time order, without redemptions or doubles", async () => {
    // Heard live while the history loads: the same alert as a stored one, and a newer one.
    mod.acceptAlert(received('a2', '2026-11-29T10:07:00.000Z', 'Berry') as never)
    mod.acceptAlert(snapshot as never)
    mod.acceptAlert(received('a3', '2026-11-29T10:08:00.000Z', 'Rain') as never)
    await flushPromises()
    expect(mod.alertFeed.value.map((a) => a.id)).toEqual(['a1', 'a2', 'a3'])
    const query = client.GET.mock.calls.find(([path]) => path === '/api/admin/chat/log')![1].params.query
    expect(query.from).toBe('2026-11-29T10:00:00.000Z')
    // A reconnect's snapshot does not read them again.
    mod.acceptAlert(snapshot as never)
    await flushPromises()
    expect(client.GET.mock.calls.filter(([path]) => path === '/api/admin/chat/log')).toHaveLength(1)
  })

  it('waits for a confirmed live state: nothing while unknown, the last hour once offline', async () => {
    vi.useFakeTimers().setSystemTime(new Date('2026-11-29T12:00:00.000Z'))
    mod.acceptAlert(snapshotWith('unknown') as never)
    await flushPromises()
    expect(client.GET).not.toHaveBeenCalled()
    mod.acceptAlert(status('offline') as never)
    await flushPromises()
    expect(client.GET.mock.calls.find(([path]) => path === '/api/admin/chat/log')![1].params.query.from).toBe('2026-11-29T11:00:00.000Z')
    vi.useRealTimers()
  })

  it('says when the stored alerts could not be read, and tries again at the next snapshot', async () => {
    answers['/api/admin/chat/log'] = () => Promise.reject(new Error('offline'))
    mod.acceptAlert(snapshot as never)
    await flushPromises()
    expect(mod.alertHistoryFailed.value).toBe(true)
    answers['/api/admin/chat/log'] = () => ok({ messages: [], truncated: false, events: [{ id: 'a1', at: '2026-11-29T10:05:00.000Z', kind: 'follow', userName: 'Fish' }] })
    mod.acceptAlert(snapshot as never)
    await flushPromises()
    expect(mod.alertHistoryFailed.value).toBe(false)
    expect(mod.alertFeed.value.map((a) => a.id)).toEqual(['a1'])
  })
})
