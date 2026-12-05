// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import { shareModules } from './features'
import SingingBoothPage from './SingingBoothPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const request = (id: string, title: string, artist = '') => ({
  id,
  song_id: `s-${id}`,
  title,
  artist,
  viewer: null,
  by_hand: false,
  points: false,
  random: false,
  requested_at: '2026-11-28T12:00:00.000000Z',
  finished_at: null,
})
let booth: { address: string; connected: boolean; requests: { id: string; state: string }[] }

beforeEach(() => {
  vi.stubGlobal('WebSocket', class {
    close() {}
  })
  const modules = [{ id: 'singing-booth', enabled: true, closed: false }]
  shareModules(modules as never)
  booth = {
    address: '127.0.0.1:8765',
    connected: true,
    requests: [
      { id: 'r1', state: 'ready' },
      { id: 'r2', state: 'missing' },
    ],
  }
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      path === '/api/admin/singing-booth'
        ? booth
        : path === '/api/admin/modules'
          ? modules
          : { singing: request('r1', '晴天', '周杰倫'), queued: [request('r2', '告白氣球')], sung: [], reviews: [] },
    )) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  shareModules([])
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  toastAdd.mockReset()
})

async function open() {
  const w = mount(SingingBoothPage, { global: { plugins: [testRouter(), i18n, PrimeVue] } })
  await flushPromises()
  return w
}

const button = (w: Awaited<ReturnType<typeof open>>, label: string) => w.findAll('button').find((b) => b.text() === label || b.attributes('aria-label') === label)

it('lists the song being sung and the queue with their accompaniments, and opens the booth in its own window', async () => {
  const post = vi.spyOn(client, 'POST').mockImplementation(((path: string) => ok(path.endsWith('/prepare') ? { refused: [] } : undefined)) as never)
  const w = await open()
  expect(w.text()).toContain(t('singingBooth.connectedAt', { address: '127.0.0.1:8765' }))
  expect(w.get('[data-request="r1"]').text()).toContain('晴天')
  expect(w.get('[data-request="r1"] [data-booth-state]').text()).toBe(t('singingBooth.state.ready'))
  await w.get('[data-request="r2"] [data-booth-state]').trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/singing-booth/prepare', { body: { ids: ['r2'] } })
  await button(w, t('singingBooth.openOwn'))!.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/singing-booth/window')
  // Never embedded: no frame of the booth's screen here.
  expect(w.find('iframe').exists()).toBe(false)
})

it('says the booth is not connected and still lists the queue', async () => {
  booth = { address: '127.0.0.1:8765', connected: false, requests: [] }
  const w = await open()
  expect(w.get('[role="status"]').text()).toContain(t('singingBooth.offBody'))
  expect(button(w, t('singingBooth.openOwn'))!.attributes('disabled')).toBeDefined()
  expect(w.get('[data-request="r2"]').text()).toContain('告白氣球')
  expect(w.find('[data-booth-state]').exists()).toBe(false)
})
