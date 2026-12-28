// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { defineComponent, h, ref } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { useDrawer } from './drawer'
import { useHomeData } from './homeData'
import { testRouter } from './testRouter'
import ViewersDrawer from './ViewersDrawer.vue'

const t = i18n.global.t
const viewer = (id: string, first_chat = false) => ({ twitch_user_id: id, login: `login_${id}`, display_name: `觀眾${id}`, avatar_url: null, first_seen_at: '2026-11-18T13:32:00Z', first_chat })
const page = (items: unknown[]) => Promise.resolve({ data: { items, matching: items.length, total: 1900 }, response: new Response(null, { status: 200 }) })

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.useFakeTimers({ now: new Date(2026, 10, 18, 23, 59, 30), toFake: ['Date', 'setInterval', 'clearInterval'] })
})
enableAutoUnmount(afterEach)
afterEach(async () => {
  await useDrawer().close()
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('lists who was first seen today, reads again when it opens and every minute, and starts over at midnight', async () => {
  const get = vi.spyOn(client, 'GET').mockImplementation((() => page([viewer('1', true), viewer('2')])) as never)
  const since = () => (get.mock.lastCall as unknown as [string, { params: { query: { new_since: string } } }])[1].params.query.new_since
  const home = ref<ReturnType<typeof useHomeData>>()
  mount(
    defineComponent({
      setup() {
        const data = (home.value = useHomeData(useDrawer(), () => {}))
        return () => h(ViewersDrawer, { title: '觀眾', viewers: data.newViewers.value, onRetry: data.loadNewViewers })
      },
    }),
    { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body },
  )
  useDrawer().open('viewers')
  await flushPromises()
  expect(since()).toBe(new Date(2026, 10, 18).toISOString())
  const rows = () => [...document.querySelectorAll('.new-viewers li')].map((li) => li.textContent)
  expect(rows()).toHaveLength(2)
  expect(rows()[0]).toContain(`觀眾1 ${t('chat.firstChat')}`)
  expect(rows()[1]).not.toContain(t('chat.firstChat'))

  get.mockImplementation((() => page([])) as never)
  vi.advanceTimersByTime(60_000)
  await flushPromises()
  expect(since()).toBe(new Date(2026, 10, 19).toISOString())
  expect(document.body.textContent).toContain(t('viewers.noneNew'))

  get.mockImplementation((() => Promise.resolve({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })) as never)
  vi.advanceTimersByTime(60_000)
  await flushPromises()
  expect(document.querySelector('[role="alert"] > span')?.textContent).toBe(t('viewers.newFailed'))
  get.mockImplementation((() => page([viewer('3')])) as never)
  document.querySelector<HTMLElement>('.load-failed button')!.click()
  await flushPromises()
  expect(rows()).toHaveLength(1)
})
