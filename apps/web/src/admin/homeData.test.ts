// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { defineComponent, h, ref } from 'vue'
import { client } from './api'
import type { useDrawer } from './drawer'
import { useHomeData } from './homeData'
import { rewardDeleted } from './pendingCounts'

enableAutoUnmount(afterEach)
afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
})

const ok = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })

function homeData() {
  let home!: ReturnType<typeof useHomeData>
  mount(
    defineComponent({
      setup() {
        home = useHomeData({ current: ref() } as unknown as ReturnType<typeof useDrawer>, () => {})
        return () => h('div')
      },
    }),
  )
  return home
}

it('keeps the newer feed when an older read answers late', async () => {
  vi.useFakeTimers()
  const answers: ((data: unknown) => void)[] = []
  vi.spyOn(client, 'GET').mockImplementation((() => new Promise((done) => answers.push((d) => done(ok(d)))) as never))
  const home = homeData()
  home.reloadFeedSoon()
  vi.advanceTimersByTime(1000)
  home.reloadFeedSoon()
  vi.advanceTimersByTime(1000)
  expect(answers).toHaveLength(2)
  answers[1]!([{ id: 'newer' }])
  await flushPromises()
  answers[0]!([{ id: 'older' }])
  await flushPromises()
  expect(home.feed.value).toEqual({ state: 'ready', items: [{ id: 'newer' }] })
})

it("reads the waiting redemptions again when which rewards are the toolkit's changes", async () => {
  let total = 5
  const get = vi.spyOn(client, 'GET').mockImplementation((() => Promise.resolve(ok({ items: [], total, failed_writes: 0 }))) as never)
  const home = homeData()
  await home.loadUnfulfilled()
  expect(home.unfulfilled.value).toMatchObject({ state: 'ready', total: 5 })
  // A reward deleted here: its redemptions are not the toolkit's any more.
  total = 1
  get.mockClear()
  rewardDeleted()
  await flushPromises()
  expect(get).toHaveBeenCalledWith('/api/admin/redemptions', { params: { query: expect.objectContaining({ status: 'unfulfilled', managed: true }) } })
  expect(home.unfulfilled.value).toMatchObject({ state: 'ready', total: 1 })
})

it('keeps the newer sound library when an older read answers late', async () => {
  const answers: ((data: unknown) => void)[] = []
  vi.spyOn(client, 'GET').mockImplementation((() => new Promise((done) => answers.push((d) => done(ok(d)))) as never))
  const home = homeData()
  void home.loadSounds()
  void home.loadSounds()
  answers[1]!({ sounds: [{ id: 'newer' }] })
  await flushPromises()
  answers[0]!({ sounds: [{ id: 'older' }] })
  await flushPromises()
  expect(home.sounds.value).toEqual({ state: 'ready', items: [{ id: 'newer' }] })
})
