// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { useDrawer } from './drawer'
import { shareModules } from './features'
import { HOME_DRAWER } from './homeDrawer'
import SongsDrawer from './SongsDrawer.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const song = (id: string) => ({ id, song_id: id, title: `歌 ${id}`, artist: '', viewer: null, key_shift: 0 })

enableAutoUnmount(afterEach)
afterEach(async () => {
  await useDrawer().close()
  shareModules([])
  vi.restoreAllMocks()
})

it('takes the focus off 唱完了, so that the next Enter does not finish the song that comes on', async () => {
  const queue = ['a', 'b', 'c'].map(song)
  const answer = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    answer(path === '/api/admin/modules' ? [] : { singing: queue[0], queued: queue.slice(1), reviews: [], sung: [], unsettled: [] })) as never)
  const post = vi.spyOn(client, 'POST').mockImplementation((() => {
    queue.shift()
    return answer(undefined)
  }) as never)
  const w = mount(SongsDrawer, {
    props: { title: '點歌', changed: 0 },
    global: {
      plugins: [testRouter(), i18n, OpenVue],
      provide: { [HOME_DRAWER as symbol]: { notice: ref(), busy: ref(false), run: vi.fn(), notify: vi.fn(), failed: vi.fn() } },
      stubs: { AppDrawer: { template: '<div><slot name="now" /></div>' } },
    },
    attachTo: document.body,
  })
  await useDrawer().open('songs')
  await flushPromises()
  const finish = () => w.get<HTMLElement>('[data-singing] button')
  // The second press of a double click does nothing.
  await finish().trigger('click', { detail: 2 })
  expect(post).not.toHaveBeenCalled()
  finish().element.focus()
  await finish().trigger('click', { detail: 1 })
  await flushPromises()
  expect(post).toHaveBeenCalledExactlyOnceWith('/api/admin/song-requests/finish', { body: { id: 'a' } })
  expect(w.get('[data-singing]').text()).toContain('歌 b')
  expect(document.activeElement).toBe(w.get('[role="group"]').element)
  expect(document.activeElement?.getAttribute('aria-label')).toBe(t('songs.now'))
})

it('shows the KEY and who asked for the song on now, and opens it in 練唱台 only once its accompaniment is ready', async () => {
  const booth = [{ id: 'singing-booth', enabled: true, closed: false }]
  shareModules(booth as never)
  const answer = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
  const board = {
    singing: { ...song('a'), artist: '歌手', viewer: '小魚', key_shift: -2 },
    queued: [{ ...song('b'), viewer: '阿明' }],
    reviews: [song('r')],
    sung: [],
    unsettled: [],
  }
  let state = 'missing'
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    answer(path === '/api/admin/modules' ? booth : path === '/api/admin/singing-booth' ? { connected: true, requests: [{ id: 'a', state }] } : board)) as never)
  const post = vi.spyOn(client, 'POST').mockImplementation(((path: string) => {
    if (path.endsWith('/prepare')) state = 'ready'
    return answer(path.endsWith('/prepare') ? { refused: [{ id: 'a', reason: '練唱台說不行' }] } : undefined)
  }) as never)
  const notify = vi.fn()
  const w = mount(SongsDrawer, {
    props: { title: '點歌', changed: 0 },
    global: {
      plugins: [testRouter(), i18n, OpenVue],
      provide: { [HOME_DRAWER as symbol]: { notice: ref(), busy: ref(false), run: vi.fn(), notify, failed: vi.fn() } },
      stubs: { AppDrawer: { template: '<div><slot name="now" /></div>' } },
    },
    attachTo: document.body,
  })
  await useDrawer().open('songs')
  await flushPromises()
  const now = w.get('[data-singing]')
  expect(now.text()).toContain('歌手 · KEY −2 · @小魚')
  expect(w.get('ol').text()).toContain('@阿明')
  expect(w.get('a.reviews').text()).toBe(t('songs.reviewsWaiting', { n: 1 }))
  const practice = () => now.findAll('button').find((b) => b.text() === t('singingBooth.practice'))!
  expect(practice().attributes('disabled')).toBeDefined()

  const prepare = now.get<HTMLElement>('[data-booth-state="missing"]')
  prepare.element.focus()
  await prepare.trigger('click')
  await flushPromises()
  // What the booth refused is said in its own words; the button that went leaves the focus on the song.
  expect(notify).toHaveBeenLastCalledWith('練唱台說不行', true)
  expect(document.activeElement).toBe(w.get('[role="group"]').element)

  await practice().trigger('click')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith('/api/admin/singing-booth/open', { body: { request_id: 'a', song_id: 'a' } })
  expect(notify).toHaveBeenLastCalledWith(t('songs.practicingKey', { title: '歌 a', key: 'KEY −2' }), false)
})
