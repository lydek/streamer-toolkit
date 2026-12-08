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
})
