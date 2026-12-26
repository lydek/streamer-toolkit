import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Schemas } from './api'
import { type TileData, avatarLine, commandsLine, queueLine, rewardsLine, songsLine, tileLines, tileName } from './homeLines'
import type { HomeLists } from './homeLists'
import type { LiveState } from './liveState'
import { TILES } from './tiles'
import { i18n } from '../i18n'

describe('tileLines', () => {
  it('has a line for every built tile, so none stays on 載入中', () => {
    const loading = { state: 'loading' } as const
    const data = {
      live: { status: 'open' },
      recent: loading,
      unfulfilled: loading,
      checkinToday: loading,
      sounds: loading,
      playlists: [],
      feed: loading,
      credits: loading,
      newViewers: loading,
      lists: {},
      stats: loading,
      summary: loading,
      mixer: loading,
    } as unknown as TileData
    const lines = tileLines(data, (key) => key)
    expect(TILES.filter((tile) => !tile.unbuilt && !lines[tile.id]).map((tile) => tile.id)).toEqual([])
    expect(lines.raids).toEqual({ state: 'ready', text: 'raids.tile' })
  })

  it('counts the redemptions waiting, names the first one, and says when none are left', () => {
    const loading = { state: 'loading' } as const
    const line = (unfulfilled: unknown) =>
      tileLines(
        { live: { status: 'open' }, recent: loading, checkinToday: loading, sounds: loading, playlists: [], feed: loading, credits: loading, newViewers: loading, lists: {}, stats: loading, summary: loading, mixer: loading, unfulfilled } as unknown as TileData,
        i18n.global.t,
      ).fulfill
    const unit = i18n.global.t('home.units.fulfill')
    // Counted before the list has any to name.
    expect(line({ state: 'ready', total: 3, items: [] })).toEqual({ state: 'ready', num: '3', unit, text: '' })
    expect(line({ state: 'ready', total: 1, items: [{ reward_title: '點歌', user_name: '小魚' }] })).toEqual({ state: 'ready', num: '1', unit, text: '最新：點歌（小魚）' })
    expect(line({ state: 'ready', total: 0, items: [] })).toEqual({ state: 'ready', text: i18n.global.t('home.noUnfulfilled') })
    expect(line({ state: 'failed' })).toEqual({ state: 'failed' })
  })

  it('counts the redemptions waiting on the redemption tile too, and the latest ones once none wait', () => {
    const loading = { state: 'loading' } as const
    const recent = { state: 'ready', items: [{ user_name: 'Kai', reward_title: '喝水' }] }
    const lines = (total: number) =>
      tileLines(
        { live: { status: 'open' }, recent, unfulfilled: { state: 'ready', total, items: [] }, checkinToday: loading, sounds: loading, playlists: [], feed: loading, credits: loading, newViewers: loading, lists: {}, stats: loading, summary: loading, mixer: loading } as unknown as TileData,
        i18n.global.t,
      )
    expect(lines(3).redemption).toEqual(lines(3).fulfill)
    expect(lines(0).redemption).toEqual({ state: 'ready', num: '1', unit: i18n.global.t('home.units.redemption'), text: 'Kai：喝水' })
  })

  it("masks today's new viewers with the tile's number", () => {
    const loading = { state: 'loading' } as const
    const line = (viewersMasked: boolean) =>
      tileLines(
        { live: { status: 'open' }, recent: loading, unfulfilled: loading, checkinToday: loading, sounds: loading, playlists: [], feed: loading, credits: loading, newViewers: { state: 'ready', today: 12, total: 340 }, viewersMasked, lists: {}, stats: loading, summary: loading, mixer: loading } as unknown as TileData,
        i18n.global.t,
      ).viewers
    expect(line(false)).toMatchObject({ num: '340', text: i18n.global.t('viewers.newCount', { n: '12' }) })
    expect(line(true)).toMatchObject({ num: '340', text: i18n.global.t('viewers.newCount', { n: '––' }) })
  })

  it("counts this stream's shoutouts over the clip's state, which stands alone before the first", () => {
    const loading = { state: 'loading' } as const
    const line = (shoutouts?: unknown[]) =>
      tileLines(
        { live: { status: 'open', clip: { state: 'idle' } }, recent: loading, unfulfilled: loading, checkinToday: loading, sounds: loading, playlists: [], feed: loading, credits: loading, newViewers: loading, lists: { shoutouts }, stats: loading, summary: loading, mixer: loading } as unknown as TileData,
        (key) => key,
      ).shoutouts
    expect(line([{}, {}])).toEqual({ state: 'ready', num: '2', unit: 'home.units.shoutouts', text: 'shoutouts.state.idle' })
    expect(line([])).toEqual({ state: 'ready', text: 'shoutouts.state.idle' })
    expect(line()).toEqual({ state: 'ready', text: 'shoutouts.state.idle' })
  })

  it("puts the session's alert and chat counts over the latest of each; none before the stream", () => {
    const loading = { state: 'loading' } as const
    const data = { live: { status: 'open' }, recent: loading, unfulfilled: loading, checkinToday: loading, sounds: loading, playlists: [], feed: loading, credits: loading, newViewers: loading, lists: {}, stats: loading, summary: loading, mixer: loading } as unknown as TileData
    const session = { alerts: 6, chatMessages: 1280 } as TileData['session']
    const lines = tileLines({ ...data, session }, (key) => key)
    expect(lines.alerts).toEqual({ state: 'ready', num: '6', unit: 'home.units.alerts', text: 'alerts.empty' })
    expect(lines.chat).toEqual({ state: 'ready', num: '1,280', unit: 'home.units.chat', text: 'home.chatEmpty' })
    const before = tileLines(data, (key) => key)
    expect(before.alerts).toEqual({ state: 'ready', text: 'alerts.empty' })
    expect(before.chat).toEqual({ state: 'ready', text: 'home.chatEmpty' })
  })
})

describe('the lines of the lists read for home', () => {
  const t = i18n.global.t
  afterEach(() => vi.useRealTimers())

  it('say what the tile is for while a list is missing', () => {
    expect(songsLine({}, t)).toEqual({ state: 'ready', text: t('songs.tile') })
    expect(commandsLine({}, t)).toEqual({ state: 'ready', text: t('bot.tile') })
    expect(rewardsLine({}, t)).toEqual({ state: 'ready', text: t('rewards.tile') })
  })

  it('count the songs waiting and name the one being sung', () => {
    const board = (singing: unknown) => ({ songs: { singing, queued: [{}, {}] } }) as unknown as HomeLists
    expect(songsLine(board({ title: '晴天' }), t)).toEqual({ state: 'ready', num: '2', unit: t('home.units.songs'), text: '正在演唱：晴天' })
    expect(songsLine(board(null), t)).toMatchObject({ num: '2', text: t('songs.nothingNow') })
  })

  it('count the commands and tell when the next timed message goes out', () => {
    vi.useFakeTimers({ now: Date.parse('2026-12-26T12:00:00Z') })
    const line = (...timers: [enabled: boolean, next_at: string | null][]) =>
      commandsLine({ commands: [{}, {}, {}], timers: timers.map(([enabled, next_at]) => ({ enabled, next_at })) } as unknown as HomeLists, t)
    // The soonest one that is on, whatever their order and time zone.
    expect(line([true, '2026-12-26T12:20:00Z'], [true, '2026-12-26T20:07:00+08:00'], [false, '2026-12-26T12:01:00Z'])).toEqual({
      state: 'ready',
      num: '3',
      unit: t('home.units.commands'),
      text: '定時訊息：7 分鐘後',
    })
    // Due, but not read again yet.
    expect(line([true, '2026-12-26T11:59:00Z'])).toMatchObject({ text: `定時訊息：${t('bot.timers.soon')}` })
    // Not live: none has a time.
    expect(line([true, null])).toMatchObject({ num: '3', text: t('bot.tile') })
  })

  it('count the rewards open to viewers and name the paused ones, not those turned off', () => {
    const reward = (title: string, is_enabled: boolean, is_paused: boolean) => ({ title, is_enabled, is_paused })
    const line = (...rewards: unknown[]) => rewardsLine({ rewards } as HomeLists, t)
    expect(line(reward('點歌', true, true), reward('喝水', true, false), reward('舊的', false, true))).toEqual({
      state: 'ready',
      num: '1',
      unit: t('home.units.rewards'),
      text: '已暫停：點歌',
    })
    expect(line(reward('喝水', true, false))).toMatchObject({ num: '1', text: t('rewards.tile') })
  })
})

describe('the 虛擬形象 tile', () => {
  const { t, te } = i18n.global
  const line = (live: unknown) => avatarLine(live as LiveState, t)

  it('has its own name, not that of its page', () => {
    expect(tileName('avatar', t, te)).toBe('虛擬形象')
  })

  it('shows the face with the connection and the health, and no face while not connected', () => {
    const avatar = { address: '', connected: true, expression: 'joy' }
    expect(line({ avatar, hp: 80 })).toEqual({ state: 'ready', num: '開心', text: 'VTuber Plus：已連線 · 血量：80' })
    expect(line({ avatar, hp: null })).toMatchObject({ num: '開心', text: 'VTuber Plus：已連線' })
    expect(line({ avatar: { ...avatar, connected: false } })).toEqual({ state: 'ready', text: 'VTuber Plus：未連線' })
    expect(line({})).toEqual({ state: 'ready', text: 'VTuber Plus：未連線' })
  })
})

describe('queueLine', () => {
  const status = (stage: Schemas['Stage'], waiting: number, playing?: string): Schemas['QueueStatus'] => ({
    stage,
    current: playing ? { stage, subject: { kind: 'sound', sound: playing, viewer: 'Kai' }, showMs: 1000, startedAt: '', problem: null } : null,
    waiting: Array.from({ length: waiting }, () => ({ stage, subject: { kind: 'sound' as const, sound: 'x', viewer: 'Kai' }, showMs: 1000, onAir: true })),
    gapMs: 0,
  })

  it('counts what waits on every overlay and names what plays on each', () => {
    const line = queueLine([status('alerts', 2, 'Bell'), status('checkin', 0), status('sound', 3, 'Pop')], i18n.global.t)
    expect(line).toMatchObject({ state: 'ready', num: '5' })
    expect(line).toMatchObject({ text: expect.stringContaining('Bell') })
    expect(line).toMatchObject({ text: expect.stringContaining('Pop') })
    expect(queueLine([status('alerts', 0), status('sound', 0)], (key) => key)).toMatchObject({ state: 'ready', text: 'home.queueIdle' })
    expect(queueLine(undefined, (key) => key)).toEqual({ state: 'loading' })
  })
})
