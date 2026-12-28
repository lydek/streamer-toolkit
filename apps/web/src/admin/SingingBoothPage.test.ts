// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import { shareModules } from './features'
import SingingBoothPage from './SingingBoothPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

/** The page's live connection: the last socket opened, to push events into. */
class FakeSocket {
  static last: FakeSocket
  onmessage?: (e: { data: string }) => void
  constructor() {
    FakeSocket.last = this
  }
  close() {}
}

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
  vi.stubGlobal('WebSocket', FakeSocket)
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
  const w = mount(SingingBoothPage, { global: { plugins: [testRouter(), i18n, OpenVue] } })
  await flushPromises()
  return w
}

const button = (w: Awaited<ReturnType<typeof open>>, label: string) => w.findAll('button').find((b) => b.text() === label || b.attributes('aria-label') === label)

it('says that the queue could not be read, and not that it is empty, until the live connection brought it', async () => {
  const answer = vi.mocked(client.GET).getMockImplementation() as unknown as (path: string) => Promise<unknown>
  const refuse: (() => void)[] = []
  const refused = { error: { code: 'songs.storage_failed' }, response: new Response(null, { status: 409 }) }
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    path === '/api/admin/song-requests' ? new Promise((r) => refuse.push(() => r(refused))) : answer(path)) as never)
  const w = await open()
  const changed = async () => {
    FakeSocket.last.onmessage!({ data: JSON.stringify({ type: 'songs.changed', id: 'e', version: 1, seq: 2, occurredAt: '', source: 'system', payload: {} }) })
    await flushPromises()
  }
  // Asked again before the first answer, and neither read is good.
  await changed()
  expect(w.text()).not.toContain(t('songs.emptyQueue'))
  refuse.forEach((r) => r())
  await flushPromises()
  expect(w.text()).not.toContain(t('songs.emptyQueue'))
  expect(w.get('[role="alert"] span').text()).toBe(errorMessage('songs.storage_failed'))

  vi.mocked(client.GET).mockImplementation(answer as never)
  await changed()
  expect(w.find('[role="alert"]').exists()).toBe(false)
  expect(w.get('[data-request="r1"]').text()).toContain('晴天')
})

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
