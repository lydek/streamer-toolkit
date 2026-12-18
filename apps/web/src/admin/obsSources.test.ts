import { describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import { OVERLAYS, addOverlay, missingFrom, obsPresence, obsProblems, overlayRows, pickedBoard, presenceTint, sourceSize, useObsSources } from './obsSources'

const source = (name: string, overlay: string, scenes: string[], indirect: { scene: string; via: 'group' | 'nested' }[] = []) => ({ name, overlay, scenes, indirect })

describe('overlayRows', () => {
  it('gathers the sources of each overlay, the scenes they are in, and keeps grey rows for unbuilt ones', () => {
    const rows = overlayRows([
      source('Chat', '/overlay/chat/', ['Game', 'Talk']),
      source('Chat 2', '/overlay/chat/?x=1', ['Talk']),
      source('Cards', '/overlay/checkin/', ['Game']),
    ])
    const chat = rows.find((r) => r.key === 'chat')!
    expect(chat.sources.map((s) => s.name)).toEqual(['Chat', 'Chat 2'])
    expect(chat.scenes).toEqual(['Game', 'Talk'])
    expect(rows.find((r) => r.key === 'checkin')!.sources).toHaveLength(1)
    expect(rows.find((r) => r.key === 'bgm')!.sources).toEqual([])
    const goals = rows.find((r) => r.key === 'goals')!
    expect([goals.url, goals.entry.path]).toEqual([undefined, undefined])
    expect(rows.find((r) => r.key === 'songs')!.url).toContain('/overlay/songs/')
  })

  it('acts as the picked board in 「排行榜：其他」: the one OBS has, else a new one', () => {
    const overlay = '/overlay/leaderboard/?period=stream&board=bits'
    const rows = overlayRows([{ name: 'Bits', overlay, scenes: ['Game'], indirect: [] }])
    expect(pickedBoard(rows, 'bits', 'stream')).toMatchObject({ key: 'leaderboard-other', url: overlay, scenes: ['Game'] })
    expect(pickedBoard(rows, 'chat', 'all')).toMatchObject({
      key: 'leaderboard-other',
      url: '/overlay/leaderboard/?board=chat&period=all',
      board: { board: 'chat', period: 'all' },
      scenes: [],
    })
  })

  it('gives a leaderboard one row per board and period in OBS, then 「其他」', () => {
    const rows = overlayRows([
      source('Bits', '/overlay/leaderboard/?board=bits&period=stream', ['Game']),
      source('Bits again', '/overlay/leaderboard/?board=bits&period=stream', ['Talk']),
      source('Broken', '/overlay/leaderboard/', []),
    ]).filter((r) => r.entry.id === 'leaderboard')
    expect(rows.map((r) => [r.key, r.board, r.sources.length])).toEqual([
      ['/overlay/leaderboard/?board=bits&period=stream', { board: 'bits', period: 'stream' }, 2],
      ['leaderboard-other', undefined, 0],
    ])
  })

  it('leaves out the overlays of modules turned off', () => {
    const ids = overlayRows([], new Set(['counter', 'warnings'])).map((r) => r.key)
    expect(ids).not.toContain('counter')
    expect(ids).not.toContain('warnings')
    // The marathon and the break card have switches of their own.
    expect(ids).toContain('marathon')
    expect(ids).toContain('break')
  })

  it('has its texts for every overlay that can be added', () => {
    // The leaderboard names its rows by board and period, so its keys differ.
    for (const o of OVERLAYS.filter((o) => o.path && o.id !== 'leaderboard')) {
      for (const key of ['names', 'desc', 'twice']) expect(i18n.global.te(`obsSources.${key}.${o.id}`), `${key}.${o.id}`).toBe(true)
    }
  })

  it('has one row per overlay, so 投票與預測 is listed once and goes with its module', () => {
    const ids = OVERLAYS.map((o) => o.id)
    expect(new Set(ids).size).toBe(ids.length)
    expect(overlayRows([]).filter((r) => r.key === 'polls')).toHaveLength(1)
    expect(overlayRows([], new Set(['polls'])).map((r) => r.key)).not.toContain('polls')
  })
})

describe('presenceTint', () => {
  it('is green on air, yellow off air or added twice, grey not added or OBS down (prototype chips)', () => {
    expect(presenceTint({ kind: 'in', scenes: 2, live: true })).toBe('green')
    expect(presenceTint({ kind: 'in', scenes: 2, live: false })).toBe('yellow')
    expect(presenceTint({ kind: 'duplicate', sources: 2 })).toBe('yellow')
    expect(presenceTint({ kind: 'missing' })).toBe('muted')
    expect(presenceTint({ kind: 'offline' })).toBe('muted')
  })
})

describe('obsPresence', () => {
  const data = (sources: ReturnType<typeof source>[]) => ({ connected: true, local: true, live_scene: 'Game', scenes: ['Game', 'Talk'], sources })

  it('says whether OBS is offline, has the overlay nowhere, twice, or in how many scenes with the live one', () => {
    expect(obsPresence('/overlay/chat/', undefined)).toEqual({ kind: 'offline' })
    expect(obsPresence('/overlay/chat/', { ...data([]), connected: false })).toEqual({ kind: 'offline' })
    expect(obsPresence('/overlay/chat/', data([]))).toEqual({ kind: 'missing' })
    expect(obsPresence('/overlay/chat/', data([source('A', '/overlay/chat/', [])]))).toEqual({ kind: 'missing' })
    expect(obsPresence('/overlay/chat/', data([source('A', '/overlay/chat/', ['Talk'])]))).toEqual({ kind: 'in', scenes: 1, live: false })
    expect(obsPresence('/overlay/chat/', data([source('A', '/overlay/chat/?x', ['Game', 'Talk'])]))).toEqual({ kind: 'in', scenes: 2, live: true })
    expect(obsPresence('/overlay/chat/', data([source('A', '/overlay/chat/', []), source('B', '/overlay/chat/', [])]))).toEqual({
      kind: 'duplicate',
      sources: 2,
    })
  })

  it('matches a leaderboard by its board and period', () => {
    const lb = data([source('A', '/overlay/leaderboard/?board=bits&period=stream', ['Game'])])
    expect(obsPresence('/overlay/leaderboard/?board=bits&period=stream', lb).kind).toBe('in')
    expect(obsPresence('/overlay/leaderboard/?board=chat&period=stream', lb).kind).toBe('missing')
  })

  it('takes whether OBS is connected from the live state when it is known, over an older read', () => {
    const inScene = data([source('A', '/overlay/chat/', ['Game'])])
    // The read saw OBS, but it has gone since.
    expect(obsPresence('/overlay/chat/', inScene, false)).toEqual({ kind: 'offline' })
    // OBS is back, but the read is from before: nothing to show until the next one.
    expect(obsPresence('/overlay/chat/', { ...inScene, connected: false }, true)).toEqual({ kind: 'checking' })
    expect(obsPresence('/overlay/chat/', undefined, true)).toEqual({ kind: 'checking' })
    expect(obsPresence('/overlay/chat/', inScene, true)).toEqual({ kind: 'in', scenes: 1, live: true })
    // Unknown (loading, the Host's own connection lost): the read decides.
    expect(obsPresence('/overlay/chat/', inScene, undefined)).toEqual({ kind: 'in', scenes: 1, live: true })
    expect(obsPresence('/overlay/chat/', { ...inScene, connected: false }, undefined)).toEqual({ kind: 'offline' })
  })
})

describe('obsProblems', () => {
  const t = (key: string, values?: Record<string, unknown>) => `${key} ${JSON.stringify(values ?? {})}`
  const data = (sources: ReturnType<typeof source>[]) => ({ connected: true, local: true, live_scene: 'Talk', scenes: ['Game', 'Talk'], sources })
  const rule = (scenes: string[], enabled = true) => ({
    id: 'r', name: 'Talk music', autoplay: true, enabled, playlist: 'p', scenes, shuffle: false, stop_on_leave: false, volume: 100,
  })

  it('lists an overlay with two sources, and background music missing from a live scene with a playlist', () => {
    const problems = obsProblems(
      data([source('A', '/overlay/checkin/', []), source('B', '/overlay/checkin/', []), source('M', '/overlay/bgm/', ['Game'])]),
      [rule(['talk'])],
      new Set(),
      t,
    )
    expect(problems.map((p) => [p.id, p.to])).toEqual([
      ['duplicate:checkin', '/obs-sources'],
      ['bgm:scene', '/obs-sources'],
    ])
  })

  it('has nothing once the causes are gone, or while OBS is offline', () => {
    const fixed = data([source('A', '/overlay/checkin/', []), source('M', '/overlay/bgm/', ['Talk'])])
    expect(obsProblems(fixed, [rule(['Talk'])], new Set(), t)).toEqual([])
    expect(obsProblems(data([]), [rule(['Talk'], false)], new Set(), t)).toEqual([])
    expect(obsProblems(data([]), [rule(['Talk'])], new Set(['bgm']), t)).toEqual([])
    expect(obsProblems(undefined, [rule(['Talk'])], new Set(), t)).toEqual([])
  })
})

describe('addOverlay', () => {
  it('creates the source at the suggested size, named after the overlay', async () => {
    const post = vi.spyOn(client, 'POST').mockResolvedValue({ data: undefined, response: new Response(null, { status: 204 }) } as never)
    const t = (key: string, values?: Record<string, unknown>) => (key === 'obsSources.sourceName' ? `${values!.name}（${values!.app}）` : key)
    const chat = overlayRows([]).find((r) => r.key === 'chat')!
    await addOverlay('Game', chat, t)
    expect(post).toHaveBeenCalledWith('/api/admin/obs/sources', {
      body: { scene: 'Game', overlay: '/overlay/chat/', name: 'obsSources.names.chat（app.name）', width: 400, height: 600 },
    })
    expect(sourceSize('audio')).toEqual([100, 100])
    expect(sourceSize({ width: 500, height: 300 })).toEqual([500, 300])
    post.mockRestore()
  })
})

describe('missingFrom', () => {
  it('leaves out an overlay the scene holds itself or through a group or a nested scene, and keeps one only elsewhere', () => {
    const data = {
      connected: true,
      local: true,
      live_scene: 'Live',
      scenes: ['Live', 'Game', 'Box'],
      sources: [
        source('Chat', '/overlay/chat/', ['Live']),
        source('Alerts', '/overlay/alerts/', ['Live'], [{ scene: 'Live', via: 'group' }]),
        source('Card', '/overlay/checkin/', ['Live', 'Box'], [{ scene: 'Live', via: 'nested' }]),
        source('Sound', '/overlay/sound/', ['Game']),
      ],
    }
    const paths = ['/overlay/chat/', '/overlay/alerts/', '/overlay/checkin/', '/overlay/sound/', '/overlay/bgm/']
    expect(missingFrom('Live', paths, data).map((r) => r.key)).toEqual(['sound', 'bgm'])
  })
})

describe('useObsSources', () => {
  it('reads once more after a read asked for right now while another was under way', async () => {
    const answers: ((v: unknown) => void)[] = []
    const get = vi.spyOn(client, 'GET').mockImplementation((() => new Promise((resolve) => answers.push(resolve))) as never)
    const shared = useObsSources(true)
    useObsSources(true)
    expect(get).toHaveBeenCalledTimes(1)
    const answer = (scenes: string[]) =>
      answers.at(-1)!({ data: { connected: true, local: true, live_scene: null, scenes, sources: [] }, response: new Response(null, { status: 200 }) })
    answer(['Old'])
    await vi.waitFor(() => expect(get).toHaveBeenCalledTimes(2))
    answer(['Old', 'New'])
    await vi.waitFor(() => expect(shared.value?.scenes).toEqual(['Old', 'New']))
    get.mockRestore()
  })
})
