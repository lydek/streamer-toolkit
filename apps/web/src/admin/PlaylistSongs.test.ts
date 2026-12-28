// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { shallowRef, watch } from 'vue'
import { i18n } from '../i18n'
import { playlistSaver } from './playlistSongs'
import PlaylistSongs from './PlaylistSongs.vue'
import { client } from './api'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client: { PUT: vi.fn() } }))
enableAutoUnmount(afterEach)

const track = (id: string) => ({ id, title: id, duration_ms: 1000, missing: false })
const playlist = (tracks: string[]) => ({ id: 'p', name: 'P', tracks })
let saved: string[]
/** Whether the list can be read again after a change. */
let readable = true
const onError = vi.fn()

function songs() {
  saved = ['A', 'B', 'C']
  const library = shallowRef({ playlists: [playlist(saved)] }) as unknown as Parameters<typeof playlistSaver>[0]
  const read = async () => {
    await new Promise((r) => setTimeout(r))
    if (readable) library.value = { ...library.value!, playlists: [playlist(saved)] as never }
  }
  const save = playlistSaver(library, read, onError)
  const w = mount(PlaylistSongs, {
    props: { playlist: playlist(saved) as never, tracks: saved.map(track) as never, save: (edit) => save.songs('p', edit) },
    global: { plugins: [i18n, OpenVue], stubs: { AddSongs: true } },
    attachTo: document.body,
  })
  watch(library, (now) => w.setProps({ playlist: now!.playlists[0]! }), { flush: 'sync' })
  const press = (id: string, act: string) => w.get(`[data-song="${id}"] ${act}`).trigger('click')
  return { w, press, save, library }
}
const put = vi.mocked(client.PUT) as unknown as ReturnType<typeof vi.fn>

it('starts each change from what the one before left', async () => {
  put.mockImplementation((_: string, init: { body: { tracks: string[] } }) => {
    saved = init.body.tracks
    return Promise.resolve({ response: new Response(null, { status: 204 }) })
  })
  const { press } = songs()
  // All before the first is read back.
  void press('A', '[data-act=down]')
  void press('C', '[data-act=up]')
  void press('B', '.remove')
  await vi.waitFor(() => expect(saved).toEqual(['C', 'A']))
  expect(put).toHaveBeenLastCalledWith('/api/admin/music/playlists/{id}/tracks', {
    params: { path: { id: 'p' } },
    body: { tracks: ['C', 'A'] },
  })
  await flushPromises()
})

it('never undoes a song put into the playlist from the library while a change waits', async () => {
  put.mockImplementation((path: string, init: { params: { path: { id: string } }; body: { tracks: string[] } }) => {
    saved = path.endsWith('/tracks') ? init.body.tracks : [...saved, init.params.path.id]
    return Promise.resolve({ response: new Response(null, { status: 204 }) })
  })
  const { press, save, library } = songs()
  void press('A', '.remove')
  void save.playlists('D', ['p'])
  void press('B', '.remove')
  await save.songs('p', (ids) => ids)
  expect(saved).toEqual(['C', 'D'])
  expect(library.value!.playlists[0]!.tracks).toEqual(['C', 'D'])
})

it('removes one song for a double click', async () => {
  put.mockImplementation((_: string, init: { body: { tracks: string[] } }) => {
    saved = init.body.tracks
    return Promise.resolve({ response: new Response(null, { status: 204 }) })
  })
  const { w } = songs()
  const first = () => w.get('[data-song] .remove')
  await first().trigger('click', { detail: 1 })
  await vi.waitFor(() => expect(w.findAll('[data-song]')).toHaveLength(2))
  await first().trigger('click', { detail: 2 })
  await flushPromises()
  expect(saved).toEqual(['B', 'C'])
})

it('never brings a removed song back, with the list unreadable and the playlist closed meanwhile', async () => {
  const sent: string[][] = []
  put.mockImplementation((_: string, init: { body: { tracks: string[] } }) => {
    sent.push((saved = init.body.tracks))
    return Promise.resolve({ response: new Response(null, { status: 204 }) })
  })
  readable = false
  const { w, press } = songs()
  void press('A', '.remove')
  void press('B', '.remove')
  w.unmount()
  await vi.waitFor(() => expect(sent).toEqual([['B', 'C'], ['C']]))
  readable = true
})

it('leaves the focus where it was moved to while a song was on its way', async () => {
  put.mockImplementation((_: string, init: { body: { tracks: string[] } }) => {
    saved = init.body.tracks
    return Promise.resolve({ response: new Response(null, { status: 204 }) })
  })
  const { w, press } = songs()
  const order = () => w.findAll('[data-song]').map((r) => r.attributes('data-song'))
  const down = w.get<HTMLElement>('[data-song="A"] [data-act=down]')
  down.element.focus()
  await press('A', '[data-act=down]')
  await vi.waitFor(() => expect(order()).toEqual(['B', 'A', 'C']))
  await flushPromises()
  expect(document.activeElement).toBe(down.element)

  const elsewhere = w.get<HTMLElement>('button').element
  void press('A', '[data-act=down]')
  elsewhere.focus()
  await vi.waitFor(() => expect(order()).toEqual(['B', 'C', 'A']))
  await flushPromises()
  expect(document.activeElement).toBe(elsewhere)
})

it('says a refused change and shows the list as saved', async () => {
  put.mockImplementation(() =>
    Promise.resolve({ error: { code: 'music.save_failed' }, response: new Response(null, { status: 500 }) }),
  )
  const { w, press } = songs()
  await press('A', '.remove')
  await vi.waitFor(() => expect(onError).toHaveBeenCalled())
  await flushPromises()
  expect(w.findAll('[data-song]').map((r) => r.attributes('data-song'))).toEqual(['A', 'B', 'C'])
})

it('keeps the drop line while the pointer moves over the parts of a row', async () => {
  const { w } = songs()
  const row = w.get('[data-song="B"]')
  await w.get('[data-song="A"]').trigger('dragstart')
  await row.trigger('dragover')
  await row.get('.title').trigger('dragleave', { relatedTarget: row.get('.n').element })
  expect(row.classes().join()).toContain('drop-')
  await row.trigger('dragleave', { relatedTarget: document.body })
  expect(row.classes().join()).not.toContain('drop-')
})
