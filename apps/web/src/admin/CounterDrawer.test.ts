// @vitest-environment jsdom
import { afterEach, expect, it, vi } from 'vitest'
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { i18n } from '../i18n'
import { client } from './api'
import CounterDrawer from './CounterDrawer.vue'
import { useDrawer } from './drawer'
import { testRouter } from './testRouter'

vi.mock('./homeDrawer', () => ({ useHomeDrawer: () => ({ failed: () => {}, notice: undefined }), HOME_DRAWER: Symbol('test') }))
enableAutoUnmount(afterEach)
afterEach(async () => {
  await useDrawer().close()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('names the first counter with a chat command, and says nothing without one', async () => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  let list: unknown[] = [{ id: 'c1', name: '死亡次數', command: '' }, { id: 'c2', name: '抽獎次數', command: '抽獎' }]
  vi.spyOn(client, 'GET').mockImplementation((() => Promise.resolve({ data: list, response: new Response(null, { status: 200 }) })) as never)
  mount(CounterDrawer, {
    props: { title: '計數器', counters: [{ id: 'c1', name: '死亡次數', value: 3 }] as never },
    global: { plugins: [testRouter(), i18n, OpenVue], stubs: { ObsStatusLink: true } },
    attachTo: document.body,
  })
  await useDrawer().open('counter')
  await flushPromises()
  expect(document.body.textContent).toContain('在聊天室打 !抽獎，「抽獎次數」也會加一。')
  await useDrawer().close()
  list = [{ id: 'c1', name: '死亡次數', command: '' }]
  await useDrawer().open('counter')
  await flushPromises()
  expect(document.body.textContent).toContain('死亡次數')
  expect(document.body.textContent).not.toContain('在聊天室打')
})
