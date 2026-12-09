import { describe, expect, it } from 'vitest'
import { type TileData, tileLines } from './homeLines'
import { TILES } from './tiles'

describe('tileLines', () => {
  it('has a line for every built tile, so none stays on 載入中', () => {
    const loading = { state: 'loading' } as const
    const data = {
      live: { status: 'open' },
      recent: loading,
      checkinToday: loading,
      sounds: loading,
      playlists: [],
      feed: loading,
      credits: loading,
      stats: loading,
      mixer: loading,
    } as unknown as TileData
    const lines = tileLines(data, (key) => key)
    expect(TILES.filter((tile) => !tile.unbuilt && !lines[tile.id]).map((tile) => tile.id)).toEqual([])
    expect(lines.raids).toEqual({ state: 'ready', text: 'raids.tile' })
  })

  it("puts the session's alert and chat counts over the latest of each; none before the stream", () => {
    const loading = { state: 'loading' } as const
    const data = { live: { status: 'open' }, recent: loading, checkinToday: loading, sounds: loading, playlists: [], feed: loading, credits: loading, stats: loading, mixer: loading } as unknown as TileData
    const session = { alerts: 6, chatMessages: 1280 } as TileData['session']
    const lines = tileLines({ ...data, session }, (key) => key)
    expect(lines.alerts).toEqual({ state: 'ready', num: '6', unit: 'home.units.alerts', text: 'alerts.empty' })
    expect(lines.chat).toEqual({ state: 'ready', num: '1,280', unit: 'home.units.chat', text: 'home.chatEmpty' })
    const before = tileLines(data, (key) => key)
    expect(before.alerts).toEqual({ state: 'ready', text: 'alerts.empty' })
    expect(before.chat).toEqual({ state: 'ready', text: 'home.chatEmpty' })
  })
})
