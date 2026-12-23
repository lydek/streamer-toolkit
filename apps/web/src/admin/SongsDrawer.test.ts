// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { useDrawer } from './drawer'
import { HOME_DRAWER } from './homeDrawer'
import SongsDrawer from './SongsDrawer.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const song = (id: string) => ({ id, song_id: id, title: `歌 ${id}`, artist: '', viewer: null })

enableAutoUnmount(afterEach)
afterEach(async () => {
  await useDrawer().close()
  vi.restoreAllMocks()
})

it('takes the focus off 唱完了, so that the next Enter does not finish the song that comes on', async () => {
  const queue = ['a', 'b', 'c'].map(song)
  const answer = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
  vi.spyOn(client, 'GET').mockImplementation((() => answer({ singing: queue[0], queued: queue.slice(1), reviews: [], sung: [], unsettled: [] })) as never)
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
