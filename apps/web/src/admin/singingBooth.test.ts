// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { defineComponent, ref } from 'vue'
import { client } from './api'
import { shareModules } from './features'
import { useSingingBooth } from './singingBooth'

const modules = [{ id: 'singing-booth', enabled: true, closed: false }]
beforeEach(() => {
  vi.useFakeTimers()
  shareModules(modules as never)
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    Promise.resolve({
      data: path === '/api/admin/modules' ? modules : { address: '127.0.0.1:8765', connected: true, requests: [] },
      response: new Response(null, { status: 200 }),
    })) as never)
})
afterEach(() => {
  shareModules([])
  vi.restoreAllMocks()
  vi.useRealTimers()
})

it('reads the booth only while shown, and keeps what it read while hidden', async () => {
  const shown = ref(false)
  let booth!: ReturnType<typeof useSingingBooth>
  const w = mount(defineComponent({ setup: () => ((booth = useSingingBooth(() => shown.value)), () => null) }))
  const reads = () => (vi.mocked(client.GET).mock.calls as unknown[][]).filter(([p]) => p === '/api/admin/singing-booth').length
  await vi.advanceTimersByTimeAsync(11_000)
  expect(reads()).toBe(0)
  shown.value = true
  await flushPromises()
  expect(reads()).toBe(1)
  expect(booth.connected.value).toBe(true)
  await vi.advanceTimersByTimeAsync(5_000)
  expect(reads()).toBe(2)
  shown.value = false
  await vi.advanceTimersByTimeAsync(11_000)
  expect(reads()).toBe(2)
  expect(booth.overview.value?.address).toBe('127.0.0.1:8765')
  w.unmount()
})
