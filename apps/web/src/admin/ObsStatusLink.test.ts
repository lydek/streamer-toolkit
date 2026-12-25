// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import ObsStatusLink from './ObsStatusLink.vue'
import { setObsConnected } from './status'
import { testRouter } from './testRouter'

const t = i18n.global.t
const ok = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
const sources = (connected: boolean) => ({ connected, local: true, live_scene: 'Game', scenes: ['Game'], sources: [{ name: 'Chat', overlay: '/overlay/chat/', scenes: ['Game'] }] })

afterEach(() => {
  setObsConnected(undefined)
  vi.useRealTimers()
  vi.restoreAllMocks()
})

it('reads again while OBS is up but the last read is not, until one shows it, so the link never stays hidden', async () => {
  vi.useFakeTimers()
  // The first read is from before OBS came up, the next one fails, then one sees OBS.
  const reads = [ok(sources(false)), Promise.reject(new Error('down')), ok(sources(true))]
  vi.spyOn(client, 'GET').mockImplementation((() => reads.shift() ?? ok(sources(true))) as never)
  setObsConnected(true)
  const wrapper = mount(ObsStatusLink, { props: { overlay: '/overlay/chat/' }, global: { plugins: [testRouter(), i18n] } })
  await flushPromises()
  expect(wrapper.find('a').exists()).toBe(false)
  await vi.advanceTimersByTimeAsync(4000)
  expect(reads).toHaveLength(0)
  expect(wrapper.get('a').text()).toContain(t('obsStatus.in', { n: 1, live: t('obsStatus.withLive') }))
  expect(wrapper.get('a').classes()).toContain('green')
  // OBS goes away: the link says so at once, whatever the last read saw.
  setObsConnected(false)
  await flushPromises()
  expect(wrapper.get('a').text()).toBe(t('obsStatus.offline'))
  expect(wrapper.get('a').classes()).toContain('muted')
  wrapper.unmount()
})
