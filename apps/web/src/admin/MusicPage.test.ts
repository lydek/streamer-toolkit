// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import MultiSelect from 'openvue/multiselect'
import Select from 'openvue/select'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { type Schemas, client } from './api'
import { formatLength } from '../clock'
import { MUSIC_MAX_BYTES } from './music'
import MusicPage from './MusicPage.vue'
import { switchProfile } from './profiles'
import { testRouter } from './testRouter'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const t = i18n.global.t
// jsdom has no dialogs; a playlist just made opens its song picker.
HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
  this.open = true
}
const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const fail = (code: string, status: number) => Promise.resolve({ error: { code }, response: new Response(null, { status }) })

let library: Schemas['MusicLibrary']
// Lengths in seconds that the fake `<audio>` reads per URL.
let lengths: Record<string, number>
let get: ReturnType<typeof vi.fn>, post: ReturnType<typeof vi.fn>, put: ReturnType<typeof vi.fn>
let socket: { onmessage?: (e: { data: string }) => void }

/** One of the background music pages: 播放 (the default), 音樂歌單 or 音樂庫. */
async function page(part?: 'player' | 'playlists' | 'library') {
  const wrapper = mount(MusicPage, { props: { part }, global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return wrapper
}

function chooseFiles(wrapper: Awaited<ReturnType<typeof page>>, files: File[]) {
  const input = wrapper.get<HTMLInputElement>('#music-file')
  Object.defineProperty(input.element, 'files', { value: files, configurable: true })
  return input.trigger('change')
}

beforeEach(() => {
  library = {
    tracks: [
      { id: 't1', title: 'Lo-fi Morning', duration_ms: 188_000, missing: false, used_by: [] },
      { id: 't2', title: 'Gone', duration_ms: 60_000, missing: true, used_by: [] },
    ],
    playlists: [{ id: 'p1', name: '聊天時段', tracks: ['t1'], used_by: [] }],
    scene_rules: [],
  }
  lengths = {}
  vi.stubGlobal(
    'Audio',
    class {
      duration = NaN
      onloadedmetadata: (() => void) | null = null
      onerror: (() => void) | null = null
      set src(url: string) {
        queueMicrotask(() => {
          if (url in lengths) {
            this.duration = lengths[url]
            this.onloadedmetadata?.()
          } else this.onerror?.()
        })
      }
    },
  )
  vi.stubGlobal(
    'WebSocket',
    class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    },
  )
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  get = vi.fn((path: string) => (path === '/api/admin/sounds' ? ok({ sounds: [], slots: {}, volume: 80 }) : ok(structuredClone(library))))
  post = vi.fn((path: string, init: { params?: { query: { name: string } }; body: { name: string } }) => {
    if (path === '/api/admin/music/playlists') {
      const p = { id: `p${library.playlists.length + 1}`, name: init.body.name, tracks: [], used_by: [] }
      library.playlists.push(p)
      return ok(p)
    }
    const track = { id: `t${library.tracks.length + 1}`, title: init.params!.query.name.replace(/\.\w+$/, ''), duration_ms: null, missing: false, used_by: [] }
    library.tracks.push(track)
    return ok(track)
  })
  put = vi.fn((path: string, init: { params: { path: { id: string } }; body: { duration_ms: number } }) => {
    if (path === '/api/admin/music/{id}/duration') library.tracks.find((t) => t.id === init.params.path.id)!.duration_ms = init.body.duration_ms
    return ok()
  })
  vi.spyOn(client, 'GET').mockImplementation(get as never)
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  toastAdd.mockReset()
})

enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('MusicPage', () => {
  it('lists each track with its length, or says its file is gone', async () => {
    const wrapper = await page('library')
    const rows = wrapper.findAll('li.track')
    expect(rows.map((r) => (r.get('input').element as HTMLInputElement).value)).toEqual(['Lo-fi Morning', 'Gone'])
    expect(rows[0].text()).toContain('3:08')
    expect(rows[1].text()).toContain(t('music.missing'))
    expect(rows[1].get(`[aria-label="${t('music.play', { title: 'Gone' })}"]`).attributes('disabled')).toBeDefined()
  })

  it.each(['player', 'playlists', 'library'] as const)('says the %s part could not be read, and asks again', async (part) => {
    get.mockImplementation(() => fail('music.storage_failed', 500))
    const wrapper = await page(part)
    expect(wrapper.text()).toContain(errorMessage('music.storage_failed'))
    expect(wrapper.findAll('button').some((b) => b.text() === t('loadFailed.retry'))).toBe(true)
  })

  it('imports each chosen file up to the limit, refuses one byte over, and measures the new tracks', async () => {
    lengths['/music/t3'] = 125.4
    const wrapper = await page('library')
    const edge = new File(['ID3'], 'Opening.mp3')
    Object.defineProperty(edge, 'size', { value: MUSIC_MAX_BYTES })
    const big = new File(['x'], 'big.wav')
    Object.defineProperty(big, 'size', { value: MUSIC_MAX_BYTES + 1 })
    await chooseFiles(wrapper, [edge, big])
    await flushPromises()

    expect(post).toHaveBeenCalledTimes(1)
    expect(post.mock.calls[0][1].params.query.name).toBe('Opening.mp3')
    expect(wrapper.get('[role="alert"]').text()).toBe(
      t('music.importFailed', { file: 'big.wav', reason: errorMessage('music.too_large') }),
    )
    expect(put).toHaveBeenCalledWith('/api/admin/music/{id}/duration', { params: { path: { id: 't3' } }, body: { duration_ms: 125_400 } })
    const added = wrapper.findAll('li.track')[2]
    expect((added.get('input').element as HTMLInputElement).value).toBe('Opening')
    expect(added.text()).toContain('2:05')
  })

  // Vue drops the emits of an unmounted component, and the search unmounts a row.
  it.each([true, false])('shows a track\'s new name when the search took its row away (saved while away: %s)', async (whileAway) => {
    library.tracks.push(...Array.from({ length: 20 }, (_, i) => ({ id: `x${i}`, title: `Filler ${i}`, duration_ms: 1000, missing: false, used_by: [] })))
    let save!: () => void
    put.mockImplementation(
      (path: string, init: { params: { path: { id: string } }; body: { title: string } }) =>
        new Promise((resolve) => {
          save = () => {
            library.tracks.find((t) => t.id === init.params.path.id)!.title = init.body.title
            resolve(ok())
          }
        }),
    )
    const wrapper = await page('library')
    const input = wrapper.get('li.track input')
    await input.setValue('Renamed')
    await input.trigger('blur')
    await flushPromises()
    const search = wrapper.get('.shown-search')
    await search.setValue('zzzz')
    expect(wrapper.findAll('li.track')).toHaveLength(0)
    if (!whileAway) await search.setValue('')
    save()
    await flushPromises()
    if (whileAway) await search.setValue('')
    expect((wrapper.get('li.track input').element as HTMLInputElement).value).toBe('Renamed')
  })

  it('shows a playlist\'s new name when the search took its row away before the save finished', async () => {
    library.playlists.push(...Array.from({ length: 20 }, (_, i) => ({ id: `q${i}`, name: `Filler ${i}`, tracks: [], used_by: [] })))
    let save!: () => void
    put.mockImplementation(
      (path: string, init: { body: { name: string } }) =>
        new Promise((resolve) => {
          save = () => {
            library.playlists[0]!.name = init.body.name
            resolve(ok())
          }
        }),
    )
    const wrapper = await page('playlists')
    await wrapper.get('tbody.playlist .opener').trigger('click')
    const input = wrapper.get('tbody.playlist .name-input')
    await input.setValue('Renamed')
    await input.trigger('blur')
    await flushPromises()
    const search = wrapper.get('.shown-search')
    await search.setValue('zzzz')
    save()
    await flushPromises()
    await search.setValue('')
    expect(wrapper.get('tbody.playlist b').text()).toBe('Renamed')
  })

  it('shows why the Host refused a file', async () => {
    post.mockImplementation(() => fail('music.unsupported_type', 400))
    const wrapper = await page('library')
    await chooseFiles(wrapper, [new File(['RIFF'], 'fake.mp3')])
    await flushPromises()
    expect(wrapper.get('[role="alert"]').text()).toContain(t('errors.music.unsupported_type'))
    expect(toastAdd).not.toHaveBeenCalled()
  })

  it('puts a track into playlists and adds new playlists', async () => {
    // 音樂歌單 adds playlists; 音樂庫 puts tracks into them.
    const wrapper = await page('playlists')
    await wrapper.get('#new-playlist').setValue('遊戲 BGM')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/music/playlists', { body: { name: '遊戲 BGM' } })
    expect(wrapper.findAll('tbody.playlist')).toHaveLength(2)

    const tracks = await page('library')
    const select = tracks.findAllComponents(MultiSelect)[1]
    expect(select.props('modelValue')).toEqual([])
    select.vm.$emit('update:modelValue', ['p1', 'p2'])
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/music/{id}/playlists', {
      params: { path: { id: 't2' } },
      body: { playlists: ['p1', 'p2'] },
    })
  })
})

describe('MusicPage player', () => {
  const player = (p: Partial<Schemas['BgmPlayerPayload']> = {}) => ({
    id: 'b',
    type: 'bgm.player',
    version: 1,
    seq: 1,
    occurredAt: new Date().toISOString(),
    source: 'system',
    payload: { state: 'stopped', playlist: null, track: null, positionMs: 0, onAir: true, shuffle: false, volume: 50, rule: null, trackIndex: null, trackCount: null, ...p },
  })
  const snapshot = (event: ReturnType<typeof player>) => ({
    type: 'snapshot',
    version: 1,
    seq: 1,
    payload: { 'chat.message': [], 'chat.removed': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [event], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [] },
  })
  const receive = async (msg: unknown) => {
    socket.onmessage!({ data: JSON.stringify(msg) })
    await flushPromises()
  }
  const control = (wrapper: Awaited<ReturnType<typeof page>>, key: string) =>
    wrapper.get<HTMLButtonElement>(`[aria-label="${t(`music.player.${key}`)}"]`)
  const slide = async (wrapper: Awaited<ReturnType<typeof page>>, id: string, value: number) => {
    const input = wrapper.get<HTMLInputElement>(`#${id}`)
    await input.setValue(value)
    await input.trigger('change')
    await flushPromises()
  }

  it('plays the chosen playlist and shows what plays, or that no overlay is open', async () => {
    const wrapper = await page()
    await receive(snapshot(player()))
    expect(wrapper.text()).toContain(t('music.player.stopped'))
    expect(control(wrapper, 'play').element.disabled).toBe(true)
    expect(control(wrapper, 'play').classes()).toContain('play-big')

    wrapper.findAllComponents(Select)[0].vm.$emit('update:modelValue', 'p1')
    await flushPromises()
    await control(wrapper, 'play').trigger('click')
    expect(post).toHaveBeenCalledWith('/api/admin/music/player', { body: { action: 'play', playlist: 'p1' } })

    const track = { id: 't1', title: 'Lo-fi Morning', url: '/music/t1', durationMs: 188_000 }
    await receive({ ...player({ state: 'playing', playlist: 'p1', track, positionMs: 65_000 }), seq: 2 })
    // The pause button already says it plays, so the line is the title alone.
    expect(wrapper.get('.player .now').text()).toBe('Lo-fi Morning')
    expect(wrapper.findAll('.prog .time').map((x) => x.text())).toEqual(['1:05', '3:08'])
    expect(wrapper.get('#player-position').attributes('aria-valuetext')).toBe('1:05 / 3:08')
    expect(wrapper.find('[role="status"]').exists()).toBe(false)
    // The one big play button becomes 暫停 while playing.
    expect(control(wrapper, 'pause').classes()).toContain('play-big')
    await control(wrapper, 'pause').trigger('click')
    expect(post).toHaveBeenLastCalledWith('/api/admin/music/player', { body: { action: 'pause' } })
    await slide(wrapper, 'player-position', 120_000)
    expect(post).toHaveBeenLastCalledWith('/api/admin/music/player', { body: { action: 'seek', position_ms: 120_000 } })
    for (const key of ['next', 'previous', 'stop']) {
      await control(wrapper, key).trigger('click')
      expect(post).toHaveBeenLastCalledWith('/api/admin/music/player', { body: { action: key } })
    }

    // Not pretending: without a music overlay it says so instead of the track.
    await receive({ ...player({ state: 'playing', playlist: 'p1', track, onAir: false }), seq: 3 })
    expect(wrapper.get('[role="status"]').text()).toBe(t('music.player.offAir'))
    expect(wrapper.get('.player .now').text()).not.toContain('Lo-fi Morning')
  })

  it('names the rule that started the music, the track place, and marks that rule by id', async () => {
    const rule = (id: string) => ({ id, name: id, scenes: ['Game'], playlist: 'p1', shuffle: false, volume: 50, autoplay: true, stop_on_leave: false, enabled: true })
    library.scene_rules = [rule('r1'), rule('r2')]
    const wrapper = await page()
    const track = { id: 't1', title: 'Lo-fi Morning', url: '/music/t1', durationMs: 188_000 }
    const playing = { state: 'playing' as const, playlist: 'p1', track, trackIndex: 1, trackCount: 8 }
    await receive(snapshot(player({ ...playing, rule: { id: 'r2', name: '<b>Game</b>' } })))
    const place = t('music.player.trackOf', { index: 2, count: 8 })
    expect(wrapper.get('.pl-title .where').text()).toBe(`${t('music.player.rule', { rule: '<b>Game</b>' })} · ${place}`)
    expect(wrapper.findAll('.rule-group .playing')).toHaveLength(1)
    expect(wrapper.findAll('.rule-group')[1].get('.playing').text()).toBe(t('music.rules.playing'))
    // Played by hand: no rule named or marked.
    await receive({ ...player(playing), seq: 2 })
    expect(wrapper.get('.pl-title .where').text()).toBe(place)
    expect(wrapper.find('.rule-group .playing').exists()).toBe(false)
  })

  it('saves the music volume and the order', async () => {
    const wrapper = await page()
    await receive(snapshot(player()))
    // The sound master volume is on 音效 only.
    expect(wrapper.find('#sound-volume').exists()).toBe(false)
    await slide(wrapper, 'player-volume', 30)
    expect(put).toHaveBeenCalledWith('/api/admin/music/player/options', { body: { volume: 30, shuffle: false } })
    await wrapper.get('#player-shuffle').setValue(true)
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/music/player/options', { body: { volume: 50, shuffle: true } })
  })

  it('shows why the Host refused to play', async () => {
    post.mockImplementation(() => fail('music.nothing_to_play', 409))
    const wrapper = await page()
    await receive(snapshot(player({ playlist: 'p1' })))
    await control(wrapper, 'play').trigger('click')
    await flushPromises()
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.music.nothing_to_play') }))
  })
})

describe('formatLength', () => {
  it('shows minutes and seconds, and hours once there are any', () => {
    expect(formatLength(188_000)).toBe('3:08')
    expect(formatLength(59_600)).toBe('1:00')
    expect(formatLength(36_000_000)).toBe('10:00:00')
  })

  it.each([
    [0, '0:00'],
    [59_900, '1:00'],
    [3_600_000, '1:00:00'],
    [-5_000, '0:00'],
    [NaN, '0:00'],
    [Infinity, '0:00'],
  ])('%d ms is %s', (ms, text) => {
    expect(formatLength(ms)).toBe(text)
  })
})

describe('MusicPage scene rules', () => {
  const rule = (p: Partial<Schemas['SceneRuleBody']> = {}): Schemas['SceneRuleBody'] => ({
    id: 'r1',
    name: '聊天',
    scenes: ['Chat'],
    playlist: 'p1',
    shuffle: false,
    volume: 60,
    autoplay: true,
    stop_on_leave: true,
    enabled: true,
    ...p,
  })
  const obsSnapshot = (scenes: string[]) => ({
    type: 'snapshot',
    version: 1,
    seq: 1,
    payload: {
      'chat.message': [],
      'chat.removed': [],
      'obs.status': [],
      'obs.state': [
        {
          id: 'o',
          type: 'obs.state',
          version: 1,
          seq: 1,
          occurredAt: '',
          source: 'system',
          payload: { scene: scenes[0], scenes: scenes.map((name) => ({ name, items: [] })), inputs: [], streaming: false, recording: false },
        },
      ],
      'presentation.queue': [],
      'stream.status': [],
      'bgm.player': [],
      'counter.values': [],
      'counter.marathon': [],
      'screen.break': [],
      'screen.warnings': [],
      'screen.appearance': [],
      'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
    },
  })

  const edit = (wrapper: Awaited<ReturnType<typeof page>>, name = '聊天') =>
    wrapper.get(`[aria-label="${t('music.rules.editFor', { name })}"]`).trigger('click')

  it('draws the edit form of the rule being edited only', async () => {
    library.scene_rules = [rule(), rule({ id: 'r2', name: '遊戲' }), rule({ id: 'r3', name: '唱歌' })]
    const wrapper = await page()
    expect(wrapper.findAll('.edit-row')).toHaveLength(0)
    await edit(wrapper, '遊戲')
    expect(wrapper.findAll('.edit-row').map((r) => r.attributes('id'))).toEqual(['rule-edit-1'])
    await edit(wrapper, '遊戲')
    expect(wrapper.findAll('.edit-row')).toHaveLength(0)
  })

  it('names the scene on air in the page head, following OBS', async () => {
    const wrapper = await page()
    expect(wrapper.find('.scene-pill').exists()).toBe(false)
    socket.onmessage!({ data: JSON.stringify(obsSnapshot(['Chat', 'Game'])) })
    await flushPromises()
    expect(wrapper.get('.scene-pill').text()).toBe(t('music.currentScene', { scene: 'Chat' }))
    const next = obsSnapshot(['Game', 'Chat']).payload['obs.state'][0]
    socket.onmessage!({ data: JSON.stringify({ ...next, id: 'o2', seq: 2 }) })
    await flushPromises()
    expect(wrapper.get('.scene-pill').text()).toBe(t('music.currentScene', { scene: 'Game' }))
  })

  it('switches profiles only after the queued rule saves, and takes no edit meanwhile', async () => {
    library.scene_rules = [rule()]
    get.mockImplementation((path: string) => (path === '/api/admin/music' ? ok(structuredClone(library)) : ok([])))
    const answers: (() => void)[] = []
    put.mockImplementation(() => new Promise((resolve) => answers.push(() => resolve({ response: new Response(null, { status: 204 }) }))))
    post.mockImplementation(() => ok({ previous: 'A', held: [], unlinked: [], profiles: [] }))
    const wrapper = await page()
    await edit(wrapper)
    const volume = wrapper.get<HTMLInputElement>('#rule-volume-0')
    for (const value of [35, 40]) {
      await volume.setValue(value)
      await volume.trigger('change')
    }
    const switching = switchProfile('B')
    await flushPromises()
    const rules = () => wrapper.getComponent({ name: 'SceneRules' }).element as HTMLElement
    expect(rules().hasAttribute('inert')).toBe(true)
    // Each answer lets the next queued save out; the switch waits for the last.
    for (let next = 0; next < answers.length; next++) {
      expect(post).not.toHaveBeenCalled()
      answers[next]()
      await flushPromises()
    }
    expect(answers.length).toBeGreaterThan(1)
    await switching
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/profile-switch', expect.anything())
    expect(rules().hasAttribute('inert')).toBe(false)
  })

  it('lists the scenes without a rule, saves every change and adds rules', async () => {
    library.scene_rules = [rule()]
    const wrapper = await page()
    socket.onmessage!({ data: JSON.stringify(obsSnapshot(['Chat', 'Singing'])) })
    await flushPromises()
    expect(wrapper.text()).toContain(t('music.rules.unmappedList', { scenes: 'Singing' }))
    // Three by name, then how many there are.
    socket.onmessage!({ data: JSON.stringify(obsSnapshot(['Chat', 'Singing', 'B', 'C', 'D'])) })
    await flushPromises()
    expect(wrapper.text()).toContain(t('music.rules.unmappedList', { scenes: t('music.rules.unmappedMore', { scenes: 'Singing、B、C', n: 4 }) }))
    socket.onmessage!({ data: JSON.stringify(obsSnapshot(['Chat', 'Singing'])) })
    await flushPromises()

    await edit(wrapper)
    const volume = wrapper.get<HTMLInputElement>('#rule-volume-0')
    await volume.setValue(35)
    await volume.trigger('change')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/music/scene-rules', { body: [rule({ volume: 35 })] })

    await wrapper.get('#rule-leave-0').setValue(false)
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/music/scene-rules', { body: [rule({ stop_on_leave: false })] })

    const add = wrapper.findAll('button').find((b) => b.text() === t('music.rules.add'))!
    await add.trigger('click')
    await flushPromises()
    expect(put.mock.lastCall![1].body[1]).toEqual(
      rule({ id: '', name: t('music.rules.newName', { n: 2 }), scenes: [], volume: 50 }),
    )
  })

  it('asks before it deletes a rule, then moves on to the next one', async () => {
    library.scene_rules = [rule(), rule({ id: 'r2', name: '遊戲' })]
    const wrapper = await page()
    await edit(wrapper)
    const saves = put.mock.calls.length
    await wrapper.get('.edit-row .pi-trash').trigger('click')
    expect(put.mock.calls.length).toBe(saves)
    await wrapper.get('.edit-row .delete .p-button-danger').trigger('click')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/music/scene-rules', { body: [rule({ id: 'r2', name: '遊戲' })] })
    expect(document.activeElement?.getAttribute('aria-label')).toBe(t('music.rules.editFor', { name: '遊戲' }))
  })

  it('keeps a saved change when the list could not be read again before the next save fails', async () => {
    library.scene_rules = [rule()]
    const wrapper = await page()
    await edit(wrapper)
    const get = vi.mocked(client.GET)
    const reads = get.getMockImplementation()!
    get.mockImplementation((() => fail('internal', 500)) as never)
    await wrapper.get('#rule-leave-0').setValue(false)
    await flushPromises()
    put.mockImplementationOnce(() => fail('settings.save_failed', 500))
    await wrapper.get('#rule-volume-0').setValue(35)
    await wrapper.get('#rule-volume-0').trigger('change')
    await flushPromises()
    get.mockImplementation(reads)
    await wrapper.get('#rule-volume-0').setValue(70)
    await wrapper.get('#rule-volume-0').trigger('change')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/music/scene-rules', { body: [rule({ stop_on_leave: false, volume: 70 })] })
  })

  it('keeps a change being saved when a read from before it arrives', async () => {
    library.scene_rules = [rule()]
    const wrapper = await page()
    await edit(wrapper)
    const get = vi.mocked(client.GET)
    const reads = get.getMockImplementation()!
    const before = structuredClone(library)
    let arrive!: () => void
    get.mockImplementationOnce((() => new Promise((resolve) => (arrive = () => resolve({ data: before, response: new Response(null, { status: 200 }) })))) as never)
    await wrapper.get('#rule-leave-0').setValue(false)
    await flushPromises()
    get.mockImplementation(reads)
    let answer!: () => void
    put.mockImplementationOnce(() => new Promise((resolve) => (answer = () => resolve({ response: new Response(null, { status: 204 }) }))))
    await wrapper.get('#rule-volume-0').setValue(35)
    await wrapper.get('#rule-volume-0').trigger('change')
    await flushPromises()
    arrive()
    await flushPromises()
    expect(wrapper.get<HTMLInputElement>('#rule-volume-0').element.value).toBe('35')
    expect(wrapper.get<HTMLInputElement>('#rule-leave-0').element.checked).toBe(false)
    answer()
    await flushPromises()
  })

  it('goes back to the last change that was saved when the one after it fails', async () => {
    library.scene_rules = [rule()]
    const wrapper = await page()
    await edit(wrapper)
    let answer!: () => void
    put.mockImplementationOnce((_: string, init: { body: Schemas['MusicLibrary']['scene_rules'] }) => {
      library.scene_rules = structuredClone(init.body)
      return new Promise((resolve) => (answer = () => resolve({ response: new Response(null, { status: 204 }) })))
    })
    put.mockImplementationOnce(() => fail('settings.save_failed', 500))
    await wrapper.get('#rule-leave-0').setValue(false)
    await flushPromises()
    const volume = wrapper.get<HTMLInputElement>('#rule-volume-0')
    await volume.setValue(35)
    await volume.trigger('change')
    answer()
    await flushPromises()
    expect(wrapper.get<HTMLInputElement>('#rule-leave-0').element.checked).toBe(false)
    expect(wrapper.get<HTMLInputElement>('#rule-volume-0').element.value).toBe(String(rule().volume))
    // The next change is sent with the saved one, not over it.
    await wrapper.get('#rule-volume-0').setValue(60)
    await wrapper.get('#rule-volume-0').trigger('change')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/music/scene-rules', { body: [rule({ stop_on_leave: false, volume: 60 })] })
  })

  it('shows a rule whose playlist is gone, which cannot be enabled', async () => {
    library.scene_rules = [rule({ playlist: null, enabled: false })]
    const wrapper = await page()
    expect(wrapper.text()).toContain(t('music.rules.playlistGone'))
    expect(wrapper.get('#rule-enabled-0').attributes('disabled')).toBeDefined()
    expect(wrapper.text()).toContain(t('scene.notConnected'))
  })

  it('lists the rules a playlist or track deletion affects', async () => {
    library.playlists[0].used_by = ['聊天']
    library.tracks[0].used_by = ['聊天']
    const playlists = await page('playlists')
    const deleteIn = (wrapper: typeof playlists, row: string) =>
      wrapper.get(row).findAll('button').find((b) => b.find('.pi-trash').exists())!.trigger('click')
    await deleteIn(playlists, 'tbody.playlist')
    expect(playlists.get('tbody.playlist').text()).toContain(t('music.playlistUsedBy'))
    expect(playlists.get('tbody.playlist .confirm li').text()).toBe('聊天')
    const tracks = await page('library')
    await deleteIn(tracks, 'li.track')
    expect(tracks.get('li.track').text()).toContain(t('music.trackUsedBy'))
  })
})
