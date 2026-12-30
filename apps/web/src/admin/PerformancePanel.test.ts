// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import PerformancePanel from './PerformancePanel.vue'

const t = i18n.global.t

enableAutoUnmount(afterEach)
afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
})

const sample = (obs: object | null, warning = false) => ({
  cpu_percent: 12.5,
  memory_used_mb: 8000,
  memory_total_mb: 16000,
  app_cpu_percent: 1.2,
  app_memory_mb: 180,
  obs,
  warning,
})
const answer = (data: unknown) =>
  vi.spyOn(client, 'GET').mockResolvedValue({ data, response: new Response(null, { status: 200 }) } as never)

it('shows — for OBS while it is not connected and the rest as usual', async () => {
  answer(sample(null))
  const wrapper = mount(PerformancePanel, { global: { plugins: [i18n] } })
  await flushPromises()
  expect(wrapper.text()).toContain('12.5%')
  expect(wrapper.text()).toContain(t('performance.memoryOf', { used: 7.8, total: 15.6 }))
  // CPU, memory, OBS CPU, dropped frames, bitrate, this app.
  expect(wrapper.findAll('dd').slice(2, 5).map((d) => d.text())).toEqual(['—', `— ${t('performance.droppedWindow')}`, '—'])
  expect(wrapper.find('[role="alert"]').exists()).toBe(false)
})

it('warns when more than 5 % of frames dropped in the last minute', async () => {
  answer(sample({ cpu_percent: 4, dropped_percent: 6.25, bitrate_kbps: 6000 }, true))
  const wrapper = mount(PerformancePanel, { global: { plugins: [i18n] } })
  await flushPromises()
  expect(wrapper.get('[role="alert"]').text()).toBe(t('performance.warning', { n: '6.3' }))
  expect(wrapper.text()).toContain(t('performance.kbps', { n: '6,000' }))
})

it('sends no new read while the last one has not answered', async () => {
  vi.useFakeTimers()
  let answer!: () => void
  const get = vi.spyOn(client, 'GET').mockImplementation(
    (() =>
      new Promise((done) => {
        answer = () => done({ data: sample(null), response: new Response(null, { status: 200 }) })
      })) as never,
  )
  mount(PerformancePanel, { global: { plugins: [i18n] } })
  vi.advanceTimersByTime(6000)
  expect(get).toHaveBeenCalledTimes(1)
  answer()
  await flushPromises()
  vi.advanceTimersByTime(2000)
  expect(get).toHaveBeenCalledTimes(2)
})

it('reads again after a failed read', async () => {
  vi.useFakeTimers()
  const get = vi.spyOn(client, 'GET').mockRejectedValue(new Error('down'))
  mount(PerformancePanel, { global: { plugins: [i18n] } })
  await flushPromises()
  vi.advanceTimersByTime(2000)
  expect(get).toHaveBeenCalledTimes(2)
})

it('stops reading once it is gone, also with an answer still on its way', async () => {
  vi.useFakeTimers()
  let answer!: () => void
  const get = vi.spyOn(client, 'GET').mockImplementation(
    (() => new Promise((done) => (answer = () => done({ data: null, response: new Response(null, { status: 200 }) })))) as never,
  )
  mount(PerformancePanel, { global: { plugins: [i18n] } }).unmount()
  answer()
  await flushPromises()
  vi.advanceTimersByTime(6000)
  expect(get).toHaveBeenCalledTimes(1)
})

it('stops reading once it is gone, also with both the first numbers and the next sample waited for', async () => {
  vi.useFakeTimers()
  const answers: (() => void)[] = []
  const get = vi.spyOn(client, 'GET').mockImplementation(
    (() => new Promise((done) => answers.push(() => done({ data: null, response: new Response(null, { status: 200 }) })))) as never,
  )
  const wrapper = mount(PerformancePanel, { global: { plugins: [i18n] } })
  await vi.advanceTimersByTimeAsync(1800)
  answers[0]!()
  await vi.advanceTimersByTimeAsync(200)
  answers[1]!()
  await vi.advanceTimersByTimeAsync(0)
  wrapper.unmount()
  await vi.advanceTimersByTimeAsync(6000)
  expect(get).toHaveBeenCalledTimes(2)
})

it('reads nothing while the window is hidden', async () => {
  vi.useFakeTimers()
  const get = answer(sample(null))
  const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true)
  mount(PerformancePanel, { global: { plugins: [i18n] } })
  await vi.advanceTimersByTimeAsync(6000)
  expect(get).not.toHaveBeenCalled()
  hidden.mockReturnValue(false)
  await vi.advanceTimersByTimeAsync(2000)
  expect(get).toHaveBeenCalledTimes(1)
})

it('keeps the numbers on screen while the Host starts reading them again', async () => {
  vi.useFakeTimers()
  const get = answer(sample(null))
  const wrapper = mount(PerformancePanel, { global: { plugins: [i18n] } })
  await vi.advanceTimersByTimeAsync(0)
  get.mockResolvedValue({ data: null, response: new Response(null, { status: 200 }) } as never)
  await vi.advanceTimersByTimeAsync(2000)
  expect(get).toHaveBeenCalledTimes(2)
  expect(wrapper.text()).toContain('12.5%')
  await vi.advanceTimersByTimeAsync(500)
  expect(get).toHaveBeenCalledTimes(3)
})
