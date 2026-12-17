import { expect, it } from 'vitest'
import { type SongSort, sortSongs } from './songSort'

const song = (id: string, over: { artist?: string; category_id?: string | null; last_sung_at?: string | null; request_count?: number }) =>
  ({ id, title: id, artist: '', category_id: null, last_sung_at: null, request_count: 0, ...over }) as Parameters<typeof sortSongs>[0][number]
const songs = [
  song('b', { artist: 'Mori', category_id: '2', last_sung_at: '2026-12-10T00:00:00Z', request_count: 2 }),
  song('a', { artist: 'aki', category_id: '1', request_count: 9 }),
  song('c', { artist: 'Aki', category_id: '1', last_sung_at: '2026-12-16T00:00:00Z', request_count: 2 }),
]
const ids = (by: SongSort['by'], order: SongSort['order']) =>
  sortSongs(songs, { by, order }, (id) => (id === '1' ? 'A' : 'B')).map((s) => s.id)

it.each([
  ['title', 'asc', ['a', 'b', 'c']],
  ['title', 'desc', ['c', 'b', 'a']],
  ['artist', 'asc', ['a', 'c', 'b']],
  ['category', 'desc', ['b', 'a', 'c']],
  ['last_sung', 'desc', ['c', 'b', 'a']],
  ['last_sung', 'asc', ['a', 'b', 'c']],
  ['requested', 'desc', ['a', 'b', 'c']],
] as const)('%s %s', (by, order, expected) => {
  expect(ids(by, order)).toEqual(expected)
})

it('leaves the list it was given as it was', () => {
  sortSongs(songs, { by: 'requested', order: 'desc' }, () => '')
  expect(songs.map((s) => s.id)).toEqual(['b', 'a', 'c'])
})
