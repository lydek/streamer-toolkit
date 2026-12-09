// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { defineComponent, h, reactive } from 'vue'
import { client } from './api'
import type { LiveState } from './liveState'
import { useStage } from './stage'

enableAutoUnmount(afterEach)
afterEach(() => vi.restoreAllMocks())

const summary = (endedAt: string | null, peakViewers: number) => ({
  startedAt: '2026-11-21T10:00:00.000Z',
  endedAt,
  endedSinceLaunch: true,
  peakViewers,
  follows: 0,
  subs: 0,
  bits: 0,
  raids: 0,
  redemptions: 0,
  chatMessages: 0,
  firstChats: 0,
  alerts: 0,
})

it('keeps the newer summary when an older read answers late, even with an error', async () => {
  const answers: { ok: (data: unknown) => void; fail: () => void }[] = []
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    path === '/api/admin/stream/summary'
      ? new Promise((done) =>
          answers.push({
            ok: (data) => done({ data, response: new Response(null, { status: 200 }) }),
            fail: () => done({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) }),
          }),
        )
      : Promise.resolve({ data: undefined, response: new Response(null, { status: 200 }) })) as never)
  const live = reactive({
    status: 'open',
    lastSeq: 1,
    stream: { state: 'offline', startedAt: null, viewers: null },
  }) as unknown as LiveState
  let stage!: ReturnType<typeof useStage>
  mount(
    defineComponent({
      setup() {
        stage = useStage({ live: () => live, modules: () => undefined })
        return () => h('div')
      },
    }),
  )
  // The stream goes live while the first read (of the ended session) is still on its way.
  live.stream = { state: 'live', startedAt: '2026-11-21T10:00:00.000Z', viewers: 42 }
  await flushPromises()
  expect(answers).toHaveLength(2)
  answers[1]!.ok(summary(null, 99))
  await flushPromises()
  answers[0]!.ok(summary('2026-11-21T09:00:00.000Z', 1))
  await flushPromises()
  expect(stage.session.value?.peakViewers).toBe(99)

  live.stream = { state: 'offline', startedAt: null, viewers: null }
  await flushPromises()
  live.stream = { state: 'live', startedAt: '2026-11-21T10:00:00.000Z', viewers: 42 }
  await flushPromises()
  expect(answers).toHaveLength(4)
  answers[3]!.ok(summary(null, 100))
  answers[2]!.fail()
  await flushPromises()
  expect(stage.failed.value).toBe('')
  expect(stage.session.value?.peakViewers).toBe(100)
})
