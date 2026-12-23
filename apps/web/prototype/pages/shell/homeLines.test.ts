import { expect, it } from 'vitest'
import { type TileData, tileLines } from './homeLines'

it('counts the redemptions waiting before their list has any to name', () => {
  const loading = { state: 'loading' } as const
  const data = {
    live: { status: 'open' },
    recent: loading,
    checkinToday: loading,
    sounds: loading,
    playlists: [],
    feed: loading,
    unfulfilled: { state: 'ready', total: 3, items: [] },
    extras: {},
    viewers: { total: 0, today: 0 },
    credits: loading,
    stats: loading,
    summary: loading,
    mixer: loading,
  } as unknown as TileData
  expect(tileLines(data, (key) => key).fulfill).toEqual({ state: 'ready', num: '3', unit: 'appBar.tile.unfulfilled', text: '' })
})
