// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import FeatureOffPage from './FeatureOffPage.vue'
import { FEATURES, useModules } from './features'
import { tabPage } from './tabs'
import { testRouter } from './testRouter'

const t = i18n.global.t

it("says the feature is off and leads to its row in settings, focusing the notice", async () => {
  const router = testRouter()
  await router.push('/commands')
  const bot = FEATURES.find((f) => f.id === 'bot')!
  const wrapper = mount(FeatureOffPage, { props: { feature: bot }, global: { plugins: [router, i18n, PrimeVue] }, attachTo: document.body })
  const title = wrapper.get('h1')
  expect(title.text()).toBe(t('features.offPage', { name: t('features.bot.name') }))
  expect(document.activeElement).toBe(title.element)
  await wrapper.get('button').trigger('click')
  await flushPromises()
  expect(router.currentRoute.value.fullPath).toBe('/settings/features#feat-bot')
  wrapper.unmount()
})

afterEach(() => vi.restoreAllMocks())

it("leads a page opened by other features' modules (兌換播放) to the first of them, which has a row", async () => {
  const router = testRouter()
  await router.push('/reward-playback')
  const playback = FEATURES.find((f) => f.id === 'rewardPlayback')!
  const first = FEATURES.find((f) => f.module === playback.openWith![0])!
  const wrapper = mount(FeatureOffPage, { props: { feature: playback }, global: { plugins: [router, i18n, PrimeVue] } })
  expect(wrapper.get('h1').text()).toBe(t('features.offPage', { name: t(tabPage('/reward-playback')!.label) }))
  await wrapper.get('button').trigger('click')
  await flushPromises()
  expect(router.currentRoute.value.hash).toBe(`#feat-${first.id}`)
  wrapper.unmount()
})

it('reads the switches again when the window comes back to the front, so a change made elsewhere shows', async () => {
  const list = (enabled: boolean) => Promise.resolve({ data: [{ id: 'bot', enabled, closed: false }], response: new Response(null, { status: 200 }) })
  const get = vi.spyOn(client, 'GET').mockImplementation((() => list(true)) as never)
  const { hidden } = useModules()
  await flushPromises()
  get.mockImplementation((() => list(false)) as never)
  window.dispatchEvent(new Event('focus'))
  await flushPromises()
  expect(hidden.value.has('/commands')).toBe(true)
})
