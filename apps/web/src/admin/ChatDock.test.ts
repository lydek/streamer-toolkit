// @vitest-environment jsdom
import { flushPromises, shallowMount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { shallowRef } from 'vue'
import { i18n } from '../i18n'
import ChatDock from './ChatDock.vue'
import { testRouter } from './testRouter'

vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))
const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), POST: vi.fn(), PUT: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: () => shallowRef({}),
}))

afterEach(() => vi.unstubAllGlobals())

it('saves a keyboard resize when the key is let go, one write at a time', async () => {
  vi.stubGlobal('matchMedia', () => ({ matches: true, addEventListener() {}, removeEventListener() {} }))
  const answers: (() => void)[] = []
  client.GET.mockImplementation(async (path: string) => ({
    data: path === '/api/admin/chat-dock' ? { open: true, width: 320, side: 'right' } : [],
    response: new Response(),
  }))
  client.PUT.mockImplementation(() => new Promise((done) => answers.push(() => done({ data: {}, response: new Response() }))))
  const wrapper = shallowMount(ChatDock, { global: { plugins: [testRouter(), i18n] } })
  await flushPromises()
  const edge = wrapper.get('.resize')
  const tap = async () => {
    await edge.trigger('keydown', { key: 'ArrowLeft' })
    await edge.trigger('keydown', { key: 'ArrowLeft' })
    await edge.trigger('keyup', { key: 'ArrowLeft' })
  }
  await tap()
  await tap()
  expect(client.PUT).toHaveBeenCalledTimes(1)
  answers[0]()
  await flushPromises()
  expect(client.PUT).toHaveBeenCalledTimes(2)
})
