// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import SongRulesPage from './SongRulesPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const fail = (code: string) => Promise.resolve({ error: { code }, response: new Response(null, { status: 400 }) })

const replies = {
  queued: '{觀眾} 點了「{歌名}」',
  review: 'r',
  not_found: 'n',
  several: 's',
  not_open: 'o',
  already_queued: 'a',
  full: 'f',
  too_many: 'm',
  cooldown: 'c',
  blocked: 'b',
}
let rules: { fuzzy: boolean; per_viewer: number; same_song_days: number; blocked: string[] }

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  rules = { fuzzy: true, per_viewer: 2, same_song_days: 3, blocked: ['troll'] }
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      path === '/api/admin/song-list'
        ? { songs: [], categories: [{ id: 'c1', name: '華語', requestable: true, songs: 3 }, { id: 'c2', name: '待練', requestable: false, songs: 1 }] }
        : { rules, replies },
    )) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  toastAdd.mockReset()
})

async function open() {
  const w = mount(SongRulesPage, { global: { plugins: [testRouter(), i18n, PrimeVue] }, attachTo: document.body })
  await flushPromises()
  return w
}

it('saves a switched rule and a changed reply with the whole form', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: unknown }) => ok(body)) as never)
  const w = await open()
  await w.get('[aria-labelledby="sr-fuzzy"]').trigger('click')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', { body: { rules: { ...rules, fuzzy: false }, replies } })
  const reply = w.get('#sr-reply-cooldown')
  await reply.setValue('{歌名} 剛唱過')
  await reply.trigger('blur')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-rules', {
    body: { rules: { ...rules, fuzzy: false }, replies: { ...replies, cooldown: '{歌名} 剛唱過' } },
  })
})

it('adds and removes a blocked viewer, keeping the names the Host saved', async () => {
  // What was sent, as it was then (the page goes on with the same form).
  const sent: string[][] = []
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, { body }: { body: { rules: typeof rules } }) => {
    sent.push([...body.rules.blocked])
    return ok({ ...body, rules: { ...body.rules, blocked: body.rules.blocked.map((n) => n.replace(/^@/, '')) } })
  }) as never)
  const w = await open()
  await w.get('#sr-blocked').setValue(' @小黑 ')
  await w.get('form.add-name').trigger('submit')
  await flushPromises()
  expect(sent.at(-1)).toEqual(['troll', '@小黑'])
  expect(w.findAll('.names li').map((li) => li.text())).toEqual(['troll', '小黑'])
  await w.get(`[aria-label="${t('songRules.unblock', { name: 'troll' })}"]`).trigger('click')
  await flushPromises()
  expect(sent.at(-1)).toEqual(['小黑'])
})

it('opens or closes a category to requests', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok({})) as never)
  const w = await open()
  expect(w.get('[data-category="c1"]').attributes('aria-pressed')).toBe('true')
  await w.get('[data-category="c2"]').trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/song-list/categories/{id}', { params: { path: { id: 'c2' } }, body: { name: '待練', requestable: true } })
})

it('shows why the Host refused and reads the saved rules again', async () => {
  vi.spyOn(client, 'PUT').mockImplementation((() => fail('songs.invalid')) as never)
  const w = await open()
  const get = vi.mocked(client.GET)
  get.mockClear()
  await w.get('[aria-labelledby="sr-fuzzy"]').trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.songs.invalid') }))
  expect(get).toHaveBeenCalledWith('/api/admin/song-rules')
})
