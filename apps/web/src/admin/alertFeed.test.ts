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
          { id: 'r1', at: '2026-11-29T10:06:00.000Z', kind: 'redemption', userName: 'Kai', reward: '喝水', cost: 200 },
          { id: 'a2', at: '2026-11-29T10:07:00.000Z', kind: 'cheer', userName: 'Berry', bits: 100 },
        ],
      }),
    '/api/admin/redemptions': () => ok({ items: [] }),
  }
  client.GET.mockReset()
  client.GET.mockImplementation((path: string) => answers[path]!())
  mod = await import('./alertFeed')
})

describe('alertFeed', () => {
  it("brings back this stream's stored events once, in time order, without doubles", async () => {
    // Heard live while the history loads: the same alert as a stored one, and a newer one.
    mod.acceptAlert(received('a2', '2026-11-29T10:07:00.000Z', 'Berry') as never)
    mod.acceptAlert(snapshot as never)
    mod.acceptAlert(received('a3', '2026-11-29T10:08:00.000Z', 'Rain') as never)
    await flushPromises()
    expect(mod.alertFeed.value.map((a) => a.id)).toEqual(['a1', 'r1', 'a2', 'a3'])
    expect(mod.alertFeed.value[1]).toMatchObject({ kind: 'redemption', title: 'Kai 兌換了「喝水」', cost: 200 })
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

  const record = (id: string, minute: number) => ({ id, redeemed_at: `2026-11-29T10:${minute}:00.000Z`, user_name: 'Rain', reward_title: '點歌', reward_cost: 500, user_input: '' })
  const changed = { id: 'c', type: 'redemption.changed', version: 1, seq: 4, occurredAt: '', source: 'twitch', payload: { id: 'r2' } }

  it('adds a redemption as it comes in, once however often it changes, and those missed while disconnected', async () => {
    mod.acceptAlert(snapshot as never)
    await flushPromises()
    answers['/api/admin/redemptions'] = () => ok({ items: [record('r2', 20), record('r1', 10)] })
    mod.acceptAlert(changed as never)
    mod.acceptAlert(changed as never)
    await flushPromises()
    expect(mod.alertFeed.value.map((a) => a.id)).toEqual(['a1', 'r1', 'a2', 'r2'])
    expect(mod.alertFeed.value.at(-1)).toMatchObject({ kind: 'redemption', title: 'Rain 兌換了「點歌」', cost: 500, simulated: false })
    expect(client.GET.mock.calls.find(([path]) => path === '/api/admin/redemptions')![1].params.query.from).toBe('2026-11-29T10:00:00.000Z')
    answers['/api/admin/redemptions'] = () => ok({ items: [record('r3', 30)] })
    mod.acceptAlert(snapshot as never)
    await flushPromises()
    expect(mod.alertFeed.value.at(-1)!.id).toBe('r3')
  })

  it('says when redemptions could not be read, and tries again at the next status', async () => {
    mod.acceptAlert(snapshot as never)
    await flushPromises()
    answers['/api/admin/redemptions'] = () => Promise.reject(new Error('offline'))
    mod.acceptAlert(changed as never)
    await flushPromises()
    expect(mod.alertHistoryFailed.value).toBe(true)
    answers['/api/admin/redemptions'] = () => ok({ items: [record('r2', 20)] })
    mod.acceptAlert(status('live', '2026-11-29T10:00:00.000Z') as never)
    await flushPromises()
    expect(mod.alertHistoryFailed.value).toBe(false)
    expect(mod.alertFeed.value.at(-1)!.id).toBe('r2')
  })

  it('keeps a failed read failed when an older one answers after it', async () => {
    mod.acceptAlert(snapshot as never)
    await flushPromises()
    let answer!: (r: unknown) => void
    answers['/api/admin/redemptions'] = () => new Promise((r) => (answer = r))
    mod.acceptAlert(changed as never)
    answers['/api/admin/redemptions'] = () => Promise.reject(new Error('offline'))
    mod.acceptAlert(changed as never)
    await flushPromises()
    answer(ok({ items: [record('r1', 10)] }))
    await flushPromises()
    expect(mod.alertHistoryFailed.value).toBe(true)
    // So the next status fetches the one it missed.
    answers['/api/admin/redemptions'] = () => ok({ items: [record('r2', 20)] })
    mod.acceptAlert(status('live', '2026-11-29T10:00:00.000Z') as never)
    await flushPromises()
    expect(mod.alertHistoryFailed.value).toBe(false)
    expect(mod.alertFeed.value.at(-1)!.id).toBe('r2')
  })

  it('says so when a redemption could not be read while the stored events were still coming', async () => {
    let answer!: (r: unknown) => void
    const log = answers['/api/admin/chat/log']!
    answers['/api/admin/chat/log'] = () => new Promise((r) => (answer = r))
    answers['/api/admin/redemptions'] = () => Promise.reject(new Error('offline'))
    mod.acceptAlert(snapshot as never)
    mod.acceptAlert(changed as never)
    await flushPromises()
    answer(await (log as () => unknown)())
    await flushPromises()
    expect(mod.alertHistoryFailed.value).toBe(true)
  })

  it('fetches what was redeemed while disconnected, also when the stored events were still coming', async () => {
    let answer!: (r: unknown) => void
    const log = answers['/api/admin/chat/log']!
    answers['/api/admin/chat/log'] = () => new Promise((r) => (answer = r))
    mod.acceptAlert(snapshot as never)
    answers['/api/admin/redemptions'] = () => ok({ items: [record('r2', 20)] })
    mod.acceptAlert(snapshot as never)
    answer(await log())
    await flushPromises()
    expect(mod.alertFeed.value.map((a) => a.id)).toEqual(['a1', 'r1', 'a2', 'r2'])
    expect(mod.alertHistoryFailed.value).toBe(false)
  })

  it('does not say so for a failed read that a later one made good while the stored events were coming', async () => {
    let answer!: (r: unknown) => void
    let refuse!: (e: Error) => void
    const log = answers['/api/admin/chat/log']!
    answers['/api/admin/chat/log'] = () => new Promise((r) => (answer = r))
    mod.acceptAlert(snapshot as never)
    answers['/api/admin/redemptions'] = () => new Promise((_, no) => (refuse = no))
    mod.acceptAlert(changed as never)
    answers['/api/admin/redemptions'] = () => ok({ items: [record('r2', 20)] })
    mod.acceptAlert(changed as never)
    await flushPromises()
    refuse(new Error('offline'))
    await flushPromises()
    answer(await log())
    await flushPromises()
    expect(mod.alertHistoryFailed.value).toBe(false)
  })

  it('keeps the follows and subs through a run of redemptions', async () => {
    mod.acceptAlert(received('a1', '2026-11-29T10:01:00.000Z', 'Fish') as never)
    for (const batch of [0, 1]) {
      answers['/api/admin/redemptions'] = () => ok({ items: Array.from({ length: 100 }, (_, i) => record(`r${batch}-${i}`, 10 + batch)) })
      mod.acceptAlert(changed as never)
      await flushPromises()
    }
    expect(mod.alertFeed.value).toHaveLength(101)
    expect(mod.alertFeed.value[0]!.id).toBe('a1')
  })
})
