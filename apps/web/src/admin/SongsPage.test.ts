// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import Select from 'openvue/select'
import { shareModules } from './features'
import SongsPage from './SongsPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

/** The page's live connection: the last socket opened, to push events into. */
class FakeSocket {
  static last: FakeSocket
  onmessage?: (e: { data: string }) => void
  onclose?: () => void
  constructor() {
    FakeSocket.last = this
  }
  close() {}
}

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const fail = (code: string) => Promise.resolve({ error: { code }, response: new Response(null, { status: 409 }) })

const request = (id: string, title: string, more: object = {}) => ({
  id,
  song_id: `s-${id}`,
  title,
  artist: '',
  viewer: null,
  by_hand: false,
  points: false,
  cost: null,
  random: false,
  requested_at: '2026-11-28T12:00:00.000000Z',
  started_at: null,
  finished_at: null,
  key_shift: 0,
  ...more,
})
let board: { singing: unknown; queued: unknown[]; sung: unknown[]; reviews: unknown[]; unsettled: unknown[] }
let rules: unknown = { rules: { random_days: 7 }, replies: {} }
let booth: { address: string; connected: boolean; requests: { id: string; state: string }[] }

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.stubGlobal('WebSocket', FakeSocket)
  board = {
    singing: request('r1', '晴天', { artist: '周杰倫', viewer: '小魚' }),
    queued: [
      request('r2', '小幸運', { artist: '田馥甄', viewer: '橘子', points: true }),
      request('r3', '告白氣球', { random: true }),
    ],
    sung: [request('r0', '稻香', { finished_at: '2026-11-28T13:18:00.000000Z' })],
    reviews: [],
    unsettled: [],
  }
  rules = { rules: { random_days: 7 }, replies: {} }
  booth = { address: '127.0.0.1:8765', connected: false, requests: [] }
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      path === '/api/admin/song-list'
        ? { songs: [{ id: 's9', title: '倒數', artist: '鄧紫棋', category_id: null, youtube_url: null, last_sung_at: null, request_count: 0 }], categories: [] }
        : path === '/api/admin/modules'
          ? []
          : path === '/api/admin/singing-booth'
            ? booth
            : path === '/api/admin/song-rules'
              ? rules
              : board,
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
  const w = mount(SongsPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}

const button = (w: Awaited<ReturnType<typeof open>>, label: string) => w.findAll('button').find((b) => b.text() === label || b.attributes('aria-label') === label)!

it('takes the load error away once the live connection brought the board and the song list again', async () => {
  const answer = vi.mocked(client.GET).getMockImplementation()!
  vi.mocked(client.GET).mockImplementation(((path: string) => (path === '/api/admin/song-list' ? fail('songs.storage_failed') : (answer as (path: string) => unknown)(path))) as never)
  const w = await open()
  expect(w.get('[role="alert"]').text()).toContain(errorMessage('songs.storage_failed'))
  const changed = async () => {
    FakeSocket.last.onmessage!({ data: JSON.stringify({ type: 'songs.changed', id: 'e', version: 1, seq: 2, occurredAt: '', source: 'system', payload: {} }) })
    await flushPromises()
  }
  await changed()
  expect(w.find('[role="alert"]').exists()).toBe(true)
  vi.mocked(client.GET).mockImplementation(answer)
  await changed()
  expect(w.find('[role="alert"]').exists()).toBe(false)
})

it('goes by the newest read of the song list, whatever an older one says after it', async () => {
  const answer = vi.mocked(client.GET).getMockImplementation() as unknown as (path: string) => Promise<unknown>
  const answers: ((good: boolean) => Promise<void>)[] = []
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    path === '/api/admin/song-list'
      ? new Promise((r) => {
          answers.push(async (good) => {
            r(await (good ? answer(path) : fail('songs.storage_failed')))
            await flushPromises()
          })
        })
      : answer(path)) as never)
  const w = await open()
  const changed = async () => {
    FakeSocket.last.onmessage!({ data: JSON.stringify({ type: 'songs.changed', id: 'e', version: 1, seq: 2, occurredAt: '', source: 'system', payload: {} }) })
    await flushPromises()
  }
  // The first read fails after a newer one brought the list: nothing is wrong on screen.
  await changed()
  await answers[1](true)
  await answers[0](false)
  expect(w.find('[role="alert"]').exists()).toBe(false)
  w.unmount()

  // The first read failed; of the next two the newer fails too, so the older one's good answer is not shown.
  answers.length = 0
  const again = await open()
  await answers[0](false)
  await changed()
  await changed()
  await answers[2](false)
  await answers[1](true)
  expect(again.find('[role="alert"]').exists()).toBe(true)
})

it.each([
  ['the board', '/api/admin/song-requests'],
  ['the song list', '/api/admin/song-list'],
])('says that %s could not be read when the live connection asks again before the first answer', async (_, wanted) => {
  const answer = vi.mocked(client.GET).getMockImplementation() as unknown as (path: string) => Promise<unknown>
  const refuse: (() => void)[] = []
  vi.mocked(client.GET).mockImplementation(((path: string) => (path === wanted ? new Promise((r) => refuse.push(() => r(fail('songs.storage_failed')))) : answer(path))) as never)
  const w = await open()
  FakeSocket.last.onmessage!({ data: JSON.stringify({ type: 'songs.changed', id: 'e', version: 1, seq: 2, occurredAt: '', source: 'system', payload: {} }) })
  await flushPromises()
  expect(refuse).toHaveLength(2)
  refuse.forEach((r) => r())
  await flushPromises()
  expect(w.get('[role="alert"]').text()).toContain(errorMessage('songs.storage_failed'))

  // 重試 reads both again.
  vi.mocked(client.GET).mockImplementation(answer as never)
  await w.get('[role="alert"] button').trigger('click')
  await flushPromises()
  expect(w.find('[role="alert"]').exists()).toBe(false)
  expect(w.get('[data-singing]').text()).toContain('晴天')
})

it('shows the song being sung, the queue in order and what was sung', async () => {
  const w = await open()
  expect(w.get('[data-singing]').text()).toContain('晴天')
  expect(w.get('[data-singing]').text()).toContain(t('songs.by', { viewer: '小魚' }))
  expect(w.findAll('.timeline.queue li').map((li) => li.find('.t').text())).toEqual([
    `小幸運田馥甄 · @橘子 · ${t('songs.points')} · ${t('songs.eta', { n: 4 })}`,
    `告白氣球${t('songs.random')} · ${t('songs.eta', { n: 8 })}`,
  ])
  expect(w.get('.sung li').text()).toContain('稻香')
  // While a song is being sung, no other one can start.
  expect(w.find(`[aria-label="${t('songs.startLabel', { title: '小幸運' })}"]`).exists()).toBe(false)
})

it('finishes the song and reads the queue again', async () => {
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok()) as never)
  const w = await open()
  const get = vi.mocked(client.GET)
  get.mockClear()
  await button(w, t('songs.finishNext')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/song-requests/finish', { body: { id: 'r1' } })
  expect(get).toHaveBeenCalledWith('/api/admin/song-requests')
})

it('leaves the focus on the stage after 唱完了 and ▶, so the same key cannot finish the song that came on', async () => {
  vi.spyOn(client, 'POST').mockImplementation(((path: string) => {
    board = path.endsWith('/finish') ? { ...board, singing: null } : { ...board, singing: request('r2', '小幸運'), queued: [] }
    return ok()
  }) as never)
  const w = await open()
  const press = async (label: string) => {
    const pressed = button(w, label).element as HTMLElement
    pressed.focus()
    pressed.click()
    await flushPromises()
  }
  await press(t('songs.finishNext'))
  expect(document.activeElement).toBe(w.get('.stage').element)
  await press(t('songs.startLabel', { title: '小幸運' }))
  expect(w.get('[data-singing]').text()).toContain('小幸運')
  expect(document.activeElement).toBe(w.get('.stage').element)
})

it('lists the redemptions Twitch refused to settle and clears them', async () => {
  board.unsettled = [{ id: 'u1', fulfil: false, viewer: '小魚', asked: '晴天' }]
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok()) as never)
  const w = await open()
  expect(w.get('[data-unsettled]').text()).toContain(t('songs.notRefunded', { what: '@小魚 · 晴天' }))
  await button(w, t('songs.unsettledSeen')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/song-requests/unsettled/dismiss', { body: { ids: ['u1'] } })
})

it('moves a queued song and removes one', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
  const del = vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
  const w = await open()
  await button(w, `${t('arrange.later')}：小幸運`).trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/song-requests/order', { body: { ids: ['r3', 'r2'] } })
  await button(w, t('songs.removeLabel', { title: '告白氣球' })).trigger('click')
  await flushPromises()
  expect(del).toHaveBeenCalledWith('/api/admin/song-requests/{id}', { params: { path: { id: 'r3' } } })
})

it('draws another song for a request picked at random, reading the queue and 練唱台 again, and says when there is none', async () => {
  boothOn()
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok()) as never)
  const w = await open()
  expect(w.find(`[aria-label="${t('songs.redrawLabel', { title: '小幸運' })}"]`).exists()).toBe(false)
  const reads = (path: string) => (vi.mocked(client.GET).mock.calls as unknown[][]).filter(([p]) => p === path).length
  const [queue, states] = [reads('/api/admin/song-requests'), reads('/api/admin/singing-booth')]
  await button(w, t('songs.redrawLabel', { title: '告白氣球' })).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/song-requests/{id}/redraw', { params: { path: { id: 'r3' } } })
  expect(reads('/api/admin/song-requests')).toBeGreaterThan(queue)
  expect(reads('/api/admin/singing-booth')).toBeGreaterThan(states)

  post.mockImplementation((() => fail('songs.nothing_to_pick')) as never)
  await button(w, t('songs.redrawLabel', { title: '告白氣球' })).trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.songs.nothing_to_pick') }))
})

it('starts a queued song when none is being sung, and shows why the Host refused', async () => {
  board.singing = null
  vi.spyOn(client, 'POST').mockImplementation((() => fail('songs.not_allowed')) as never)
  const w = await open()
  expect(w.text()).toContain(t('songs.nothingNow'))
  expect(button(w, t('songs.finishNext')).attributes('disabled')).toBeDefined()
  await button(w, t('songs.startLabel', { title: '小幸運' })).trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.songs.not_allowed') }))
})

it('reads the queue again when a request comes in from chat', async () => {
  await open()
  const get = vi.mocked(client.GET)
  get.mockClear()
  FakeSocket.last.onmessage!({ data: JSON.stringify({ type: 'songs.changed', id: 'e', version: 1, seq: 2, occurredAt: '', source: 'system', payload: {} }) })
  await flushPromises()
  expect(get).toHaveBeenCalledWith('/api/admin/song-requests')
})

it('requests a song by hand for someone, found by typing', async () => {
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok()) as never)
  const w = await open()
  const search = w.get<HTMLInputElement>(`input[aria-label="${t('songs.search')}"]`)
  await search.setValue('倒')
  await w.get(`input[aria-label="${t('songs.for')}"]`).setValue(' 莓莓 ')
  const plus = button(w, t('songs.addLabel', { title: '倒數' }))
  ;(plus.element as HTMLButtonElement).focus()
  await plus.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/song-requests', { body: { song_id: 's9', viewer: '莓莓' } })
  // The + button went with the results; focus stays in the search box for the next song.
  expect(document.activeElement).toBe(search.element)
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('songs.added', { title: '倒數', n: board.queued.length + 1 }) }))
  expect(search.element.value).toBe('')
  expect(w.get<HTMLInputElement>(`input[aria-label="${t('songs.for')}"]`).element.value).toBe('')
})

const song = (id: string, title: string, artist = '', last_sung_at: string | null = null) => ({
  id,
  title,
  artist,
  category_id: null,
  youtube_url: null,
  last_sung_at,
  request_count: 0,
})

it('lists up to 5 matches by title or artist, any case, only once something is typed', async () => {
  const list = [song('a', 'Lemon', '米津玄師'), ...Array.from({ length: 6 }, (_, i) => song(`b${i}`, `Love ${i}`, 'LiSA')), song('c', '晴天', '周杰倫', new Date().toISOString())]
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    ok(path === '/api/admin/song-list' ? { songs: list, categories: [] } : path === '/api/admin/modules' ? [] : board)) as never)
  const w = await open()
  const search = w.get(`input[aria-label="${t('songs.search')}"]`)
  const results = () => w.findAll('.results li').map((li) => li.text())
  expect(w.find('.results').exists()).toBe(false)
  await search.setValue('lisa')
  expect(results()).toHaveLength(5)
  await search.setValue('LEMON')
  expect(results()).toEqual([`Lemon米津玄師 · ${t('songList.never')}`])
  await search.setValue('周杰倫')
  // Sung in the last 24 hours: marked so, and still open to be requested again.
  expect(results()).toEqual([`晴天周杰倫${t('songs.justSung')}`])
  expect(button(w, t('songs.addLabel', { title: '晴天' })).attributes('disabled')).toBeUndefined()
  await search.setValue('沒有這首')
  expect(results()).toEqual([t('songs.noResults')])
})

it('keeps what was typed when the Host refuses the song', async () => {
  vi.spyOn(client, 'POST').mockImplementation((() => fail('songs.already_queued')) as never)
  const w = await open()
  await w.get(`input[aria-label="${t('songs.search')}"]`).setValue('倒')
  await w.get(`input[aria-label="${t('songs.for')}"]`).setValue('莓莓')
  await button(w, t('songs.addLabel', { title: '倒數' })).trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.songs.already_queued') }))
  expect(w.get<HTMLInputElement>(`input[aria-label="${t('songs.search')}"]`).element.value).toBe('倒')
  expect(w.get<HTMLInputElement>(`input[aria-label="${t('songs.for')}"]`).element.value).toBe('莓莓')
})

it('reads the song list again when the queue changes, keeping only the latest read', async () => {
  const replies: ((songs: unknown[]) => void)[] = []
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    path === '/api/admin/song-list'
      ? new Promise((resolve) => replies.push((songs) => resolve({ data: { songs, categories: [] }, response: new Response() })))
      : ok(path === '/api/admin/modules' ? [] : board)) as never)
  const w = await open()
  const event = { data: JSON.stringify({ type: 'songs.changed', id: 'e', version: 1, seq: 2, occurredAt: '', source: 'system', payload: {} }) }
  FakeSocket.last.onmessage!(event)
  await flushPromises()
  expect(replies).toHaveLength(2)
  // The newer read answers first; the start's slow reply comes after and is dropped.
  replies[1]([song('s9', '倒數', '鄧紫棋', new Date().toISOString())])
  await flushPromises()
  replies[0]([song('s9', '倒數', '鄧紫棋', null)])
  await flushPromises()
  await w.get(`input[aria-label="${t('songs.search')}"]`).setValue('倒')
  expect(w.get('.results li').text()).toContain(t('songs.justSung'))
})

const review = (id: string, words: string, song: object | null, score = 0) => ({
  id,
  words,
  viewer: '路人甲',
  song,
  score,
  requested_at: '2026-11-28T12:00:00.000000Z',
})

it('shows reviews only while there are some, with the suggested song filled in', async () => {
  let w = await open()
  expect(w.find('[data-review]').exists()).toBe(false)
  expect(w.text()).not.toContain(t('songs.review'))
  w.unmount()
  board.reviews = [review('v1', '晴天 周董', { id: 's1', title: '晴天', artist: '周杰倫' }, 92), review('v2', '抖音歌', null)]
  w = await open()
  const [first, second] = w.findAll('[data-review]')
  expect(first.text()).toContain(t('songs.typed', { viewer: '路人甲', words: '晴天 周董' }))
  expect(first.text()).toContain(t('songs.score', { n: 92 }))
  expect((first.get(`input[aria-label="${t('songList.title')}"]`).element as HTMLInputElement).value).toBe('晴天')
  expect((first.get(`input[aria-label="${t('songList.artist')}"]`).element as HTMLInputElement).value).toBe('周杰倫')
  expect(second.text()).toContain(t('songs.noMatch'))
  // `.none` is the empty lists' box: on the score it makes this card taller than a matched one.
  expect(second.get('.score').classes()).not.toContain('none')
  // Nothing to queue until a title is typed or picked.
  expect((second.get(`input[aria-label="${t('songList.title')}"]`).element as HTMLInputElement).validationMessage).toBe(t('app.required'))
})

it('keeps the queue where it is under the pointer when a review comes in or goes', async () => {
  const review = (id: string, words: string) => ({ id, viewer: '小魚', words, points: false, score: 0, requested_at: '2026-11-28T12:00:00.000000Z', song: null })
  board.reviews = [review('v1', '晴')]
  const w = await open()
  const push = async (reviews: unknown[]) => {
    board = { ...board, reviews }
    FakeSocket.last.onmessage!({ data: JSON.stringify({ type: 'songs.changed', payload: {} }) })
    await flushPromises()
  }
  const shown = () => w.findAll('[data-review]').map((r) => r.attributes('data-review'))
  await w.get('.timeline.queue li').trigger('pointermove')
  await push([review('v1', '晴'), review('v2', '雨')])
  expect(shown()).toEqual(['v1'])
  // Moving between the reviews and the queue lets nothing in.
  const leave = Object.assign(new Event('pointerleave'), { pointerType: 'mouse' })
  w.get('.timeline.queue').element.dispatchEvent(leave)
  await w.get('.timeline.reviews li').trigger('pointermove')
  expect(shown()).toEqual(['v1'])
  // Handled in another window: its row and what was typed in it stay until the list is let go.
  await push([review('v2', '雨')])
  expect(shown()).toEqual(['v1'])
  document.body.click()
  await flushPromises()
  expect(shown()).toEqual(['v2'])
})

it('queues a review as typed, and skips another', async () => {
  board.reviews = [review('v1', '晴天 周董', { id: 's1', title: '晴天', artist: '周杰倫' }, 92), review('v2', '抖音歌', null)]
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok()) as never)
  const del = vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
  const w = await open()
  const second = w.findAll('[data-review]')[1]
  await second.get(`input[aria-label="${t('songList.title')}"]`).setValue(' 抖音神曲 ')
  await second.findAll('button').find((b) => b.text() === t('songs.accept'))!.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/song-requests/reviews/{id}/accept', {
    params: { path: { id: 'v2' } },
    body: { title: '抖音神曲', artist: '' },
  })
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('songs.accepted', { title: '抖音神曲' }) }))
  await button(w, t('songs.skipLabel', { words: '晴天 周董' })).trigger('click')
  await flushPromises()
  expect(del).toHaveBeenCalledWith('/api/admin/song-requests/reviews/{id}', { params: { path: { id: 'v1' } } })
})

it('copies the title of the song being sung, and says so when it cannot', async () => {
  const writeText = vi.fn().mockResolvedValue(undefined)
  vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } })
  const w = await open()
  await button(w, t('songs.copy')).trigger('click')
  await flushPromises()
  expect(writeText).toHaveBeenCalledWith('晴天')
  expect(toastAdd.mock.calls.at(-1)![0].summary).toBe(t('songs.copied', { title: '晴天' }))

  writeText.mockRejectedValue(new Error('denied'))
  await button(w, t('songs.copy')).trigger('click')
  await flushPromises()
  expect(toastAdd.mock.calls.at(-1)![0].summary).toBe(t('songs.copyFailed'))
})

it('puts singing, what comes next and the folded sung list in the main column, adding a song beside them', async () => {
  boothOn()
  const w = await open()
  const main = w.get('.song-board > .sb-main')
  const side = w.get('.song-board > .sb-side')
  expect(main.findAll(':scope > *').map((el) => el.attributes('aria-labelledby') ?? el.element.tagName)).toEqual(['song-now', 'song-queue', 'DETAILS'])
  // 已唱 starts folded, its summary naming the latest ones.
  const sung = main.get<HTMLDetailsElement>('details[data-sung]')
  expect(sung.element.open).toBe(false)
  expect(sung.get('summary').text()).toContain(t('songs.sungSummary', { n: 1 }))
  expect(sung.get('summary').text()).toContain('稻香')
  expect(side.find('[aria-labelledby="song-add"]').exists() && side.find('[data-booth-card]').exists()).toBe(true)
  // Whether 練唱台 is connected sits on its card, not in the page header.
  expect(side.find('[data-booth-card] [data-booth-status]').exists()).toBe(true)
})

it('shows each way a song was asked for on the stage, channel points and a random pick side by side', async () => {
  board.singing = request('r1', '晴天', { artist: '周杰倫', viewer: '小魚', points: true, random: true })
  const w = await open()
  const meta = w.get('[data-singing] .st-meta').text()
  for (const m of [t('songs.by', { viewer: '小魚' }), t('songs.points'), t('songs.random')]) expect(meta).toContain(m)
  w.unmount()
  board.singing = request('r1', '晴天')
  const plain = await open()
  expect(plain.get('[data-singing] .st-meta').text()).toBe('')
})

it('tells how long the song has been sung, what it cost and when it was last sung', async () => {
  vi.useFakeTimers({ now: Date.parse('2026-11-28T12:10:00Z'), toFake: ['Date', 'setInterval', 'clearInterval'] })
  try {
    const get = vi.mocked(client.GET).getMockImplementation() as unknown as (path: string) => unknown
    const s9 = { id: 's9', title: '倒數', artist: '鄧紫棋', category_id: null, youtube_url: null, last_sung_at: '2026-11-25T12:00:00Z', request_count: 3 }
    vi.mocked(client.GET).mockImplementation(((path: string) => (path === '/api/admin/song-list' ? ok({ songs: [s9], categories: [] }) : get(path))) as never)
    board.singing = request('r1', '倒數', { song_id: 's9', points: true, cost: 1500, started_at: '2026-11-28T12:08:55Z' })
    const w = await open()
    expect(w.get('[data-elapsed]').text()).toBe(t('songs.elapsed', { time: '1:05' }))
    const meta = w.get('[data-singing] .st-meta').text()
    expect(meta).toContain(t('songs.pointsCost', { n: '1,500' }))
    expect(meta).toContain(t('songs.lastWas', { when: t('songList.daysAgo', { n: 3 }) }))
    vi.advanceTimersByTime(2000)
    await flushPromises()
    expect(w.get('[data-elapsed]').text()).toBe(t('songs.elapsed', { time: '1:07' }))
    w.unmount()

    // Started before the time was kept: nothing to count from.
    board.singing = request('r1', '晴天')
    expect((await open()).find('[data-elapsed]').exists()).toBe(false)
  } finally {
    vi.useRealTimers()
  }
})

it('stops singing a song without finishing it', async () => {
  const del = vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok()) as never)
  const w = await open()
  await button(w, t('songs.skipSong')).trigger('click')
  await flushPromises()
  expect(del).toHaveBeenCalledWith('/api/admin/song-requests/{id}', { params: { path: { id: 'r1' } } })
  expect(post).not.toHaveBeenCalled()
})

it('shows only the reviews on request, and all again once the last one is handled', async () => {
  board.reviews = [review('v1', '抖音歌', null)]
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
  vi.spyOn(client, 'DELETE').mockImplementation((() => {
    // A new board each read, as the Host sends.
    board = { ...board, reviews: [] }
    return ok()
  }) as never)
  const w = await open()
  const reviewsOnly = button(w, t('songs.showReviews', { n: 1 }))
  expect(reviewsOnly.attributes('aria-pressed')).toBe('false')
  await reviewsOnly.trigger('click')
  expect(reviewsOnly.attributes('aria-pressed')).toBe('true')
  expect(w.find('[data-review]').exists()).toBe(true)
  expect(w.find('.timeline.queue').exists()).toBe(false)

  await button(w, t('songs.skipLabel', { words: '抖音歌' })).trigger('click')
  await flushPromises()
  expect(w.find(`[aria-label="${t('songs.show')}"]`).exists()).toBe(false)
  expect(w.findAll('.timeline.queue li')).toHaveLength(2)
  // Reordering still sends only the queued requests.
  await button(w, `${t('arrange.later')}：小幸運`).trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/song-requests/order', { body: { ids: ['r3', 'r2'] } })
})

it('marks a review requested with channel points, and leaves out the viewer when there is none', async () => {
  board.reviews = [{ ...review('v1', '抖音歌', null), viewer: null, points: true }]
  const w = await open()
  const text = w.get('[data-review]').text()
  expect(text).toContain(t('songs.typedNoViewer', { words: '抖音歌' }))
  expect(text).toContain(t('songs.points'))
  expect(text).not.toContain('@')
})

it('queues a review as another song picked from the list, and keeps it when the Host refuses', async () => {
  board.reviews = [review('v1', '抖音歌', null)]
  const post = vi.spyOn(client, 'POST').mockImplementation((() => fail('songs.already_queued')) as never)
  const w = await open()
  w.findAllComponents(Select)
    .find((s) => s.props('ariaLabel') === t('songs.pickOther'))!
    .vm.$emit('update:modelValue', 's9')
  await flushPromises()
  expect((w.get(`[data-review] input[aria-label="${t('songList.title')}"]`).element as HTMLInputElement).value).toBe('倒數')
  await w.get('[data-review]').findAll('button').find((b) => b.text() === t('songs.accept'))!.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/song-requests/reviews/{id}/accept', {
    params: { path: { id: 'v1' } },
    body: { title: '倒數', artist: '鄧紫棋' },
  })
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.songs.already_queued') }))
  // Still there, with what was picked.
  expect((w.get(`[data-review] input[aria-label="${t('songList.title')}"]`).element as HTMLInputElement).value).toBe('倒數')
})

it('takes one click at a time on a review until the queue is read again', async () => {
  board.reviews = [review('v1', '抖音歌', null)]
  let answer!: () => void
  const del = vi.spyOn(client, 'DELETE').mockImplementation((() => new Promise((resolve) => (answer = () => resolve(ok())))) as never)
  const w = await open()
  const skip = button(w, t('songs.skipLabel', { words: '抖音歌' }))
  await skip.trigger('click')
  expect(skip.attributes('disabled')).toBeDefined()
  await skip.trigger('click')
  answer()
  await flushPromises()
  expect(del).toHaveBeenCalledTimes(1)
})

const boothOn = () => shareModules([{ id: 'singing-booth', enabled: true, closed: false }] as never)

it('shows nothing of 練唱台 while it is off', async () => {
  const w = await open()
  expect(w.find('[data-booth-status]').exists()).toBe(false)
  expect(w.find('[data-booth-card]').exists()).toBe(false)
  expect(w.find('[data-booth-state]').exists()).toBe(false)
  expect(client.GET).not.toHaveBeenCalledWith('/api/admin/singing-booth')
})

it('shows each accompaniment from 練唱台 and prepares the next songs that need it', async () => {
  boothOn()
  board.queued.push(request('r4', '天后'), request('r5', '倒數'))
  booth = {
    address: '127.0.0.1:8765',
    connected: true,
    requests: [
      { id: 'r1', state: 'ready' },
      { id: 'r2', state: 'preparing' },
      { id: 'r3', state: 'missing' },
      { id: 'r4', state: 'failed' },
      { id: 'r5', state: 'no_link' },
    ],
  }
  const post = vi.spyOn(client, 'POST').mockImplementation(((path: string) =>
    ok(path === '/api/admin/singing-booth/prepare' ? { refused: [{ id: 'r3', reason: '這首歌已經在下載佇列裡：告白氣球' }] } : undefined)) as never)
  const w = await open()
  expect(w.get('[data-booth-status]').text()).toBe(t('singingBooth.connected'))
  const state = (id: string) => w.get(`[data-request="${id}"] [data-booth-state]`)
  expect(w.get('[data-singing] [data-booth-state]').text()).toBe(t('songs.boothReady'))
  expect(state('r2').text()).toBe(t('singingBooth.state.preparing'))
  expect(state('r5').text()).toBe(t('singingBooth.state.no_link'))
  // Only missing and failed ones are buttons.
  expect(state('r2').element.tagName).toBe('SPAN')
  expect(state('r5').element.tagName).toBe('SPAN')
  expect(w.get('[data-booth-card]').text()).toContain(t('singingBooth.summary', { n: 4, ready: 0, preparing: 1, waiting: 3 }))

  await state('r4').trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/singing-booth/prepare', { body: { ids: ['r4'] } })
  // The next 3 queued: 小幸運 is being prepared, so 告白氣球 and 天后.
  await button(w, t('singingBooth.prepareNext', { n: 3 })).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/singing-booth/prepare', { body: { ids: ['r3', 'r4'] } })
  // The booth's own reason, as it said it.
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: '這首歌已經在下載佇列裡：告白氣球' }))
  // Two were sent and one was refused.
  expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: t('songs.preparing', { n: 1 }) }))

  await button(w, t('singingBooth.practice')).trigger('click')
  await flushPromises()
  // The request and the song shown at that moment, so the Host never opens another one.
  expect(post).toHaveBeenCalledWith('/api/admin/singing-booth/open', { body: { request_id: 'r1', song_id: 's-r1' } })
})

it('carries on without states while 練唱台 is not connected', async () => {
  boothOn()
  const w = await open()
  expect(w.get('[data-booth-status]').text()).toBe(t('singingBooth.off'))
  expect(w.get('[data-booth-card]').text()).toContain(t('singingBooth.offBody'))
  expect(button(w, t('singingBooth.prepareNext', { n: 3 })).attributes('disabled')).toBeDefined()
  expect(w.find('[data-booth-state]').exists()).toBe(false)
  expect(button(w, t('singingBooth.practice'))).toBeUndefined()
  expect(w.get('[data-request="r2"]').text()).toContain('小幸運')
})

it('opens the song being sung in 練唱台 only once its accompaniment is ready', async () => {
  boothOn()
  booth = { address: '127.0.0.1:8765', connected: true, requests: [{ id: 'r1', state: 'preparing' }] }
  const w = await open()
  expect(button(w, t('singingBooth.practice')).attributes('disabled')).toBeDefined()
})

describe('今天', () => {
  // 22:00 local on 2026-11-28; only Date and the minute timer are faked, so promises still settle.
  const NOW = new Date(2026, 10, 28, 22, 0)
  const at = (...d: [number, number, number, number, number]) => new Date(...d).toISOString()
  beforeEach(() => vi.useFakeTimers({ now: NOW, toFake: ['Date', 'setInterval', 'clearInterval'] }))
  afterEach(() => vi.useRealTimers())
  const tiles = (w: Awaited<ReturnType<typeof open>>) => w.findAll('[data-today] dd').map((d) => d.text())

  it('counts songs finished on the local date only, leaving the streamer’s own out of 觀眾點的', async () => {
    board.sung = [
      request('a', 'A', { finished_at: at(2026, 10, 28, 21, 0) }),
      request('b', 'B', { finished_at: at(2026, 10, 28, 13, 0), by_hand: true }),
      // Just after local midnight: the UTC date can still be yesterday's.
      request('c', 'C', { finished_at: at(2026, 10, 28, 0, 30) }),
      request('d', 'D', { finished_at: at(2026, 10, 27, 23, 50) }),
    ]
    const w = await open()
    expect(tiles(w)).toEqual(['3', '2', t('songs.days', { n: 7 })])
  })

  it('says about how long the queue takes, from how long the latest songs took', async () => {
    const took = (id: string, from: number, to: number) => request(id, id, { started_at: at(2026, 10, 28, 20, from), finished_at: at(2026, 10, 28, 20, to) })
    board.singing = null
    board.queued = [request('q1', '甲'), request('q2', '乙')]
    // Four minutes each before any was timed.
    let w = await open()
    expect(w.text()).toContain(t('songs.countAbout', { n: 2, minutes: 8 }))
    expect(w.text()).toContain(t('songs.eta', { n: 4 }))
    // 5 minutes each: the one left on for 45 changes nothing. Two of the current song's are gone.
    board.sung = [took('a', 0, 5), took('b', 5, 50), took('c', 50, 55), request('d', 'D', { finished_at: at(2026, 10, 28, 19, 0) })]
    board.singing = request('r1', '丙', { started_at: at(2026, 10, 28, 21, 58) })
    w = await open()
    expect(w.text()).toContain(t('songs.countAbout', { n: 2, minutes: 13 }))
    expect(w.get('[data-request="q1"]').text()).toContain(t('songs.eta', { n: 3 }))
    expect(w.get('[data-request="q2"]').text()).toContain(t('songs.eta', { n: 8 }))
    // 唱完了 pressed in a row for the songs sung before: a second each, which is no song.
    board.sung = [...['x', 'y', 'z'].map((id) => request(id, id, { started_at: '2026-11-28T12:55:00Z', finished_at: '2026-11-28T12:55:01Z' })), ...board.sung]
    w = await open()
    expect(w.text()).toContain(t('songs.countAbout', { n: 2, minutes: 13 }))
    // 2 and 8 minutes: 5 each.
    board.sung = [took('a', 0, 2), took('b', 5, 13)]
    board.singing = null
    w = await open()
    expect(w.text()).toContain(t('songs.countAbout', { n: 2, minutes: 10 }))
  })

  it('counts again after midnight without an event', async () => {
    board.sung = [request('a', 'A', { finished_at: at(2026, 10, 28, 21, 0) })]
    const w = await open()
    expect(tiles(w)[0]).toBe('1')
    vi.advanceTimersByTime(2 * 3_600_000 + 60_000)
    await flushPromises()
    expect(tiles(w).slice(0, 2)).toEqual(['0', '0'])
  })

  it('says “at least” when all 50 sung songs the Host sends are from today', async () => {
    board.sung = Array.from({ length: 50 }, (_, i) => request(`s${i}`, `S${i}`, { finished_at: at(2026, 10, 28, 12, 0), by_hand: i % 2 === 0 }))
    const w = await open()
    expect(tiles(w).slice(0, 2)).toEqual(['50+', '25+'])
  })

  it('shows 不限 for no random cooldown, and — when the rules cannot be read', async () => {
    rules = { rules: { random_days: 0 }, replies: {} }
    let w = await open()
    expect(tiles(w)[2]).toBe(t('songs.noCooldown'))
    w.unmount()
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      path === '/api/admin/song-rules' ? fail('internal') : ok(path === '/api/admin/modules' ? [] : path === '/api/admin/song-list' ? { songs: [], categories: [] } : board)) as never)
    w = await open()
    expect(tiles(w)[2]).toBe('—')
    expect(w.find('[role="alert"]').exists()).toBe(false)
    expect(w.get('[data-singing]').text()).toContain('晴天')
  })

  it('stops its minute timer when the page goes away', async () => {
    const clear = vi.spyOn(window, 'clearInterval')
    const w = await open()
    w.unmount()
    expect(clear).toHaveBeenCalled()
  })
})

describe('KEY and practising from a row', () => {
  const changed = () =>
    FakeSocket.last.onmessage!({ data: JSON.stringify({ type: 'songs.changed', id: 'e', version: 1, seq: 2, occurredAt: '', source: 'system', payload: {} }) })
  const keyButtons = (w: Awaited<ReturnType<typeof open>>) => [button(w, t('songs.keyDown')), button(w, t('songs.keyUp'))]
  const ready = () => {
    booth = { address: '127.0.0.1:8765', connected: true, requests: [{ id: 'r1', state: 'ready' }, { id: 'r2', state: 'ready' }, { id: 'r3', state: 'missing' }] }
  }
  /** A reply that waits until `answer` is called. */
  function later() {
    let answer!: (v: unknown) => void
    const reply = new Promise((r) => (answer = r))
    return { reply, answer }
  }

  it('is not there while 練唱台 is off, and while it is on it shows and changes the KEY even when not connected', async () => {
    let w = await open()
    expect(w.find('[data-key]').exists()).toBe(false)
    w.unmount()

    boothOn()
    const put = vi.spyOn(client, 'PUT').mockImplementation((() => {
      board = { ...board, singing: request('r1', '晴天', { key_shift: -1 }) }
      return ok()
    }) as never)
    w = await open()
    const key = w.get('[data-key]')
    expect(key.attributes('role')).toBe('group')
    expect(key.text()).toBe(t('songs.key', { n: '0' }))
    await button(w, t('songs.keyDown')).trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/song-requests/{id}/key', { params: { path: { id: 'r1' } }, body: { key_shift: -1 } })
    expect(w.get('[data-key]').text()).toBe(t('songs.key', { n: '−1' }))
  })

  it('stops each way at the Host’s limits', async () => {
    boothOn()
    ;(board.singing as { key_shift: number }).key_shift = 6
    const w = await open()
    expect(w.get('[data-key]').text()).toBe(t('songs.key', { n: '+6' }))
    expect(keyButtons(w).map((b) => b.attributes('disabled') !== undefined)).toEqual([false, true])
    board = { ...board, singing: request('r1', '晴天', { key_shift: -6 }) }
    changed()
    await flushPromises()
    expect(keyButtons(w).map((b) => b.attributes('disabled') !== undefined)).toEqual([true, false])
  })

  it('waits on a slow save with the KEY and 練唱 off, then shows the new KEY', async () => {
    boothOn()
    ready()
    const { reply, answer } = later()
    vi.spyOn(client, 'PUT').mockImplementation((() => reply) as never)
    const w = await open()
    const practise = () => button(w, t('singingBooth.practice'))
    expect(practise().attributes('disabled')).toBeUndefined()
    await button(w, t('songs.keyUp')).trigger('click')
    await flushPromises()
    // 練唱 goes off only once the save takes a while, and until then a press on it opens nothing at the old KEY.
    expect(keyButtons(w).every((b) => b.attributes('disabled') !== undefined)).toBe(true)
    const post = vi.spyOn(client, 'POST').mockImplementation((() => ok()) as never)
    await practise().trigger('click')
    expect(post).not.toHaveBeenCalled()
    await vi.waitFor(() => expect(practise().attributes('disabled')).toBeDefined())
    expect(w.get('[data-key]').text()).toBe(t('songs.key', { n: '0' }))
    board = { ...board, singing: request('r1', '晴天', { key_shift: 1 }) }
    answer({ data: undefined, response: new Response(null, { status: 204 }) })
    await flushPromises()
    expect(w.get('[data-key]').text()).toBe(t('songs.key', { n: '+1' }))
    expect([...keyButtons(w), practise()].every((b) => b.attributes('disabled') === undefined)).toBe(true)
  })

  it('keeps the KEY and says why when the Host refuses it', async () => {
    boothOn()
    vi.spyOn(client, 'PUT').mockImplementation((() => fail('songs.request_finished')) as never)
    const w = await open()
    await button(w, t('songs.keyUp')).trigger('click')
    await flushPromises()
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.songs.request_finished') }))
    expect(w.get('[data-key]').text()).toBe(t('songs.key', { n: '0' }))
    expect(keyButtons(w).every((b) => b.attributes('disabled') === undefined)).toBe(true)
  })

  it('lets the next song alone when the last song’s save answers after it started', async () => {
    boothOn()
    const [first, second] = [later(), later()]
    vi.spyOn(client, 'PUT')
      .mockImplementationOnce((() => first.reply) as never)
      .mockImplementationOnce((() => second.reply) as never)
    const w = await open()
    await button(w, t('songs.keyUp')).trigger('click')
    await flushPromises()
    // 唱完了 elsewhere: 小幸運 is being sung now, at a KEY of its own, and can be changed at once.
    board = { ...board, singing: request('r2', '小幸運', { key_shift: -2 }), queued: [] }
    changed()
    await flushPromises()
    expect(w.get('[data-singing] .st-name b').text()).toBe('小幸運')
    expect(keyButtons(w).every((b) => b.attributes('disabled') === undefined)).toBe(true)
    await button(w, t('songs.keyDown')).trigger('click')
    await flushPromises()
    const done = { data: undefined, response: new Response(null, { status: 204 }) }
    // 晴天's late answer neither frees 小幸運's buttons nor changes its KEY.
    first.answer(done)
    await flushPromises()
    expect(w.get('[data-key]').text()).toBe(t('songs.key', { n: '−2' }))
    expect(keyButtons(w).every((b) => b.attributes('disabled') !== undefined)).toBe(true)
    board = { ...board, singing: request('r2', '小幸運', { key_shift: -3 }) }
    second.answer(done)
    await flushPromises()
    expect(w.get('[data-key]').text()).toBe(t('songs.key', { n: '−3' }))
    expect(keyButtons(w).every((b) => b.attributes('disabled') === undefined)).toBe(true)
  })

  it('keeps keyboard focus on the KEY button pressed, or on the other one at a limit', async () => {
    boothOn()
    ;(board.singing as { key_shift: number }).key_shift = 4
    let next = 4
    vi.spyOn(client, 'PUT').mockImplementation(((_: string, o: { body: { key_shift: number } }) => {
      next = o.body.key_shift
      board = { ...board, singing: request('r1', '晴天', { key_shift: next }) }
      return ok()
    }) as never)
    const w = await open()
    const up = () => button(w, t('songs.keyUp')).element as HTMLButtonElement
    up().focus()
    await button(w, t('songs.keyUp')).trigger('click')
    await flushPromises()
    expect(next).toBe(5)
    expect(document.activeElement).toBe(up())
    await button(w, t('songs.keyUp')).trigger('click')
    await flushPromises()
    // +6: 升 KEY stops, so focus goes to 降 KEY instead of the page.
    expect(up().disabled).toBe(true)
    expect(document.activeElement).toBe(button(w, t('songs.keyDown')).element)
  })

  it('practises a queued song from its row once its accompaniment is ready, sending that request and its song', async () => {
    boothOn()
    ready()
    const post = vi.spyOn(client, 'POST').mockImplementation((() => ok()) as never)
    const w = await open()
    const mic = (title: string) => button(w, t('songs.practiceLabel', { title }))
    expect(mic('告白氣球').attributes('disabled')).toBeDefined()
    await mic('小幸運').trigger('click')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/singing-booth/open', { body: { request_id: 'r2', song_id: 's-r2' } })

    // Drawn again or finished meanwhile: the Host says no, and the page says why.
    post.mockImplementation((() => fail('singing_booth.request_gone')) as never)
    await mic('小幸運').trigger('click')
    await flushPromises()
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.singing_booth.request_gone') }))
  })

  it('has no row 練唱 while 練唱台 is not connected', async () => {
    boothOn()
    const w = await open()
    expect(w.findAll('button').some((b) => b.attributes('aria-label') === t('songs.practiceLabel', { title: '小幸運' }))).toBe(false)
  })
})

it('drops a dragged song below the row whose lower half it is let go on', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
  const w = await open()
  const [first, last] = w.findAll('.timeline.queue li')
  await first.trigger('dragstart')
  // jsdom boxes are all zeros: any pointer height above 0 is the lower half.
  await last.trigger('dragover', { clientY: 1 })
  await last.trigger('drop')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/song-requests/order', { body: { ids: ['r3', 'r2'] } })
})

it('leaves the queue alone when the dragged song is gone by the time it is let go', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
  const w = await open()
  const [first, last] = w.findAll('.timeline.queue li')
  await first.trigger('dragstart')
  await last.trigger('dragover', { clientY: 1 })
  board = { ...board, queued: board.queued.slice(1) }
  FakeSocket.last.onmessage!({ data: JSON.stringify({ type: 'songs.changed', id: 'e', version: 1, seq: 2, occurredAt: '', source: 'system', payload: {} }) })
  await flushPromises()
  await w.get('.timeline.queue li').trigger('drop')
  await flushPromises()
  expect(put).not.toHaveBeenCalled()
  expect(w.findAll('.timeline.queue li')).toHaveLength(1)
})

it('hands the focus of a handled review to the one that took its place, not to its buttons', async () => {
  board.reviews = [review('v1', '一', null), review('v2', '二', null), review('v3', '三', null)]
  vi.spyOn(client, 'DELETE').mockImplementation((() => {
    board = { ...board, reviews: [review('v1', '一', null), review('v3', '三', null)] }
    return ok()
  }) as never)
  const w = await open()
  const skip = button(w, t('songs.skipLabel', { words: '二' })).element as HTMLButtonElement
  skip.focus()
  skip.click()
  await flushPromises()
  expect(document.activeElement).toBe(w.get('[data-review="v3"]').element)
})

it('removes one queued song on a double click, not the one that moved up as well', async () => {
  const del = vi.spyOn(client, 'DELETE').mockImplementation((() => {
    board = { ...board, queued: board.queued.slice(1) }
    return ok()
  }) as never)
  const w = await open()
  const press = (title: string, detail: number) => {
    const el = button(w, t('songs.removeLabel', { title })).element as HTMLButtonElement
    el.focus()
    el.dispatchEvent(new MouseEvent('click', { bubbles: true, detail }))
    return flushPromises()
  }
  await press('小幸運', 1)
  expect(document.activeElement).toBe(w.get('[data-request="r3"]').element)
  await press('告白氣球', 2)
  expect(del).toHaveBeenCalledTimes(1)
})
