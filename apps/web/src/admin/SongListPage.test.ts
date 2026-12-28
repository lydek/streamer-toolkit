// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import { shareModules } from './features'
import SongListPage from './SongListPage.vue'
import { testRouter } from './testRouter'
import limits from '../api/limits.json'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const fail = (code: string) => Promise.resolve({ error: { code }, response: new Response(null, { status: 409 }) })

const song = (id: string, title: string, more: object = {}) => ({
  id,
  title,
  artist: '',
  category_id: null,
  youtube_url: null,
  last_sung_at: null,
  request_count: 0,
  ...more,
})
let library: { songs: unknown[]; categories: unknown[] }
let modules: unknown[]
let booth: { address: string; connected: boolean; requests: unknown[] }

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
  }
})
beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  library = {
    songs: [
      song('s1', '晴天', { artist: '周杰倫', category_id: 'c1', request_count: 14, youtube_url: 'https://youtu.be/abc' }),
      song('s2', 'Lemon', { artist: '米津玄師', category_id: 'c2', last_sung_at: new Date(Date.now() - 3 * 86_400_000).toISOString() }),
    ],
    categories: [
      { id: 'c1', name: '華語', requestable: true, songs: 1 },
      { id: 'c2', name: '待練勿點', requestable: false, songs: 1 },
    ],
  }
  modules = []
  booth = { address: '127.0.0.1:8765', connected: true, requests: [] }
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(path === '/api/admin/modules' ? modules : path === '/api/admin/singing-booth' ? booth : library)) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  shareModules([])
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  toastAdd.mockReset()
})

async function open() {
  const w = mount(SongListPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}

it('marks a song sung too lately to be requested again', async () => {
  const get = vi.mocked(client.GET).getMockImplementation() as unknown as (path: string) => unknown
  const rules = { same_song_days: 4 }
  vi.mocked(client.GET).mockImplementation(((path: string) => (path === '/api/admin/song-rules' ? ok({ rules }) : get(path))) as never)
  const marked = async () => (await open()).findAll('tr[data-song]').filter((r) => r.text().includes(t('songList.coolingDown'))).map((r) => r.attributes('data-song'))
  expect(await marked()).toEqual(['s2'])
  rules.same_song_days = 3
  expect(await marked()).toEqual([])
})

it('lists each song with its category, when it was last sung and how often it was requested', async () => {
  const w = await open()
  const rows = w.findAll('tbody tr').map((r) => r.findAll('th, td').map((c) => c.text()))
  expect(rows).toEqual([
    ['', '晴天', '周杰倫', '華語', t('songList.never'), '14', ''],
    ['', 'Lemon', '米津玄師', '待練勿點', t('songList.daysAgo', { n: 3 }), '0', ''],
  ])
  expect(w.find('[data-song="s1"] .pi-youtube').exists()).toBe(true)
  expect(w.text()).toContain(t('songList.links', { n: 2, linked: 1 }))
})

it('searches by title, artist or category', async () => {
  const w = await open()
  await w.get('input[type="search"]').setValue('米津')
  expect(w.findAll('tbody tr').map((r) => r.attributes('data-song'))).toEqual(['s2'])
  await w.get('input[type="search"]').setValue('華語')
  expect(w.findAll('tbody tr').map((r) => r.attributes('data-song'))).toEqual(['s1'])
})

it('opens or closes a category for requests from its chip', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok({})) as never)
  const w = await open()
  const chip = w.get('.chips [data-category="c2"]')
  expect(chip.attributes('aria-pressed')).toBe('false')
  await chip.trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/song-list/categories/{id}', {
    params: { path: { id: 'c2' } },
    body: { name: '待練勿點', requestable: true },
  })
})

it('draws the categories to edit only while their dialog is open, ten and a search at first', async () => {
  library.categories = Array.from({ length: 300 }, (_, i) => ({ id: `k${i}`, name: `分類${i}`, requestable: true, songs: 0 }))
  const w = await open()
  const dialog = w.get('.category-dialog')
  expect(dialog.findAll('input')).toHaveLength(0)
  await w.findAll('button').find((b) => b.text() === t('songList.manageCategories'))!.trigger('click')
  await flushPromises()
  expect(dialog.findAll('.categories li')).toHaveLength(10)
  await dialog.get('.shown-search').setValue('分類299')
  expect(dialog.findAll('.categories li').map((li) => li.attributes('data-category'))).toEqual(['k299'])
  await dialog.findAll('button').find((b) => b.text() === t('songList.done'))!.trigger('click')
  dialog.element.dispatchEvent(new Event('close'))
  await flushPromises()
  expect(dialog.findAll('input')).toHaveLength(0)
})

describe('deleting a category', () => {
  /** Opens the categories; closing a dialog tells it, as in a browser. */
  async function categories() {
    vi.spyOn(HTMLDialogElement.prototype, 'close').mockImplementation(function (this: HTMLDialogElement, value?: string) {
      if (value !== undefined) this.returnValue = value
      this.open = false
      this.dispatchEvent(new Event('close'))
    })
    const w = await open()
    await w.findAll('button').find((b) => b.text() === t('songList.manageCategories'))!.trigger('click')
    await flushPromises()
    const trash = (id: string) => w.get<HTMLButtonElement>(`.categories [data-category="${id}"] [data-delete-category]`)
    const answer = (label: string) => w.findAll('.confirm button').find((b) => b.text() === label)!
    return { w, trash, answer }
  }

  it('asks first, saying what becomes of its songs, and deletes nothing on cancel', async () => {
    const del = vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
    const { w, trash, answer } = await categories()
    await trash('c1').trigger('click')
    const { name, songs } = library.categories[0] as { name: string; songs: number }
    expect(w.get('.confirm h2').text()).toBe(t('songList.deleteCategoryTitle', { name }))
    expect(w.get('.confirm p').text()).toBe(t('songList.deleteCategoryText', { n: songs }))
    await answer(t('features.cancel')).trigger('click')
    await flushPromises()
    expect(del).not.toHaveBeenCalled()
  })

  it('deletes it once: the button is off while the deletion is on its way', async () => {
    let reply!: (r: unknown) => void
    const del = vi.spyOn(client, 'DELETE').mockReturnValue(new Promise((resolve) => (reply = resolve)) as never)
    const { trash, answer } = await categories()
    await trash('c1').trigger('click')
    await answer(t('songList.delete')).trigger('click')
    await trash('c1').trigger('click')
    expect(del).toHaveBeenCalledTimes(1)
    expect(trash('c1').element.disabled).toBe(true)
    reply({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })
    await flushPromises()
    expect(trash('c1').element.disabled).toBe(false)
  })

  it('goes to the next category, past the chips of the same categories on the page', async () => {
    const { w, trash, answer } = await categories()
    vi.spyOn(client, 'DELETE').mockImplementation((() => {
      vi.mocked(client.GET).mockImplementation(((path: string) =>
        ok(path === '/api/admin/modules' ? modules : path === '/api/admin/singing-booth' ? booth : { ...library, categories: library.categories.slice(1) })) as never)
      return ok()
    }) as never)
    trash('c1').element.focus()
    await trash('c1').trigger('click')
    await answer(t('songList.delete')).trigger('click')
    await flushPromises()
    expect(w.find('.categories [data-category="c1"]').exists()).toBe(false)
    expect(document.activeElement).toBe(trash('c2').element)
  })

  it('puts the name back when it is left empty, and saves nothing', async () => {
    const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
    const { w } = await categories()
    const box = w.get<HTMLInputElement>('.categories [data-category="c1"] input')
    const { name } = library.categories[0] as { name: string }
    await box.setValue('  ')
    await box.trigger('change')
    await flushPromises()
    expect(box.element.value).toBe(name)
    expect(put).not.toHaveBeenCalled()

    // Still there once the rows are drawn again, as when another category gets a new name.
    await w.get('.categories [data-category="c2"] input').setValue('日文')
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    expect(box.element.value).toBe(name)
  })

  it('shows the stored name again when the Host refuses a new one', async () => {
    const put = vi.spyOn(client, 'PUT').mockImplementation((() => fail('songs.duplicate')) as never)
    const { w } = await categories()
    const box = w.get<HTMLInputElement>('.categories [data-category="c1"] input')
    const { name } = library.categories[0] as { name: string }
    await box.setValue('待練勿點')
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    expect(box.element.value).toBe(name)
  })
})

it('says the list could not be read, instead of showing an empty one', async () => {
  vi.mocked(client.GET).mockImplementation((() => fail('internal')) as never)
  const w = await open()
  expect(w.get('[role="alert"]').text()).not.toBe('')
  expect(w.text()).not.toContain(t('songList.summary', { n: 0 }))
  expect(w.text()).not.toContain(t('songList.empty'))
  expect(w.find('[data-links]').exists()).toBe(false)
  // Asking again reads the list, and the notice goes.
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    ok(path === '/api/admin/modules' ? modules : path === '/api/admin/singing-booth' ? booth : library)) as never)
  await w.get('[role="alert"] button').trigger('click')
  await flushPromises()
  expect(w.find('[role="alert"]').exists()).toBe(false)
})

it('adds a song, and shows why the Host refused one', async () => {
  const post = vi.spyOn(client, 'POST').mockImplementationOnce((() => fail('songs.duplicate')) as never)
  const w = await open()
  await w.findAll('button').find((b) => b.text() === t('songList.add'))!.trigger('click')
  expect(w.get('#song-category').text()).toBe(t('songList.uncategorised'))
  await w.get('#song-name').setValue('晴天')
  await w.get('#song-artist').setValue('周杰倫')
  await w.get('#song-form').trigger('submit')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/song-list/songs', {
    body: { title: '晴天', artist: '周杰倫', category_id: null, youtube_url: '' },
  })
  expect(w.get('.song-dialog [role="alert"]').text()).toBe(t('errors.songs.duplicate'))
  expect((w.get('.song-dialog').element as HTMLDialogElement).open).toBe(true)
})

it('previews an import with what it adds, updates and skips, and writes only when confirmed', async () => {
  const preview = { added: 3, updated: 1, unchanged: 2, new_categories: ['日語'], skipped: [{ sheet: '華語', row: 4, reason: 'no_title' }, { sheet: '華語', row: 5, reason: 'too_long' }] }
  const post = vi
    .spyOn(client, 'POST')
    .mockImplementationOnce((() => ok(preview)) as never)
    .mockImplementationOnce((() => ok(preview)) as never)
  const w = await open()
  const input = w.get('input[data-import]')
  const file = new File(['歌名\n晴天'], 'songs.csv')
  Object.defineProperty(input.element, 'files', { value: [file], configurable: true })
  await input.trigger('change')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith(
    '/api/admin/song-list/import/preview',
    expect.objectContaining({ params: { query: { format: 'csv' } }, body: file }),
  )
  const dialog = w.get('.import-dialog')
  expect(dialog.get('[data-preview]').text()).toBe(t('songList.importSummary', { added: 3, updated: 1, unchanged: 2 }))
  expect(dialog.text()).toContain('日語')
  const { titleMax, artistMax } = limits.songs
  expect(dialog.findAll('.skipped li').map((li) => li.text())).toEqual([
    `${t('songList.skipWhereSheet', { sheet: '華語', row: 4 })}：${t('songList.skip.no_title')}`,
    `${t('songList.skipWhereSheet', { sheet: '華語', row: 5 })}：歌名超過 ${titleMax} 字或歌手超過 ${artistMax} 字`,
  ])
  expect(post).toHaveBeenCalledTimes(1)
  await dialog.findAll('button').find((b) => b.text() === t('songList.importOk'))!.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith('/api/admin/song-list/import', expect.objectContaining({ body: file }))
  expect((dialog.element as HTMLDialogElement).open).toBe(false)
})

it('sends a file of exactly 5 MB for a preview', async () => {
  const post = vi.spyOn(client, 'POST').mockImplementation((() => new Promise(() => {})) as never)
  const w = await open()
  const input = w.get('input[data-import]')
  const file = new File(['x'], 'edge.xlsx')
  Object.defineProperty(file, 'size', { value: 5 * 1024 * 1024 })
  Object.defineProperty(input.element, 'files', { value: [file], configurable: true })
  await input.trigger('change')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/song-list/import/preview', expect.objectContaining({ body: file }))
})

it('refuses a file over 5 MB without sending it', async () => {
  const post = vi.spyOn(client, 'POST')
  const w = await open()
  const input = w.get('input[data-import]')
  const file = new File(['x'], 'big.xlsx')
  Object.defineProperty(file, 'size', { value: 5 * 1024 * 1024 + 1 })
  Object.defineProperty(input.element, 'files', { value: [file], configurable: true })
  await input.trigger('change')
  await flushPromises()
  expect(post).not.toHaveBeenCalled()
  expect(w.get('.import-dialog [role="alert"]').text()).toBe(errorMessage('songs.unreadable_file'))
})

const boothOn = () => {
  modules = [{ id: 'singing-booth', enabled: true, closed: false }]
  shareModules(modules as never)
}
const findButton = (w: Awaited<ReturnType<typeof open>>) => w.findAll('button').find((b) => b.text() === t('songList.findLinks'))!

it('cannot look for links without 練唱台, and says why', async () => {
  let w = await open()
  expect(findButton(w).attributes('disabled')).toBeDefined()
  expect(w.get('[data-links]').text()).toContain(t('songList.findNeedsBooth'))
  w.unmount()
  boothOn()
  booth.connected = false
  w = await open()
  expect(findButton(w).attributes('disabled')).toBeDefined()
  expect(w.get('[data-links]').text()).toContain(t('songList.findOffline'))
})

it('finds links for the songs without one, saves the sure ones and lets the streamer pick or paste the rest', async () => {
  boothOn()
  library.songs.push(song('s3', '新歌練習中'), song('s4', '天后', { artist: '陳勢安', category_id: 'c1' }))
  const video = (title: string) => ({ url: 'https://www.youtube.com/watch?v=SX_ViT4Ra7k', title, channel: '某頻道' })
  const post = vi.spyOn(client, 'POST').mockImplementation((() =>
    ok({
      found: [
        { id: 's2', video: video('米津玄師 MV「Lemon」'), sure: true },
        { id: 's3', video: null, sure: false },
        { id: 's4', video: video('天后 cover'), sure: false },
      ],
    })) as never)
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok({})) as never)
  const w = await open()
  await findButton(w).trigger('click')
  await flushPromises()
  // Only the songs without a link, as they are.
  expect(post).toHaveBeenCalledWith('/api/admin/singing-booth/find-links', {
    body: { songs: [{ id: 's2', title: 'Lemon', artist: '米津玄師' }, { id: 's3', title: '新歌練習中', artist: '' }, { id: 's4', title: '天后', artist: '陳勢安' }] },
    signal: expect.any(AbortSignal),
  })
  expect(put).toHaveBeenCalledTimes(1)
  expect(put).toHaveBeenCalledWith('/api/admin/song-list/songs/{id}', {
    params: { path: { id: 's2' } },
    body: { title: 'Lemon', artist: '米津玄師', category_id: 'c2', youtube_url: 'https://www.youtube.com/watch?v=SX_ViT4Ra7k' },
  })
  expect(w.get('[data-links]').text()).toContain(t('songList.foundSaved', { n: 1, unsure: 2 }))
  expect(w.get('[data-unsure="s3"]').text()).toContain(t('songList.foundNone'))
  expect(w.get('[data-unsure="s4"]').text()).toContain(t('songList.foundOne', { title: '天后 cover', channel: '某頻道' }))

  await w.get('[data-unsure="s4"]').findAll('button').find((b) => b.text() === t('songList.useThis'))!.trigger('click')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-list/songs/{id}', {
    params: { path: { id: 's4' } },
    body: { title: '天后', artist: '陳勢安', category_id: 'c1', youtube_url: 'https://www.youtube.com/watch?v=SX_ViT4Ra7k' },
  })
  expect(w.find('[data-unsure="s4"]').exists()).toBe(false)

  await w.get('[data-unsure="s3"] input').setValue(' https://youtu.be/dQw4w9WgXcQ ')
  await w.get('[data-unsure="s3"] form').trigger('submit')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/song-list/songs/{id}', {
    params: { path: { id: 's3' } },
    body: { title: '新歌練習中', artist: '', category_id: null, youtube_url: 'https://youtu.be/dQw4w9WgXcQ' },
  })
  expect(w.find('[data-unsure]').exists()).toBe(false)
})

it('never overwrites a link added or a song renamed while searching, and stops when the page is left', async () => {
  boothOn()
  library.songs = [song('s2', 'Lemon', { artist: '米津玄師' }), song('s3', '天后', { artist: '陳勢安' })]
  const video = { url: 'https://www.youtube.com/watch?v=SX_ViT4Ra7k', title: '米津玄師 Lemon 天后 陳勢安', channel: '' }
  vi.spyOn(client, 'POST').mockImplementation((() => {
    // While the booth searches, s2 gets a link by hand and s3 is renamed.
    library.songs = [song('s2', 'Lemon', { artist: '米津玄師', youtube_url: 'https://youtu.be/byhand00000' }), song('s3', '天后 (Live)', { artist: '陳勢安' })]
    return ok({ found: [{ id: 's2', video, sure: true }, { id: 's3', video, sure: true }] })
  }) as never)
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok({})) as never)
  let w = await open()
  await findButton(w).trigger('click')
  await flushPromises()
  expect(put).not.toHaveBeenCalled()
  expect(w.find('[data-unsure="s2"]').exists()).toBe(false)
  expect(w.get('[data-unsure="s3"]').text()).toContain('天后 (Live)')
  w.unmount()

  // Left while the search runs: the answer that comes back saves nothing.
  library.songs = [song('s2', 'Lemon', { artist: '米津玄師' })]
  let answer!: () => void
  const post = vi.spyOn(client, 'POST').mockImplementation(
    (() => new Promise((r) => (answer = () => r({ data: { found: [{ id: 's2', video, sure: true }] }, response: new Response(null, { status: 200 }) })))) as never,
  )
  w = await open()
  await findButton(w).trigger('click')
  await flushPromises()
  expect((post.mock.calls.at(-1)![1] as { signal: AbortSignal }).signal.aborted).toBe(false)
  w.unmount()
  expect((post.mock.calls.at(-1)![1] as { signal: AbortSignal }).signal.aborted).toBe(true)
  answer()
  await flushPromises()
  expect(put).not.toHaveBeenCalled()
})

it('ignores Enter in an empty link field, and drops picks for songs linked or deleted since', async () => {
  boothOn()
  library.songs = [song('s3', '新歌練習中'), song('s4', '天后'), song('s5', '倒數')]
  vi.spyOn(client, 'POST').mockImplementation((() =>
    ok({ found: ['s3', 's4', 's5'].map((id) => ({ id, video: null, sure: false })) })) as never)
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok({})) as never)
  const w = await open()
  await findButton(w).trigger('click')
  await flushPromises()
  await w.get('[data-unsure="s3"] form').trigger('submit')
  await flushPromises()
  expect(put).not.toHaveBeenCalled()
  expect(w.find('[data-unsure="s3"]').exists()).toBe(true)

  // Meanwhile 天后 got a link in the song dialog and 倒數 was deleted; saving 新歌練習中 reads the list again.
  library.songs = [song('s3', '新歌練習中', { youtube_url: 'https://youtu.be/dQw4w9WgXcQ' }), song('s4', '天后', { youtube_url: 'https://youtu.be/byhand00000' })]
  await w.get('[data-unsure="s3"] input').setValue('https://youtu.be/dQw4w9WgXcQ')
  await w.get('[data-unsure="s3"] form').trigger('submit')
  await flushPromises()
  expect(w.find('[data-unsure]').exists()).toBe(false)
})

it('keeps a pick when the Host refuses its link, and says why', async () => {
  boothOn()
  library.songs = [song('s3', '新歌練習中')]
  vi.spyOn(client, 'POST').mockImplementation((() => ok({ found: [{ id: 's3', video: null, sure: false }] })) as never)
  vi.spyOn(client, 'PUT').mockImplementation((() => fail('songs.invalid')) as never)
  const w = await open()
  await findButton(w).trigger('click')
  await flushPromises()
  await w.get('[data-unsure="s3"] input').setValue('not a link')
  await w.get('[data-unsure="s3"] form').trigger('submit')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: expect.stringContaining('新歌練習中') }))
  expect(w.find('[data-unsure="s3"]').exists()).toBe(true)
})

it('draws a long list a page at a time, and sorts it by a column before paging', async () => {
  library.songs = Array.from({ length: 120 }, (_, i) => song(`p${i}`, `歌${String(i).padStart(3, '0')}`, { request_count: i }))
  const w = await open()
  const ids = () => w.findAll('tbody tr').map((r) => r.attributes('data-song'))
  expect(ids()).toHaveLength(50)
  expect(ids()[0]).toBe('p0')
  await w.get('[data-page="1"]').trigger('click')
  expect(ids()[0]).toBe('p50')
  await w.findAll('.sort-th').find((b) => b.text() === t('songList.requested'))!.trigger('click')
  expect(ids()[0]).toBe('p119')
  await w.get('[data-page="1"]').trigger('click')
  await w.get('input[type="search"]').setValue('歌00')
  expect(ids()).toEqual(Array.from({ length: 10 }, (_, i) => `p${9 - i}`))
})

it('orders titles the same way ascending and descending, whatever order the Host sent them in', async () => {
  // The Host sorts titles by code point; the page by zh-TW collation: both directions must use the page's.
  library.songs = ['中', '大', '小', 'abc', 'Zed'].map((title, i) => song(`s${i}`, title))
  const w = await open()
  const titles = () => w.findAll('tbody tr th').map((c) => c.text())
  const up = titles()
  await w.findAll('.sort-th').find((b) => b.text() === t('songList.title'))!.trigger('click')
  expect(titles()).toEqual([...up].reverse())
})

it('deletes the ticked songs one by one after a second press', async () => {
  const del = vi.spyOn(client, 'DELETE').mockImplementation(((_: string, init: { params: { path: { id: string } } }) => {
    library.songs = (library.songs as { id: string }[]).filter((s) => s.id !== init.params.path.id)
    return ok()
  }) as never)
  const w = await open()
  expect(w.find('.bulk-float').exists()).toBe(false)
  await w.get('[data-select-all] input').setValue(true)
  expect(w.get('.bulk-float [role="status"]').text()).toBe(t('bulk.selected', { n: 2 }))
  await w.get('[data-bulk-delete]').trigger('click')
  expect(del).not.toHaveBeenCalled()
  await w.get('[data-bulk-confirm]').trigger('click')
  await flushPromises()
  expect(del.mock.calls.map((c) => (c[1] as { params: { path: { id: string } } }).params.path.id)).toEqual(['s1', 's2'])
  expect(w.findAll('[data-song]')).toHaveLength(0)
})

it('asks in a dialog that starts on cancel, so a double click on delete deletes nothing', async () => {
  const del = vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
  const w = await open()
  await w.get('[data-select-all] input').setValue(true)
  await w.get('[data-bulk-delete]').trigger('click')
  await w.get('[data-bulk-delete]').trigger('click')
  await flushPromises()
  expect(del).not.toHaveBeenCalled()
  expect(w.find('dialog [data-bulk-confirm]').exists()).toBe(true)
  expect(w.get('dialog [autofocus]').text()).toBe(t('bulk.cancel'))
})

it('keeps the bar over ticks that a page turn or a search took off screen, and deletes none of them', async () => {
  library.songs = Array.from({ length: 120 }, (_, i) => song(`p${i}`, `歌${String(i).padStart(3, '0')}`))
  const del = vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
  const w = await open()
  await w.get('[data-select-all] input').setValue(true)
  await w.get('[data-page="1"]').trigger('click')
  expect(w.get('.bulk-float [role="status"]').text()).toBe(t('bulk.selectedAway', { n: 50, m: 50 }))
  expect(w.get('[data-bulk-delete]').attributes('disabled')).toBeDefined()
  await w.get('input[type="search"]').setValue('不存在的歌')
  expect(w.get('.bulk-float [role="status"]').text()).toBe(t('bulk.selectedAway', { n: 50, m: 50 }))
  expect(del).not.toHaveBeenCalled()
})

it('drops the delete question when another page of the same number of ticks is shown', async () => {
  library.songs = Array.from({ length: 60 }, (_, i) => song(`p${i}`, `歌${String(i).padStart(3, '0')}`))
  const del = vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
  const w = await open()
  await w.get('[data-song="p0"] input[type="checkbox"]').setValue(true)
  await w.get('[data-page="1"]').trigger('click')
  await w.get('[data-song="p50"] input[type="checkbox"]').setValue(true)
  await w.get('[data-page="-1"]').trigger('click')
  await w.get('[data-bulk-delete]').trigger('click')
  expect(w.find('[data-bulk-confirm]').exists()).toBe(true)
  await w.get('[data-page="1"]').trigger('click')
  // One tick on each page: the count is the same, the songs it would delete are not.
  expect(w.find('[data-bulk-confirm]').exists()).toBe(false)
  expect(del).not.toHaveBeenCalled()
})

describe('deleting a song from its dialog', () => {
  const answerWith = (answer: () => unknown) =>
    vi.spyOn(client, 'DELETE').mockImplementation(((_: string, init: { params: { path: { id: string } } }) => {
      const { id } = init.params.path
      const res = answer() as { error?: unknown }
      if (!res.error) library.songs = (library.songs as { id: string }[]).filter((s) => s.id !== id)
      return Promise.resolve(res)
    }) as never)
  const gone = () => ({ response: new Response(null, { status: 204 }) })
  const pencil = (w: Awaited<ReturnType<typeof open>>, id: string) => w.get<HTMLButtonElement>(`[data-song="${id}"] td:last-child button`)
  /** Opens s1 and presses its 刪除; the question is on screen. */
  async function ask() {
    // Closing tells the dialog, as in a browser.
    vi.spyOn(HTMLDialogElement.prototype, 'close').mockImplementation(function (this: HTMLDialogElement, value?: string) {
      if (value !== undefined) this.returnValue = value
      this.open = false
      this.dispatchEvent(new Event('close'))
    })
    const w = await open()
    pencil(w, 's1').element.focus()
    await pencil(w, 's1').trigger('click')
    const remove = w.get<HTMLButtonElement>('.song-dialog .delete')
    remove.element.focus()
    await remove.trigger('click')
    await flushPromises()
    const answer = (label: string) => w.findAll('.confirm button').find((b) => b.text() === label)!
    return { w, remove, answer }
  }

  it('asks first, on cancel, which deletes nothing and goes back to the button', async () => {
    const del = answerWith(gone)
    const { w, remove, answer } = await ask()
    expect(w.get('.confirm h2').text()).toBe(t('songList.deleteTitle', { title: '晴天' }))
    expect(document.activeElement).toBe(answer(t('features.cancel')).element)
    await answer(t('features.cancel')).trigger('click')
    await flushPromises()
    expect(del).not.toHaveBeenCalled()
    expect((w.get('.song-dialog').element as HTMLDialogElement).open).toBe(true)
    expect(document.activeElement).toBe(remove.element)
  })

  it('deletes once confirmed and goes to the next song', async () => {
    const del = answerWith(gone)
    const { w, answer } = await ask()
    await answer(t('songList.delete')).trigger('click')
    await flushPromises()
    expect(del).toHaveBeenCalledOnce()
    expect(w.findAll('[data-song]').map((r) => r.attributes('data-song'))).toEqual(['s2'])
    expect((w.get('.song-dialog').element as HTMLDialogElement).open).toBe(false)
    expect(document.activeElement).toBe(pencil(w, 's2').element)
  })

  it('stays in the song dialog with the reason when it is refused', async () => {
    answerWith(() => ({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) }))
    const { w, remove, answer } = await ask()
    await answer(t('songList.delete')).trigger('click')
    await flushPromises()
    expect(w.get('.song-dialog [role="alert"]').text()).toBe(errorMessage('internal'))
    expect(document.activeElement).toBe(remove.element)
  })
})

it('does not turn to a page again that a delete emptied, when songs are added later', async () => {
  library.songs = Array.from({ length: 101 }, (_, i) => song(`p${String(i).padStart(3, '0')}`, `歌${String(i).padStart(3, '0')}`))
  vi.spyOn(client, 'PUT').mockImplementation((() => ok({})) as never)
  const w = await open()
  // Any change reads the list again.
  const reread = async () => {
    await w.get('.chips [data-category="c2"]').trigger('click')
    await flushPromises()
  }
  const pager = w.findComponent({ name: 'TablePager' })
  pager.vm.$emit('page', 2)
  await flushPromises()
  expect(w.findAll('[data-song]').map((r) => r.attributes('data-song'))).toEqual(['p100'])
  const all = library.songs
  library.songs = all.slice(0, 100)
  await reread()
  expect(w.findAll('[data-song]')).toHaveLength(50)
  library.songs = all
  await reread()
  expect(w.findAll('[data-song]')[0]!.attributes('data-song')).toBe('p050')
})

it('shows how far a bulk delete is, can stop it, and gives the focus to the search box after', async () => {
  const answers: (() => void)[] = []
  const del = vi.spyOn(client, 'DELETE').mockImplementation(
    (() => new Promise((r) => answers.push(() => r({ response: new Response(null, { status: 204 }) })))) as never,
  )
  const w = await open()
  await w.get('[data-select-all] input').setValue(true)
  await w.get('[data-bulk-delete]').trigger('click')
  await w.get('[data-bulk-confirm]').trigger('click')
  await flushPromises()
  expect(w.get('.bulk-float [role="status"]').text()).toBe(t('bulk.progress', { done: 0, total: 2 }))
  await w.get('[data-bulk-stop]').trigger('click')
  answers.shift()!()
  await flushPromises()
  expect(del).toHaveBeenCalledTimes(1)
  expect(w.find('[data-bulk-stop]').exists()).toBe(false)
  expect(document.activeElement).toBe(w.get('input[type="search"]').element)
})

it('keeps the bulk bar and the focus when every song is ticked or the ticks are cleared', async () => {
  const w = await open()
  await w.get('[data-song="s1"] input[type="checkbox"]').setValue(true)
  const bar = w.get('.bulk-float').element
  const all = w.findAll('.bulk-float button').find((b) => b.text() === t('bulk.all'))!
  ;(all.element as HTMLElement).focus()
  await all.trigger('click')
  await flushPromises()
  expect(w.get('.bulk-float').element).toBe(bar)
  expect(document.activeElement).toBe(w.get('[data-bulk-clear]').element)
  await w.get('[data-bulk-clear]').trigger('click')
  await flushPromises()
  expect(w.find('.bulk-float').exists()).toBe(false)
  expect(document.activeElement).toBe(w.get('input[type="search"]').element)
})

it('lets the keyboard pass a long page of songs', async () => {
  library.songs = Array.from({ length: 20 }, (_, i) => song(`p${i}`, `歌${String(i).padStart(3, '0')}`))
  const w = await open()
  await w.get('.skip-list').trigger('click')
  expect(document.activeElement?.textContent).toBe(t('shownList.end'))
  // The page's own search box is the only one over the songs.
  expect(w.findAll('.shown-search')).toHaveLength(0)
})

it('leaves a song opened meanwhile alone when an earlier save ends, and says a refusal in a toast', async () => {
  const answers: ((v: unknown) => void)[] = []
  vi.spyOn(client, 'PUT').mockImplementation((() => new Promise((r) => answers.push(r))) as never)
  const w = await open()
  const dialog = () => w.get('.song-dialog').element as HTMLDialogElement
  const edit = (id: string) => w.get(`[data-song="${id}"] td:last-child button`).trigger('click')
  await edit('s1')
  await w.get('#song-form').trigger('submit')
  dialog().close()
  await edit('s2')
  answers[0](await ok({}))
  await flushPromises()
  expect(dialog().open).toBe(true)
  expect((w.get('#song-name').element as HTMLInputElement).value).toBe('Lemon')

  await w.get('#song-form').trigger('submit')
  dialog().close()
  answers[1](await fail('songs.duplicate'))
  await flushPromises()
  expect(w.find('.song-dialog [role="alert"]').exists()).toBe(false)
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: t('errors.songs.duplicate') }))
})

it('shows the preview of the file picked last', async () => {
  const answers: ((v: unknown) => void)[] = []
  vi.spyOn(client, 'POST').mockImplementation((() => new Promise((r) => answers.push(r))) as never)
  const w = await open()
  const input = w.get('input[data-import]')
  const pick = (name: string) => {
    Object.defineProperty(input.element, 'files', { value: [new File(['x'], name)], configurable: true })
    return input.trigger('change')
  }
  const preview = (added: number) => ok({ added, updated: 0, unchanged: 0, new_categories: [], skipped: [] })
  await pick('first.csv')
  ;(w.get('.import-dialog').element as HTMLDialogElement).close()
  await pick('second.csv')
  answers[1](await preview(2))
  await flushPromises()
  answers[0](await preview(1))
  await flushPromises()
  expect(w.get('[data-preview]').text()).toBe(t('songList.importSummary', { added: 2, updated: 0, unchanged: 0 }))
})
