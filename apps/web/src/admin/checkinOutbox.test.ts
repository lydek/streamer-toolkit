// @vitest-environment jsdom
import { flushPromises } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, ref } from 'vue'

const { client } = vi.hoisted(() => ({ client: { GET: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const ok = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
const reads = () => client.GET.mock.calls.filter(([path]) => path === '/api/admin/checkin/outbox').length
const empty = { pending: 0, oldest_pending_at: null, dead_letters: [] }
const failed = { pending: 0, oldest_pending_at: null, dead_letters: [{ event_id: 'e1' }] }
const pushed = (payload: unknown) => ({ id: 'o', type: 'checkin.outbox', version: 1, seq: 9, occurredAt: '', source: 'system', payload })

// The outbox is shared module state: each test starts with a fresh module.
let mod: typeof import('./checkinOutbox')
beforeEach(async () => {
  vi.resetModules()
  vi.useFakeTimers()
  client.GET.mockReset()
  client.GET.mockResolvedValue(ok(empty))
  mod = await import('./checkinOutbox')
})
afterEach(() => vi.useRealTimers())

describe('useCheckinOutbox', () => {
  it('reads once however many readers there are, never asks again, and every reader follows what is pushed', async () => {
    const settings = effectScope()
    const drawer = effectScope()
    const a = settings.run(() => mod.useCheckinOutbox())!
    const b = drawer.run(() => mod.useCheckinOutbox())!
    await flushPromises()
    expect(reads()).toBe(1)
    await vi.advanceTimersByTimeAsync(60_000)
    expect(reads()).toBe(1)
    mod.acceptOutbox(pushed(failed) as never)
    expect(a.outbox.value).toEqual(failed)
    expect(b.outbox.value).toEqual(failed)
    // The admin socket's snapshot (after a reconnect too) carries it as well.
    mod.acceptOutbox({ type: 'snapshot', version: 1, seq: 10, payload: { 'checkin.outbox': [pushed(empty)] } } as never)
    expect(a.outbox.value).toEqual(empty)
    settings.stop()
    drawer.stop()
  })

  it('reads only once wanted (home, while the check-in module is on)', async () => {
    const on = ref(false)
    const home = effectScope()
    const { outbox } = home.run(() => mod.useCheckinOutbox(() => on.value))!
    await vi.advanceTimersByTimeAsync(4000)
    expect(reads()).toBe(0)
    client.GET.mockResolvedValue(ok(failed))
    on.value = true
    await nextTick()
    await flushPromises()
    expect(outbox.value?.dead_letters).toHaveLength(1)
    home.stop()
  })

  it('a pushed outbox wins over a read that was already on its way', async () => {
    let answerOld!: (v: unknown) => void
    client.GET.mockReturnValueOnce(new Promise((r) => (answerOld = r)))
    const scope = effectScope()
    const { outbox } = scope.run(() => mod.useCheckinOutbox(() => false))!
    const old = mod.loadOutbox()
    mod.acceptOutbox(pushed(empty) as never)
    answerOld(ok(failed))
    await old
    expect(outbox.value).toEqual(empty)
    scope.stop()
  })

  it('a fresh read after a change wins over a read that was already on its way', async () => {
    let answerOld!: (v: unknown) => void
    client.GET.mockReturnValueOnce(new Promise((r) => (answerOld = r))).mockResolvedValueOnce(ok(empty))
    const scope = effectScope()
    const { outbox } = scope.run(() => mod.useCheckinOutbox(() => false))!
    const old = mod.loadOutbox()
    await mod.loadOutbox(true)
    expect(outbox.value).toEqual(empty)
    answerOld(ok(failed))
    await old
    expect(outbox.value).toEqual(empty)
    scope.stop()
  })
})
