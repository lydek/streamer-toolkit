// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { defineComponent, h, ref } from 'vue'
import { client } from './api'
import type { useDrawer } from './drawer'
import { useHomeData } from './homeData'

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
