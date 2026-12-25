import { describe, expect, it } from 'vitest'
import type { Schemas } from './api'
import { type TileData, queueLine, tileLines } from './homeLines'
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
        { live: { status: 'open' }, recent: loading, checkinToday: loading, sounds: loading, playlists: [], feed: loading, credits: loading, stats: loading, summary: loading, mixer: loading, unfulfilled } as unknown as TileData,
        i18n.global.t,
      ).fulfill
    const unit = i18n.global.t('home.units.fulfill')
    // Counted before the list has any to name.
    expect(line({ state: 'ready', total: 3, items: [] })).toEqual({ state: 'ready', num: '3', unit, text: '' })
    expect(line({ state: 'ready', total: 1, items: [{ reward_title: '點歌', user_name: '小魚' }] })).toEqual({ state: 'ready', num: '1', unit, text: '最新：點歌（小魚）' })
    expect(line({ state: 'ready', total: 0, items: [] })).toEqual({ state: 'ready', text: i18n.global.t('home.noUnfulfilled') })
    expect(line({ state: 'failed' })).toEqual({ state: 'failed' })
  })

  it("puts the session's alert and chat counts over the latest of each; none before the stream", () => {
    const loading = { state: 'loading' } as const
    const data = { live: { status: 'open' }, recent: loading, unfulfilled: loading, checkinToday: loading, sounds: loading, playlists: [], feed: loading, credits: loading, stats: loading, summary: loading, mixer: loading } as unknown as TileData
    const session = { alerts: 6, chatMessages: 1280 } as TileData['session']
    const lines = tileLines({ ...data, session }, (key) => key)
    expect(lines.alerts).toEqual({ state: 'ready', num: '6', unit: 'home.units.alerts', text: 'alerts.empty' })
    expect(lines.chat).toEqual({ state: 'ready', num: '1,280', unit: 'home.units.chat', text: 'home.chatEmpty' })
    const before = tileLines(data, (key) => key)
    expect(before.alerts).toEqual({ state: 'ready', text: 'alerts.empty' })
    expect(before.chat).toEqual({ state: 'ready', text: 'home.chatEmpty' })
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
